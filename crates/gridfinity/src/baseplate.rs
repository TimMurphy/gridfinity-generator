use crate::Mesh;
use crate::grid::{Facing, GRID_PITCH, Grid};
use crate::surface::Surface;

/// Height of a baseplate.
pub const BASEPLATE_HEIGHT: f64 = CLEARANCE + LOWER_CHAMFER + STRAIGHT + UPPER_CHAMFER;

/// Corner radius of a baseplate, and of its sockets at their widest. This makes
/// each socket as wide as a grid square, so neighbours meet in a sharp ridge.
const RADIUS: f64 = 4.0;

// The socket profile from bottom to top, with 45 degree chamfers like a foot's.
// The clearance keeps feet off the table, so that they rest on the chamfers.
const CLEARANCE: f64 = 0.35;
const LOWER_CHAMFER: f64 = 0.7;
const STRAIGHT: f64 = 1.8;
const UPPER_CHAMFER: f64 = 2.15;

/// Size of a baseplate in grid squares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaseplateUnits {
    /// Grid squares along X.
    pub length: u32,
    /// Grid squares along Y.
    pub width: u32,
}

impl BaseplateUnits {
    /// Outside length, width and height in millimetres.
    pub fn outside_size(self) -> [f64; 3] {
        let across = |units| f64::from(units) * GRID_PITCH;
        [across(self.length), across(self.width), BASEPLATE_HEIGHT]
    }
}

/// A frame that holds bins in place, with an open socket for every grid square.
/// It is centred on the Z axis and stands on `z = 0`.
///
/// # Panics
///
/// Panics if either size is zero.
pub fn baseplate(units: BaseplateUnits) -> Mesh {
    assert!(
        units.length >= 1 && units.width >= 1,
        "a baseplate must be at least 1x1 units"
    );
    const WAIST: f64 = RADIUS - UPPER_CHAMFER;

    let mut surface = Surface::default();
    let grid = Grid::new(units.length, units.width);
    for cell in grid.cells() {
        // Down the inside of the socket, then out along the underside.
        let rings = [
            (BASEPLATE_HEIGHT, RADIUS),
            (BASEPLATE_HEIGHT - UPPER_CHAMFER, WAIST),
            (CLEARANCE + LOWER_CHAMFER, WAIST),
            (CLEARANCE, WAIST - LOWER_CHAMFER),
            (0.0, WAIST - LOWER_CHAMFER),
            (0.0, RADIUS),
        ]
        .map(|(z, radius)| grid.cell_ring(&mut surface, cell, z, radius));
        for pair in rings.windows(2) {
            surface.join(&pair[0], &pair[1]);
        }
    }
    grid.fill_gaps(&mut surface, 0.0, RADIUS, Facing::Down);
    grid.fill_gaps(&mut surface, BASEPLATE_HEIGHT, RADIUS, Facing::Up);

    let bottom = grid.outer_ring(&mut surface, 0.0, RADIUS);
    let top = grid.outer_ring(&mut surface, BASEPLATE_HEIGHT, RADIUS);
    surface.join(&bottom, &top);
    surface.into_mesh()
}
