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
use crate::shadow::ShadowForm;
use crate::slicer;

/// The largest part the app offers: the most whole units that fit in 1,000 mm
/// each way. The library has no upper limit.
pub const MAX_UNITS: BinUnits = BinUnits {
    length: (1000.0 / GRID_PITCH) as u32,
    width: (1000.0 / GRID_PITCH) as u32,
    height: (1000.0 / UNIT_HEIGHT) as u32,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bin,
    ShadowBox,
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
    /// Only hollow bins use these.
    stacking_lip: bool,
    scoop: bool,
    /// As chosen, which can be more than this bin allows.
    scoop_radius: f64,
    label: LabelForm,
    /// Only shadow boxes use these.
    shadow_lip: bool,
    shadow: ShadowForm,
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
            shadow_lip: false,
            shadow: ShadowForm::default(),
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
        // Whatever the part, as saving has to wait for the file dialog.
        self.shadow.check_loading();

        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut self.kind, Kind::Bin, "Hollow bin");
            ui.radio_value(&mut self.kind, Kind::ShadowBox, "Shadow box")
                .on_hover_text("A solid bin with pockets in the shape of your items");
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
            if self.kind != Kind::Baseplate {
                ui.label("×");
                units_box(ui, "Height", &mut units.height, min.height..=max.height);
            }
            ui.label("units");
        });
        ui.horizontal_wrapped(|ui| {
            if self.kind == Kind::ShadowBox {
                ui.checkbox(&mut self.shadow_lip, "Stacking lip");
            }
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
        // Only one file dialog can be open at a time.
        let is_free = self.busy.is_none() && !self.shadow.is_loading();
        if self.kind == Kind::ShadowBox {
            self.shadow.show(ui, self.units, self.busy.is_none());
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
                if ui.add_enabled(is_free, button).clicked() {
                    self.start_save(ui.ctx().clone(), format);
                }
            }
            let button = egui::Button::new("Send to slicer");
            if ui.add_enabled(is_free, button).clicked() {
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

        if self.kind != Kind::ShadowBox {
            self.preview.show(ui, &part, self.colours);
            return;
        }
        if self.shadow.show_photo(ui, &mut self.units, self.shadow_lip) {
            return;
        }
        // The plan and the preview share the space, along its longer side.
        let space = ui.available_rect_before_wrap();
        let (plan, view) = if space.width() > space.height() {
            space.split_left_right_at_fraction(0.5)
        } else {
            space.split_top_bottom_at_fraction(0.5)
        };
        let within = |rect: egui::Rect| egui::UiBuilder::new().max_rect(rect);
        ui.scope_builder(within(view), |ui| {
            self.preview.show(ui, &part, self.colours);
        });
        if let Part::ShadowBox(options) = &part {
            ui.scope_builder(within(plan), |ui| self.shadow.show_plan(ui, options));
        }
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
            Kind::ShadowBox => Part::ShadowBox(self.shadow.options(
                self.units,
                self.shadow_lip,
                self.magnet_holes.then_some(self.magnet),
            )),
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
pub fn millimetres_box(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
) -> egui::Response {
    let label = ui.label(name);
    ui.add(millimetres(value, range)).labelled_by(label.id)
}

pub fn millimetres(value: &mut f64, range: RangeInclusive<f64>) -> egui::DragValue<'_> {
    egui::DragValue::new(value)
        .range(range)
        .speed(0.05)
        .max_decimals(2)
        .suffix(" mm")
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
            _ => panic!("expected a bin"),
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
            _ => panic!("expected a baseplate"),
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
            .with_size([304.0, 492.0])
            .build_ui_state(|ui, app: &mut App| app.show(ui), app);
        for name in ["Screw holes", "Send to slicer", "Reset view"] {
            let rect = harness.get_by_label(name).rect();
            assert!(
                rect.right() <= 304.0 && rect.bottom() <= 300.0,
                "{name} {rect:?}"
            );
        }
    }

    fn shadow_box() -> Harness<'static, App> {
        let mut app = App {
            kind: Kind::ShadowBox,
            ..App::default()
        };
        app.shadow
            .open_for_test(crate::photo_import::tests::loaded());
        let mut harness = harness(app);
        for _ in 0..1000 {
            harness.run();
            if harness.query_by_label_contains("2 items").is_some() {
                return harness;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the items were not found in time");
    }

    fn items(harness: &Harness<'_, App>) -> Vec<gridfinity::Item> {
        harness.state().shadow.items().to_vec()
    }

    #[test]
    fn items_from_a_photo_get_a_place_in_the_box() {
        let mut harness = shadow_box();
        harness.get_by_label("Add items").click();
        harness.run();
        assert_eq!(items(&harness).len(), 2);
        // A 100 mm bar needs a longer box, and the finger scoops a wider one.
        let Part::ShadowBox(options) = harness.state().part() else {
            panic!("expected a shadow box");
        };
        assert_eq!((options.units.length, options.units.width), (3, 3));
        assert!(options.items.iter().all(|item| options.fits(item)));
        assert_eq!(
            harness.state().part().file_stem(),
            "shadow-box-3x3x3-no-lip"
        );
        harness.get_by_label("Size: 125.5 × 125.5 × 21 mm");

        // The next photo adds to them.
        let app = harness.state_mut();
        app.shadow
            .open_for_test(crate::photo_import::tests::loaded());
        for _ in 0..1000 {
            harness.run();
            if harness.query_by_label_contains("2 items").is_some() {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        harness.get_by_label("Add items").click();
        harness.run();
        assert_eq!(items(&harness).len(), 4);
        let Part::ShadowBox(options) = harness.state().part() else {
            panic!("expected a shadow box");
        };
        assert!(options.items.iter().all(|item| options.fits(item)));
    }

    #[test]
    fn a_photo_that_was_not_chosen_does_not_hold_up_other_parts() {
        let mut app = App::default();
        app.shadow.cancel_loading_for_test();
        assert!(app.shadow.is_loading());
        let harness = harness(app);
        assert!(!harness.state().shadow.is_loading());
    }

    #[test]
    fn typing_a_width_does_not_move_the_scoop() {
        let mut harness = shadow_box();
        harness.get_by_label("Add items").click();
        harness.run();
        type_units(&mut harness, "Scoop along", "99");
        let position =
            |harness: &Harness<'_, App>| items(harness)[1].finger_scoop.unwrap().position;
        let before = position(&harness);
        type_units(&mut harness, "Scoop width", "5");
        assert_eq!(position(&harness), before);
        type_units(&mut harness, "Scoop width", "30");
        assert_eq!(position(&harness), before);
    }

    #[test]
    fn shadow_boxes_have_their_own_stacking_lip() {
        let mut harness = harness(App::default());
        harness.get_by_label("Shadow box").click();
        harness.run();
        harness.get_by_label("Size: 41.5 × 41.5 × 21 mm");
        harness.get_by_label("Stacking lip").click();
        harness.run();
        harness.get_by_label("Size: 41.5 × 41.5 × 24.55 mm");
        harness.get_by_label("Stacking lip").click();
        harness.run();
        harness.get_by_label("Hollow bin").click();
        harness.run();
        harness.get_by_label("Size: 41.5 × 41.5 × 24.55 mm");
    }

    #[test]
    fn items_can_be_changed_and_removed() {
        let mut harness = shadow_box();
        harness.get_by_label("Add items").click();
        harness.run();
        // The square was added last, so it is selected.
        type_units(&mut harness, "Item length", "33");
        type_units(&mut harness, "Pocket depth", "99");
        type_units(&mut harness, "Turn", "45");
        // New items have one, which can be taken away and put back.
        assert!(items(&harness)[1].finger_scoop.is_some());
        harness.get_by_label("Finger scoop").click();
        harness.run();
        assert_eq!(items(&harness)[1].finger_scoop, None);
        assert!(harness.query_by_label("Scoop along").is_none());
        harness.get_by_label("Finger scoop").click();
        harness.run();
        type_units(&mut harness, "Scoop along", "99");
        type_units(&mut harness, "Scoop across", "-4");
        type_units(&mut harness, "Scoop length", "70");
        type_units(&mut harness, "Scoop width", "30");
        type_units(&mut harness, "Scoop turn", "100");
        type_units(&mut harness, "Turn", "50");
        let item = items(&harness)[1].clone();
        assert!((item.outline_length() * item.scale - 33.0).abs() < 0.01);
        assert!((item.depth - 12.8).abs() < 1e-9);
        assert_eq!(item.turn, 50.0);
        let scoop = item.finger_scoop.unwrap();
        let [along, across] = scoop.position.map(|v| v * item.scale);
        assert!((along - 26.5).abs() < 0.01, "{along}");
        assert!((across + 4.0).abs() < 0.01, "{across}");
        // Turning the item leaves the scoop's own angle alone.
        assert_eq!((scoop.length, scoop.width, scoop.turn), (70.0, 30.0, 100.0));

        harness.get_by_label("Duplicate").click();
        harness.run();
        assert_eq!(items(&harness).len(), 3);
        assert_eq!(items(&harness)[2].depth, item.depth);
        harness.get_by_label("Remove").click();
        harness.run();
        assert_eq!(items(&harness).len(), 2);
        assert!(harness.query_by_label("Remove").is_none());
        harness.get_by_label("Click an item to change it.");
    }

    #[test]
    fn items_can_be_dragged_and_turned() {
        let mut harness = shadow_box();
        harness.get_by_label("Add items").click();
        harness.run();
        let plan = harness.get_by_label("Plan of the items").rect();
        let scale = (plan.shrink(8.0).size() / egui::vec2(125.5, 125.5)).min_elem();
        let at = |[x, y]: [f64; 2]| plan.center() + egui::vec2(x as f32, -y as f32) * scale;
        let drag = |harness: &mut Harness<'_, App>, from: egui::Pos2, to: egui::Pos2| {
            harness.drag_at(from);
            harness.run();
            harness.hover_at(from.lerp(to, 0.5));
            harness.run();
            harness.hover_at(to);
            harness.run();
            harness.drop_at(to);
            harness.run();
        };

        let before = items(&harness)[0].position;
        // Away from the circle for turning, which is near the right end.
        let start = at(before);
        drag(&mut harness, start, start + egui::vec2(10.0, 5.0) * scale);
        let after = items(&harness)[0].position;
        assert!(
            (after[0] - before[0] - 10.0).abs() < 0.1,
            "{before:?} {after:?}"
        );
        assert!(
            (after[1] - before[1] + 5.0).abs() < 0.1,
            "{before:?} {after:?}"
        );
        // The other one stays where it was, and this one is now selected.
        type_units(&mut harness, "Turn", "0");
        let end = items(&harness)[0].outline_length() / 2.0;
        let handle = at([after[0] + end, after[1]]) - egui::vec2(14.0, 0.0);
        drag(&mut harness, handle, at([after[0] + 1.0, after[1] + 30.0]));
        assert_eq!(items(&harness)[0].turn, 90.0);

        // The scoop went with the item, and kept its direction.
        let before = items(&harness)[0].clone();
        assert_eq!(before.finger_scoop.unwrap().turn, 90.0);
        // The item's own circle is at the top, so use the scoop's side.
        type_units(&mut harness, "Scoop turn", "0");
        let middle = items(&harness)[0].scoop_position().unwrap();
        let half = items(&harness)[0].finger_scoop.unwrap().length / 2.0;
        // Between the squares and the circle.
        let start = at([middle[0] - half + 5.0, middle[1] - 6.0]);
        drag(&mut harness, start, start + egui::vec2(0.0, 12.0) * scale);
        let after_drag = items(&harness)[0].clone();
        let moved = after_drag.scoop_position().unwrap();
        assert!((moved[0] - middle[0]).abs() < 0.1, "{middle:?} {moved:?}");
        assert!(
            (moved[1] - middle[1] + 12.0).abs() < 0.1,
            "{middle:?} {moved:?}"
        );
        assert_eq!(after_drag.position, before.position);
        let circle = at([moved[0] + half, moved[1]]) - egui::vec2(14.0, 0.0);
        drag(&mut harness, circle, at([moved[0] + 20.0, moved[1] + 20.0]));
        let turned = items(&harness)[0].clone();
        assert!((turned.finger_scoop.unwrap().turn - 45.0).abs() < 0.5);
        assert_eq!((turned.position, turned.turn), (before.position, 90.0));

        // The squares change its size at both ends, and on both sides.
        type_units(&mut harness, "Scoop turn", "0");
        let end = at([moved[0] - half, moved[1]]);
        drag(&mut harness, end, end - egui::vec2(8.0, 0.0) * scale);
        let side = at([moved[0], moved[1] + 10.0]);
        drag(&mut harness, side, side - egui::vec2(0.0, 5.0) * scale);
        let scoop = items(&harness)[0].finger_scoop.unwrap();
        assert!((scoop.length - 2.0 * half - 16.0).abs() < 0.1, "{scoop:?}");
        assert!((scoop.width - 30.0).abs() < 0.1, "{scoop:?}");
        let middle = items(&harness)[0].scoop_position().unwrap();
        assert_eq!(middle, moved);

        let warning = "The part of an item outside the box will be missing.";
        assert!(harness.query_by_label(warning).is_none());
        // Away from the handles, which are nearer the middle and the top.
        let start = at([after[0], after[1] - 35.0]);
        drag(&mut harness, start, start + egui::vec2(0.0, 50.0) * scale);
        harness.get_by_label(warning);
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
            .with_size([304.0, 492.0])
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
                rect.right() <= 304.0 && rect.bottom() <= 378.0,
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
            .with_size([304.0, 492.0])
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
            assert!(rect.right() <= 304.0 && rect.bottom() <= 252.0, "{rect:?}");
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
