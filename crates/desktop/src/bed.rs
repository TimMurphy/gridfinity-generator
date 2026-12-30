//! The controls for cutting a baseplate into pieces for the print bed.

use std::ops::RangeInclusive;

use eframe::egui;
use gridfinity::{BaseplateUnits, Bed, Edging, GRID_PITCH};

use crate::app::millimetres;
use crate::part::hundredths;
use crate::widgets::{field, switch};

/// Length and width of a print bed, in millimetres. Less has no space for one unit.
pub const BEDS: RangeInclusive<f64> = GRID_PITCH..=2000.0;

pub fn split_switch(ui: &mut egui::Ui, on: &mut bool) {
    switch(ui, on, "Split for print bed").on_hover_text(
        "Cuts a large baseplate between its units, into pieces that fit on the bed in the settings. In an STL file they are one object, which most slicers can split.",
    );
}

pub fn bed_boxes(ui: &mut egui::Ui, bed: &mut Bed) {
    for (name, value, side) in [
        ("Bed length", &mut bed.length, "left to right"),
        ("Bed width", &mut bed.width, "front to back"),
    ] {
        let number = millimetres(value, BEDS).speed(1.0);
        field(ui, name, |ui| ui.add(number)).on_hover_text(format!(
            "What your printer can print on, from {side}, less any brim. Baseplates in the window use this straight away."
        ));
    }
}

/// How many pieces of a baseplate fit on the bed, or an error if none can.
pub fn pieces_note(bed: Bed, units: BaseplateUnits, edging: Edging) -> Result<String, String> {
    let Some(split) = bed.split(units, edging) else {
        let smallest = Bed::smallest(units, edging);
        let [length, width] = [smallest.length, smallest.width].map(|side| {
            // Up, as edging on both sides can be half a hundredth wide.
            hundredths(side + 0.004)
        });
        return Err(format!(
            "The bed in Settings has to be at least {length} × {width} mm."
        ));
    };
    let pieces = match (split.count(), split.turned) {
        (1, false) => "One piece".to_owned(),
        (1, true) => "One piece, once turned,".to_owned(),
        (count, _) => format!("{count} pieces"),
    };
    let Bed { length, width } = bed;
    Ok(format!(
        "{pieces} for the {length} × {width} mm bed in Settings."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_bed_in_the_message_is_large_enough() {
        let units = BaseplateUnits {
            length: 3,
            width: 3,
        };
        for (edging, text) in [(0.0, "42"), (10.25, "52.25"), (11.505, "53.51")] {
            let side = 42.0 + edging;
            let edging = Edging {
                left: edging,
                right: edging,
                front: edging,
                back: edging,
            };
            let bed = |side| Bed {
                length: side,
                width: side,
            };
            let message = pieces_note(bed(side - 0.01), units, edging).unwrap_err();
            assert!(
                message.contains(&format!("least {text} × {text} mm")),
                "{message}"
            );
            assert!(pieces_note(bed(text.parse().unwrap()), units, edging).is_ok());
        }
    }
}
