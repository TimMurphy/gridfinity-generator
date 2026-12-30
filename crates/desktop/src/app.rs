use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui::{self, containers::menu::MenuButton};
use gridfinity::{
    BaseplateOptions, BaseplateUnits, Bed, BinOptions, BinUnits, Drawer, Edging, GRID_PITCH,
    Magnet, SMALLEST_SCOOP, Screw, Split, UNIT_HEIGHT, largest_scoop,
};

use crate::bed::{BEDS, Splits, pieces_note, split_switch};
use crate::dialog;
use crate::drawer::{MOST, drawer_boxes, too_large_note, why_too_small};
use crate::help::{Help, Topic};
use crate::history::{History, Way, take_keys};
use crate::label::LabelForm;
use crate::new_version::{NewVersion, VersionCheck};
use crate::part::{Colours, Part, hundredths};
use crate::photo_import::PhotoSettings;
use crate::preview::{Preview, RepaintOnDrop};
use crate::projects::{Answer, Command, Next, Projects};
use crate::save::{Format, save_part};
use crate::settings::Settings;
use crate::settings_dialog::{Action, SettingsDialog};
use crate::shadow::ShadowForm;
use crate::slicer;
use crate::snapshot::Snapshot;
use crate::theme;
use crate::widgets::{
    choices, colour_box, field, is_pressed_once, is_sidebar, main_button, number_box, scrolling,
    section, sidebar, stepper, switch, window_message,
};

/// The largest part the app offers: the most whole units that fit in 1,000 mm
/// each way. The library has no upper limit.
pub const MAX_UNITS: BinUnits = BinUnits {
    length: (1000.0 / GRID_PITCH) as u32,
    width: (1000.0 / GRID_PITCH) as u32,
    height: (1000.0 / UNIT_HEIGHT) as u32,
};

/// The narrowest window, inside its margins, that has the controls in a sidebar. This
/// leaves just enough width for the preview.
const SIDEBAR_FROM: f32 = 640.0;
/// The smallest window. The controls scroll in this, so that there is still space for
/// the preview.
pub const SMALLEST_WINDOW: egui::Vec2 = egui::vec2(480.0, 400.0);
const SIDEBAR_WIDTH: f32 = 400.0;
/// Heights of the buttons under the sidebar.
const SEND_HEIGHT: f32 = 32.0;
const SAVE_HEIGHT: f32 = 28.0;
/// Width of the buttons for undo and redo beside the kinds.
const UNDO_WIDTH: f32 = 48.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bin,
    ShadowBox,
    Baseplate,
}

/// The kinds with their names and hints.
pub const KINDS: [(Kind, &str, &str); 3] = [
    (Kind::Bin, "Hollow bin", ""),
    (
        Kind::ShadowBox,
        "Shadow box",
        "A solid bin with pockets in the shape of your items",
    ),
    (Kind::Baseplate, "Baseplate", ""),
];

/// The name of a size, its value and what it can be.
type Size<'a> = (&'static str, &'a mut u32, RangeInclusive<u32>);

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
    /// Only baseplates use these. The drawer decides the length and width if they fit it.
    fit_drawer: bool,
    drawer: Drawer,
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
    /// The size of the bed is in the settings.
    splits: Splits,
    colours: Colours,
    history: History,
    projects: Projects,
    /// The button for undo or redo that was clicked in the last frame.
    clicked_way: Option<Way>,
    preview: Preview,
    help: Help,
    /// What the controls start as.
    settings: Settings,
    /// The settings in the file, or `None` if there is something wrong with it.
    saved_settings: Option<Settings>,
    /// `None` if there is no place for it.
    settings_file: Option<PathBuf>,
    /// Why the settings could not be read or saved.
    settings_error: Option<String>,
    /// The settings for photos that were passed on last.
    photo_settings: PhotoSettings,
    settings_dialog: SettingsDialog,
    new_version: NewVersion,
    /// Set while a part is being saved or sent, including while the save dialog
    /// is open.
    busy: Option<Receiver<Outcome>>,
    outcome: Outcome,
    /// What `outcome` is about.
    written: Option<(Part, Colours)>,
    /// Locked while a file is being written or sent.
    writing: Arc<Mutex<()>>,
}

impl Default for App {
    /// The app as it is when new. Nothing is read or written.
    fn default() -> Self {
        Self::new(Settings::default(), None)
    }
}

impl App {
    fn new(settings: Settings, file: Option<PathBuf>) -> Self {
        let mut app = Self {
            maximised: false,
            kind: settings.kind,
            units: settings.units,
            magnet_holes: settings.magnet_holes,
            magnet: settings.magnet,
            fit_drawer: settings.fit_drawer,
            drawer: settings.drawer,
            screw_holes: settings.screw_holes,
            screw: settings.screw,
            splits: settings.splits,
            stacking_lip: settings.stacking_lip,
            scoop: settings.scoop,
            scoop_radius: settings.scoop_radius,
            label: LabelForm::default(),
            shadow_lip: settings.shadow_lip,
            shadow: ShadowForm::default(),
            colours: settings.colours,
            history: History::default(),
            projects: Projects::new(Snapshot::new(&settings, Vec::new())),
            clicked_way: None,
            preview: Preview::default(),
            help: Help::default(),
            saved_settings: Some(settings.clone()),
            photo_settings: settings.photo,
            settings,
            settings_file: file,
            settings_error: None,
            settings_dialog: SettingsDialog::default(),
            new_version: NewVersion::default(),
            busy: None,
            outcome: None,
            written: None,
            writing: Arc::default(),
        };
        app.start_from_settings();
        app.use_settings();
        app
    }

    /// The app with the settings in a file.
    pub fn load(file: Option<PathBuf>) -> Self {
        let (settings, message) = match &file {
            Some(file) => Settings::load(file),
            None => (Settings::default(), None),
        };
        let mut app = Self::new(settings, file);
        if message.is_some() {
            app.saved_settings = None;
            app.settings_error = message;
        }
        app
    }

    /// Sets the format of the window's pixels, which the preview needs.
    pub fn set_window(&mut self, format: eframe::egui_wgpu::wgpu::TextureFormat) {
        self.preview.set_window(format);
    }

    pub fn opens_maximised(&self) -> bool {
        self.settings.maximised
    }

    pub fn window_size(&self) -> [f32; 2] {
        self.settings.window.map(|v| v as f32)
    }

    /// Changes the controls to the settings. Items stay.
    fn use_settings(&mut self) {
        let settings = self.settings.clone();
        let items = self.shadow.items().to_vec();
        self.restore(Snapshot::new(&settings, items), None);
        self.shadow.use_photo_settings(settings.photo);
        self.preview.set_start(settings.view);
        self.preview.reset_view();
    }

