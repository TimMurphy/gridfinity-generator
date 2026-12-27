use std::ops::RangeInclusive;

/// The size of a countersunk screw. Its hole is a little larger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screw {
    /// Kept within [`Screw::DIAMETERS`].
    pub diameter: f64,
    /// Kept within [`Screw::head_diameters`].
    pub head_diameter: f64,
}

impl Screw {
    /// A 3 mm wood screw.
    pub const STANDARD: Self = Self {
        diameter: 3.0,
        head_diameter: 6.0,
    };
    pub const DIAMETERS: RangeInclusive<f64> = 2.0..=5.0;
    /// Wider heads would leave little of the opening beside them.
    const LARGEST_HEAD: f64 = 12.0;
    /// How much wider than its screw a head must be, to hold anything down.
    const HEAD_RIM: f64 = 1.0;

    fn kept_diameter(self) -> f64 {
        self.diameter
            .clamp(*Self::DIAMETERS.start(), *Self::DIAMETERS.end())
    }

    /// The heads allowed for a screw of this diameter.
    pub fn head_diameters(self) -> RangeInclusive<f64> {
        self.kept_diameter() + Self::HEAD_RIM..=Self::LARGEST_HEAD
    }

    pub fn hole_diameter(self) -> f64 {
        self.kept_diameter() + EXTRA_DIAMETER
    }

    /// Diameter of the top of the hole.
    pub fn countersink_diameter(self) -> f64 {
        let heads = self.head_diameters();
        self.head_diameter.clamp(*heads.start(), *heads.end()) + EXTRA_HEAD
    }

    /// Depth of the sloping part of the hole, which is at 45 degrees.
    pub fn countersink_depth(self) -> f64 {
        (self.countersink_diameter() - self.hole_diameter()) / 2.0
    }
}

/// How much wider than its screw a hole is.
const EXTRA_DIAMETER: f64 = 0.4;
/// How much wider than the head the top of the hole is. This keeps the head just
/// below the floor, clear of the feet of a bin.
const EXTRA_HEAD: f64 = 0.5;
