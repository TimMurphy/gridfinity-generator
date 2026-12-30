use crate::baseplate::{BaseplateUnits, Edging};
use crate::grid::GRID_PITCH;

/// Which ends of the length get edging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LengthEdging {
    /// The same on the left and right.
    #[default]
    Both,
    Left,
    Right,
}

impl LengthEdging {
    pub const ALL: [Self; 3] = [Self::Both, Self::Left, Self::Right];
}

/// Which ends of the width get edging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WidthEdging {
    /// The same on the front and back.
    #[default]
    Both,
    Front,
    Back,
}

impl WidthEdging {
    pub const ALL: [Self; 3] = [Self::Both, Self::Front, Self::Back];
}

/// A drawer to fill with a baseplate, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drawer {
    /// Inside, along X.
    pub length: f64,
    /// Inside, along Y.
    pub width: f64,
    /// How much smaller the baseplate is than the drawer, in each direction, so
    /// that it goes in easily.
    pub space: f64,
    pub length_edging: LengthEdging,
    pub width_edging: WidthEdging,
}

impl Drawer {
    /// How many whole grid squares fit, which can be none.
    pub fn units(self) -> BaseplateUnits {
        BaseplateUnits {
            length: whole_units(self.room(self.length)),
            width: whole_units(self.room(self.width)),
        }
    }

    /// The baseplate for this drawer: its grid squares, and the edging that fills
    /// the rest. It has at least one square and at most `most` in each direction.
    /// If the drawer needs fewer or more, that direction has no edging.
    pub fn fill(self, most: BaseplateUnits) -> (BaseplateUnits, Edging) {
        let fit = self.units();
        let gap = |size, units, most| {
            if (1..=most).contains(&units) {
                self.room(size) - f64::from(units) * GRID_PITCH
            } else {
                0.0
            }
        };
        let units = BaseplateUnits {
            length: fit.length.clamp(1, most.length),
            width: fit.width.clamp(1, most.width),
        };
        let length = gap(self.length, fit.length, most.length);
        let width = gap(self.width, fit.width, most.width);
        let (left, right) = match self.length_edging {
            LengthEdging::Both => (length / 2.0, length / 2.0),
            LengthEdging::Left => (length, 0.0),
            LengthEdging::Right => (0.0, length),
        };
        let (front, back) = match self.width_edging {
            WidthEdging::Both => (width / 2.0, width / 2.0),
            WidthEdging::Front => (width, 0.0),
            WidthEdging::Back => (0.0, width),
        };
        let edging = Edging {
            left,
            right,
            front,
            back,
        };
        (units, edging)
    }

    /// The most that a baseplate can take up of a length or width. It is in
    /// hundredths of a millimetre, so that rounding errors cannot lose a grid square
    /// or add edging of almost nothing.
    fn room(self, size: f64) -> f64 {
        ((size - self.space) * 100.0).round() / 100.0
    }
}

fn whole_units(room: f64) -> u32 {
    // Less than nothing becomes zero.
    (room / GRID_PITCH) as u32
}
