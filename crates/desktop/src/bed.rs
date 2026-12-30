//! The controls for cutting a part into pieces for the print bed.

use std::ops::RangeInclusive;

use eframe::egui;
use gridfinity::{Bed, GRID_PITCH, Split};

use crate::app::{Kind, millimetres};
use crate::part::hundredths;
use crate::widgets::{field, switch};

/// Length and width of a print bed, in millimetres. Less has no space for one unit.
pub const BEDS: RangeInclusive<f64> = GRID_PITCH..=2000.0;

/// Which kinds of part are cut if they are too large for the bed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Splits {
    pub bin: bool,
    pub shadow_box: bool,
    pub baseplate: bool,
}

impl Splits {
    pub fn of(&mut self, kind: Kind) -> &mut bool {
        match kind {
            Kind::Bin => &mut self.bin,
            Kind::ShadowBox => &mut self.shadow_box,
            Kind::Baseplate => &mut self.baseplate,
        }
    }

    pub fn has(mut self, kind: Kind) -> bool {
        *self.of(kind)
    }
}

pub fn split_switch(ui: &mut egui::Ui, on: &mut bool) {
    switch(ui, on, "Split for print bed").on_hover_text(
        "Cuts a large part between its units, into pieces that fit on the bed in the settings. Those of bins and shadow boxes need glue. In an STL file they are one object, which most slicers can split.",
    );
}

pub fn bed_boxes(ui: &mut egui::Ui, bed: &mut Bed) {
    for (name, value, side) in [
        ("Bed length", &mut bed.length, "left to right"),
        ("Bed width", &mut bed.width, "front to back"),
    ] {
        let number = millimetres(value, BEDS).speed(1.0);
        field(ui, name, |ui| ui.add(number)).on_hover_text(format!(
            "What your printer can print on, from {side}, less any brim. The part in the window uses this straight away."
        ));
    }
}

/// How many pieces a part has on this bed, or an error if none fit. `smallest` is the
/// smallest bed that the part can be cut for.
pub fn pieces_note(bed: Bed, split: Option<Split>, smallest: Bed) -> Result<String, String> {
    let Some(split) = split else {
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
    use gridfinity::{BaseplateUnits, Edging};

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
            let note =
                |bed: Bed| pieces_note(bed, bed.split(units, edging), Bed::smallest(units, edging));
            let message = note(bed(side - 0.01)).unwrap_err();
            assert!(
                message.contains(&format!("least {text} × {text} mm")),
                "{message}"
            );
            assert!(note(bed(text.parse().unwrap())).is_ok());
        }
    }
}
