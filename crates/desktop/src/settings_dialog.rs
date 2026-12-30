//! The controls for changing the settings, over the rest of the window.

use eframe::egui::{self, RichText};
use gridfinity::{
    BinUnits, NARROWEST_FINGER_SCOOP, Paper, SHALLOWEST_POCKET, SMALLEST_SCOOP, deepest_pocket,
    largest_scoop,
};

use crate::app::{KINDS, MAX_UNITS, magnet_boxes, millimetres_box, screw_boxes};
use crate::bed::{bed_boxes, split_switch};
use crate::drawer::drawer_boxes;
use crate::fonts::Fonts;
use crate::label;
use crate::new_version::VersionCheck;
use crate::photo_import::{PAPERS, SENSITIVITIES};
use crate::settings::{
    DENSITIES, GAPS, INFILLS, Settings, VIEW_TILTS, VIEW_TURNS, WINDOW_HEIGHTS, WINDOW_WIDTHS,
    deepest_of_all,
};
use crate::shadow::{CLEARANCES, WIDEST_SCOOP};
use crate::theme;
use crate::widgets::{
    choices, colour_box, dialog, dialog_page, field, main_button, rows, switch, wide_field,
};

/// Space that every page gets, so that the buttons stay in place.
const HEIGHT: f32 = 215.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum Page {
    #[default]
    Start,
    Printer,
    Bins,
    Baseplates,
    Label,
    ShadowBoxes,
}

const PAGES: [(Page, &str, &str); 6] = [
    (Page::Start, "General", ""),
    (Page::Printer, "Printer", ""),
    (Page::Bins, "Bins", ""),
    (Page::Baseplates, "Baseplates", ""),
    (Page::Label, "Labels", ""),
    (Page::ShadowBoxes, "Shadow boxes", ""),
];

/// What the user asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Keep the settings.
    Close,
    /// Keep the settings, and change the controls in the window to them.
    UseNow,
    /// Change the settings to what the controls in the window are.
    CopyControls,
}

#[derive(Default)]
pub struct SettingsDialog {
    pub is_open: bool,
    page: Page,
    /// Typed to shorten the list of fonts.
    search: String,
}

impl SettingsDialog {
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        settings: &mut Settings,
        fonts: &mut Fonts,
    ) -> Option<Action> {
        if !self.is_open {
            return None;
        }
        let mut action = None;
        let is_closed = dialog(ctx, "Settings", |ui| {
            ui.label(
                RichText::new(
                    "What the app starts with. New items and photos use these straight away.",
                )
                .color(theme::QUIET),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                choices(ui, &mut self.page, &PAGES);
            });
            ui.add_space(4.0);
            let buttons = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
            dialog_page(ui, self.page, HEIGHT, buttons, |ui| {
                rows(ui, |ui| match self.page {
                    Page::Start => general(ui, settings),
                    Page::Printer => printer(ui, settings),
                    Page::Bins => bins(ui, settings),
                    Page::Baseplates => baseplates(ui, settings),
                    Page::Label => self.label(ui, settings, fonts),
                    Page::ShadowBoxes => shadow_boxes(ui, settings),
                });
            });
            ui.horizontal_wrapped(|ui| {
                let size = egui::Vec2::ZERO;
                if main_button(ui, true, "Use now", size)
                    .on_hover_text("Change the controls in the window to these settings. Items in a shadow box stay.")
                    .clicked()
                {
                    action = Some(Action::UseNow);
                }
                if ui
                    .button("Copy from window")
                    .on_hover_text("Change these settings to what the controls in the window are now")
                    .clicked()
                {
                    action = Some(Action::CopyControls);
                }
                let original = settings.original();
                let button = egui::Button::new("Restore original");
                if ui
                    .add_enabled(*settings != original, button)
                    .on_hover_text("Change every setting on all pages back, but not whether to check for new versions")
                    .clicked()
                {
                    *settings = original;
                }
            });
        });
        if is_closed {
            action = Some(Action::Close);
        }
        if matches!(action, Some(Action::Close | Action::UseNow)) {
            self.is_open = false;
        }
        action
    }

    fn label(&mut self, ui: &mut egui::Ui, settings: &mut Settings, fonts: &mut Fonts) {
        let choices = &mut settings.label;
        label::side_box(ui, &mut choices.side);
        label::position_box(ui, &mut choices.position);
        label::text_box(ui, &mut choices.text);
        label::font_box(ui, fonts, &mut choices.font, &mut self.search, true);
        label::style_buttons(ui, choices);
        label::size_box(ui, &mut choices.size);
        label::depth_box(ui, "Text height", &mut choices.depth, deepest_of_all())
            .on_hover_text("Or the depth of engraved text. Some tabs allow less.");
        wide_field(ui, "Text colour", |ui| {
            colour_box(ui, "text colour", &mut settings.colours.text)
        });
    }
}

fn whole_box(ui: &mut egui::Ui, name: &str, value: &mut u32, range: std::ops::RangeInclusive<u32>) {
    field(ui, name, |ui| {
        ui.add(egui::DragValue::new(value).range(range))
    });
}

