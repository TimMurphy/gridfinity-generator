use std::ops::RangeInclusive;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui;
use gridfinity::{
    BaseplateOptions, BaseplateUnits, BinOptions, BinUnits, GRID_PITCH, Magnet, SMALLEST_SCOOP,
    Screw, UNIT_HEIGHT, largest_scoop,
};

use crate::dialog;
use crate::label::LabelForm;
use crate::part::{Colours, Part};
use crate::preview::Preview;
use crate::save::{Format, save_part};
use crate::slicer;

/// The largest part the app offers: the most whole units that fit in 1,000 mm
/// each way. The library has no upper limit.
const MAX_UNITS: BinUnits = BinUnits {
    length: (1000.0 / GRID_PITCH) as u32,
    width: (1000.0 / GRID_PITCH) as u32,
    height: (1000.0 / UNIT_HEIGHT) as u32,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bin,
    Baseplate,
}

/// What to tell the user after saving or sending a part, or `None` if they
/// cancelled.
type Outcome = Option<Result<String, String>>;

pub struct App {
    /// Whether the window has been asked to maximise since it became visible.
    maximised: bool,
    kind: Kind,
    /// Baseplates ignore the height, but it is kept for the next bin.
    units: BinUnits,
    /// Bins and baseplates share this, so that they match.
    magnet_holes: bool,
    magnet: Magnet,
    /// Only baseplates use these.
    screw_holes: bool,
    /// As chosen, which can be a smaller head than this screw allows.
    screw: Screw,
    /// Only bins use these.
    stacking_lip: bool,
    scoop: bool,
    /// As chosen, which can be more than this bin allows.
    scoop_radius: f64,
    label: LabelForm,
    colours: Colours,
    preview: Preview,
    /// Set while a part is being saved or sent, including while the save dialog
    /// is open.
    busy: Option<Receiver<Outcome>>,
    outcome: Outcome,
    /// Locked while a file is being written or sent.
    writing: Arc<Mutex<()>>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            maximised: false,
            kind: Kind::Bin,
            units: BinUnits {
                length: 1,
                width: 1,
                height: 3,
            },
            magnet_holes: false,
            magnet: Magnet::STANDARD,
            screw_holes: false,
            screw: Screw::STANDARD,
            stacking_lip: true,
            scoop: false,
            scoop_radius: 10.0,
            label: LabelForm::default(),
            colours: Colours::default(),
            preview: Preview::default(),
            busy: None,
            outcome: None,
            writing: Arc::default(),
        }
    }
}

