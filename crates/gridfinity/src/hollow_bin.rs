use crate::Mesh;
use crate::foot::{foot_sections, section};
use crate::loft::loft;

/// Height of one Gridfinity height unit.
pub const UNIT_HEIGHT: f64 = 7.0;
/// Thickness of the bin walls.
pub const WALL_THICKNESS: f64 = 1.2;
/// The shortest bin with any space inside, as the first unit is solid.
pub const MIN_BIN_UNITS: u32 = 2;

/// A 1x1 bin with an open top, centred on the Z axis and standing on `z = 0`.
///
/// `height_units` is the total height, including the foot. The first unit is
/// solid, so the inside floor is at `z = UNIT_HEIGHT`.
///
/// # Panics
///
/// Panics if `height_units` is less than [`MIN_BIN_UNITS`].
pub fn hollow_bin(height_units: u32) -> Mesh {
    assert!(
        height_units >= MIN_BIN_UNITS,
        "a hollow bin must be at least {MIN_BIN_UNITS} units high"
    );
    let top = f64::from(height_units) * UNIT_HEIGHT;

    // Up the outside, across the rim, then down the inside to the floor.
    let mut sections = foot_sections().to_vec();
    sections.extend([
        section(top, 0.0),
        section(top, WALL_THICKNESS),
        section(UNIT_HEIGHT, WALL_THICKNESS),
    ]);
    loft(&sections)
}
