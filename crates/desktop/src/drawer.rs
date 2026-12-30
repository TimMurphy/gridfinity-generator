//! The controls for fitting a baseplate to a drawer.

use std::ops::RangeInclusive;

use eframe::egui;
use gridfinity::{BaseplateUnits, Drawer, GRID_PITCH, LengthEdging, WidthEdging};

use crate::app::{MAX_UNITS, millimetres, millimetres_box};
use crate::part::hundredths;
use crate::widgets::field_for;

/// Inside length and width of a drawer, in millimetres. Some are too small or too
/// large for one baseplate, which gives a message.
pub const DRAWERS: RangeInclusive<f64> = 10.0..=2000.0;
/// Space to leave in a drawer, in millimetres.
pub const SPACES: RangeInclusive<f64> = 0.0..=20.0;

/// Width of the widest boxes here.
const WIDEST: f32 = 96.0;

/// The largest baseplate.
pub const MOST: BaseplateUnits = BaseplateUnits {
    length: MAX_UNITS.length,
    width: MAX_UNITS.width,
};

pub fn drawer_boxes(ui: &mut egui::Ui, drawer: &mut Drawer) {
    millimetres_box(ui, "Space to leave", &mut drawer.space, SPACES).on_hover_text(
        "How much smaller the baseplate is than the drawer, in total in each direction, so that it goes in easily",
    );
    for (name, value, hint) in [
        (
            "Drawer length",
            &mut drawer.length,
            "Inside, from left to right",
        ),
        (
            "Drawer width",
            &mut drawer.width,
            "Inside, from front to back",
        ),
    ] {
        let number = millimetres(value, DRAWERS).speed(1.0);
        field_for(ui, name, WIDEST, |ui| ui.add(number))
            .on_hover_text(format!("{hint}. Measure where the drawer is narrowest."));
    }
    let edging = "Fills what is left beside the whole units, so that the baseplate does not slide";
    field_for(ui, "Length edging", WIDEST, |ui| {
        let name = |option| match option {
            LengthEdging::Both => "Both",
            LengthEdging::Left => "Left",
            LengthEdging::Right => "Right",
        };
        list(
            ui,
            "length edging",
            &mut drawer.length_edging,
            LengthEdging::ALL,
            name,
        )
    })
    .on_hover_text(edging);
    field_for(ui, "Width edging", WIDEST, |ui| {
        let name = |option| match option {
            WidthEdging::Both => "Both",
            WidthEdging::Front => "Front",
            WidthEdging::Back => "Back",
        };
        list(
            ui,
            "width edging",
            &mut drawer.width_edging,
            WidthEdging::ALL,
            name,
        )
    })
    .on_hover_text(edging);
}

fn list<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut T,
    options: [T; 3],
    name: impl Fn(T) -> &'static str,
) -> egui::Response {
    egui::ComboBox::from_id_salt(id)
        .width(74.0)
        .selected_text(name(*value))
        .show_ui(ui, |ui| {
            for option in options {
                ui.selectable_value(value, option, name(option));
            }
        })
        .response
}

/// Why nothing fits in this drawer, if that is so.
pub fn why_too_small(drawer: Drawer) -> Option<String> {
    let units = drawer.units();
    let least = hundredths(GRID_PITCH + drawer.space);
    (units.length.min(units.width) == 0)
        .then(|| format!("The drawer has to be at least {least} mm each way for one unit."))
}

/// What to know if the drawer is larger than any baseplate.
pub fn too_large_note(drawer: Drawer) -> Option<String> {
    let units = drawer.units();
    let direction = match (units.length > MOST.length, units.width > MOST.width) {
        (false, false) => return None,
        (true, false) => "length",
        (false, true) => "width",
        (true, true) => "length or width",
    };
    Some(format!(
        "{} units is the most, which does not fill the {direction}.",
        MOST.length
    ))
}