impl App {
    fn show(&mut self, ui: &mut egui::Ui) {
        self.check_outcome();

        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut self.kind, Kind::Bin, "Hollow bin");
            ui.radio_value(&mut self.kind, Kind::Baseplate, "Baseplate");
            colour_button(ui, "Colour", &mut self.colours.body);
        });
        ui.add_space(8.0);

        let (min, max) = (BinUnits::MIN, MAX_UNITS);
        ui.horizontal_wrapped(|ui| {
            let units = &mut self.units;
            units_box(ui, "Length", &mut units.length, min.length..=max.length);
            ui.label("×");
            units_box(ui, "Width", &mut units.width, min.width..=max.width);
            if self.kind == Kind::Bin {
                ui.label("×");
                units_box(ui, "Height", &mut units.height, min.height..=max.height);
            }
            ui.label("units");
        });
        ui.horizontal_wrapped(|ui| {
            if self.kind == Kind::Bin {
                ui.checkbox(&mut self.stacking_lip, "Stacking lip");
                ui.checkbox(&mut self.label.tab, "Label tab");
                ui.checkbox(&mut self.scoop, "Scoop")
                    .on_hover_text("A curve opposite the label tab, for sliding small parts out");
                if self.scoop {
                    self.scoop_box(ui);
                }
            }
            ui.checkbox(&mut self.magnet_holes, "Magnet holes")
                .on_hover_text(
                    "Four in each grid square, in the bottom of a bin or the sockets of a baseplate",
                );
            if self.magnet_holes {
                self.magnet_boxes(ui);
            }
            if self.kind == Kind::Baseplate {
                ui.checkbox(&mut self.screw_holes, "Screw holes")
                    .on_hover_text("One in the middle of each grid square, to screw the baseplate down");
                if self.screw_holes {
                    self.screw_boxes(ui);
                }
            }
        });
        if self.kind == Kind::Bin && self.label.tab {
            self.label
                .show(ui, &mut self.colours.text, self.stacking_lip);
        }
        let part = self.part();
        if let Part::Bin(options) = &part {
            self.label.show_fit(ui, options);
        }
        // To the nearest hundredth, without zeros on the end.
        let size = part.outside_size();
        let [length, width, height] = size.map(|x| (x * 100.0).round() / 100.0);
        ui.label(format!("Size: {length} × {width} × {height} mm"));
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            for format in Format::ALL {
                let button = egui::Button::new(format!("Save {}…", format.name()));
                if ui.add_enabled(self.busy.is_none(), button).clicked() {
                    self.start_save(ui.ctx().clone(), format);
                }
            }
            let button = egui::Button::new("Send to slicer");
            if ui.add_enabled(self.busy.is_none(), button).clicked() {
                self.start_send(ui.ctx().clone());
            }
            if ui.button("Reset view").clicked() {
                self.preview.reset_view();
            }
        });

        match &self.outcome {
            Some(Ok(message)) => {
                ui.label(message);
            }
            Some(Err(message)) => {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
            None => {}
        }
        ui.add_space(8.0);

        self.preview.show(ui, &part, self.colours);
    }

    /// The chosen radius, or the most that fits in this bin.
    fn scoop_radius(&self) -> f64 {
        self.scoop_radius.min(largest_scoop(self.units))
    }

    fn scoop_box(&mut self, ui: &mut egui::Ui) {
        let label = ui.label("Scoop radius");
        let largest = largest_scoop(self.units);
        let mut radius = self.scoop_radius();
        let number = egui::DragValue::new(&mut radius)
            .range(SMALLEST_SCOOP..=largest)
            .speed(0.05)
            .max_decimals(1)
            .suffix(" mm");
        let response = ui.add(number).labelled_by(label.id);
        // Typing a height can pass through lower ones, which must not lose the
        // choice.
        if response.changed() {
            self.scoop_radius = radius;
        }
        response.on_hover_text(format!("Up to {largest:.1} mm in this bin"));
    }

    fn magnet_boxes(&mut self, ui: &mut egui::Ui) {
        let magnet = &mut self.magnet;
        let hint = "The size of the magnet itself. The hole is made a little larger.";
        for (name, value, range) in [
            ("Magnet diameter", &mut magnet.diameter, Magnet::DIAMETERS),
            (
                "Magnet thickness",
                &mut magnet.thickness,
                Magnet::THICKNESSES,
            ),
        ] {
            millimetres_box(ui, name, value, range).on_hover_text(hint);
        }
    }

    fn screw_boxes(&mut self, ui: &mut egui::Ui) {
        let hint = "The size of the screw itself. The hole is made a little larger.";
        let diameter = &mut self.screw.diameter;
        millimetres_box(ui, "Screw diameter", diameter, Screw::DIAMETERS).on_hover_text(hint);
        let heads = self.screw.head_diameters();
        let mut head = self.screw.head_diameter.max(*heads.start());
        let response = millimetres_box(ui, "Head diameter", &mut head, heads);
        // Typing a wider screw must not lose the choice.
        if response.changed() {
            self.screw.head_diameter = head;
        }
        response.on_hover_text(hint);
    }

    fn part(&self) -> Part {
        match self.kind {
            Kind::Bin => Part::Bin(BinOptions {
                units: self.units,
                stacking_lip: self.stacking_lip,
                label_tab: self.label.label_tab(),
                scoop: self.scoop.then_some(self.scoop_radius()),
                magnet: self.magnet_holes.then_some(self.magnet),
            }),
            Kind::Baseplate => Part::Baseplate(BaseplateOptions {
                units: BaseplateUnits {
                    length: self.units.length,
                    width: self.units.width,
                },
                magnet: self.magnet_holes.then_some(self.magnet),
                screw: self.screw_holes.then_some(self.screw),
            }),
        }
    }

    /// Asks where to save, then writes the file.
    fn start_save(&mut self, ctx: egui::Context, format: Format) {
        let (part, colours) = (self.part(), self.colours);
        let writing = Arc::clone(&self.writing);
        self.start(ctx, move || {
            let file_name = format!("{}.{}", part.file_stem(), format.extension());
            match dialog::ask_where_to_save(&file_name, format) {
                Ok(Some(path)) => {
                    let _writing = writing.lock();
                    let saved = save_part(&path, &part, colours, format);
                    Some(saved.map(|path| format!("Saved {}", path.display())))
                }
                Ok(None) => None,
                Err(message) => Some(Err(message)),
            }
        });
    }

    fn start_send(&mut self, ctx: egui::Context) {
        let (part, colours) = (self.part(), self.colours);
        let writing = Arc::clone(&self.writing);
        self.start(ctx, move || {
            let _writing = writing.lock();
            let sent = slicer::send(&part, colours);
            Some(sent.map(|()| "Sent to your slicer".to_owned()))
        });
    }

    /// Saves or sends a part on another thread, so that the window keeps
    /// responding.
    fn start(&mut self, ctx: egui::Context, work: impl FnOnce() -> Outcome + Send + 'static) {
        let (sender, receiver) = channel();
        self.busy = Some(receiver);
        self.outcome = None;
        thread::spawn(move || {
            let outcome = work();
            // This only fails if the app has closed.
            let _ = sender.send(outcome);
            ctx.request_repaint();
        });
    }

    fn check_outcome(&mut self) {
        let Some(receiver) = &self.busy else { return };
        self.outcome = match receiver.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Some(Err("Saving or sending stopped unexpectedly.".to_owned()))
            }
        };
        self.busy = None;
    }
}