fn general(ui: &mut egui::Ui, settings: &mut Settings) {
    choices(ui, &mut settings.kind, &KINDS);
    let (min, max) = (BinUnits::MIN, MAX_UNITS);
    let units = &mut settings.units;
    for (name, value, range) in [
        (
            "Length in units",
            &mut units.length,
            min.length..=max.length,
        ),
        ("Width in units", &mut units.width, min.width..=max.width),
        (
            "Height in units",
            &mut units.height,
            min.height..=max.height,
        ),
    ] {
        whole_box(ui, name, value, range);
    }
    field(ui, "Colour", |ui| {
        colour_box(ui, "colour", &mut settings.colours.body)
    });
    let [turn, tilt] = &mut settings.view;
    for (name, value, range) in [
        ("Preview turn", turn, VIEW_TURNS),
        ("Preview tilt", tilt, VIEW_TILTS),
    ] {
        let number = egui::DragValue::new(value)
            .range(range)
            .max_decimals(1)
            .suffix("°");
        field(ui, name, |ui| ui.add(number))
            .on_hover_text("Where the 3D preview is seen from. Reset view goes there.");
    }
    let mut checks = settings.version_check == VersionCheck::On;
    let response = switch(ui, &mut checks, "Check for new versions");
    if response.changed() {
        settings.version_check = if checks {
            VersionCheck::On
        } else {
            VersionCheck::Off
        };
    }
    response.on_hover_text(
        "Asks GitHub each time the app opens. GitHub sees your IP address, and nothing else about you.",
    );
    switch(ui, &mut settings.maximised, "Open maximised");
    if !settings.maximised {
        let [width, height] = &mut settings.window;
        whole_box(ui, "Window width", width, WINDOW_WIDTHS);
        whole_box(ui, "Window height", height, WINDOW_HEIGHTS);
    }
}

/// What has no control in the window, as it goes with the printer and not with the part.
fn printer(ui: &mut egui::Ui, settings: &mut Settings) {
    let hint = "For the rough weight beside the size of the part, which changes straight away";
    let density = egui::DragValue::new(&mut settings.density)
        .range(DENSITIES)
        .speed(0.01)
        .max_decimals(2)
        .suffix(" g/cm³");
    field(ui, "Filament density", |ui| ui.add(density))
        .on_hover_text(format!("{hint}. PLA is about 1.24, and PETG about 1.27."));
    let infill = egui::DragValue::new(&mut settings.infill)
        .range(INFILLS)
        .suffix("%");
    field(ui, "Infill", |ui| ui.add(infill))
        .on_hover_text(format!("{hint}. Your slicer has its own setting for it."));
    bed_boxes(ui, &mut settings.bed);
}

fn bins(ui: &mut egui::Ui, settings: &mut Settings) {
    switch(ui, &mut settings.stacking_lip, "Stacking lip");
    switch(ui, &mut settings.label_tab, "Label tab");
    switch(ui, &mut settings.scoop, "Scoop");
    let radii = SMALLEST_SCOOP..=largest_scoop(MAX_UNITS);
    millimetres_box(ui, "Scoop radius", &mut settings.scoop_radius, radii)
        .on_hover_text("Low bins allow less");
    switch(ui, &mut settings.magnet_holes, "Magnet holes")
        .on_hover_text("In shadow boxes and baseplates as well");
    magnet_boxes(ui, &mut settings.magnet);
    split_switch(ui, &mut settings.splits.bin);
}

fn baseplates(ui: &mut egui::Ui, settings: &mut Settings) {
    switch(ui, &mut settings.fit_drawer, "Fit to drawer");
    drawer_boxes(ui, &mut settings.drawer);
    switch(ui, &mut settings.screw_holes, "Screw holes");
    screw_boxes(ui, &mut settings.screw);
    split_switch(ui, &mut settings.splits.baseplate);
}

fn shadow_boxes(ui: &mut egui::Ui, settings: &mut Settings) {
    switch(ui, &mut settings.shadow_lip, "Stacking lip");
    split_switch(ui, &mut settings.splits.shadow_box);
    millimetres_box(ui, "Clearance", &mut settings.clearance, CLEARANCES)
        .on_hover_text("Space round every item");
    let items = &mut settings.new_items;
    let depths = SHALLOWEST_POCKET..=deepest_pocket(MAX_UNITS);
    millimetres_box(ui, "Pocket depth", &mut items.depth, depths)
        .on_hover_text("Low bins allow less");
    millimetres_box(ui, "Space between", &mut items.gap, GAPS)
        .on_hover_text("Space to leave between new items");
    switch(ui, &mut items.finger_scoop, "Finger scoop");
    let widths = NARROWEST_FINGER_SCOOP..=WIDEST_SCOOP;
    millimetres_box(ui, "Scoop width", &mut items.scoop_width, widths);
    millimetres_box(ui, "Scoop past item", &mut items.scoop_past, GAPS)
        .on_hover_text("How far a finger scoop goes past the item on both sides");
    let number = egui::DragValue::new(&mut settings.photo.sensitivity)
        .range(SENSITIVITIES)
        .max_decimals(0)
        .suffix("%");
    field(ui, "Photo sensitivity", |ui| ui.add(number))
        .on_hover_text("Higher finds paler items, and lower leaves out more of the shadows");
    field(ui, "Photo paper", |ui| {
        let paper = &mut settings.photo.paper;
        let name = |paper: Paper| PAPERS.iter().find(|p| p.0 == paper).map_or("", |p| p.1);
        egui::ComboBox::from_id_salt("paper")
            .width(80.0)
            .selected_text(name(*paper))
            .show_ui(ui, |ui| {
                for (option, name, _) in PAPERS {
                    ui.selectable_value(paper, option, name);
                }
            })
            .response
    });
}
