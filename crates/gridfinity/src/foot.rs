use crate::Mesh;
use crate::loft::{RoundedSquare, loft};

/// Width and depth of a 1x1 foot at its widest. This is the 42 mm grid pitch
/// less 0.5 mm of clearance.
pub const FOOT_SIZE: f64 = 41.5;
/// Height of the foot profile.
pub const FOOT_HEIGHT: f64 = LOWER_CHAMFER + STRAIGHT + UPPER_CHAMFER;

const CORNER_RADIUS: f64 = 3.75;

// The profile from bottom to top. Both chamfers are at 45 degrees, so each
// one's height is also how far it steps in.
const LOWER_CHAMFER: f64 = 0.8;
const STRAIGHT: f64 = 1.8;
const UPPER_CHAMFER: f64 = 2.15;

/// A solid 1x1 foot, centred on the Z axis and standing on `z = 0`.
pub fn foot() -> Mesh {
    loft(&foot_sections())
}

/// The foot profile, from bottom to top.
pub(crate) fn foot_sections() -> [RoundedSquare; 4] {
    [
        section(0.0, UPPER_CHAMFER + LOWER_CHAMFER),
        section(LOWER_CHAMFER, UPPER_CHAMFER),
        section(LOWER_CHAMFER + STRAIGHT, UPPER_CHAMFER),
        section(FOOT_HEIGHT, 0.0),
    ]
}

/// The full outline at height `z`, moved in by `inset` on every side.
pub(crate) fn section(z: f64, inset: f64) -> RoundedSquare {
    RoundedSquare {
        z,
        size: FOOT_SIZE - 2.0 * inset,
        radius: CORNER_RADIUS - inset,
    }
}