    /// Everything that makes up the part.
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            kind: self.kind,
            units: self.units,
            colours: self.colours,
            magnet_holes: self.magnet_holes,
            magnet: self.magnet,
            fit_drawer: self.fit_drawer,
            drawer: self.drawer,
            screw_holes: self.screw_holes,
            screw: self.screw,
            splits: self.splits,
            stacking_lip: self.stacking_lip,
            scoop: self.scoop,
            scoop_radius: self.scoop_radius,
            label_tab: self.label.tab,
            label: self.label.choices.clone(),
            shadow_lip: self.shadow_lip,
            clearance: self.shadow.clearance,
            items: self.shadow.items().to_vec(),
        }
    }

    /// Changes the part to another one. `selected` is the item to select if it has other
    /// items.
    fn restore(&mut self, part: Snapshot, selected: Option<usize>) {
        // Every field is named, so that a new one cannot be forgotten here.
        let Snapshot {
            kind,
            units,
            colours,
            magnet_holes,
            magnet,
            fit_drawer,
            drawer,
            screw_holes,
            screw,
            splits,
            stacking_lip,
            scoop,
            scoop_radius,
            label_tab,
            label,
            shadow_lip,
            clearance,
            items,
        } = part;
        self.kind = kind;
        self.units = units;
        self.colours = colours;
        self.magnet_holes = magnet_holes;
        self.magnet = magnet;
        self.fit_drawer = fit_drawer;
        self.drawer = drawer;
        self.screw_holes = screw_holes;
        self.screw = screw;
        self.splits = splits;
        self.stacking_lip = stacking_lip;
        self.scoop = scoop;
        self.scoop_radius = scoop_radius;
        self.label.tab = label_tab;
        self.label.choices = label;
        self.shadow_lip = shadow_lip;
        self.shadow.clearance = clearance;
        self.shadow.replace_items(items, selected);
    }

    /// Whether there is something to undo or redo. A photo being checked covers the
    /// items, so that nobody would see them change.
    fn can_go(&self, way: Way) -> bool {
        self.history.can_go(way) && !(self.kind == Kind::ShadowBox && self.shadow.has_photo())
    }

    fn go(&mut self, way: Way) {
        if !self.can_go(way) {
            return;
        }
        let Some(step) = self.history.go(way) else {
            return;
        };
        if step.part.kind != self.kind {
            self.shadow.set_error(None);
        }
        self.restore(step.part, step.selected);
    }

    /// Goes through the changes with the buttons, and with keys unless something covers
    /// the controls.
    fn check_undo(&mut self, ui: &egui::Ui) {
        if let Some(way) = self.clicked_way.take() {
            self.go(way);
        }
        let ctx = ui.ctx();
        // A box in a list, such as the one to search fonts, keeps its own undo.
        let is_covered = !ui.memory(|memory| memory.allows_interaction(ui.layer_id()))
            || egui::Popup::is_any_open(ctx);
        if is_covered {
            return;
        }
        for way in take_keys(ctx) {
            // A drag would go on from another place.
            let is_dragging = ctx.input(|i| i.pointer.any_down());
            if !is_dragging && !(way == Way::Undo && self.history.drop_unused_text(ctx)) {
                self.go(way);
            }
        }
    }

    /// The settings with everything that has a control in the window as it is now.
    fn current(&self) -> Settings {
        Settings {
            kind: self.kind,
            units: self.units,
            colours: self.colours,
            density: self.settings.density,
            infill: self.settings.infill,
            maximised: self.settings.maximised,
            window: self.settings.window,
            view: self.settings.view,
            stacking_lip: self.stacking_lip,
            label_tab: self.label.tab,
            scoop: self.scoop,
            scoop_radius: self.scoop_radius,
            magnet_holes: self.magnet_holes,
            magnet: self.magnet,
            fit_drawer: self.fit_drawer,
            drawer: self.drawer,
            screw_holes: self.screw_holes,
            screw: self.screw,
            splits: self.splits,
            bed: self.settings.bed,
            label: self.label.choices.clone(),
            shadow_lip: self.shadow_lip,
            clearance: self.shadow.clearance,
            new_items: self.settings.new_items,
            photo: self.shadow.photo_settings,
            version_check: self.settings.version_check,
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        self.check_outcome();
        // Whatever the part, as saving has to wait for the file dialog.
        if self.shadow.check_loading() {
            // A photo can be dropped on any part.
            self.kind = Kind::ShadowBox;
        }
        self.check_project_work();
        self.check_undo(ui);
        self.check_project_keys(ui);
        self.check_drop(ui);
        if self.projects.next.is_some() {
            self.ask_about_changes(ui.ctx());
        } else {
            self.help.show(ui.ctx(), self.help_topic());
            self.show_settings(ui.ctx());
        }
        self.show_window(ui);
        let selected = self.shadow.selected();
        self.history.watch(ui.ctx(), self.snapshot(), selected);
    }

    /// Whether a project can be saved. Only one file dialog can be open at a time.
    fn can_save_project(&self) -> bool {
        self.busy.is_none() && !self.projects.is_busy() && !self.shadow.is_loading()
    }

    /// Whether a command for projects can be used. A photo being checked would be lost, or
    /// add its items to the wrong part.
    fn can_do(&self, command: Command) -> bool {
        self.can_save_project() && !(command == Command::Open && self.shadow.has_photo())
    }

    fn do_command(&mut self, ctx: &egui::Context, command: Command) {
        self.outcome = None;
        egui::Popup::close_all(ctx);
        let ctx = ctx.clone();
        if command == Command::Open {
            self.projects.open(ctx, dialog::ask_for_project);
            return;
        }
        let (part, name) = (self.snapshot(), self.part().file_stem());
        let writing = Arc::clone(&self.writing);
        self.projects.save(ctx, command, part, name, writing);
    }

    /// Does what the keys for projects ask for, unless something covers the controls.
    fn check_project_keys(&mut self, ui: &egui::Ui) {
        let ctx = ui.ctx();
        if !ui.memory(|memory| memory.allows_interaction(ui.layer_id())) {
            return;
        }
        for (command, _, keys) in Command::ALL {
            if keys.is_some_and(|keys| is_pressed_once(ctx, keys.modifiers, keys.logical_key))
                && self.can_do(command)
            {
                self.do_command(ctx, command);
            }
        }
    }

    /// Opens a list of what can be done with a project.
    fn project_button(&mut self, ui: &mut egui::Ui, size: egui::Vec2) {
        let button = egui::Button::new("Project").min_size(size);
        let (response, _) = MenuButton::from_button(button).ui(ui, |ui| {
            for (command, name, keys) in Command::ALL {
                let mut button = egui::Button::new(name);
                if let Some(keys) = keys {
                    button = button.shortcut_text(ui.ctx().format_shortcut(&keys));
                }
                let mut response = ui.add_enabled(self.can_do(command), button);
                if command == Command::Save
                    && let Some(file) = self.projects.file()
                {
                    response = response.on_hover_text(format!("Replaces {}", file.display()));
                }
                if command == Command::Open && self.shadow.has_photo() {
                    response = response.on_disabled_hover_text(
                        "Add the items of the photo to the shadow box first, or cancel it",
                    );
                }
                if response.clicked() {
                    self.do_command(ui.ctx(), command);
                }
            }
        });
        response.on_hover_text("Keep the part in a file, to change it later");
    }

    /// Takes in a project that was saved or opened.
    fn check_project_work(&mut self) {
        let Some((command, done)) = self.projects.check_work() else {
            return;
        };
        match done {
            Ok(Some((file, part))) if command == Command::Open => {
                self.projects.next = Some(Next::Use(file, Box::new(part)));
            }
            Ok(Some((file, part))) => {
                let mut message = format!("Saved {}", file.display());
                self.projects.set_saved(file, part);
                // The part can be changed while the save dialog is open.
                if self.projects.is_changed(&self.snapshot()) {
                    message.push_str(", without your latest changes");
                }
                self.say(Ok(message));
            }
            // What had to wait for the save does not go on without it.
            failed => {
                if command != Command::Open {
                    self.projects.next = None;
                }
                if let Err(message) = failed {
                    self.say(Err(message));
                }
            }
        }
    }

    /// Shows a message until the part changes.
    fn say(&mut self, message: Result<String, String>) {
        self.outcome = Some(message);
        self.written = Some((self.part(), self.colours));
    }

    /// Keeps the app open if closing it would lose something, and asks about that. The
    /// window may be minimised.
    fn check_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested())
            || self.projects.may_close
            // Nobody would see the question.
            || crate::has_driver_stopped()
            || !(self.shadow.has_photo() || self.projects.is_changed(&self.snapshot()))
        {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        // An open list would stay behind the question.
        egui::Popup::close_all(ctx);
        self.projects.next = Some(Next::Close);
        ctx.request_repaint();
    }

    /// Goes on with what replaces the part, once nothing is lost by that or the user
    /// agrees.
    fn ask_about_changes(&mut self, ctx: &egui::Context) {
        let is_changed = self.projects.is_changed(&self.snapshot());
        let has_photo = self.shadow.has_photo();
        let answer = if is_changed || has_photo {
            let is_free = self.can_save_project();
            self.projects.ask(ctx, is_changed, has_photo, is_free)
        } else {
            Some(Answer::GoOn)
        };
        match answer {
            Some(Answer::Save) => self.do_command(ctx, Command::Save),
            Some(Answer::Cancel) => self.projects.next = None,
            Some(Answer::GoOn) => match self.projects.next.take() {
                Some(Next::Close) => {
                    self.projects.may_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Some(Next::Use(file, part)) => self.use_project(ctx, file, *part),
                None => {}
            },
            None => {}
        }
    }

    /// Changes the part to the one in a project. That cannot be undone.
    fn use_project(&mut self, ctx: &egui::Context, file: PathBuf, part: Snapshot) {
        egui::Popup::close_all(ctx);
        self.shadow.set_error(None);
        // Nothing stays selected, even if there are as many items as before.
        self.shadow.replace_items(Vec::new(), None);
        self.restore(part.clone(), None);
        self.history = History::default();
        self.say(Ok(format!("Opened {}", file.display())));
        self.projects.set_saved(file, part);
        ctx.request_repaint();
    }

    /// Shows everything that is not in front of the rest of the window.
    fn show_window(&mut self, ui: &mut egui::Ui) {
        let space = ui.available_rect_before_wrap();
        // The sidebar scrolls in a low window, so only the width matters.
        if space.width() < SIDEBAR_FROM {
            self.show_kinds(ui);
            let height = ui.available_height() - Self::height_below(ui);
            scrolling(ui, "controls", height, |ui| self.show_controls(ui));
            let part = self.part();
            ui.horizontal(|ui| {
                ui.label(format!("Size: {}", size_text(&part)));
                let font = egui::TextStyle::Body.resolve(ui.style());
                self.show_weight(ui, &part, font);
                let end = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(end, |ui| {
                    self.help_button(ui);
                    self.settings_button(ui);
                    self.project_button(ui, egui::Vec2::ZERO);
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                // All of them only just fit in the smallest window.
                ui.spacing_mut().item_spacing.x = 6.0;
                self.save_buttons(ui);
                self.send_button(ui, egui::Vec2::ZERO);
                self.reset_button(ui);
                self.undo_buttons(ui, egui::Vec2::ZERO);
            });
            self.show_size_message(ui, &part);
            self.show_messages(ui, &part);
            ui.add_space(8.0);
            self.show_part(ui, &part);
            return;
        }

        let (side, main) = space.split_left_right_at_x(space.left() + SIDEBAR_WIDTH);
        let part = sidebar(ui, side, |ui| {
            self.show_kinds(ui);
            // Messages about the size can come below the buttons, each on a line.
            let is_too_large = self.drawer_to_fit().and_then(too_large_note).is_some();
            let has_label = self.kind == Kind::Bin && self.label.tab;
            let messages = if (is_too_large || has_label) && self.splits.has(self.kind) {
                2.0
            } else {
                1.0
            };
            let space = ui.spacing().item_spacing.y;
            let message = ui.text_style_height(&egui::TextStyle::Body) + space;
            let below = SEND_HEIGHT + SAVE_HEIGHT + 2.0 * space + messages * message;
            let height = ui.available_height() - below;
            scrolling(ui, "controls", height, |ui| self.show_controls(ui));
            self.sidebar_buttons(ui);
            let part = self.part();
            self.show_size_message(ui, &part);
            part
        });
        let main = main.with_min_x(main.left() + 12.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(main), |ui| {
            theme::make_roomy(ui);
            // The longest size only has space beside the buttons in small text, and in a
            // narrow window it goes below them.
            let width = ui.available_width();
            let is_narrow = width < 480.0;
            let height = if width < 600.0 { 14.0 } else { 18.0 };
            ui.horizontal(|ui| {
                if !is_narrow {
                    self.show_size(ui, &part, height);
                }
                let end = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(end, |ui| {
                    self.help_button(ui);
                    self.settings_button(ui);
                    self.reset_button(ui);
                });
            });
            if is_narrow {
                ui.horizontal_wrapped(|ui| self.show_size(ui, &part, height));
            }
            self.show_messages(ui, &part);
            self.show_part(ui, &part);
        });
    }

    /// Opens a photo that is dropped on the window. While one is over the window, this
    /// says what dropping it does.
    fn check_drop(&mut self, ui: &egui::Ui) {
        let (hovered, dropped) = ui.input(|i| {
            let hovered = i.raw.hovered_files.iter();
            let dropped = i.raw.dropped_files.iter();
            (
                hovered.filter_map(|file| file.path.clone()).collect(),
                dropped.map(|file| file.path().to_owned()).collect(),
            )
        });
        let (hovered, dropped): (Vec<PathBuf>, Vec<PathBuf>) = (hovered, dropped);
        let is_covered = !ui.memory(|memory| memory.allows_interaction(ui.layer_id()));
        let problem = |files: &[PathBuf]| {
            if is_covered {
                Some("A photo cannot be added while something else covers the window.")
            } else if files.iter().any(|file| *file != files[0]) {
                // X11 can report the same file more than once.
                Some("Only one photo can be added at a time.")
            } else if self.projects.is_busy() {
                Some("A photo cannot be added while a project is being opened or saved.")
            } else {
                self.shadow.why_no_drop()
            }
        };
        if !hovered.is_empty() {
            let (text, colour) = match problem(&hovered) {
                Some(problem) => (problem, ui.visuals().error_fg_color),
                None => (
                    "Drop the photo to add its items to a shadow box",
                    theme::ACCENT,
                ),
            };
            window_message(ui.ctx(), text, colour);
        }
        let problem = problem(&dropped);
        if let Some(file) = dropped.into_iter().next() {
            match problem {
                Some(problem) => self.shadow.set_error(Some(problem.to_owned())),
                None => self.shadow.open_dropped(ui.ctx().clone(), file),
            }
        }
    }

    /// Height for the buttons and the picture, under controls in lines.
    fn height_below(ui: &egui::Ui) -> f32 {
        // Enough for the plan of a shadow box, or for a preview and a few messages.
        const PICTURE: f32 = 150.0;
        let spacing = ui.spacing();
        let row = spacing.interact_size.y + spacing.item_spacing.y;
        // The size of the part, the buttons, and the space after each.
        2.0 * (row + 8.0) + PICTURE
    }

    /// The buttons for the kind of part, which do not scroll with the other controls.
    /// There is space beside them for undo and redo, or without a sidebar for the colour.
    fn show_kinds(&mut self, ui: &mut egui::Ui) {
        let last = self.kind;
        if is_sidebar(ui) {
            // With large text, these need more than one line.
            ui.horizontal_wrapped(|ui| {
                let undo = 2.0 * (UNDO_WIDTH + ui.spacing().item_spacing.x);
                let height = ui.spacing().interact_size.y;
                let size = egui::vec2(ui.available_width() - undo, height);
                ui.allocate_ui(size, |ui| choices(ui, &mut self.kind, &KINDS));
                self.undo_buttons(ui, egui::vec2(UNDO_WIDTH, 0.0));
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                choices(ui, &mut self.kind, &KINDS);
                field(ui, "Colour", |ui| {
                    colour_box(ui, "colour", &mut self.colours.body)
                });
            });
            ui.add_space(8.0);
        }
        if self.kind != last {
            self.shadow.set_error(None);
        }
    }

    fn show_controls(&mut self, ui: &mut egui::Ui) {
        let is_sidebar = is_sidebar(ui);
        self.show_sizes(ui);
        if self.kind == Kind::Baseplate {
            section(ui, "Drawer", |ui| {
                switch(ui, &mut self.fit_drawer, "Fit to drawer").on_hover_text(
                    "As many units as fit, with edging to fill the rest of the drawer",
                );
                if self.fit_drawer {
                    drawer_boxes(ui, &mut self.drawer);
                }
            });
        }
        section(ui, "Details", |ui| {
            if is_sidebar {
                field(ui, "Colour", |ui| {
                    colour_box(ui, "colour", &mut self.colours.body)
                });
            }
            self.show_details(ui);
        });
        if self.kind == Kind::Bin && self.label.tab {
            section(ui, "Label", |ui| {
                self.label
                    .show(ui, &mut self.colours.text, self.stacking_lip);
            });
        }
        if self.kind == Kind::ShadowBox {
            let can_open = self.busy.is_none() && !self.projects.is_busy();
            self.shadow.show(ui, self.units, can_open);
        }
    }

    /// The boxes for the size in units. A drawer decides what is in them.
    fn show_sizes(&mut self, ui: &mut egui::Ui) {
        let is_free = self.drawer_to_fit().is_none();
        let mut units = self.units;
        BaseplateUnits {
            length: units.length,
            width: units.width,
        } = self.baseplate_units().0;
        let sizes = self.sizes(&mut units);
        let row = ui.add_enabled_ui(is_free, |ui| {
            if is_sidebar(ui) {
                size_card(ui, sizes);
                return;
            }
            ui.horizontal_wrapped(|ui| {
                for (i, (name, value, range)) in sizes.into_iter().enumerate() {
                    if i > 0 {
                        ui.label("×");
                    }
                    field(ui, name, |ui| {
                        // Just wide enough for the largest size.
                        stepper(ui, name, value, range, egui::vec2(72.0, 20.0))
                    });
                }
                ui.label("units");
            });
        });
        row.response
            .on_disabled_hover_text("As many as fit in the drawer");
        // The choice comes back once there is no drawer to fit.
        if is_free {
            self.units = units;
        }
    }

    /// The drawer that decides the size, if any.
    fn drawer_to_fit(&self) -> Option<Drawer> {
        (self.kind == Kind::Baseplate && self.fit_drawer).then_some(self.drawer)
    }

    /// The length and width in units, and any edging.
    fn baseplate_units(&self) -> (BaseplateUnits, Edging) {
        let chosen = BaseplateUnits {
            length: self.units.length,
            width: self.units.width,
        };
        self.drawer_to_fit()
            .map_or((chosen, Edging::NONE), |drawer| drawer.fill(MOST))
    }

    /// How the part fits on the bed, even if that is whole. `None` if no piece fits.
    fn fit_on_bed(&self) -> Option<Split> {
        let bed = self.settings.bed;
        if self.kind == Kind::Baseplate {
            let (units, edging) = self.baseplate_units();
            bed.split(units, edging)
        } else {
            bed.split_bin(self.units)
        }
    }

    /// Where to cut the part, or `None` if it stays whole.
    fn split(&self) -> Option<Split> {
        let split = self.splits.has(self.kind).then(|| self.fit_on_bed());
        split.flatten().filter(|split| split.count() > 1)
    }

    /// How many pieces the part is cut into, or an error if none fit on the bed.
    fn split_note(&self) -> Option<Result<String, String>> {
        let smallest = if self.kind == Kind::Baseplate {
            let (units, edging) = self.baseplate_units();
            Bed::smallest(units, edging)
        } else {
            // Every bed has space for one unit of a bin.
            Bed {
                length: *BEDS.start(),
                width: *BEDS.start(),
            }
        };
        self.splits
            .has(self.kind)
            .then(|| pieces_note(self.settings.bed, self.fit_on_bed(), smallest))
    }

    /// The sizes that this kind of part has.
    fn sizes<'a>(&self, units: &'a mut BinUnits) -> Vec<Size<'a>> {
        let (min, max) = (BinUnits::MIN, MAX_UNITS);
        let mut sizes = vec![
            ("Length", &mut units.length, min.length..=max.length),
            ("Width", &mut units.width, min.width..=max.width),
        ];
        if self.kind != Kind::Baseplate {
            sizes.push(("Height", &mut units.height, min.height..=max.height));
        }
        sizes
    }

    fn show_details(&mut self, ui: &mut egui::Ui) {
        if self.kind == Kind::ShadowBox {
            switch(ui, &mut self.shadow_lip, "Stacking lip");
        }
        if self.kind == Kind::Bin {
            switch(ui, &mut self.stacking_lip, "Stacking lip");
            switch(ui, &mut self.label.tab, "Label tab");
            switch(ui, &mut self.scoop, "Scoop")
                .on_hover_text("A curve opposite the label tab, for sliding small parts out");
            if self.scoop {
                self.scoop_box(ui);
            }
        }
        switch(ui, &mut self.magnet_holes, "Magnet holes").on_hover_text(
            "Four in each grid square, in the bottom of a bin or the sockets of a baseplate",
        );
        if self.magnet_holes {
            magnet_boxes(ui, &mut self.magnet);
        }
        if self.kind == Kind::Baseplate {
            switch(ui, &mut self.screw_holes, "Screw holes").on_hover_text(
                "One in the middle of each grid square, to screw the baseplate down",
            );
            if self.screw_holes {
                screw_boxes(ui, &mut self.screw);
            }
        }
        split_switch(ui, self.splits.of(self.kind));
    }

    /// Whether a part can be saved or sent. Only one file dialog can be open at a
    /// time, a label needs its font, and a baseplate has to fit in its drawer and on the
    /// print bed.
    fn is_free(&self) -> bool {
        let is_waiting = self.kind == Kind::Bin && self.label.is_waiting_for_font();
        let is_too_large = self.drawer_to_fit().and_then(why_too_small).is_some();
        self.can_save_project()
            && !is_waiting
            && !is_too_large
            && !matches!(self.split_note(), Some(Err(_)))
    }

    /// The buttons for saving and sending, as wide as the sidebar.
    fn sidebar_buttons(&mut self, ui: &mut egui::Ui) {
        let full = egui::vec2(ui.available_width(), SEND_HEIGHT);
        ui.vertical_centered(|ui| self.send_button(ui, full));
        ui.columns(Format::ALL.len() + 1, |columns| {
            let size = egui::vec2(columns[0].available_width(), SAVE_HEIGHT);
            for (ui, format) in columns.iter_mut().zip(Format::ALL) {
                ui.vertical_centered(|ui| self.save_button(ui, format, size));
            }
            let ui = &mut columns[Format::ALL.len()];
            ui.vertical_centered(|ui| self.project_button(ui, size));
        });
    }

    fn save_buttons(&mut self, ui: &mut egui::Ui) {
        for format in Format::ALL {
            self.save_button(ui, format, egui::Vec2::ZERO);
        }
    }

    fn save_button(&mut self, ui: &mut egui::Ui, format: Format, size: egui::Vec2) {
        let button = egui::Button::new(format!("Save {}…", format.name())).min_size(size);
        let is_free = self.is_free();
        let is_clicked = ui.add_enabled(is_free, button).clicked();
        // The keys must not save while the help or the settings cover the button.
        let is_shortcut = format == Format::Stl
            && is_free
            && ui.memory(|memory| memory.allows_interaction(ui.layer_id()))
            && is_pressed_once(ui.ctx(), egui::Modifiers::COMMAND, egui::Key::S);
        if is_clicked || is_shortcut {
            self.start_save(ui.ctx().clone(), format);
        }
    }

    fn send_button(&mut self, ui: &mut egui::Ui, size: egui::Vec2) {
        if main_button(ui, self.is_free(), "Send to slicer", size).clicked() {
            self.start_send(ui.ctx().clone());
        }
    }

    fn undo_buttons(&mut self, ui: &mut egui::Ui, size: egui::Vec2) {
        let keys = |shift| {
            let modifiers = egui::Modifiers::COMMAND | shift;
            ui.ctx()
                .format_shortcut(&egui::KeyboardShortcut::new(modifiers, egui::Key::Z))
        };
        let (undo, redo) = (keys(egui::Modifiers::NONE), keys(egui::Modifiers::SHIFT));
        for (way, name, keys) in [(Way::Undo, "Undo", undo), (Way::Redo, "Redo", redo)] {
            let button = egui::Button::new(name).min_size(size);
            let response = ui.add_enabled(self.can_go(way), button);
            if response.on_hover_text(format!("Or press {keys}")).clicked() {
                // The controls before this one have already been shown.
                self.clicked_way = Some(way);
                ui.ctx().request_repaint();
            }
        }
    }

    fn reset_button(&mut self, ui: &mut egui::Ui) {
        if ui.button("Reset view").clicked() {
            self.preview.reset_view();
        }
    }

    fn settings_button(&mut self, ui: &mut egui::Ui) {
        let button = ui.button("Settings");
        if button
            .on_hover_text("What the app starts with. Or press Ctrl+comma")
            .clicked()
        {
            self.settings_dialog.is_open = true;
        }
    }

    fn show_settings(&mut self, ctx: &egui::Context) {
        if is_pressed_once(ctx, egui::Modifiers::COMMAND, egui::Key::Comma)
            && !self.settings_dialog.is_open
        {
            // An open list would stay behind the settings.
            egui::Popup::close_all(ctx);
            self.settings_dialog.is_open = true;
        }
        let fonts = &mut self.label.fonts;
        let action = self.settings_dialog.show(ctx, &mut self.settings, fonts);
        match action {
            Some(Action::Close) => {}
            Some(Action::UseNow) => self.use_settings(),
            Some(Action::CopyControls) => self.settings = self.current(),
            None => return,
        }
        self.start_from_settings();
        if action != Some(Action::CopyControls) {
            self.save_settings();
        }
    }

    /// Passes on the settings that do not have a control of their own.
    fn start_from_settings(&mut self) {
        self.shadow.new_items = self.settings.new_items;
        self.preview.set_start(self.settings.view);
        // Otherwise the next photo keeps the choices for the last one.
        if self.photo_settings != self.settings.photo {
            self.photo_settings = self.settings.photo;
            self.shadow.photo_settings = self.settings.photo;
        }
    }

    fn save_settings(&mut self) {
        self.settings_error = None;
        if self.saved_settings.as_ref() == Some(&self.settings) {
            return;
        }
        let saved = match &self.settings_file {
            Some(file) => self.settings.save(file),
            None => Err("Found no folder to keep the settings in.".to_owned()),
        };
        match saved {
            Ok(()) => self.saved_settings = Some(self.settings.clone()),
            Err(message) => self.settings_error = Some(message),
        }
    }

    /// Asks the user whether to check for a new version, and checks if they agreed. This
    /// is apart from [`Self::show`], so that the question does not cover what is tested.
    fn check_version(&mut self, ctx: &egui::Context) {
        // The settings can still change the answer.
        if self.help.is_open() || self.settings_dialog.is_open || self.projects.next.is_some() {
            return;
        }
        // Settings that could not be read may have an answer, and saving a new one
        // would replace them.
        if self.settings.version_check == VersionCheck::Ask
            && self.settings_error.is_none()
            && let Some(answer) = self.new_version.ask(ctx)
        {
            self.settings.version_check = answer;
            self.save_settings();
        }
        if self.settings.version_check == VersionCheck::On {
            self.new_version.check(ctx);
        }
    }

    fn help_button(&mut self, ui: &mut egui::Ui) {
        if ui.button("Help").on_hover_text("Or press F1").clicked() {
            self.help.open(self.help_topic());
        }
    }

    /// The help to start with, which can be changed there.
    fn help_topic(&self) -> Topic {
        match self.kind {
            Kind::ShadowBox if self.shadow.items_are_placed() => Topic::ShadowBoxes,
            Kind::ShadowBox => Topic::Photos,
            Kind::Bin | Kind::Baseplate => Topic::Basics,
        }
    }

    /// The size and weight of the part, in text of this height.
    fn show_size(&mut self, ui: &mut egui::Ui, part: &Part, height: f32) {
        ui.label(egui::RichText::new(size_text(part)).size(height))
            .on_hover_text("Outside length, width and height");
        self.show_weight(ui, part, egui::FontId::proportional(height));
    }

    /// Shows roughly how much filament the part needs, once that has been worked out.
    fn show_weight(&mut self, ui: &mut egui::Ui, part: &Part, font: egui::FontId) {
        let Settings {
            density, infill, ..
        } = self.settings;
        let filling = self.preview.filling(ui.ctx(), part);
        let volume = filling.map(|filling| filling.volume(f64::from(infill) / 100.0));
        // There are 1,000 cubic millimetres in a cubic centimetre.
        let weight = volume.map(|volume| volume / 1000.0 * density);
        let text = egui::RichText::new(weight_text(weight)).font(font);
        ui.label(text.color(theme::QUIET)).on_hover_text(format!(
            "Filament needed, with {infill}% infill and {density} g/cm³. Change these in the settings. Your slicer gives a better figure."
        ));
    }

    /// Says so if a size is not as asked for. This goes below the buttons, so that
    /// they do not move.
    fn show_size_message(&mut self, ui: &mut egui::Ui, part: &Part) {
        if let Part::Bin(options, _) = part {
            self.label.show_size_used(ui, options);
        }
        if let Some(drawer) = self.drawer_to_fit() {
            if let Some(message) = why_too_small(drawer) {
                ui.colored_label(ui.visuals().error_fg_color, message);
                return;
            }
            if let Some(message) = too_large_note(drawer) {
                ui.label(message);
            }
        }
        match self.split_note() {
            Some(Ok(message)) => {
                ui.label(message);
            }
            Some(Err(message)) => {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
            None => {}
        }
    }

    /// Everything else there is to say, which can take up several lines.
    fn show_messages(&mut self, ui: &mut egui::Ui, part: &Part) {
        self.clear_old_outcome(ui, part);
        if let Part::Bin(options, _) = part
            && options.label_tab.is_some()
        {
            self.label.show_notes(ui, options);
        }
        // Whatever the part, as a photo can be dropped on any.
        self.shadow.show_error(ui);
        if self.settings.version_check == VersionCheck::On {
            self.new_version.show(ui);
        }
        if let Some(message) = &self.settings_error {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        match &self.outcome {
            Some(Ok(message)) => {
                ui.label(message);
            }
            Some(Err(message)) => {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
            None => {}
        }
    }

    /// Forgets that a part was saved or sent once it has changed. Errors stay, as
    /// there is still something to do about them.
    fn clear_old_outcome(&mut self, ui: &egui::Ui, part: &Part) {
        let is_old = || {
            let written = self.written.as_ref();
            written.is_none_or(|(last, colours)| last != part || *colours != self.colours)
        };
        // This moves the plan, which must not happen while an item is dragged.
        let is_dragging = ui.input(|i| i.pointer.any_down());
        if matches!(self.outcome, Some(Ok(_))) && !is_dragging && is_old() {
            self.outcome = None;
        }
    }

    /// Fills the rest of `ui` with the part, and any plan or photo.
    fn show_part(&mut self, ui: &mut egui::Ui, part: &Part) {
        if self.kind == Kind::ShadowBox
            && self.shadow.show_photo(ui, &mut self.units, self.shadow_lip)
        {
            return;
        }
        let mut space = ui.available_rect_before_wrap();
        let within = |rect: egui::Rect| egui::UiBuilder::new().max_rect(rect);
        if let Part::ShadowBox(options, _) = part {
            // The plan and the preview share the space, along its longer side.
            let plan;
            let gap = 4.0;
            if space.width() > space.height() {
                (plan, space) = space.split_left_right_at_fraction(0.5);
                space.min.x += gap;
            } else {
                (plan, space) = space.split_top_bottom_at_fraction(0.5);
                space.min.y += gap;
            }
            ui.scope_builder(within(plan), |ui| {
                theme::picture_frame().show(ui, |ui| self.shadow.show_plan(ui, options));
            });
        }
        ui.scope_builder(within(space), |ui| {
            theme::picture_frame().show(ui, |ui| self.preview.show(ui, part, self.colours));
        });
    }

    /// The chosen radius, or the most that fits in this bin.
    fn scoop_radius(&self) -> f64 {
        self.scoop_radius.min(largest_scoop(self.units))
    }

    fn scoop_box(&mut self, ui: &mut egui::Ui) {
        let largest = largest_scoop(self.units);
        let mut radius = self.scoop_radius();
        let number = number_box(&mut radius, 1)
            .range(SMALLEST_SCOOP..=largest)
            .speed(0.05)
            .suffix(" mm");
        let response = field(ui, "Scoop radius", |ui| ui.add(number));
        // Typing a height can pass through lower ones, which must not lose the
        // choice.
        if response.changed() {
            self.scoop_radius = radius;
        }
        response.on_hover_text(format!("Up to {largest:.1} mm in this bin"));
    }

    fn part(&self) -> Part {
        match self.kind {
            Kind::Bin => {
                let options = BinOptions {
                    units: self.units,
                    stacking_lip: self.stacking_lip,
                    label_tab: self.label.label_tab(self.stacking_lip),
                    scoop: self.scoop.then_some(self.scoop_radius()),
                    magnet: self.magnet_holes.then_some(self.magnet),
                };
                Part::Bin(options, self.split())
            }
            Kind::ShadowBox => {
                let options = self.shadow.options(
                    self.units,
                    self.shadow_lip,
                    self.magnet_holes.then_some(self.magnet),
                );
                Part::ShadowBox(options, self.split())
            }
            Kind::Baseplate => {
                let (units, edging) = self.baseplate_units();
                let options = BaseplateOptions {
                    units,
                    edging,
                    magnet: self.magnet_holes.then_some(self.magnet),
                    screw: self.screw_holes.then_some(self.screw),
                };
                Part::Baseplate(options, self.split())
            }
        }
    }

    /// Asks where to save, then writes the file.
    fn start_save(&mut self, ctx: egui::Context, format: Format) {
        let (part, colours) = (self.part(), self.colours);
        let writing = Arc::clone(&self.writing);
        self.start(ctx, move || {
            let file_name = format!("{}.{}", part.file_stem(), format.extension());
            match dialog::ask_where_to_save(file_name.as_ref(), format.name(), format.extension()) {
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
        self.written = Some((self.part(), self.colours));
        thread::spawn(move || {
            let _repaint = RepaintOnDrop(ctx);
            let sender = sender;
            // Sending only fails if the app has closed.
            let _ = sender.send(work());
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
        // The part can be changed while the save dialog is open.
        let now = Some((self.part(), self.colours));
        if self.written != now
            && let Some(Ok(message)) = &mut self.outcome
        {
            message.push_str(", without your latest changes");
            self.written = now;
        }
    }
}

/// The sizes side by side in a card, each with its name above.
fn size_card(ui: &mut egui::Ui, sizes: Vec<Size<'_>>) {
    theme::card().show(ui, |ui| {
        ui.columns(sizes.len(), |columns| {
            for (ui, (name, value, range)) in columns.iter_mut().zip(sizes) {
                let label = ui.label(format!("{name} in units"));
                let size = egui::vec2(ui.available_width(), 30.0);
                ui.style_mut().drag_value_text_style = egui::TextStyle::Heading;
                stepper(ui, name, value, range, size).labelled_by(label.id);
            }
        });
    });
}

pub fn magnet_boxes(ui: &mut egui::Ui, magnet: &mut Magnet) {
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

pub fn screw_boxes(ui: &mut egui::Ui, screw: &mut Screw) {
    let hint = "The size of the screw itself. The hole is made a little larger.";
    let diameter = &mut screw.diameter;
    millimetres_box(ui, "Screw diameter", diameter, Screw::DIAMETERS).on_hover_text(hint);
    let heads = screw.head_diameters();
    let mut head = screw.head_diameter.max(*heads.start());
    let response = millimetres_box(ui, "Head diameter", &mut head, heads);
    // Typing a wider screw must not lose the choice.
    if response.changed() {
        screw.head_diameter = head;
    }
    response.on_hover_text(hint);
}

/// The outside size to the nearest hundredth, without zeros on the end.
fn size_text(part: &Part) -> String {
    let [length, width, height] = part.outside_size().map(hundredths);
    format!("{length} × {width} × {height} mm")
}

/// A rough weight in whole grams, or in tenths of a kilogram.
fn weight_text(grams: Option<f64>) -> String {
    match grams.map(f64::round) {
        // This keeps its place, as it only takes a moment.
        None => "about … g".to_owned(),
        Some(grams) if grams < 1.0 => "less than 1 g".to_owned(),
        Some(grams) if grams < 1000.0 => format!("about {grams} g"),
        Some(grams) => format!("about {:.1} kg", grams / 1000.0),
    }
}

/// A labelled box for typing a size to the nearest hundredth.
pub fn millimetres_box(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
) -> egui::Response {
    field(ui, name, |ui| ui.add(millimetres(value, range)))
}

pub fn millimetres(value: &mut f64, range: RangeInclusive<f64>) -> egui::DragValue<'_> {
    number_box(value, 2).range(range).speed(0.05).suffix(" mm")
}

impl eframe::App for App {
    /// Also called while the window is minimised.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.check_close(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // eframe hides the window until the first frame is drawn, and some X11
        // window managers ignore a hidden window's request to start maximised.
        if !self.maximised {
            self.maximised = true;
            ui.send_viewport_cmd(egui::ViewportCommand::Maximized(self.settings.maximised));
        }

        self.check_version(ui.ctx());
        egui::CentralPanel::default().show(ui, |ui| self.show(ui));
    }

    /// Waits for a file that is being written, as closing ends its thread.
    fn on_exit(&mut self) {
        if self.settings_dialog.is_open {
            self.save_settings();
        }
        // Keep the lock, so that no new write can start while the app closes.
        std::mem::forget(self.writing.lock());
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use gridfinity::{LabelTab, Side, TabPosition, TabText, TextStyle};

    use super::*;
    use crate::fonts::{FontList, Fonts};
    use crate::photo_import;
    use crate::project;
    use crate::temp_dir::TempDir;

    /// The smallest window without its margins.
    const SMALLEST: egui::Vec2 = egui::vec2(SMALLEST_WINDOW.x - 16.0, SMALLEST_WINDOW.y - 16.0);
    /// The smallest window, inside its margins, with every control in the sidebar in
    /// view without scrolling.
    const ROOMY: egui::Vec2 = egui::vec2(900.0, 640.0);
    /// A window that is too narrow for the sidebar, which most tests use.
    const IN_LINES: egui::Vec2 = egui::vec2(600.0, 600.0);
    /// A window as low as it can be without anything having to scroll.
    const NO_SCROLLING: egui::Vec2 = egui::vec2(480.0, 508.0);

    fn harness(app: App) -> Harness<'static, App> {
        // The preview repaints until its model is built, however long that takes.
        Harness::builder()
            .with_size(IN_LINES)
            .with_max_steps(100_000)
            .build_ui_state(
                |ui, app: &mut App| {
                    theme::apply(ui.ctx());
                    app.show(ui);
                },
                app,
            )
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

    /// Waits for the weight of the part, as it is worked out on another thread.
    fn weight(harness: &mut Harness<'_, App>) -> String {
        for _ in 0..1000 {
            harness.run();
            let text = harness.get_by_label_contains("about ").value();
            let text = text.expect("the weight has no text");
            if !text.contains('…') {
                return text;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the weight was not worked out in time");
    }

    #[test]
    fn the_weight_goes_with_the_part_and_the_settings() {
        for size in [SMALLEST_WINDOW, ROOMY + egui::Vec2::splat(16.0)] {
            let mut harness = harness(App::default());
            harness.set_size(size);
            // PrusaSlicer needs 10.9 g for this bin with 15% infill, and its volume is
            // 14.7 cubic centimetres.
            assert_eq!(weight(&mut harness), "about 11 g");
            harness.state_mut().settings.infill = 100;
            assert_eq!(weight(&mut harness), "about 18 g");
            harness.state_mut().settings.density = 2.48;
            assert_eq!(weight(&mut harness), "about 36 g");

            // The old weight does not stay for even one frame.
            harness.state_mut().units.height = 6;
            harness.step();
            harness.get_by_label("about … g");
            let higher = weight(&mut harness);
            assert_ne!(higher, "about 36 g");
            harness.state_mut().units.height = 3;
            assert_eq!(weight(&mut harness), "about 36 g");
        }
    }

    #[test]
    fn weights_are_round_numbers() {
        for (grams, text) in [
            (None, "about … g"),
            (Some(0.4), "less than 1 g"),
            (Some(1.4), "about 1 g"),
            (Some(999.4), "about 999 g"),
            (Some(999.6), "about 1.0 kg"),
            (Some(12_345.0), "about 12.3 kg"),
        ] {
            assert_eq!(weight_text(grams), text);
        }
    }

    #[test]
    fn the_weight_has_space_beside_the_largest_size() {
        let bin = App {
            units: MAX_UNITS,
            ..App::default()
        };
        // A drawer makes a longer one, with the highest floor.
        let mut baseplate = App {
            kind: Kind::Baseplate,
            fit_drawer: true,
            screw_holes: true,
            ..App::default()
        };
        (baseplate.drawer.length, baseplate.drawer.width) = (1008.99, 1008.99);
        (baseplate.screw.diameter, baseplate.screw.head_diameter) = (2.0, 12.0);
        for (app, text) in [(bin, "965.5 × 965.5"), (baseplate, "1007.99 × 1007.99")] {
            let mut harness = harness(app);
            for (window, button) in [
                (SMALLEST_WINDOW, "Settings"),
                (ROOMY + egui::Vec2::splat(16.0), "Reset view"),
                (egui::vec2(1030.0, 700.0), "Reset view"),
            ] {
                harness.set_size(window);
                harness.run();
                let size = harness.get_by_label_contains(text).rect();
                let weight = harness.get_by_label_contains("about ").rect();
                let button = harness.get_by_label(button).rect();
                assert!(size.right() < weight.left(), "{size:?} {weight:?}");
                // The longest weight is a little wider than while it is worked out.
                assert!(
                    weight.right() + 20.0 < button.left(),
                    "{weight:?} {button:?}"
                );
                assert_eq!(size.height(), weight.height());
            }
        }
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

    /// A baseplate that fits a drawer of this size.
    fn drawer(length: f64, width: f64) -> Harness<'static, App> {
        let mut app = App {
            kind: Kind::Baseplate,
            fit_drawer: true,
            ..App::default()
        };
        (app.drawer.length, app.drawer.width) = (length, width);
        harness(app)
    }

    #[test]
    fn a_baseplate_can_fit_a_drawer() {
        let mut harness = harness(App::default());
        assert!(harness.query_by_label("Fit to drawer").is_none());
        type_units(&mut harness, "Length", "2");
        harness.get_by_label("Baseplate").click();
        harness.run();
        assert!(harness.query_by_label("Drawer length").is_none());
        harness.get_by_label("Fit to drawer").click();
        harness.run();
        type_units(&mut harness, "Drawer length", "299.5");
        type_units(&mut harness, "Drawer width", "200");
        harness.get_by_label("Size: 298.5 × 199 × 5 mm");
        let stem = "baseplate-7x4-298.5x199mm";
        assert_eq!(harness.state().part().file_stem(), stem);

        // The number of units is shown, but only the drawer changes it.
        let role = egui::accesskit::Role::SpinButton;
        for (name, units) in [("Length", "7"), ("Width", "4")] {
            let number = harness.get_by_role_and_label(role, name);
            assert_eq!(number.value().as_deref(), Some(units));
            assert!(number.accesskit_node().is_disabled());
        }

        let edging = |harness: &Harness<'_, App>| match harness.state().part() {
            Part::Baseplate(options, _) => options.edging,
            _ => panic!("expected a baseplate"),
        };
        let both = Edging {
            left: 2.25,
            right: 2.25,
            front: 15.5,
            back: 15.5,
        };
        assert_eq!(edging(&harness), both);
        for (list, side) in [("Length edging", "Left"), ("Width edging", "Back")] {
            let role = egui::accesskit::Role::ComboBox;
            harness.get_by_role_and_label(role, list).click();
            harness.run();
            harness.get_by_label(side).click();
            harness.run();
        }
        let one_side = Edging {
            left: 4.5,
            right: 0.0,
            front: 0.0,
            back: 31.0,
        };
        assert_eq!(edging(&harness), one_side);
        harness.get_by_label("Size: 298.5 × 199 × 5 mm");
        type_units(&mut harness, "Space to leave", "0");
        harness.get_by_label("Size: 299.5 × 200 × 5 mm");

        // The units that were chosen come back, and bins never use the drawer.
        harness.get_by_label("Hollow bin").click();
        harness.run();
        harness.get_by_label("Size: 83.5 × 41.5 × 24.55 mm");
        harness.get_by_label("Baseplate").click();
        harness.run();
        harness.get_by_label("Fit to drawer").click();
        harness.run();
        harness.get_by_label("Size: 84 × 42 × 5 mm");
        assert_eq!(harness.state().part().file_stem(), "baseplate-2x1");
    }

    #[test]
    fn a_baseplate_for_a_drawer_that_is_too_small_cannot_be_saved() {
        let message = "The drawer has to be at least 43 mm each way for one unit.";
        for (length, width, is_too_small) in [
            (42.99, 300.0, true),
            (300.0, 10.0, true),
            (43.0, 43.0, false),
        ] {
            let harness = drawer(length, width);
            assert_eq!(harness.query_by_label(message).is_some(), is_too_small);
            for name in ["Send to slicer", "Save STL…", "Save 3MF…"] {
                let button = harness.get_by_label(name);
                assert_eq!(button.accesskit_node().is_disabled(), is_too_small);
            }
        }
        // It does not hold up other parts.
        let mut harness = drawer(10.0, 10.0);
        harness.get_by_label("Hollow bin").click();
        harness.run();
        assert!(harness.query_by_label(message).is_none());
        let button = harness.get_by_label("Save STL…");
        assert!(!button.accesskit_node().is_disabled());
    }

    #[test]
    fn a_drawer_larger_than_any_baseplate_is_pointed_out() {
        for (length, width, size, direction) in [
            (1008.99, 100.0, "1007.99 × 99", None),
            (1009.0, 100.0, "966 × 99", Some("length")),
            (100.0, 2000.0, "99 × 966", Some("width")),
            (2000.0, 2000.0, "966 × 966", Some("length or width")),
        ] {
            let harness = drawer(length, width);
            harness.get_by_label(&format!("Size: {size} × 5 mm"));
            let note = harness.query_by_label_contains("23 units is the most");
            let note = note.and_then(|node| node.value());
            let expected = direction.map(|direction| {
                format!("23 units is the most, which does not fill the {direction}.")
            });
            assert_eq!(note, expected);
            let button = harness.get_by_label("Save STL…");
            assert!(!button.accesskit_node().is_disabled());
        }
    }

    #[test]
    fn messages_about_a_drawer_fit_in_one_line() {
        for size in [SMALLEST_WINDOW, ROOMY + egui::Vec2::splat(16.0)] {
            for (length, text) in [(10.0, "at least 43 mm"), (2000.0, "is the most")] {
                let mut harness = drawer(length, length);
                harness.set_size(size);
                harness.run();
                let rect = harness.get_by_label_contains(text).rect();
                assert!(rect.height() < 20.0, "{rect:?}");
                assert!(rect.bottom() <= size.y - 8.0, "{rect:?}");
                assert!(rect.top() >= harness.get_by_label("Save STL…").rect().bottom());
            }
        }
    }

    /// Where the baseplate is cut, if it is.
    fn cuts(harness: &Harness<'_, App>) -> Option<Split> {
        match harness.state().part() {
            Part::Baseplate(_, split) => split,
            _ => panic!("expected a baseplate"),
        }
    }

    #[test]
    fn a_baseplate_is_split_to_fit_the_bed_in_the_settings() {
        let mut harness = harness(App {
            kind: Kind::Baseplate,
            ..App::default()
        });
        type_units(&mut harness, "Length", "6");
        assert_eq!(cuts(&harness), None);
        assert!(harness.query_by_label_contains("bed in Settings").is_none());
        harness.get_by_label("Split for print bed").click();
        harness.run();
        let split = cuts(&harness).unwrap();
        assert_eq!((split.columns, split.rows), (vec![3, 3], vec![1]));
        harness.get_by_label("2 pieces for the 220 × 220 mm bed in Settings.");
        // It still takes up as much space.
        harness.get_by_label("Size: 252 × 42 × 5 mm");
        let stem = harness.state().part().file_stem();
        assert_eq!(stem, "baseplate-6x1-2-pieces");

        // The size of the bed counts straight away.
        harness.get_by_label("Settings").click();
        harness.run();
        harness.get_by_label("Printer").click();
        harness.run();
        type_units(&mut harness, "Bed length", "256");
        harness.get_by_label("Close").click();
        harness.run();
        // What fits is not changed at all.
        assert_eq!(cuts(&harness), None);
        harness.get_by_label("One piece for the 256 × 220 mm bed in Settings.");
        assert_eq!(harness.state().part().file_stem(), "baseplate-6x1");
        harness.state_mut().settings.bed.length = 220.0;
        harness.state_mut().settings.bed.width = 256.0;
        harness.run();
        assert_eq!(cuts(&harness), None);
        harness.get_by_label("One piece, once turned, for the 220 × 256 mm bed in Settings.");

        // Each kind of part has a switch of its own.
        harness.get_by_label("Hollow bin").click();
        harness.run();
        assert!(harness.query_by_label_contains("bed in Settings").is_none());
        assert_eq!(harness.state().part().split(), None);
    }

    #[test]
    fn bins_and_shadow_boxes_are_split_to_fit_the_bed() {
        let mut harness = harness(App {
            units: BinUnits {
                length: 6,
                width: 2,
                height: 3,
            },
            ..App::default()
        });
        for (kind, stem) in [
            ("Hollow bin", "bin-6x2x3"),
            ("Shadow box", "shadow-box-6x2x3-no-lip"),
        ] {
            harness.get_by_label(kind).click();
            harness.run();
            assert_eq!(harness.state().part().file_stem(), stem);
            harness.get_by_label("Split for print bed").click();
            harness.run();
            let part = harness.state().part();
            let split = part.split().unwrap();
            assert_eq!(
                (&split.columns, &split.rows, split.turned),
                (&vec![3, 3], &vec![2], false)
            );
            harness.get_by_label("2 pieces for the 220 × 220 mm bed in Settings.");
            // It still takes up as much space.
            harness.get_by_label_contains("Size: 251.5 × 83.5 × ");
            assert_eq!(part.file_stem(), format!("{stem}-2-pieces"));
        }

        // The smallest bed has space for one unit of a bin.
        harness.state_mut().settings.bed = gridfinity::Bed {
            length: 42.0,
            width: 42.0,
        };
        harness.run();
        harness.get_by_label("12 pieces for the 42 × 42 mm bed in Settings.");
        assert!(harness.state().is_free());
    }

    #[test]
    fn a_baseplate_with_pieces_too_large_for_the_bed_cannot_be_saved() {
        let mut harness = drawer(125.0, 200.0);
        harness.state_mut().splits.baseplate = true;
        harness.state_mut().settings.bed = gridfinity::Bed {
            length: 60.0,
            width: 57.49,
        };
        harness.run();
        // Two units and 20 mm of edging on both sides, by four units and 15.5 mm.
        let message = "The bed in Settings has to be at least 62 × 57.5 mm.";
        harness.get_by_label(message);
        assert_eq!(cuts(&harness), None);
        let is_disabled = |harness: &Harness<'_, App>| {
            let button = harness.get_by_label("Save STL…");
            button.accesskit_node().is_disabled()
        };
        assert!(is_disabled(&harness));
        // The other way round is large enough.
        harness.state_mut().settings.bed.length = 57.5;
        harness.state_mut().settings.bed.width = 62.0;
        harness.run();
        assert!(cuts(&harness).unwrap().turned);
        assert!(!is_disabled(&harness));

        // A drawer that is too small comes first, and other parts can be saved.
        harness.state_mut().settings.bed.length = 42.0;
        harness.state_mut().drawer.length = 10.0;
        harness.run();
        harness.get_by_label_contains("The drawer has to be");
        assert!(harness.query_by_label_contains("bed in Settings").is_none());
        harness.get_by_label("Hollow bin").click();
        harness.run();
        assert!(!is_disabled(&harness));
    }

    #[test]
    fn messages_about_the_pieces_fit_below_the_buttons() {
        let [_, (mut harness, _), _] = with_every_control();
        // Too long, so that there is a message about the drawer as well.
        let drawer = &mut harness.state_mut().drawer;
        (drawer.length, drawer.width) = (2000.0, 65.0);
        for (length, text) in [(1234.56, " pieces "), (50.0, "at least")] {
            harness.state_mut().settings.bed = gridfinity::Bed {
                length,
                width: 60.55,
            };
            for size in [SMALLEST_WINDOW, ROOMY + egui::Vec2::splat(16.0)] {
                harness.set_size(size);
                harness.run();
                let drawer = harness.get_by_label_contains("is the most").rect();
                let pieces = harness.get_by_label_contains(text).rect();
                let save = harness.get_by_label("Save STL…").rect();
                assert!(drawer.top() >= save.bottom(), "{drawer:?} {save:?}");
                assert!(pieces.top() >= drawer.bottom(), "{pieces:?} {drawer:?}");
                assert!(pieces.height() < 20.0, "{pieces:?}");
                assert!(pieces.bottom() <= size.y - 8.0, "{pieces:?}");
                if size != SMALLEST_WINDOW {
                    assert_eq!(scroll_bar(&harness), None);
                }
            }
        }
    }

    #[test]
    fn a_scoop_can_be_as_large_as_the_bin_allows() {
        let mut harness = harness(App::default());
        assert!(harness.query_by_label("Scoop radius").is_none());
        harness.get_by_label("Scoop").click();
        harness.run();
        let scoop = |harness: &Harness<'_, App>| match harness.state().part() {
            Part::Bin(options, _) => options.scoop.unwrap(),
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
        let Part::Baseplate(options, _) = harness.state().part() else {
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
            Part::Baseplate(options, _) => options.screw.unwrap().countersink_diameter(),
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
            .with_size(SMALLEST)
            .build_ui_state(|ui, app: &mut App| app.show(ui), app);
        for name in ["Screw holes", "Send to slicer", "Reset view"] {
            let rect = harness.get_by_label(name).rect();
            assert!(
                rect.right() <= SMALLEST.x && rect.bottom() <= 300.0,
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
        let Part::ShadowBox(options, _) = harness.state().part() else {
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
        let Part::ShadowBox(options, _) = harness.state().part() else {
            panic!("expected a shadow box");
        };
        assert!(options.items.iter().all(|item| options.fits(item)));
    }

    #[test]
    fn a_photo_that_was_not_chosen_does_not_hold_up_other_parts() {
        let mut app = App::default();
        app.shadow.load_for_test().send(Ok(None)).unwrap();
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

    /// Moves files over the window, or away from it if there are none.
    fn hover(harness: &mut Harness<'_, App>, paths: &[&Path]) {
        let file = |path: &&Path| egui::HoveredFile {
            path: Some(path.to_path_buf()),
            ..Default::default()
        };
        harness.input_mut().hovered_files = paths.iter().map(file).collect();
        // egui keeps repainting while there are any.
        harness.run_steps(3);
    }

    #[derive(Debug)]
    struct Dropped(PathBuf);

    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            unreachable!("photos are read from their path")
        }
    }

    fn drop_files(harness: &mut Harness<'_, App>, paths: &[&Path]) {
        let input = harness.input_mut();
        input.hovered_files.clear();
        for path in paths {
            input
                .dropped_files
                .push(Arc::new(Dropped(path.to_path_buf())));
        }
        harness.run();
    }

    fn wait_for_photo(harness: &mut Harness<'_, App>) {
        for _ in 0..1000 {
            harness.run();
            if !harness.state().shadow.is_loading() {
                harness.run();
                return;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the photo was not read in time");
    }

    const DROP: &str = "Drop the photo to add its items to a shadow box";
    const COVERED: &str = "A photo cannot be added while something else covers the window.";
    const ONE: &str = "Only one photo can be added at a time.";
    const OPENING: &str = "Another photo is being opened.";
    const CHECKING: &str =
        "Another photo is being checked. Add its items to the shadow box first, or cancel it.";

    #[test]
    fn a_photo_can_be_dropped_on_any_part() {
        let folder = TempDir::new("dropped-photo");
        let path = folder.0.join("photo.png");
        photo_import::tests::save_picture(&path);
        for (kind, name, _) in KINDS {
            let mut harness = harness(App {
                kind,
                ..App::default()
            });
            // X11 can report it twice.
            hover(&mut harness, &[&path, &path]);
            harness.get_by_label(DROP);
            // Taking it away again changes nothing.
            hover(&mut harness, &[]);
            assert!(harness.query_by_label(DROP).is_none(), "{name}");
            assert!(!harness.state().shadow.is_loading(), "{name}");

            drop_files(&mut harness, &[&path]);
            wait_for_photo(&mut harness);
            assert_eq!(harness.state().kind, Kind::ShadowBox, "{name}");
            harness.get_by_label("Cancel photo");
        }
    }

    #[test]
    fn files_that_are_not_photos_are_reported_on_any_part() {
        let folder = TempDir::new("dropped-file");
        let path = folder.0.join("notes.txt");
        std::fs::write(&path, "not a photo").unwrap();
        for (kind, _, _) in KINDS {
            for path in [&path, &folder.0] {
                let mut harness = harness(App {
                    kind,
                    ..App::default()
                });
                drop_files(&mut harness, &[path]);
                wait_for_photo(&mut harness);
                let hint = "Photos can be JPEG, PNG or WebP.";
                harness.get_by_label_contains(hint);
                assert_eq!(harness.state().kind, kind);
                // It is not in the way for ever.
                let other = if kind == Kind::Bin {
                    "Baseplate"
                } else {
                    "Hollow bin"
                };
                harness.get_by_label(other).click();
                harness.run();
                assert!(harness.query_by_label_contains(hint).is_none());
            }
        }
    }

    #[test]
    fn only_one_photo_can_be_dropped_at_a_time() {
        let mut harness = harness(App::default());
        let paths = ["a.png", "b.png"].map(Path::new);
        hover(&mut harness, &paths);
        harness.get_by_label(ONE);
        drop_files(&mut harness, &paths);
        harness.get_by_label(ONE);
        assert!(!harness.state().shadow.is_loading());
        assert_eq!(harness.state().kind, Kind::Bin);
    }

    #[test]
    fn a_dropped_photo_does_not_replace_one_being_checked() {
        let path = Path::new("photo.png");
        // Also when the other one is out of sight.
        for kind in ["Shadow box", "Hollow bin"] {
            let mut harness = shadow_box();
            let changed = PhotoSettings {
                sensitivity: 70.0,
                ..PhotoSettings::default()
            };
            harness.state_mut().shadow.use_photo_settings(changed);
            harness.get_by_label(kind).click();
            harness.run();
            hover(&mut harness, &[path]);
            harness.get_by_label(CHECKING);
            drop_files(&mut harness, &[path]);
            harness.get_by_label(CHECKING);
            let shadow = &harness.state().shadow;
            assert!(!shadow.is_loading());
            assert_eq!(shadow.import_settings_for_test(), Some(changed));

            // The message goes with the photo it is about.
            harness.get_by_label("Shadow box").click();
            harness.run();
            drop_files(&mut harness, &[path]);
            harness.get_by_label("Cancel photo").click();
            harness.run();
            assert!(harness.query_by_label(CHECKING).is_none());
        }
    }

    #[test]
    fn a_dropped_photo_does_not_replace_one_being_opened() {
        let mut harness = harness(App::default());
        let sender = harness.state_mut().shadow.load_for_test();
        hover(&mut harness, &[Path::new("photo.png")]);
        harness.get_by_label(OPENING);
        drop_files(&mut harness, &[Path::new("photo.png")]);
        harness.get_by_label(OPENING);
        sender
            .send(Ok(Some(photo_import::tests::loaded())))
            .unwrap();
        harness.run();
        harness.get_by_label("Cancel photo");
        assert!(harness.query_by_label(OPENING).is_none());
    }

    #[test]
    fn photos_cannot_be_dropped_on_the_help_or_the_settings() {
        for name in ["Help", "Settings"] {
            let mut harness = harness(App::default());
            harness.get_by_label(name).click();
            harness.run();
            hover(&mut harness, &[Path::new("photo.png")]);
            harness.get_by_label(COVERED);
            drop_files(&mut harness, &[Path::new("photo.png")]);
            assert!(!harness.state().shadow.is_loading(), "{name}");
            harness.key_press(egui::Key::Escape);
            harness.run();
            harness.get_by_label(COVERED);
        }
    }

    #[test]
    fn the_messages_about_dropping_fit_in_the_smallest_window() {
        let mut harness = shadow_box();
        harness.set_size(SMALLEST_WINDOW);
        harness.run();
        hover(&mut harness, &[Path::new("photo.png")]);
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, SMALLEST_WINDOW);
        let rect = harness.get_by_label(CHECKING).rect();
        assert!(window.shrink(24.0).contains_rect(rect), "{rect:?}");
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
        harness.get_by_label("Delete").click();
        harness.run();
        assert_eq!(items(&harness).len(), 2);
        assert!(harness.query_by_label("Delete").is_none());
        harness.get_by_label("Click an item, or use the arrow keys in the plan, to change it.");
    }

    #[test]
    fn deleted_items_can_be_put_back() {
        let mut harness = shadow_box();
        assert!(harness.query_by_label("Delete all items").is_none());
        harness.get_by_label("Add items").click();
        harness.run();
        let before = items(&harness);

        // Deleting text in a box leaves the item alone.
        let role = egui::accesskit::Role::SpinButton;
        harness.get_by_role_and_label(role, "Item length").click();
        harness.run();
        harness.key_press(egui::Key::Backspace);
        harness.run();
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert_eq!(items(&harness).len(), 2);

        // The square was added last, so it is selected.
        harness.key_press(egui::Key::Delete);
        harness.run();
        assert_eq!(items(&harness), before[..1]);
        // Nothing is selected now.
        harness.key_press(egui::Key::Delete);
        harness.run();
        assert_eq!(items(&harness), before[..1]);
        harness.get_by_label("Undo").click();
        harness.run();
        // A button that has the focus does not use the key.
        harness.get_by_label("Duplicate").focus();
        harness.run();
        harness.key_press(egui::Key::Delete);
        harness.run();
        assert_eq!(items(&harness), before[..1]);
        harness.get_by_label("Undo").click();
        harness.run();
        assert_eq!(items(&harness), before);

        harness.get_by_label("Delete all items").click();
        harness.run();
        assert!(items(&harness).is_empty());
        harness.get_by_label("Undo").click();
        harness.run();
        assert_eq!(items(&harness), before);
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
        let Part::Bin(options, _) = part else {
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
            let Part::Bin(options, _) = harness.state().part() else {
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
    fn the_label_controls_fit_in_a_low_window() {
        let mut app = app_with_font();
        app.label.tab = true;
        let harness = Harness::builder()
            .with_size(NO_SCROLLING)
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
                rect.right() <= SMALLEST.x && rect.bottom() <= 378.0,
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
    fn buttons_change_a_size_by_one() {
        for size in [SMALLEST, egui::vec2(1280.0, 800.0)] {
            let mut harness = harness(App::default());
            harness.set_size(size);
            harness.run();
            let mut press = |name: &str| {
                harness.get_by_label(name).click();
                harness.run();
                let BinUnits {
                    length,
                    width,
                    height,
                } = harness.state().units;
                [length, width, height]
            };
            assert_eq!(press("Increase length"), [2, 1, 3]);
            assert_eq!(press("Increase width"), [2, 2, 3]);
            assert_eq!(press("Increase height"), [2, 2, 4]);
            assert_eq!(press("Increase height"), [2, 2, 5]);
            assert_eq!(press("Decrease length"), [1, 2, 5]);
            assert_eq!(press("Decrease width"), [1, 1, 5]);
            assert_eq!(press("Decrease height"), [1, 1, 4]);

            harness.get_by_label("Baseplate").click();
            harness.run();
            harness.get_by_label("Increase width");
            assert!(harness.query_by_label("Increase height").is_none());
        }
    }

    #[test]
    fn size_buttons_are_disabled_at_the_limits() {
        let mut harness = harness(App::default());
        let between = BinUnits {
            length: 2,
            width: 2,
            height: 3,
        };
        for (units, can_decrease, can_increase) in [
            (BinUnits::MIN, false, true),
            (between, true, true),
            (MAX_UNITS, true, false),
        ] {
            harness.state_mut().units = units;
            harness.run();
            for name in ["length", "width", "height"] {
                for (verb, is_enabled) in [("Decrease", can_decrease), ("Increase", can_increase)] {
                    let name = format!("{verb} {name}");
                    let button = harness.get_by_label(&name).accesskit_node();
                    assert_eq!(button.is_disabled(), !is_enabled, "{name} {units:?}");
                }
            }
        }
    }

    #[test]
    fn a_size_button_changes_the_number_being_typed() {
        for (button, expected) in [("Increase length", 6), ("Decrease length", 4)] {
            let mut harness = harness(App::default());
            let role = egui::accesskit::Role::SpinButton;
            harness.get_by_role_and_label(role, "Length").click();
            harness.run();
            harness.event(egui::Event::Text("5".to_owned()));
            harness.run();
            harness.get_by_label(button).click();
            harness.run();
            assert_eq!(harness.state().units.length, expected);
        }
    }

    #[test]
    fn every_control_fits_in_the_smallest_sidebar() {
        for (mut harness, last) in with_every_control() {
            // Too long for the bin, which adds a message.
            harness.state_mut().label.choices.text = "M3 bolts, 10 mm".to_owned();
            let end = if last == "Text colour" {
                "Text made smaller"
            } else {
                "Save STL"
            };
            // With a margin all round.
            const MARGIN: f32 = 8.0;
            harness.set_size(ROOMY + egui::Vec2::splat(2.0 * MARGIN));
            harness.run();
            // The names of the sizes are only this long in a sidebar.
            harness.get_by_label("Length in units");
            let lowest = harness.query_all_by_label(last).map(|node| node.rect());
            let lowest = lowest.reduce(|a, b| a.union(b)).unwrap();
            let bottom = MARGIN + ROOMY.y;
            let send = harness.get_by_label("Send to slicer").rect();
            let gap = send.top() - lowest.bottom();
            assert!((4.0..=20.0).contains(&gap), "{last} {gap}");
            let role = egui::accesskit::Role::SpinButton;
            for node in harness.query_all_by_role(role) {
                let rect = node.rect();
                assert!(rect.right() <= MARGIN + SIDEBAR_WIDTH, "{rect:?}");
                assert!(rect.bottom() <= send.top(), "{rect:?}");
            }
            for name in ["Save STL…", "Save 3MF…"] {
                let rect = harness.get_by_label(name).rect();
                assert!(rect.top() >= send.bottom(), "{rect:?}");
                assert!(rect.bottom() <= bottom, "{rect:?}");
            }
            let rect = harness.get_by_label_contains(end).rect();
            assert!(rect.bottom() <= bottom, "{end} {rect:?}");
        }
    }

    /// Each kind of part with all of its controls, and the name of the last one.
    fn with_every_control() -> [(Harness<'static, App>, &'static str); 3] {
        let mut bin = App {
            scoop: true,
            magnet_holes: true,
            ..app_with_font()
        };
        bin.label.show_all_for_test();
        let baseplate = App {
            kind: Kind::Baseplate,
            fit_drawer: true,
            magnet_holes: true,
            screw_holes: true,
            splits: Splits {
                baseplate: true,
                ..Splits::default()
            },
            ..App::default()
        };
        let mut shadow_box = shadow_box();
        shadow_box.get_by_label("Add items").click();
        shadow_box.run();
        shadow_box.get_by_label("Magnet holes").click();
        [
            (harness(bin), "Text colour"),
            (harness(baseplate), "Split for print bed"),
            (shadow_box, "Delete"),
        ]
    }

    /// Where the scroll bar is, if there is one.
    fn scroll_bar(harness: &Harness<'_, App>) -> Option<egui::Rect> {
        let role = egui::accesskit::Role::ScrollBar;
        // The settings come after the controls behind them, which can scroll as well.
        let bars = harness.query_all_by_role(role);
        bars.last().map(|node| node.rect())
    }

    fn drag(harness: &mut Harness<'_, App>, from: egui::Pos2, to: egui::Pos2) {
        harness.drag_at(from);
        harness.run();
        harness.hover_at(to);
        harness.run();
        harness.drop_at(to);
        harness.run();
    }

    /// Drags the scroll bar from one end to the other.
    fn drag_scroll_bar(harness: &mut Harness<'_, App>, down: bool) {
        let bar = scroll_bar(harness).expect("nothing scrolls").shrink(4.0);
        let (top, bottom) = (bar.center_top(), bar.center_bottom());
        let (from, to) = if down { (top, bottom) } else { (bottom, top) };
        drag(harness, from, to);
    }

    /// The control with this name, not the text beside it.
    fn control(harness: &Harness<'_, App>, name: &str) -> egui::Rect {
        let nodes = harness.query_all_by_label(name);
        nodes.last().expect(name).rect()
    }

    /// Presses Tab, or Shift+Tab, until a control has the keyboard.
    fn press_tab_until(harness: &mut Harness<'_, App>, name: &str, modifiers: egui::Modifiers) {
        for _ in 0..100 {
            harness.key_press_modifiers(modifiers, egui::Key::Tab);
            harness.run();
            let mut nodes = harness.query_all_by_label(name);
            if nodes.any(|node| node.is_focused()) {
                return;
            }
        }
        panic!("the keyboard did not get to {name}");
    }

    const BUTTONS: [&str; 5] = [
        "Hollow bin",
        "Settings",
        "Send to slicer",
        "Save STL…",
        "Reset view",
    ];

    #[test]
    fn nothing_scrolls_when_everything_fits() {
        for (mut harness, last) in with_every_control() {
            for size in [
                NO_SCROLLING,
                ROOMY + egui::Vec2::splat(16.0),
                egui::vec2(1600.0, 1000.0),
            ] {
                harness.set_size(size);
                harness.run();
                assert_eq!(scroll_bar(&harness), None, "{last} {size}");
            }
        }
    }

    #[test]
    fn controls_scroll_in_the_smallest_window() {
        for (mut harness, last) in with_every_control() {
            harness.set_size(SMALLEST_WINDOW);
            harness.run();
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, SMALLEST_WINDOW);
            let places =
                |harness: &Harness<'_, App>| BUTTONS.map(|name| harness.get_by_label(name).rect());
            let before = places(&harness);
            for (name, rect) in BUTTONS.iter().zip(before) {
                assert!(window.contains_rect(rect), "{name} {rect:?}");
            }
            let preview = harness.get_by_label("3D preview").rect();
            // A message about the tab takes up some of the space.
            assert!(preview.height() >= 110.0, "{last} {preview:?}");
            assert!(window.contains_rect(preview), "{last} {preview:?}");

            let bar = scroll_bar(&harness).expect(last);
            assert!(bar.top() >= before[0].bottom(), "{last} {bar:?}");
            assert!(bar.bottom() <= before[1].top(), "{last} {bar:?}");
            assert!(control(&harness, last).top() >= bar.bottom(), "{last}");
            let first = control(&harness, "Length");
            drag_scroll_bar(&mut harness, true);
            let rect = control(&harness, last);
            assert!(rect.bottom() <= bar.bottom(), "{last} {rect:?} {bar:?}");
            assert!(rect.right() <= bar.left(), "{last} {rect:?} {bar:?}");
            assert_eq!(places(&harness), before);
            drag_scroll_bar(&mut harness, false);
            assert_eq!(control(&harness, "Length"), first);
        }
    }

    #[test]
    fn tab_scrolls_to_the_next_control() {
        for (mut harness, last) in with_every_control() {
            harness.set_size(SMALLEST_WINDOW);
            harness.run();
            let bar = scroll_bar(&harness).expect(last);
            // The drawer decides the length of a baseplate.
            let first = if last == "Split for print bed" {
                "Fit to drawer"
            } else {
                "Length"
            };
            for (name, modifiers) in [
                (last, egui::Modifiers::NONE),
                (first, egui::Modifiers::SHIFT),
                // Round past the first control and the preview.
                (last, egui::Modifiers::SHIFT),
                (first, egui::Modifiers::NONE),
            ] {
                press_tab_until(&mut harness, name, modifiers);
                let rect = control(&harness, name);
                assert!(
                    bar.top() <= rect.top() && rect.bottom() <= bar.bottom(),
                    "{name} {rect:?} {bar:?}"
                );
            }
            // Scrolling away does not go back to it.
            drag_scroll_bar(&mut harness, true);
            assert!(control(&harness, first).top() < bar.top(), "{last}");
        }
    }

    #[test]
    fn the_sidebar_scrolls_with_large_text() {
        let [(mut harness, last), ..] = with_every_control();
        harness.set_size(ROOMY + egui::Vec2::splat(16.0));
        harness.ctx.all_styles_mut(|style| {
            for font in style.text_styles.values_mut() {
                font.size *= 1.4;
            }
        });
        harness.run();
        let bar = scroll_bar(&harness).unwrap();
        let send = harness.get_by_label("Send to slicer").rect();
        assert!(bar.top() >= harness.get_by_label("Hollow bin").rect().bottom());
        assert!(bar.right() <= send.right() && bar.bottom() <= send.top());
        drag_scroll_bar(&mut harness, true);
        let rect = control(&harness, last);
        assert!(rect.bottom() <= bar.bottom(), "{rect:?} {bar:?}");
        assert_eq!(harness.get_by_label("Send to slicer").rect(), send);
        let save = harness.get_by_label("Save STL…").rect();
        assert!(save.bottom() <= 8.0 + ROOMY.y, "{save:?}");
    }

    #[test]
    fn the_settings_scroll_when_they_do_not_fit() {
        // Smaller than the window can be, as after zooming in with Ctrl+plus.
        let size = egui::vec2(480.0, 280.0);
        let mut app = app_with_font();
        app.settings.maximised = false;
        app.settings_dialog.is_open = true;
        let mut harness = harness(app);
        harness.set_size(size);
        harness.run();
        harness.run();
        let buttons = ["Close", "General", "Use now", "Restore original"];
        let places =
            |harness: &Harness<'_, App>| buttons.map(|name| harness.get_by_label(name).rect());
        let before = places(&harness);
        for rect in before {
            assert!(rect.top() >= 8.0 && rect.bottom() <= size.y - 8.0);
        }
        for (page, last) in [
            ("General", "Window height"),
            ("Bins", "Split for print bed"),
            ("Baseplates", "Split for print bed"),
            ("Labels", "Text colour"),
            ("Shadow boxes", "Photo paper"),
        ] {
            harness.get_by_label(page).click();
            harness.run();
            let bar = scroll_bar(&harness).expect(page);
            assert!(bar.top() >= before[1].bottom() && bar.bottom() <= before[2].top());
            assert!(control(&harness, last).bottom() > bar.bottom(), "{page}");
            drag_scroll_bar(&mut harness, true);
            assert!(control(&harness, last).bottom() <= bar.bottom(), "{page}");
            drag_scroll_bar(&mut harness, false);
            press_tab_until(&mut harness, last, egui::Modifiers::NONE);
            let rect = control(&harness, last);
            assert!(rect.bottom() <= bar.bottom(), "{page} {rect:?} {bar:?}");
            assert_eq!(places(&harness), before, "{page}");
        }
    }

    #[test]
    fn a_message_about_a_size_does_not_move_the_buttons() {
        for size in [SMALLEST_WINDOW, egui::vec2(1600.0, 1000.0)] {
            let mut app = app_with_font();
            app.label.tab = true;
            app.label.choices.text = "M3 bolts, 10 mm".to_owned();
            app.label.choices.size = 1.0;
            let mut harness = harness(app);
            harness.set_size(size);
            harness.run();
            let names = ["Send to slicer", "Save STL…", "Save 3MF…"];
            let buttons =
                |harness: &Harness<'_, App>| names.map(|name| harness.get_by_label(name).rect());
            let message = "Text made smaller to fit";
            let before = buttons(&harness);
            assert!(harness.query_by_label_contains(message).is_none());

            harness.state_mut().label.choices.size = 12.0;
            harness.run();
            assert_eq!(buttons(&harness), before);
            let rect = harness.get_by_label_contains(message).rect();
            for button in before {
                assert!(rect.top() >= button.bottom(), "{rect:?} {button:?}");
            }
            assert!(rect.left() < SIDEBAR_WIDTH, "{rect:?}");
        }
    }

    #[test]
    fn messages_about_a_label_and_the_pieces_fit_below_the_buttons() {
        let [(mut harness, _), ..] = with_every_control();
        let app = harness.state_mut();
        app.label.choices.text = "M3 bolts, 10 mm".to_owned();
        app.label.choices.size = 12.0;
        app.splits.bin = true;
        for size in [SMALLEST_WINDOW, ROOMY + egui::Vec2::splat(16.0)] {
            harness.set_size(size);
            harness.run();
            let save = harness.get_by_label("Save STL…").rect();
            let label = harness.get_by_label_contains("made smaller").rect();
            let pieces = harness.get_by_label_contains("bed in Settings").rect();
            assert!(label.top() >= save.bottom(), "{label:?} {save:?}");
            assert!(pieces.top() >= label.bottom(), "{pieces:?} {label:?}");
            assert!(pieces.height() < 20.0, "{pieces:?}");
            assert!(pieces.bottom() <= size.y - 8.0, "{pieces:?}");
            if size != SMALLEST_WINDOW {
                assert_eq!(scroll_bar(&harness), None);
            }
        }
    }

    #[test]
    fn an_item_moves_by_its_middle_in_a_large_box() {
        let mut harness = shadow_box();
        harness.get_by_label("Add items").click();
        harness.run();
        type_units(&mut harness, "Length", "8");
        type_units(&mut harness, "Width", "8");
        harness.set_size(SMALLEST_WINDOW);
        harness.run();
        let plan = harness.get_by_label("Plan of the items").rect();
        let scale = plan.shrink(8.0).size().min_elem() / 335.5;
        let before = items(&harness)[1].clone();
        let drag = |harness: &mut Harness<'_, App>, from: egui::Pos2, by: egui::Vec2| {
            harness.drag_at(from);
            harness.run();
            harness.hover_at(from + by * 0.5);
            harness.run();
            harness.hover_at(from + by);
            harness.run();
            harness.drop_at(from + by);
            harness.run();
        };
        let [x, y] = before.position.map(|v| v as f32 * scale);
        let middle = plan.center() + egui::vec2(x, -y);
        drag(&mut harness, middle, egui::vec2(20.0, 20.0));
        let after = items(&harness)[1].clone();
        assert!(after.position[0] > before.position[0] + 1.0);
        assert_eq!(after.finger_scoop, before.finger_scoop);

        // The square beside it does not make the scoop jump when it is taken.
        let [x, y] = after.position.map(|v| v as f32 * scale);
        let square = plan.center() + egui::vec2(x, 21.0 - y);
        drag(&mut harness, square, egui::vec2(0.0, 4.0));
        let wider = items(&harness)[1].clone();
        let added = wider.finger_scoop.unwrap().width - after.finger_scoop.unwrap().width;
        assert!((added - 8.0 / f64::from(scale)).abs() < 1.0, "{added}");
    }

    #[test]
    fn the_text_depth_comes_back_with_its_style() {
        let mut app = app_with_font();
        app.label.tab = true;
        let mut harness = harness(app);
        let role = egui::accesskit::Role::TextInput;
        harness.get_by_role_and_label(role, "Text").focus();
        harness.run();
        harness.get_by_role_and_label(role, "Text").type_text("M3");
        harness.run();
        harness.get_by_label("Engraved").click();
        harness.run();
        type_units(&mut harness, "Text depth", "1.2");
        let depth = |harness: &Harness<'_, App>| {
            let Part::Bin(options, _) = harness.state().part() else {
                panic!("expected a bin");
            };
            options.label_tab.unwrap().text.unwrap().depth
        };
        assert_eq!(depth(&harness), 1.2);
        harness.get_by_label("Raised").click();
        harness.run();
        assert_eq!(depth(&harness), 0.8);
        harness.get_by_label("Engraved").click();
        harness.run();
        assert_eq!(depth(&harness), 1.2);
    }

    #[test]
    fn work_that_fails_unexpectedly_is_reported_at_once() {
        let mut app = App::default();
        let ctx = egui::Context::default();
        let (sender, receiver) = channel();
        ctx.set_request_repaint_callback(move |_| {
            let _ = sender.send(());
        });
        app.start(ctx, || panic!("this is part of a test"));
        receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the window was not repainted");
        app.check_outcome();
        assert!(matches!(app.outcome, Some(Err(_))));
        assert!(app.busy.is_none());
    }

    #[test]
    fn a_shadow_box_has_space_for_its_plan_in_the_smallest_window() {
        let mut harness = shadow_box();
        harness.get_by_label("Add items").click();
        harness.run();
        harness.get_by_label("Magnet holes").click();
        // The harness has a margin as well.
        harness.set_size(SMALLEST_WINDOW);
        harness.run();
        harness.get_by_label("Scoop turn");
        for name in ["Plan of the items", "3D preview"] {
            let rect = harness.get_by_label(name).rect();
            assert!(
                rect.height() >= 130.0 && rect.width() >= 200.0,
                "{name} {rect:?}"
            );
            assert!(rect.bottom() <= SMALLEST_WINDOW.y, "{name} {rect:?}");
        }
    }

    #[test]
    fn smaller_windows_keep_the_sidebar() {
        let narrowest = SIDEBAR_FROM + 16.0;
        for (mut harness, last) in with_every_control() {
            harness.state_mut().units = MAX_UNITS;
            harness.set_size(ROOMY + egui::Vec2::splat(16.0));
            harness.run();
            let names = ["Hollow bin", "Undo", "Redo"];
            let places = |harness: &Harness<'_, App>| names.map(|name| control(harness, name));
            let before = places(&harness);
            let send = control(&harness, "Send to slicer");
            for size in [
                egui::vec2(800.0, 600.0),
                egui::vec2(narrowest, 600.0),
                egui::vec2(narrowest, SMALLEST_WINDOW.y),
            ] {
                harness.set_size(size);
                harness.run();
                assert_eq!(places(&harness), before, "{last} {size}");
                let new_send = control(&harness, "Send to slicer");
                // Rounded to a different fraction of a point.
                assert!((new_send.left() - send.left()).abs() < 0.1);
                assert!((new_send.right() - send.right()).abs() < 0.1);
                let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size).shrink(8.0);
                for name in ["Save STL…", "Project"] {
                    let rect = control(&harness, name);
                    assert!(window.contains_rect(rect), "{last} {size} {name} {rect:?}");
                }
                let main = window.with_min_x(8.0 + SIDEBAR_WIDTH);
                for name in ["Reset view", "Settings", "Help", "3D preview"] {
                    let rect = control(&harness, name);
                    assert!(main.contains_rect(rect), "{last} {size} {name} {rect:?}");
                }
                let weight = harness.get_by_label_contains("about ").rect();
                assert!(main.contains_rect(weight), "{last} {size} {weight:?}");
                let preview = control(&harness, "3D preview");
                assert!(preview.height() >= 110.0, "{last} {size} {preview:?}");
            }
        }
    }

    #[test]
    fn long_messages_stay_beside_the_sidebar() {
        let message = format!("Could not save /{}bin.stl", "long folder name/".repeat(12));
        let mut harness = harness(App {
            outcome: Some(Err(message.clone())),
            ..App::default()
        });
        harness.set_size(ROOMY + egui::Vec2::splat(16.0));
        harness.run();
        let rect = harness.get_by_label(&message).rect();
        assert!(
            rect.left() >= SIDEBAR_WIDTH && rect.right() <= 908.0,
            "{rect:?}"
        );
        let preview = harness.get_by_label("3D preview").rect();
        // Messages about photos go there too.
        let mut app = App {
            kind: Kind::ShadowBox,
            ..App::default()
        };
        app.shadow.set_error(Some(message.clone()));
        let mut harness = self::harness(app);
        harness.set_size(ROOMY + egui::Vec2::splat(16.0));
        harness.run();
        let photo = harness.get_by_label(&message).rect();
        assert!(photo.left() >= SIDEBAR_WIDTH, "{photo:?}");
        assert!(preview.left() >= SIDEBAR_WIDTH, "{preview:?}");
        assert!(preview.top() >= rect.bottom(), "{preview:?}");
    }

    #[test]
    fn every_control_fits_in_the_smallest_window() {
        let harness = Harness::builder()
            .with_size(SMALLEST)
            .build_ui_state(|ui, app: &mut App| app.show(ui), App::default());
        let role = egui::accesskit::Role::SpinButton;
        for node in [
            harness.get_by_label("Hollow bin"),
            harness.get_by_label("Baseplate"),
            harness.get_by_role_and_label(role, "Length"),
            harness.get_by_role_and_label(role, "Width"),
            harness.get_by_role_and_label(role, "Height"),
            harness.get_by_label("Increase height"),
            harness.get_by_label("units"),
            harness.get_by_label("Stacking lip"),
            harness.get_by_label("Label tab"),
            harness.get_by_label("Scoop"),
            harness.get_by_label("Magnet holes"),
            harness.get_by_label("Save STL…"),
            harness.get_by_label("Save 3MF…"),
            harness.get_by_label("Send to slicer"),
            harness.get_by_label("Reset view"),
            harness.get_by_label("Help"),
            harness.get_by_label("Settings"),
        ] {
            let rect = node.rect();
            // The rest of the height is for the preview.
            assert!(
                rect.right() <= SMALLEST.x && rect.bottom() <= 252.0,
                "{rect:?}"
            );
        }
    }

    #[test]
    fn the_largest_sizes_stay_on_one_line_in_the_smallest_window() {
        let mut app = app_with_font();
        app.units = MAX_UNITS;
        // Enough controls for a scroll bar, which leaves less width.
        app.label.show_all_for_test();
        let mut harness = harness(app);
        harness.set_size(SMALLEST_WINDOW);
        harness.run();
        assert!(scroll_bar(&harness).is_some());
        let role = egui::accesskit::Role::SpinButton;
        for name in ["Length", "Width", "Height"] {
            // Also while typing.
            harness.get_by_role_and_label(role, name).click();
            harness.run();
            let first = harness.get_by_label("Decrease length").rect();
            let last = harness.get_by_label("units").rect();
            assert_eq!(first.center().y, last.center().y, "{name}");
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
        eframe::App::on_exit(&mut app);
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
        let Part::Bin(mut options, _) = app.part() else {
            panic!("expected a bin");
        };
        options.label_tab = Some(tab);
        let [_, _, height] = options.outside_size();
        assert!(height > 999.9 && height < 1000.0);
        app.kind = Kind::Baseplate;
        assert_eq!(app.part().outside_size(), [966.0, 966.0, 5.0]);
    }

    /// An app that is saving, and what to finish it with.
    fn saving() -> (Harness<'static, App>, std::sync::mpsc::Sender<Outcome>) {
        let (sender, receiver) = channel();
        let app = App::default();
        let written = Some((app.part(), app.colours));
        let app = App {
            busy: Some(receiver),
            written,
            ..app
        };
        (harness(app), sender)
    }

    fn press_save(harness: &mut Harness<'_, App>) {
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
    }

    /// Waits for a save to get as far as its dialog, which tests do not open.
    fn wait_for_dialog(harness: &mut Harness<'_, App>, file_name: &str) {
        let message = format!("No dialog in tests for {file_name}");
        for _ in 0..1000 {
            harness.run();
            if harness.query_by_label(&message).is_some() {
                return;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the save did not get to its dialog in time");
    }

    #[test]
    fn ctrl_s_saves_an_stl_file() {
        for size in [SMALLEST, egui::vec2(1280.0, 800.0)] {
            let mut harness = harness(App::default());
            harness.set_size(size);
            harness.run();
            press_save(&mut harness);
            wait_for_dialog(&mut harness, "bin-1x1x3.stl");
        }

        // The button works while a photo is being checked, so the keys do too.
        let mut harness = shadow_box();
        press_save(&mut harness);
        wait_for_dialog(&mut harness, "shadow-box-1x1x3-no-lip.stl");
    }

    #[test]
    fn ctrl_s_does_nothing_while_the_button_is_covered() {
        for name in ["Help", "Settings"] {
            let mut harness = harness(App::default());
            harness.get_by_label(name).click();
            harness.run();
            press_save(&mut harness);
            assert!(harness.state().written.is_none(), "{name}");

            harness.key_press(egui::Key::Escape);
            harness.run();
            press_save(&mut harness);
            wait_for_dialog(&mut harness, "bin-1x1x3.stl");
        }
    }

    #[test]
    fn ctrl_s_does_nothing_while_the_button_is_disabled() {
        let (mut harness, sender) = saving();
        press_save(&mut harness);
        // A second save would have replaced the first one.
        sender.send(Some(Ok("Saved bin.stl".to_owned()))).unwrap();
        harness.run();
        harness.get_by_label("Saved bin.stl");
    }

    #[test]
    fn the_saved_message_goes_when_the_part_changes() {
        let (mut harness, sender) = saving();
        sender.send(Some(Ok("Saved bin.stl".to_owned()))).unwrap();
        harness.run();
        harness.get_by_label("Reset view").click();
        harness.run();
        harness.get_by_label("Saved bin.stl");
        // Not in the middle of a drag, as it moves what is below it.
        let preview = harness.get_by_label("3D preview").rect().center();
        harness.drag_at(preview);
        harness.run();
        harness.state_mut().units.length = 2;
        harness.run();
        harness.get_by_label("Saved bin.stl");
        harness.drop_at(preview);
        harness.run();
        assert!(harness.query_by_label("Saved bin.stl").is_none());
        // It does not come back with the old size.
        press_undo(&mut harness);
        assert_eq!(harness.state().units.length, 1);
        assert!(harness.query_by_label("Saved bin.stl").is_none());
    }

    #[test]
    fn changes_made_while_saving_are_pointed_out() {
        let (mut harness, sender) = saving();
        harness.state_mut().colours.body = [255, 0, 0];
        harness.run();
        sender.send(Some(Ok("Saved bin.stl".to_owned()))).unwrap();
        harness.run();
        harness.get_by_label("Saved bin.stl, without your latest changes");
        harness.state_mut().units.length = 2;
        harness.run();
        assert!(harness.query_by_label_contains("Saved").is_none());
    }

    #[test]
    fn every_setting_reaches_its_control() {
        let settings = crate::settings::tests::changed();
        let mut app = App::new(settings.clone(), None);
        assert_eq!(app.current(), settings);
        assert_eq!(app.shadow.new_items, settings.new_items);
        // The settings that have no control in the window come from the settings.
        app.settings = Settings::default();
        let current = app.current();
        assert_eq!(current.new_items, Settings::default().new_items);
        assert_eq!(current.density, Settings::default().density);
        assert_eq!(current.infill, Settings::default().infill);
        assert_eq!(current.bed, Settings::default().bed);
        assert_eq!(current.label, settings.label);
        app.use_settings();
        assert_eq!(app.current(), Settings::default());
    }

    #[test]
    fn settings_are_kept_and_used() {
        let dir = crate::temp_dir::TempDir::new("settings-dialog");
        let file = dir.0.join("settings.txt");
        let mut harness = harness(App::load(Some(file.clone())));
        harness.get_by_label("Settings").click();
        harness.run();
        type_units(&mut harness, "Length in units", "4");
        // Only the settings change until they are used.
        assert_eq!(harness.state().settings.units.length, 4);
        assert_eq!(harness.state().units.length, 1);
        harness.get_by_label("Close").click();
        harness.run();
        assert!(harness.query_by_label("Use now").is_none());
        assert_eq!(harness.state().units.length, 1);
        let app = App::load(Some(file.clone()));
        assert_eq!(app.units.length, 4);
        assert!(app.settings_error.is_none());

        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness.get_by_label("Use now").click();
        harness.run();
        assert_eq!(harness.state().units.length, 4);
        assert!(harness.query_by_label("Use now").is_none());

        harness.state_mut().units.width = 7;
        harness.get_by_label("Settings").click();
        harness.run();
        harness.get_by_label("Copy from window").click();
        harness.run();
        assert_eq!(harness.state().settings.units.width, 7);
        harness.get_by_label("Restore original").click();
        harness.run();
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert_eq!(App::load(Some(file)).settings, Settings::default());
    }

    #[test]
    fn settings_that_cannot_be_saved_are_reported() {
        let dir = crate::temp_dir::TempDir::new("settings-error");
        // A file where the folder should be.
        std::fs::write(dir.0.join("folder"), "").unwrap();
        let mut app = App::new(
            Settings::default(),
            Some(dir.0.join("folder").join("settings.txt")),
        );
        app.settings.units.length = 2;
        app.settings_dialog.is_open = true;
        let mut harness = harness(app);
        harness.get_by_label("Close").click();
        harness.run();
        harness.get_by_label_contains("Could not save the settings");

        // The message goes once it works.
        std::fs::remove_file(dir.0.join("folder")).unwrap();
        harness.get_by_label("Settings").click();
        harness.run();
        harness.get_by_label("Close").click();
        harness.run();
        assert!(harness.query_by_label_contains("Could not save").is_none());
        let file = dir.0.join("folder").join("settings.txt");
        assert_eq!(App::load(Some(file)).units.length, 2);
    }

    #[test]
    fn closing_the_settings_repairs_the_file() {
        let dir = crate::temp_dir::TempDir::new("settings-repair");
        let file = dir.0.join("settings.txt");
        std::fs::write(&file, "width = many").unwrap();
        // Not without a look at them, as this may be a slip in a text editor.
        eframe::App::on_exit(&mut App::load(Some(file.clone())));
        let mut harness = harness(App::load(Some(file.clone())));
        harness.get_by_label_contains("could not be read");
        harness.get_by_label("Settings").click();
        harness.run();
        harness.get_by_label("Close").click();
        harness.run();
        assert!(
            harness
                .query_by_label_contains("could not be read")
                .is_none()
        );
        assert!(App::load(Some(file)).settings_error.is_none());
    }

    const QUESTION: &str = "Check for new versions?";

    /// The app as `main` starts it, with the question about new versions.
    fn opened(file: &std::path::Path) -> Harness<'static, App> {
        let mut harness = Harness::builder().with_max_steps(100_000).build_ui_state(
            |ui, app: &mut App| {
                theme::apply(ui.ctx());
                app.check_version(ui.ctx());
                app.show(ui);
            },
            App::load(Some(file.to_owned())),
        );
        harness.run();
        harness
    }

    #[test]
    fn asks_once_whether_to_check_for_new_versions() {
        let dir = crate::temp_dir::TempDir::new("version-question");
        for (button, answer) in [
            ("Check for new versions", VersionCheck::On),
            ("Do not check", VersionCheck::Off),
        ] {
            // Settings from before there was a question do not have an answer.
            let file = dir.0.join(button).join("settings.txt");
            std::fs::create_dir(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "length = 4\n").unwrap();
            let mut harness = opened(&file);
            harness.get_by_label(QUESTION);
            assert!(!harness.state().new_version.has_checked());
            harness.get_by_label(button).click();
            harness.run();
            assert!(harness.query_by_label(QUESTION).is_none());

            let harness = opened(&file);
            assert!(harness.query_by_label(QUESTION).is_none());
            let app = harness.state();
            assert_eq!(app.settings.version_check, answer);
            assert_eq!(app.settings.units.length, 4);
            assert_eq!(app.new_version.has_checked(), answer == VersionCheck::On);
        }
    }

    #[test]
    fn closing_the_question_is_not_an_answer() {
        let dir = crate::temp_dir::TempDir::new("version-closed");
        let file = dir.0.join("settings.txt");
        let mut harness = opened(&file);
        // The help and the settings can be read first.
        for (modifiers, key) in [
            (egui::Modifiers::NONE, egui::Key::F1),
            (egui::Modifiers::COMMAND, egui::Key::Comma),
        ] {
            harness.key_press_modifiers(modifiers, key);
            harness.run();
            assert!(harness.query_by_label(QUESTION).is_none());
            harness.key_press(egui::Key::Escape);
            harness.run();
            harness.get_by_label(QUESTION);
        }
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(harness.query_by_label(QUESTION).is_none());
        assert!(!harness.state().new_version.has_checked());
        assert_eq!(harness.state().settings.version_check, VersionCheck::Ask);
        // It comes back the next time.
        opened(&file).get_by_label(QUESTION);
    }

    #[test]
    fn the_question_does_not_replace_settings_that_could_not_be_read() {
        let dir = crate::temp_dir::TempDir::new("version-damaged");
        let file = dir.0.join("settings.txt");
        std::fs::write(&file, "check for new versions = perhaps").unwrap();
        let mut harness = opened(&file);
        assert!(harness.query_by_label(QUESTION).is_none());
        assert!(!harness.state().new_version.has_checked());
        harness.get_by_label("Settings").click();
        harness.run();
        harness.get_by_label("Close").click();
        harness.run();
        harness.get_by_label(QUESTION);
    }

    #[test]
    fn the_settings_can_change_the_answer() {
        let dir = crate::temp_dir::TempDir::new("version-settings");
        let file = dir.0.join("settings.txt");
        std::fs::write(&file, "check for new versions = off").unwrap();
        let mut harness = opened(&file);
        harness.get_by_label("Settings").click();
        harness.run();
        // There is nothing to restore, as this is an answer and not a starting value.
        let button = harness.get_by_label("Restore original").accesskit_node();
        assert!(button.is_disabled());
        harness.get_by_label("Check for new versions").click();
        harness.run();
        harness.get_by_label("Copy from window").click();
        harness.run();
        harness.state_mut().settings.units.length = 4;
        harness.run();
        harness.get_by_label("Restore original").click();
        harness.run();
        // The answer counts once the settings are closed.
        assert!(!harness.state().new_version.has_checked());
        harness.get_by_label("Use now").click();
        harness.run();
        assert!(harness.state().new_version.has_checked());
        let expected = Settings {
            version_check: VersionCheck::On,
            ..Settings::default()
        };
        assert_eq!(App::load(Some(file)).settings, expected);
    }

    #[test]
    fn a_newer_version_is_shown_with_a_link() {
        let settings = Settings {
            version_check: VersionCheck::On,
            ..Settings::default()
        };
        for (latest, is_newer) in [(env!("CARGO_PKG_VERSION"), false), ("999.0.10", true)] {
            for size in [SMALLEST, egui::vec2(1280.0, 800.0)] {
                let mut harness = harness(App::new(settings.clone(), None));
                harness.set_size(size);
                let ctx = harness.ctx.clone();
                harness.state_mut().new_version.check_for_test(&ctx, latest);
                // The answer comes from another thread.
                for _ in 0..if is_newer { 1000 } else { 20 } {
                    thread::sleep(std::time::Duration::from_millis(10));
                    harness.state_mut().check_version(&ctx);
                    harness.run();
                    if harness.query_by_label_contains("is available").is_some() {
                        break;
                    }
                }
                let message = harness.query_by_label("Version 999.0.10 is available.");
                assert_eq!(message.is_some(), is_newer, "{latest}");
                if !is_newer {
                    continue;
                }
                let link = harness.get_by_label("See what is new and download it");
                assert!(link.rect().right() <= size.x, "{:?}", link.rect());
                link.click();
                harness.step();
                let commands = &harness.output().platform_output.commands;
                let page = "https://github.com/TimMurphy/gridfinity-generator/releases/latest";
                assert!(
                    commands.iter().any(|command| {
                        matches!(command, egui::OutputCommand::OpenUrl(open) if open.url == page)
                    }),
                    "{commands:?}"
                );
                harness.run();
                harness.state_mut().settings.version_check = VersionCheck::Off;
                harness.run();
                assert!(harness.query_by_label_contains("is available").is_none());
            }
        }
    }

    #[test]
    fn photo_settings_reach_photos() {
        let mut harness = shadow_box();
        let letter = PhotoSettings {
            paper: gridfinity::Paper::Letter,
            sensitivity: 70.0,
        };
        harness.state_mut().settings.photo = letter;
        harness.get_by_label("Settings").click();
        harness.run();
        harness.get_by_label("Close").click();
        harness.run();
        // The next photo uses them, but not the one that is open.
        let shadow = &harness.state().shadow;
        assert_eq!(shadow.photo_settings, letter);
        assert_eq!(
            shadow.import_settings_for_test(),
            Some(PhotoSettings::default())
        );
        harness.get_by_label("Settings").click();
        harness.run();
        harness.get_by_label("Use now").click();
        harness.run();
        let shadow = &harness.state().shadow;
        assert_eq!(shadow.photo_settings, letter);
        assert_eq!(shadow.import_settings_for_test(), Some(letter));
    }

    #[test]
    fn a_label_waits_for_its_font() {
        let mut settings = Settings {
            label_tab: true,
            ..Settings::default()
        };
        settings.label.text = "M3".to_owned();
        let mut app = App::new(settings, None);
        assert!(!app.is_free());
        app.label.tab = false;
        assert!(app.is_free());
        app.label.tab = true;
        app.label.fonts = Fonts::Ready(FontList::built_in());
        let mut harness = harness(app);
        harness.run();
        assert!(harness.state().is_free());
        let Part::Bin(bin, _) = harness.state().part() else {
            panic!("expected a bin");
        };
        assert!(bin.label_tab.unwrap().text.is_some());
    }

    #[test]
    fn every_setting_fits_in_the_smallest_window() {
        let mut app = app_with_font();
        app.settings.maximised = false;
        app.settings_dialog.is_open = true;
        let mut harness = harness(app);
        harness.set_size(SMALLEST_WINDOW);
        for (page, last) in [
            ("General", "Window height"),
            ("Printer", "Bed width"),
            ("Bins", "Split for print bed"),
            ("Baseplates", "Split for print bed"),
            ("Labels", "Text colour"),
            ("Shadow boxes", "Photo paper"),
        ] {
            harness.get_by_label(page).click();
            harness.run();
            let close = harness.get_by_label("Close").rect();
            let use_now = harness.get_by_label("Use now").rect();
            let last = harness.get_all_by_label(last).last().unwrap().rect();
            assert!(close.top() >= 8.0, "{page} {close:?}");
            assert!(
                last.bottom() <= use_now.top(),
                "{page} {last:?} {use_now:?}"
            );
            assert!(
                use_now.bottom() <= SMALLEST_WINDOW.y - 8.0,
                "{page} {use_now:?}"
            );
        }
    }

    #[test]
    fn the_list_of_colours_fits_in_the_window() {
        for size in [SMALLEST_WINDOW, ROOMY + egui::Vec2::splat(16.0)] {
            for (page, name) in [
                (None, "Colour"),
                (None, "Text colour"),
                (Some("General"), "Colour"),
                (Some("Labels"), "Text colour"),
            ] {
                let mut app = app_with_font();
                app.label.show_all_for_test();
                app.settings_dialog.is_open = page.is_some();
                let mut harness = harness(app);
                harness.set_size(size);
                harness.run();
                // The settings only move to the new middle in the next frame.
                harness.run();
                if let Some(page) = page {
                    harness.get_by_label(page).click();
                    harness.run();
                }
                if page.is_none() && name == "Text colour" && scroll_bar(&harness).is_some() {
                    drag_scroll_bar(&mut harness, true);
                }
                let role = egui::accesskit::Role::ComboBox;
                let boxes = harness.get_all_by_role_and_label(role, name);
                // The one in the settings comes after the one behind them.
                let list = boxes.last().unwrap();
                let role = egui::accesskit::Role::Label;
                let label = harness
                    .get_all_by_role_and_label(role, name)
                    .last()
                    .unwrap();
                let (label, rect) = (label.rect(), list.rect());
                assert!(
                    label.right() <= rect.left(),
                    "{page:?} {name} {label:?} {rect:?}"
                );
                list.click();
                harness.run();
                let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                for part in ["White", "Pink", "Code"] {
                    let rect = harness.get_by_label(part).rect();
                    assert!(
                        window.contains_rect(rect),
                        "{page:?} {name} {part} {rect:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn new_items_use_the_settings() {
        let mut harness = shadow_box();
        let settings = &mut harness.state_mut().settings;
        settings.new_items.depth = 4.0;
        settings.new_items.finger_scoop = false;
        settings.new_items.scoop_width = 12.0;
        settings.new_items.scoop_past = 9.0;
        harness.get_by_label("Settings").click();
        harness.run();
        harness.get_by_label("Close").click();
        harness.run();
        harness.get_by_label("Add items").click();
        harness.run();
        let added = items(&harness);
        assert_eq!(added.len(), 2);
        for item in &added {
            assert_eq!((item.depth, item.finger_scoop), (4.0, None));
        }
        harness.get_by_label("Finger scoop").click();
        harness.run();
        let scoop = items(&harness)[1].finger_scoop.unwrap();
        assert_eq!(scoop.width, 12.0);
        // The square is 30 mm wide.
        assert!((scoop.length - 48.0).abs() < 1.0, "{}", scoop.length);
    }

    #[test]
    fn help_opens_where_it_is_useful() {
        let mut harness = harness(App::default());
        harness.get_by_label("Help").click();
        harness.run();
        harness.get_by_label_contains("1. Choose a part.");
        harness.get_by_label("Mouse and keys").click();
        harness.run();
        harness.get_by_label_contains("Number boxes:");
        harness.get_by_label("Close").click();
        harness.run();
        assert!(harness.query_by_label("Close").is_none());

        let mut harness = shadow_box();
        harness.key_press(egui::Key::F1);
        harness.run();
        harness.get_by_label_contains("4. Check the outlines.");
        harness.key_press(egui::Key::Escape);
        harness.run();
        harness.get_by_label("Add items").click();
        harness.run();
        harness.key_press(egui::Key::F1);
        harness.run();
        harness.get_by_label_contains("Red items");
        // The items behind it are safe.
        harness.key_press(egui::Key::Delete);
        harness.run();
        assert_eq!(items(&harness).len(), 2);
        harness.key_press(egui::Key::F1);
        harness.run();
        assert!(harness.query_by_label("Close").is_none());
        harness.key_press(egui::Key::Delete);
        harness.run();
        assert_eq!(items(&harness).len(), 1);
    }

    #[test]
    fn holding_f1_opens_the_help_once() {
        let mut harness = harness(App::default());
        for _ in 0..4 {
            // egui works out which of these are repeats, as the key is not let go.
            harness.event(egui::Event::Key {
                key: egui::Key::F1,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run();
            harness.get_by_label("Close");
        }
    }

    #[test]
    fn esc_closes_the_help_when_a_list_was_open() {
        let mut harness = harness(App::default());
        harness.get_by_label("Label tab").click();
        harness.run();
        harness
            .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Side")
            .click();
        harness.run();
        assert!(egui::Popup::is_any_open(&harness.ctx));
        harness.key_press(egui::Key::F1);
        harness.run();
        harness.get_by_label("Close");
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(harness.query_by_label("Close").is_none());
    }

    #[test]
    fn items_can_be_selected_with_the_keyboard() {
        let mut harness = shadow_box();
        harness.get_by_label("Add items").click();
        harness.run();
        let selected = |harness: &Harness<'_, App>| {
            let plan = harness.get_by_label("Plan of the items");
            assert!(plan.is_focused());
            plan.value()
        };
        // Keys that act on the selected item work from anywhere.
        harness.key_press(egui::Key::Delete);
        harness.run();
        assert_eq!(items(&harness).len(), 1);
        harness.get_by_label("Undo").click();
        harness.run();

        // Tab gets there.
        for _ in 0..60 {
            if harness.get_by_label("Plan of the items").is_focused() {
                break;
            }
            harness.key_press(egui::Key::Tab);
            harness.run();
        }
        assert_eq!(selected(&harness).as_deref(), Some("Item 2 of 2"));
        for (key, expected) in [
            (egui::Key::ArrowRight, "Item 1 of 2"),
            (egui::Key::ArrowDown, "Item 2 of 2"),
            (egui::Key::ArrowLeft, "Item 1 of 2"),
            (egui::Key::ArrowUp, "Item 2 of 2"),
        ] {
            harness.key_press(key);
            harness.run();
            assert_eq!(selected(&harness).as_deref(), Some(expected), "{key:?}");
        }
        // The plan keeps the keyboard when the controls before it change.
        harness.key_press(egui::Key::Delete);
        harness.run();
        assert_eq!(selected(&harness), None);
        harness.get_by_label_contains("use the arrow keys in the plan");
        harness.key_press(egui::Key::ArrowLeft);
        harness.run();
        assert_eq!(selected(&harness).as_deref(), Some("Item 1 of 1"));
        harness.get_by_label("Item length");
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
    /// Whether there is something to undo and to redo, as the buttons show.
    fn can_undo_and_redo(harness: &Harness<'_, App>) -> [bool; 2] {
        ["Undo", "Redo"].map(|name| {
            let button = harness.get_by_label(name);
            !button.accesskit_node().is_disabled()
        })
    }

    fn press_undo(harness: &mut Harness<'_, App>) {
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
    }

    fn press_redo(harness: &mut Harness<'_, App>) {
        let modifiers = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        harness.key_press_modifiers(modifiers, egui::Key::Z);
        harness.run();
    }

    /// Clicks a number box, and types without leaving it.
    fn type_in(harness: &mut Harness<'_, App>, name: &str, text: &str) {
        let role = egui::accesskit::Role::SpinButton;
        harness.get_by_role_and_label(role, name).click();
        harness.run();
        harness.event(egui::Event::Text(text.to_owned()));
        harness.run();
    }

    #[test]
    fn every_change_to_the_part_can_be_undone_and_redone() {
        type Change = fn(&mut App);
        let changes: [Change; 29] = [
            |app| app.kind = Kind::Baseplate,
            |app| app.units.length = 2,
            |app| app.units.width = 2,
            |app| app.units.height = 4,
            |app| app.colours.body = [1, 2, 3],
            |app| app.colours.text = [1, 2, 3],
            |app| app.magnet_holes = true,
            |app| app.magnet.diameter = 5.0,
            |app| app.fit_drawer = true,
            |app| app.drawer.length = 300.0,
            |app| app.drawer.width_edging = gridfinity::WidthEdging::Front,
            |app| app.screw_holes = true,
            |app| app.screw.head_diameter = 8.0,
            |app| app.splits.baseplate = true,
            |app| app.splits.bin = true,
            |app| app.splits.shadow_box = true,
            |app| app.stacking_lip = false,
            |app| app.scoop = true,
            |app| app.scoop_radius = 12.0,
            |app| app.label.tab = true,
            |app| app.label.choices.side = Side::Left,
            |app| app.label.choices.text = "M3".to_owned(),
            |app| app.label.choices.font = "Ubuntu".to_owned(),
            |app| app.label.choices.bold = true,
            |app| app.label.choices.depth = 0.4,
            |app| app.shadow_lip = true,
            |app| app.shadow.clearance = 1.0,
            |app| app.kind = Kind::ShadowBox,
            |app| app.kind = Kind::Bin,
        ];
        let mut harness = harness(app_with_font());
        harness.run();
        assert_eq!(can_undo_and_redo(&harness), [false, false]);
        let mut parts = vec![harness.state().snapshot()];
        for change in changes {
            change(harness.state_mut());
            harness.run();
            let part = harness.state().snapshot();
            assert_ne!(Some(&part), parts.last());
            parts.push(part);
        }
        for (i, part) in parts.iter().enumerate().rev().skip(1) {
            press_undo(&mut harness);
            assert_eq!(harness.state().snapshot(), *part, "{i}");
            assert_eq!(can_undo_and_redo(&harness), [i > 0, true]);
        }
        // Nothing is left to undo.
        press_undo(&mut harness);
        assert_eq!(harness.state().snapshot(), parts[0]);
        for (i, part) in parts.iter().enumerate().skip(1) {
            if i % 2 == 0 {
                press_redo(&mut harness);
            } else {
                harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Y);
                harness.run();
            }
            assert_eq!(harness.state().snapshot(), *part, "{i}");
        }
        assert_eq!(can_undo_and_redo(&harness), [true, false]);
    }

    #[test]
    fn a_new_change_after_undo_leaves_nothing_to_redo() {
        let mut harness = harness(App::default());
        for _ in 0..2 {
            harness.get_by_label("Increase length").click();
            harness.run();
        }
        harness.get_by_label("Undo").click();
        harness.run();
        assert_eq!(harness.state().units.length, 2);
        assert_eq!(can_undo_and_redo(&harness), [true, true]);
        harness.get_by_label("Redo").click();
        harness.run();
        assert_eq!(harness.state().units.length, 3);
        harness.get_by_label("Undo").click();
        harness.run();
        harness.get_by_label("Increase width").click();
        harness.run();
        assert_eq!(can_undo_and_redo(&harness), [true, false]);
        press_redo(&mut harness);
        let units = harness.state().units;
        assert_eq!((units.length, units.width), (2, 2));
        press_undo(&mut harness);
        press_undo(&mut harness);
        assert_eq!(harness.state().units, App::default().units);
        assert_eq!(can_undo_and_redo(&harness), [false, true]);
    }

    #[test]
    fn typing_in_one_box_is_one_change() {
        let mut harness = harness(app_with_font());
        type_in(&mut harness, "Length", "1");
        harness.event(egui::Event::Text("2".to_owned()));
        harness.run();
        assert_eq!(harness.state().units.length, 12);
        // Without pressing Enter first.
        type_in(&mut harness, "Width", "3");
        harness.get_by_label("Label tab").click();
        harness.run();
        let role = egui::accesskit::Role::TextInput;
        harness.get_by_role_and_label(role, "Text").click();
        harness.run();
        for letter in ["M", "3", " ", "b"] {
            harness.event(egui::Event::Text(letter.to_owned()));
            harness.run();
        }
        assert_eq!(harness.state().label.choices.text, "M3 b");

        // The box still has the keyboard, but its own undo stays out of this.
        press_undo(&mut harness);
        assert_eq!(harness.state().label.choices.text, "");
        assert!(harness.state().label.tab);
        press_redo(&mut harness);
        assert_eq!(harness.state().label.choices.text, "M3 b");
        // Typing goes on as another change.
        harness.event(egui::Event::Text("c".to_owned()));
        harness.run();
        press_undo(&mut harness);
        assert_eq!(harness.state().label.choices.text, "M3 b");
        press_undo(&mut harness);
        press_undo(&mut harness);
        assert!(!harness.state().label.tab);
        press_undo(&mut harness);
        assert_eq!(harness.state().units.width, 1);
        assert_eq!(harness.state().units.length, 12);
        press_undo(&mut harness);
        assert_eq!(harness.state().units.length, 1);
        assert_eq!(can_undo_and_redo(&harness), [false, true]);
    }

    #[test]
    fn undo_puts_the_number_back_while_it_is_typed() {
        let mut harness = harness(App::default());
        harness.get_by_label("Increase width").click();
        harness.run();
        let role = egui::accesskit::Role::SpinButton;
        let shown = |harness: &Harness<'_, App>| {
            let number = harness.get_by_role_and_label(role, "Length");
            number.value().unwrap_or_default()
        };
        type_in(&mut harness, "Length", "5");
        press_undo(&mut harness);
        assert_eq!(shown(&harness), "1");
        assert_eq!(harness.state().units.length, 1);

        // An empty box is not a change, so this does not undo the one before.
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.key_press(egui::Key::Backspace);
        harness.run();
        assert_eq!(shown(&harness), "");
        press_undo(&mut harness);
        assert_eq!(shown(&harness), "1");
        assert_eq!(harness.state().units.width, 2);
        press_undo(&mut harness);
        assert_eq!(harness.state().units.width, 1);
    }

    #[test]
    fn typing_what_was_there_is_not_a_change() {
        let mut harness = harness(App::default());
        type_in(&mut harness, "Length", "5");
        assert_eq!(can_undo_and_redo(&harness), [true, false]);
        harness.key_press(egui::Key::Backspace);
        harness.event(egui::Event::Text("1".to_owned()));
        harness.run();
        assert_eq!(harness.state().units.length, 1);
        assert_eq!(can_undo_and_redo(&harness), [false, false]);
    }

    #[test]
    fn a_drag_is_one_change() {
        let mut harness = shadow_box();
        harness.get_by_label("Add items").click();
        harness.run();
        let added = harness.state().snapshot();
        let role = egui::accesskit::Role::SpinButton;
        let clearance = harness.get_by_role_and_label(role, "Clearance");
        let from = clearance.rect().center();
        harness.drag_at(from);
        harness.run();
        for i in 1..5 {
            harness.hover_at(from + egui::vec2(10.0 * i as f32, 0.0));
            harness.run();
            // Nothing jumps in the middle of it.
            press_undo(&mut harness);
        }
        harness.drop_at(from + egui::vec2(50.0, 0.0));
        harness.run();
        let wider = harness.state().snapshot();
        assert!(wider.clearance > added.clearance);

        // The bar was added first, so it is not selected yet.
        assert_eq!(harness.state().shadow.selected(), Some(1));
        let plan = harness.get_by_label("Plan of the items").rect();
        let scale = (plan.shrink(8.0).size() / egui::vec2(125.5, 125.5)).min_elem();
        let [x, y] = items(&harness)[0].position;
        let from = plan.center() + egui::vec2(x as f32, -y as f32) * scale;
        harness.drag_at(from);
        harness.run();
        for i in 1..5 {
            harness.hover_at(from + egui::vec2(0.0, 5.0 * i as f32));
            harness.run();
        }
        harness.drop_at(from + egui::vec2(0.0, 25.0));
        harness.run();
        assert_ne!(items(&harness)[0], wider.items[0]);

        press_undo(&mut harness);
        assert_eq!(harness.state().snapshot(), wider);
        // The item that moved is selected.
        assert_eq!(harness.state().shadow.selected(), Some(0));
        press_undo(&mut harness);
        assert_eq!(harness.state().snapshot(), added);
        // The photo made the box larger as well.
        press_undo(&mut harness);
        assert_eq!(harness.state().snapshot().items, []);
        assert_eq!(harness.state().units, App::default().units);
        assert_eq!(can_undo_and_redo(&harness), [false, true]);
        for _ in 0..3 {
            press_redo(&mut harness);
        }
        assert_eq!(items(&harness).len(), 2);
        assert_ne!(items(&harness)[0], wider.items[0]);
    }

    #[test]
    fn quick_clicks_are_separate_changes() {
        let mut harness = harness(App::default());
        let at = harness.get_by_label("Increase length").rect().center();
        harness.hover_at(at);
        harness.run();
        for _ in 0..3 {
            for pressed in [true, false] {
                // One frame each, with none between the clicks.
                harness.input_mut().events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                harness.step();
            }
        }
        assert_eq!(harness.state().units.length, 4);
        press_undo(&mut harness);
        assert_eq!(harness.state().units.length, 3);
    }

    #[test]
    fn looking_round_is_not_a_change() {
        // The lengths and angles from a photo have more decimals than the boxes show.
        let mut harness = shadow_box();
        harness.get_by_label("Add items").click();
        harness.run();
        press_undo(&mut harness);
        press_redo(&mut harness);
        harness.state_mut().units.height = 6;
        harness.run();
        press_undo(&mut harness);
        let before = harness.state().snapshot();
        for _ in 0..60 {
            harness.key_press(egui::Key::Tab);
            harness.run();
        }
        harness.get_by_label("Reset view").click();
        harness.run();
        harness.key_press(egui::Key::ArrowLeft);
        harness.run();
        assert_eq!(harness.state().snapshot(), before);
        // Any change would have cleared this.
        assert_eq!(can_undo_and_redo(&harness), [true, true]);
    }

    #[test]
    fn what_the_app_adjusts_is_not_a_change() {
        let mut app = app_with_font();
        app.scoop = true;
        app.units.height = 4;
        app.scoop_radius = 15.0;
        app.label.tab = true;
        app.label.choices.text = "M3".to_owned();
        let mut harness = harness(app);
        // The font was loaded, but nothing was changed.
        assert!(!harness.state().label.is_waiting_for_font());
        assert_eq!(can_undo_and_redo(&harness), [false, false]);
        harness.get_by_label("Decrease height").click();
        harness.run();
        assert!(harness.state().scoop_radius() < 15.0);
        type_in(&mut harness, "Scoop radius", "4");
        press_undo(&mut harness);
        press_undo(&mut harness);
        assert_eq!(harness.state().scoop_radius(), 15.0);
        assert_eq!(can_undo_and_redo(&harness), [false, true]);
    }

    #[test]
    fn undo_does_nothing_behind_something_else() {
        for name in ["Help", "Settings"] {
            let mut harness = harness(App::default());
            harness.get_by_label("Increase length").click();
            harness.run();
            harness.get_by_label(name).click();
            harness.run();
            press_undo(&mut harness);
            assert_eq!(harness.state().units.length, 2, "{name}");
            harness.key_press(egui::Key::Escape);
            harness.run();
            press_undo(&mut harness);
            assert_eq!(harness.state().units.length, 1, "{name}");
        }

        let mut harness = shadow_box();
        harness.get_by_label("Increase length").click();
        harness.run();
        assert_eq!(can_undo_and_redo(&harness), [false, false]);
        press_undo(&mut harness);
        assert_eq!(harness.state().units.length, 2);
        harness.get_by_label("Cancel photo").click();
        harness.run();
        press_undo(&mut harness);
        assert_eq!(harness.state().units.length, 1);
    }

    #[test]
    fn a_list_has_its_own_undo() {
        let mut app = app_with_font();
        app.label.tab = true;
        let mut harness = harness(app);
        harness.get_by_label("Increase length").click();
        harness.run();
        let list = |harness: &mut Harness<'_, App>| {
            let role = egui::accesskit::Role::ComboBox;
            harness.get_by_role_and_label(role, "Font").click();
            harness.run();
        };
        list(&mut harness);
        press_undo(&mut harness);
        assert_eq!(harness.state().units.length, 2);
        harness.key_press(egui::Key::Escape);
        harness.run();
        press_undo(&mut harness);
        assert_eq!(harness.state().units.length, 1);
    }

    #[test]
    fn using_the_settings_is_one_change() {
        let mut harness = harness(App::default());
        let before = harness.state().snapshot();
        let settings = &mut harness.state_mut().settings;
        settings.units.length = 5;
        settings.kind = Kind::Baseplate;
        settings.colours.body = [1, 2, 3];
        harness.get_by_label("Settings").click();
        harness.run();
        assert_eq!(can_undo_and_redo(&harness), [false, false]);
        harness.get_by_label("Use now").click();
        harness.run();
        assert_eq!(harness.state().units.length, 5);
        press_undo(&mut harness);
        assert_eq!(harness.state().snapshot(), before);
        assert_eq!(can_undo_and_redo(&harness), [false, true]);
        // The settings themselves stay.
        assert_eq!(harness.state().settings.units.length, 5);
    }

    #[test]
    fn the_buttons_for_undo_fit_beside_the_others() {
        for size in [SMALLEST_WINDOW, ROOMY + egui::Vec2::splat(16.0)] {
            let mut harness = harness(App::default());
            harness.set_size(size);
            harness.run();
            let is_small = size == SMALLEST_WINDOW;
            let before = if is_small { "Reset view" } else { "Baseplate" };
            let right = if is_small {
                size.x - 8.0
            } else {
                8.0 + SIDEBAR_WIDTH
            };
            let [before, undo, redo] =
                [before, "Undo", "Redo"].map(|name| harness.get_by_label(name).rect());
            assert!(before.right() < undo.left() && undo.right() < redo.left());
            assert!(redo.right() <= right, "{redo:?}");
            assert_eq!([undo.top(), redo.top()], [before.top(); 2]);
        }
    }

    /// The app as `eframe` runs it, which can be closed.
    fn closable(app: App) -> Harness<'static, App> {
        Harness::builder()
            .with_size(IN_LINES)
            .with_max_steps(100_000)
            .build_ui_state(
                |ui, app: &mut App| {
                    theme::apply(ui.ctx());
                    app.check_close(ui.ctx());
                    app.show(ui);
                },
                app,
            )
    }

    /// Runs one frame, and returns whether the app would close after it.
    fn closes_after_step(harness: &mut Harness<'_, App>) -> bool {
        harness.step();
        let is_asked = harness.ctx.input(|i| i.viewport().close_requested());
        let output = &harness.output().viewport_output[&egui::ViewportId::ROOT];
        let sends = |command| output.commands.contains(&command);
        let is_cancelled = sends(egui::ViewportCommand::CancelClose);
        let is_sent = sends(egui::ViewportCommand::Close);
        // The window sends this back, as it does when its button is clicked.
        let events = &mut harness.input_mut().viewports;
        let events = &mut events.entry(egui::ViewportId::ROOT).or_default().events;
        events.clear();
        if is_sent {
            events.push(egui::ViewportEvent::Close);
        }
        is_asked && !is_cancelled
    }

    /// Runs until nothing changes for a while, and returns whether the app closed.
    fn closes(harness: &mut Harness<'_, App>) -> bool {
        (0..20).any(|_| closes_after_step(harness))
    }

    /// Clicks the button that closes the window, and returns whether the app closed.
    fn close(harness: &mut Harness<'_, App>) -> bool {
        let window = &mut harness.input_mut().viewports;
        let window = window.entry(egui::ViewportId::ROOT).or_default();
        window.events.push(egui::ViewportEvent::Close);
        closes(harness)
    }

    /// Waits for a project to be saved or opened.
    fn wait_for_project(harness: &mut Harness<'_, App>) {
        for _ in 0..1000 {
            harness.step();
            if !harness.state().projects.is_busy() {
                harness.run();
                return;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the project was not saved or opened in time");
    }

    fn open_project(harness: &mut Harness<'_, App>, file: &Path) {
        let (ctx, file) = (harness.ctx.clone(), file.to_owned());
        harness.state_mut().projects.open(ctx, || Ok(Some(file)));
        wait_for_project(harness);
    }

    fn press_save_project(harness: &mut Harness<'_, App>) {
        let modifiers = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        harness.key_press_modifiers(modifiers, egui::Key::S);
        harness.step();
    }

    fn press_open(harness: &mut Harness<'_, App>) {
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
        harness.step();
    }

    /// A shadow box that is in a file, and the app with that file open.
    fn project(folder: &TempDir) -> (Harness<'static, App>, PathBuf) {
        let mut shadow_box = shadow_box();
        shadow_box.get_by_label("Add items").click();
        shadow_box.run();
        let part = shadow_box.state().snapshot();
        let file = project::save(&folder.0.join("tools"), &part, true).unwrap();
        let mut harness = closable(App::default());
        open_project(&mut harness, &file);
        assert_eq!(harness.state().snapshot(), part);
        (harness, file)
    }

    const CLOSE: &str = "Close the app?";
    const OPEN: &str = "Open the project?";

    #[test]
    fn a_project_brings_back_the_part() {
        let folder = TempDir::new("open-project");
        let (mut harness, file) = project(&folder);
        harness.get_by_label(&format!("Opened {}", file.display()));
        harness.get_by_label("Size: 125.5 × 125.5 × 21 mm");
        // It starts afresh, with nothing selected.
        assert_eq!(can_undo_and_redo(&harness), [false, false]);
        assert_eq!(harness.state().shadow.selected(), None);
        // Opening and looking at it changes nothing.
        harness.state_mut().shadow.replace_items(Vec::new(), None);
        open_project(&mut harness, &file);
        harness.get_by_label("Open without saving").click();
        harness.run();
        let plan = harness.get_by_label("Plan of the items").rect().center();
        harness.hover_at(plan);
        harness.run();
        harness.get_by_label("Baseplate").click();
        harness.run();
        harness.get_by_label("Shadow box").click();
        harness.run();
        assert!(close(&mut harness));
    }

    #[test]
    fn a_new_part_closes_without_a_question() {
        assert!(close(&mut closable(App::default())));
        // The settings do not have to be the original ones.
        let folder = TempDir::new("close-new");
        let file = folder.0.join("settings.txt");
        crate::settings::tests::changed().save(&file).unwrap();
        assert!(close(&mut closable(App::load(Some(file)))));
        // Neither does a change that was undone.
        let mut harness = closable(App::default());
        type_units(&mut harness, "Length", "3");
        press_undo(&mut harness);
        assert!(close(&mut harness));
    }

    #[test]
    fn closing_with_changes_asks_first() {
        let folder = TempDir::new("close-changed");
        let (mut harness, file) = project(&folder);
        harness.state_mut().shadow_lip = true;
        harness.run();
        assert!(!close(&mut harness));
        harness.get_by_label(CLOSE);
        harness.get_by_label("Cancel").click();
        assert!(!closes(&mut harness));
        assert!(harness.query_by_label(CLOSE).is_none());

        // Esc is the same, and so is asking to close again.
        assert!(!close(&mut harness));
        assert!(!close(&mut harness));
        harness.key_press(egui::Key::Escape);
        assert!(!closes(&mut harness));
        assert!(harness.query_by_label(CLOSE).is_none());

        assert!(!close(&mut harness));
        harness.get_by_label("Save project").click();
        let is_closed = (0..1000).any(|_| {
            thread::sleep(std::time::Duration::from_millis(5));
            closes_after_step(&mut harness)
        });
        assert!(is_closed);
        assert!(project::open(&file).unwrap().shadow_lip);
    }

    #[test]
    fn changes_can_be_given_up() {
        let folder = TempDir::new("close-without-saving");
        let (mut harness, file) = project(&folder);
        let before = std::fs::read(&file).unwrap();
        harness.state_mut().shadow_lip = true;
        assert!(!close(&mut harness));
        harness.get_by_label("Close without saving").click();
        assert!(closes(&mut harness));
        assert_eq!(std::fs::read(&file).unwrap(), before);
    }

    #[test]
    fn a_save_that_fails_or_is_cancelled_does_not_close_the_app() {
        let mut harness = closable(App::default());
        type_units(&mut harness, "Length", "3");
        assert!(!close(&mut harness));
        // There is no dialog in tests, which is an error.
        harness.get_by_label("Save project").click();
        wait_for_dialog(&mut harness, "bin-3x1x3.gridfinity");
        assert!(!closes(&mut harness));
        assert!(harness.query_by_label(CLOSE).is_none());

        assert!(!close(&mut harness));
        let sender = harness.state_mut().projects.work_for_test(Command::Save);
        assert!(!closes(&mut harness));
        harness.get_by_label("A file is still being saved or opened.");
        let save = harness.get_by_label("Save project");
        assert!(save.accesskit_node().is_disabled());
        sender.send(Ok(None)).unwrap();
        assert!(!closes(&mut harness));
        assert!(harness.query_by_label(CLOSE).is_none());
        assert_eq!(harness.state().units.length, 3);
    }

    #[test]
    fn saving_an_stl_file_does_not_count_as_saving_the_project() {
        let (sender, receiver) = channel();
        let mut harness = closable(App::default());
        type_units(&mut harness, "Length", "3");
        harness.state_mut().busy = Some(receiver);
        sender.send(Some(Ok("Saved bin.stl".to_owned()))).unwrap();
        harness.run();
        assert!(!close(&mut harness));
        harness.get_by_label(CLOSE);
    }

    #[test]
    fn a_photo_being_checked_is_not_lost_silently() {
        let mut app = App::default();
        app.shadow.open_for_test(photo_import::tests::loaded());
        let mut harness = closable(app);
        harness.run();
        // Whichever part is on show.
        press_open(&mut harness);
        harness.run();
        assert!(!harness.state().projects.is_busy());
        assert!(harness.query_by_label_contains("No dialog").is_none());
        assert!(!close(&mut harness));
        harness.get_by_label_contains("The photo that is being checked will be lost.");
        // The part itself has not changed.
        assert!(harness.query_by_label("Save project").is_none());
        harness.get_by_label("Close without saving").click();
        assert!(closes(&mut harness));
    }

    #[test]
    fn a_photo_cannot_be_added_while_a_project_is_opened() {
        let mut harness = harness(App::default());
        let sender = harness.state_mut().projects.work_for_test(Command::Open);
        drop_files(&mut harness, &[Path::new("photo.png")]);
        let message = "A photo cannot be added while a project is being opened or saved.";
        harness.get_by_label(message);
        assert!(!harness.state().shadow.is_loading());
        harness.get_by_label("Shadow box").click();
        harness.run();
        let add = harness.get_by_label("Add items from photo…");
        assert!(add.accesskit_node().is_disabled());
        sender.send(Ok(None)).unwrap();
        harness.run();
        let add = harness.get_by_label("Add items from photo…");
        assert!(!add.accesskit_node().is_disabled());
    }

    #[test]
    fn opening_a_project_over_changes_asks_first() {
        let folder = TempDir::new("open-over-changes");
        let (_, file) = project(&folder);
        let part = project::open(&file).unwrap();
        let mut harness = closable(App::default());
        type_units(&mut harness, "Length", "3");
        open_project(&mut harness, &file);
        harness.get_by_label(OPEN);
        harness.get_by_label_contains("tools.gridfinity takes the place");
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(harness.query_by_label(OPEN).is_none());
        assert_eq!(harness.state().units.length, 3);
        assert_eq!(can_undo_and_redo(&harness), [true, false]);

        // Saving comes first, in the file that the part was in.
        let old = folder.0.join("old.gridfinity");
        let app = harness.state_mut();
        let first = App::default().snapshot();
        app.projects.set_saved(old.clone(), first);
        open_project(&mut harness, &file);
        harness.get_by_label("Save project").click();
        harness.step();
        wait_for_project(&mut harness);
        assert_eq!(project::open(&old).unwrap().units.length, 3);
        assert_eq!(harness.state().snapshot(), part);
        assert_eq!(harness.state().projects.file(), Some(&*file));

        harness.state_mut().shadow_lip = true;
        open_project(&mut harness, &file);
        harness.get_by_label("Open without saving").click();
        harness.run();
        assert_eq!(harness.state().snapshot(), part);
    }

    #[test]
    fn a_project_that_does_not_open_changes_nothing() {
        let folder = TempDir::new("open-damaged");
        let (mut harness, file) = project(&folder);
        harness.state_mut().shadow_lip = true;
        harness.run();
        let part = harness.state().snapshot();
        let text = std::fs::read_to_string(&file).unwrap();
        let damaged = folder.0.join("damaged.gridfinity");
        std::fs::write(&damaged, text.replace("length = 3", "length = 300")).unwrap();
        open_project(&mut harness, &damaged);
        harness.get_by_label_contains("“length” cannot be “300”");
        assert_eq!(harness.state().snapshot(), part);
        assert_eq!(harness.state().projects.file(), Some(&*file));
        assert_eq!(can_undo_and_redo(&harness), [true, false]);
        assert!(harness.query_by_label(OPEN).is_none());
    }

    #[test]
    fn a_project_is_saved_in_its_own_file_again() {
        let folder = TempDir::new("save-again");
        let (mut harness, file) = project(&folder);
        for (lip, width) in [(true, 4), (false, 5)] {
            harness.state_mut().shadow_lip = lip;
            harness.state_mut().units.width = width;
            press_save_project(&mut harness);
            wait_for_project(&mut harness);
            harness.get_by_label(&format!("Saved {}", file.display()));
            assert_eq!(project::open(&file), Ok(harness.state().snapshot()));
        }
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 1);
        assert!(close(&mut harness));
    }

    #[test]
    fn changes_made_while_saving_a_project_are_not_forgotten() {
        let mut harness = closable(App::default());
        let part = harness.state().snapshot();
        let sender = harness.state_mut().projects.work_for_test(Command::Save);
        harness.state_mut().units.length = 2;
        sender
            .send(Ok(Some(("a.gridfinity".into(), part))))
            .unwrap();
        harness.run();
        harness.get_by_label("Saved a.gridfinity, without your latest changes");
        assert!(!close(&mut harness));
        harness.get_by_label(CLOSE);
    }

    #[test]
    fn the_project_menu_and_its_keys_do_the_same() {
        let open = "No dialog in tests for a project";
        for size in [SMALLEST_WINDOW, egui::vec2(1280.0, 800.0)] {
            for (name, message) in [
                ("Open project… Ctrl+O", open),
                (
                    "Save project Ctrl+Shift+S",
                    "No dialog in tests for bin-1x1x3.gridfinity",
                ),
                (
                    "Save project as…",
                    "No dialog in tests for bin-1x1x3.gridfinity",
                ),
            ] {
                let mut harness = harness(App::default());
                harness.set_size(size);
                harness.run();
                harness.get_by_label("Project").click();
                harness.run();
                let button = harness.get_by_label(name);
                let rect = button.rect();
                let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                assert!(window.contains_rect(rect), "{name} {rect:?}");
                button.click();
                harness.step();
                wait_for_project(&mut harness);
                harness.get_by_label(message);
            }
            let mut harness = harness(App::default());
            press_open(&mut harness);
            wait_for_project(&mut harness);
            harness.get_by_label(open);
            press_save_project(&mut harness);
            wait_for_dialog(&mut harness, "bin-1x1x3.gridfinity");
            // Not as an STL file as well.
            assert!(harness.state().busy.is_none());
        }
    }

    #[test]
    fn the_project_keys_do_nothing_while_something_covers_the_window() {
        for name in ["Help", "Settings"] {
            let mut harness = harness(App::default());
            harness.get_by_label(name).click();
            harness.run();
            press_open(&mut harness);
            press_save_project(&mut harness);
            harness.run();
            assert!(!harness.state().projects.is_busy(), "{name}");
            assert!(harness.query_by_label_contains("No dialog").is_none());
        }
        // Nor while another file dialog may be open.
        let (mut harness, _sender) = saving();
        press_open(&mut harness);
        assert!(!harness.state().projects.is_busy());
    }

    #[test]
    fn opening_a_project_while_typing_does_not_change_it() {
        let folder = TempDir::new("open-typing");
        let (_, file) = project(&folder);
        let part = project::open(&file).unwrap();
        let mut harness = closable(App::default());
        // The same as before, so there is no question that takes the keyboard.
        type_in(&mut harness, "Length", "1");
        open_project(&mut harness, &file);
        assert_eq!(harness.state().snapshot(), part);
        assert_eq!(can_undo_and_redo(&harness), [false, false]);
    }

    #[test]
    fn a_font_that_is_not_installed_is_pointed_out_and_kept() {
        let mut app = app_with_font();
        app.label.tab = true;
        app.label.choices.text = "M3".to_owned();
        app.label.choices.font = "Missing Sans".to_owned();
        let mut harness = harness(app);
        harness.run();
        harness
            .get_by_label("Missing Sans is not installed, so the text is in Ubuntu Light instead.");
        let Part::Bin(options, _) = harness.state().part() else {
            panic!("expected a bin");
        };
        assert!(options.label_tab.unwrap().text.is_some());
        assert_eq!(harness.state().snapshot().label.font, "Missing Sans");
    }

    #[test]
    fn questions_about_changes_fit_in_the_smallest_window() {
        let part = App::default().snapshot();
        let long = format!("{}.gridfinity", "long name ".repeat(20));
        for next in [Next::Close, Next::Use(long.into(), Box::new(part))] {
            let mut harness = shadow_box();
            harness.set_size(SMALLEST_WINDOW);
            harness.state_mut().units.length = 5;
            harness.state_mut().projects.next = Some(next);
            harness.run();
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, SMALLEST_WINDOW);
            let nodes = [
                harness.get_by_label("Cancel"),
                harness.get_by_label("Save project"),
                harness.get_by_label_contains("without saving"),
            ];
            for rect in nodes.map(|node| node.rect()) {
                assert!(window.shrink(8.0).contains_rect(rect), "{rect:?}");
            }
        }
    }
}