/// A labelled box for typing a whole number of units.
fn units_box(ui: &mut egui::Ui, name: &str, value: &mut u32, range: RangeInclusive<u32>) {
    let label = ui.label(name);
    ui.add(egui::DragValue::new(value).range(range))
        .labelled_by(label.id);
}

/// A labelled box for typing a size to the nearest hundredth.
fn millimetres_box(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
) -> egui::Response {
    let label = ui.label(name);
    let number = egui::DragValue::new(value)
        .range(range)
        .speed(0.05)
        .max_decimals(2)
        .suffix(" mm");
    ui.add(number).labelled_by(label.id)
}

/// A labelled box that opens a colour picker.
pub fn colour_button(ui: &mut egui::Ui, name: &str, colour: &mut [u8; 3]) {
    let label = ui.label(name);
    let button = ui.color_edit_button_srgb(colour).labelled_by(label.id);
    // egui's own outline would not show against the background.
    let visuals = ui.style().interact(&button);
    ui.painter().rect_stroke(
        button.rect.expand(visuals.expansion),
        visuals.corner_radius,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // eframe hides the window until the first frame is drawn, and some X11
        // window managers ignore a hidden window's request to start maximised.
        if !self.maximised {
            self.maximised = true;
            ui.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }

        egui::CentralPanel::default().show(ui, |ui| self.show(ui));
    }

    /// Waits for a file that is being written, as closing ends its thread.
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(gl) = gl {
            self.preview.destroy(gl);
        }
        // Keep the lock, so that no new write can start while the app closes.
        std::mem::forget(self.writing.lock());
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use gridfinity::{LabelTab, Side, TabPosition, TabText, TextStyle};

    use super::*;
    use crate::fonts::{FontList, Fonts};

    fn harness(app: App) -> Harness<'static, App> {
        // The preview repaints until its model is built, however long that takes.
        Harness::builder()
            .with_max_steps(100_000)
            .build_ui_state(|ui, app: &mut App| app.show(ui), app)
    }

    /// Clicks a box, replaces its number and presses Enter.
    fn type_units(harness: &mut Harness<'_, App>, name: &str, text: &str) {
        let role = egui::accesskit::Role::SpinButton;
        harness.get_by_role_and_label(role, name).click();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.event(egui::Event::Text(text.to_owned()));
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
    }

    #[test]
    fn typing_units_updates_the_size() {
        let mut harness = harness(App::default());
        harness.get_by_label("Size: 41.5 × 41.5 × 24.55 mm");

        type_units(&mut harness, "Length", "3");
        type_units(&mut harness, "Width", "2");
        type_units(&mut harness, "Height", "4");

        harness.get_by_label("Size: 125.5 × 83.5 × 31.55 mm");
        assert_eq!(harness.state().part().file_stem(), "bin-3x2x4");
    }

    #[test]
    fn a_baseplate_keeps_the_length_and_width() {
        let mut harness = harness(App::default());
        type_units(&mut harness, "Length", "3");
        type_units(&mut harness, "Width", "2");

        harness.get_by_label("Baseplate").click();
        harness.run();
        harness.get_by_label("Size: 126 × 84 × 5 mm");
        assert!(harness.query_by_label("Height").is_none());
        assert!(harness.query_by_label("Stacking lip").is_none());
        assert_eq!(harness.state().part().file_stem(), "baseplate-3x2");

        harness.get_by_label("Hollow bin").click();
        harness.run();
        harness.get_by_label("Size: 125.5 × 83.5 × 24.55 mm");
    }

    #[test]
    fn a_scoop_can_be_as_large_as_the_bin_allows() {
        let mut harness = harness(App::default());
        assert!(harness.query_by_label("Scoop radius").is_none());
        harness.get_by_label("Scoop").click();
        harness.run();
        let scoop = |harness: &Harness<'_, App>| match harness.state().part() {
            Part::Bin(options) => options.scoop.unwrap(),
            Part::Baseplate(_) => panic!("expected a bin"),
        };
        assert_eq!(scoop(&harness), 10.0);
        type_units(&mut harness, "Scoop radius", "99");
        assert!((scoop(&harness) - 12.8).abs() < 1e-9);
        // A lower bin makes it smaller.
        type_units(&mut harness, "Height", "2");
        assert!((scoop(&harness) - 5.8).abs() < 1e-9);
        assert_eq!(harness.state().part().file_stem(), "bin-1x1x2-scoop");
        harness.get_by_label("Size: 41.5 × 41.5 × 17.55 mm");
        // The choice comes back when there is space for it again.
        type_units(&mut harness, "Height", "3");
        assert!((scoop(&harness) - 12.8).abs() < 1e-9);
    }

    #[test]
    fn the_stacking_lip_is_optional() {
        let mut harness = harness(App::default());
        harness.get_by_label("Stacking lip").click();
        harness.run();
        harness.get_by_label("Size: 41.5 × 41.5 × 21 mm");
        assert_eq!(harness.state().part().file_stem(), "bin-1x1x3-no-lip");
    }

    #[test]
    fn bins_and_baseplates_share_the_magnet_holes() {
        let mut harness = harness(App::default());
        harness.get_by_label("Magnet holes").click();
        harness.run();
        harness.get_by_label("Size: 41.5 × 41.5 × 24.55 mm");
        assert_eq!(harness.state().part().file_stem(), "bin-1x1x3-magnets");

        harness.get_by_label("Baseplate").click();
        harness.run();
        harness.get_by_label("Size: 42 × 42 × 8.4 mm");
        assert_eq!(harness.state().part().file_stem(), "baseplate-1x1-magnets");
        // The floor is as thick as the magnets need.
        type_units(&mut harness, "Magnet diameter", "8");
        type_units(&mut harness, "Magnet thickness", "3");
        harness.get_by_label("Size: 42 × 42 × 9.4 mm");
        type_units(&mut harness, "Magnet diameter", "99");
        let Part::Baseplate(options) = harness.state().part() else {
            panic!("expected a baseplate");
        };
        let magnet = Magnet {
            diameter: 8.0,
            thickness: 3.0,
        };
        assert_eq!(options.magnet, Some(magnet));

        harness.get_by_label("Magnet holes").click();
        harness.run();
        harness.get_by_label("Size: 42 × 42 × 5 mm");
        assert!(harness.query_by_label("Magnet diameter").is_none());
    }

    #[test]
    fn only_baseplates_have_screw_holes() {
        let mut harness = harness(App::default());
        assert!(harness.query_by_label("Screw holes").is_none());
        harness.get_by_label("Baseplate").click();
        harness.run();
        assert!(harness.query_by_label("Screw diameter").is_none());
        harness.get_by_label("Screw holes").click();
        harness.run();
        harness.get_by_label("Size: 42 × 42 × 7.55 mm");
        assert_eq!(harness.state().part().file_stem(), "baseplate-1x1-screws");

        let head = |harness: &Harness<'_, App>| match harness.state().part() {
            Part::Baseplate(options) => options.screw.unwrap().countersink_diameter(),
            Part::Bin(_) => panic!("expected a baseplate"),
        };
        type_units(&mut harness, "Head diameter", "5");
        assert_eq!(head(&harness), 5.5);
        // A wide screw needs a wider head, but the choice comes back.
        type_units(&mut harness, "Screw diameter", "5");
        assert_eq!(head(&harness), 6.5);
        type_units(&mut harness, "Screw diameter", "3");
        assert_eq!(head(&harness), 5.5);

        // The floor is as thick as the deeper kind of hole needs.
        harness.get_by_label("Magnet holes").click();
        harness.run();
        harness.get_by_label("Size: 42 × 42 × 8.4 mm");
        let stem = harness.state().part().file_stem();
        assert_eq!(stem, "baseplate-1x1-magnets-screws");
        harness.get_by_label("Hollow bin").click();
        harness.run();
        assert_eq!(harness.state().part().file_stem(), "bin-1x1x3-magnets");
    }

    #[test]
    fn the_baseplate_controls_fit_in_the_smallest_window() {
        let app = App {
            kind: Kind::Baseplate,
            magnet_holes: true,
            screw_holes: true,
            ..App::default()
        };
        let harness = Harness::builder()
            .with_size([304.0, 468.0])
            .build_ui_state(|ui, app: &mut App| app.show(ui), app);
        for name in ["Screw holes", "Send to slicer", "Reset view"] {
            let rect = harness.get_by_label(name).rect();
            assert!(
                rect.right() <= 304.0 && rect.bottom() <= 300.0,
                "{name} {rect:?}"
            );
        }
    }

    /// An app with one font, so that tests do not depend on the system.
    fn app_with_font() -> App {
        let mut app = App::default();
        app.label.fonts = Fonts::Ready(FontList::built_in());
        app
    }

    #[test]
    fn label_controls_stay_hidden_until_asked_for() {
        let mut harness = harness(app_with_font());
        let controls = [
            "Side",
            "Position",
            "Text",
            "Font",
            "Bold",
            "Italic",
            "Underline",
            "Size",
            "Raised",
            "Engraved",
            "Text height",
            "Text colour",
        ];
        for name in controls {
            assert!(harness.query_all_by_label(name).next().is_none(), "{name}");
        }

        harness.get_by_label("Label tab").click();
        harness.run();
        for name in controls {
            assert!(harness.query_all_by_label(name).next().is_some(), "{name}");
        }
        // Without any text, the tab is plain.
        assert_eq!(harness.state().part().file_stem(), "bin-1x1x3-tab");
    }

    #[test]
    fn typing_a_label_puts_text_on_the_chosen_side() {
        let mut app = app_with_font();
        app.label.tab = true;
        let mut harness = harness(app);
        let role = egui::accesskit::Role::TextInput;
        harness.get_by_role_and_label(role, "Text").click();
        harness.run();
        harness.event(egui::Event::Text("M3 bolts, 10 mm".to_owned()));
        harness.get_by_label("Engraved").click();
        harness.get_by_label("Underline").click();
        harness.run();
        type_units(&mut harness, "Text depth", "0.4");
        harness
            .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Side")
            .click();
        harness.run();
        harness.get_by_label("Left").click();
        harness.run();

        let part = harness.state().part();
        assert_eq!(part.file_stem(), "bin-1x1x3-M3-bolts-10-mm");
        let Part::Bin(options) = part else {
            panic!("expected a bin");
        };
        let tab = options.label_tab.unwrap();
        assert_eq!(tab.side, Side::Left);
        let text = tab.text.unwrap();
        assert_eq!(text.text, "M3 bolts, 10 mm");
        assert_eq!(text.style, TextStyle::Engraved);
        assert!(text.underlined);
        assert_eq!(text.depth, 0.4);
        harness.get_by_label_contains("Text made smaller to fit");
    }

    #[test]
    fn the_position_changes_the_height_of_the_tab() {
        let mut app = app_with_font();
        app.label.tab = true;
        let mut harness = harness(app);
        let role = egui::accesskit::Role::ComboBox;
        let warning = "Bins cannot stack on this tab. For that, use Recessed.";
        harness.get_by_label("Size: 41.5 × 41.5 × 24.55 mm");
        assert!(harness.query_by_label(warning).is_none());

        for (name, position, size) in [
            ("Top aligned", TabPosition::TopAligned, "24.55"),
            ("Bottom aligned", TabPosition::BottomAligned, "25.95"),
        ] {
            harness.get_by_role_and_label(role, "Position").click();
            harness.run();
            harness.get_by_label(name).click();
            harness.run();
            let Part::Bin(options) = harness.state().part() else {
                panic!("expected a bin");
            };
            assert_eq!(options.label_tab.unwrap().position, position);
            harness.get_by_label(&format!("Size: 41.5 × 41.5 × {size} mm"));
            harness.get_by_label(warning);
        }

        // Without a lip, there is nothing to stack on anyway.
        harness.get_by_label("Stacking lip").click();
        harness.run();
        assert!(harness.query_by_label(warning).is_none());
    }

    #[test]
    fn the_label_controls_fit_in_the_smallest_window() {
        let mut app = app_with_font();
        app.label.tab = true;
        let harness = Harness::builder()
            .with_size([304.0, 468.0])
            .build_ui_state(|ui, app: &mut App| app.show(ui), app);
        for name in [
            "Underline",
            "Raised",
            "Engraved",
            "Send to slicer",
            "Reset view",
        ] {
            let rect = harness.get_by_label(name).rect();
            assert!(
                rect.right() <= 304.0 && rect.bottom() <= 354.0,
                "{name} {rect:?}"
            );
        }
    }

    #[test]
    fn units_stay_within_the_limits() {
        let mut harness = harness(App::default());
        for name in ["Length", "Width", "Height"] {
            type_units(&mut harness, name, "9999");
        }
        assert_eq!(harness.state().units, MAX_UNITS);
        for name in ["Length", "Width", "Height"] {
            type_units(&mut harness, name, "0");
        }
        assert_eq!(harness.state().units, BinUnits::MIN);
    }

    #[test]
    fn every_control_fits_in_the_smallest_window() {
        let harness = Harness::builder()
            .with_size([304.0, 468.0])
            .build_ui_state(|ui, app: &mut App| app.show(ui), App::default());
        let role = egui::accesskit::Role::SpinButton;
        for node in [
            harness.get_by_label("Hollow bin"),
            harness.get_by_label("Baseplate"),
            harness.get_by_role_and_label(role, "Length"),
            harness.get_by_role_and_label(role, "Width"),
            harness.get_by_role_and_label(role, "Height"),
            harness.get_by_label("units"),
            harness.get_by_label("Stacking lip"),
            harness.get_by_label("Label tab"),
            harness.get_by_label("Scoop"),
            harness.get_by_label("Magnet holes"),
            harness.get_by_label("Save STL…"),
            harness.get_by_label("Save 3MF…"),
            harness.get_by_label("Send to slicer"),
            harness.get_by_label("Reset view"),
        ] {
            let rect = node.rect();
            // The rest of the height is for the preview.
            assert!(rect.right() <= 304.0 && rect.bottom() <= 228.0, "{rect:?}");
        }
    }

    #[test]
    fn closing_waits_for_a_file_being_written() {
        let mut app = App::default();
        let writing = Arc::clone(&app.writing);
        let (started, wait_for_start) = channel();
        let writer = thread::spawn(move || {
            let _writing = writing.lock();
            started.send(()).unwrap();
            thread::sleep(std::time::Duration::from_millis(100));
            std::time::Instant::now()
        });
        wait_for_start.recv().unwrap();
        eframe::App::on_exit(&mut app, None);
        let closed = std::time::Instant::now();
        assert!(closed >= writer.join().unwrap());
    }

    #[test]
    fn the_largest_parts_fit_in_1000_mm() {
        let mut app = App {
            units: MAX_UNITS,
            ..App::default()
        };
        let [length, width, height] = app.part().outside_size();
        assert_eq!((length, width), (965.5, 965.5));
        assert!(height > 993.0 && height < 1000.0);
        // The tallest label there is.
        let list = FontList::built_in();
        let tab = LabelTab {
            side: Side::Back,
            position: TabPosition::BottomAligned,
            text: Some(TabText {
                text: "Label".to_owned(),
                font: list.families[0].load(false, false).unwrap(),
                size: 5.0,
                underlined: false,
                style: TextStyle::Raised,
                depth: 99.0,
            }),
        };
        let Part::Bin(mut options) = app.part() else {
            panic!("expected a bin");
        };
        options.label_tab = Some(tab);
        let [_, _, height] = options.outside_size();
        assert!(height > 999.9 && height < 1000.0);
        app.kind = Kind::Baseplate;
        assert_eq!(app.part().outside_size(), [966.0, 966.0, 5.0]);
    }

    #[test]
    fn shows_the_save_result_and_allows_another_save() {
        let (sender, receiver) = channel();
        let app = App {
            busy: Some(receiver),
            ..App::default()
        };
        let mut harness = harness(app);
        assert!(harness.state().busy.is_some());

        sender.send(Some(Err("Disk full".to_owned()))).unwrap();
        harness.run();
        harness.get_by_label("Disk full");
        assert!(harness.state().busy.is_none());
    }
}
