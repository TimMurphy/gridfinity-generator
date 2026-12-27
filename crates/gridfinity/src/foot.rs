use crate::Mesh;
use crate::grid::{Facing, Grid, outline_width};
use crate::magnets::{FaceWithHoles, Magnet, add_magnet_hole, magnet_holes};
use crate::surface::Surface;

/// Width and depth of a 1x1 foot at its widest. This is the 42 mm grid pitch
/// less 0.5 mm of clearance.
pub const FOOT_SIZE: f64 = outline_width(FOOT_RADIUS);
/// Height of the foot profile.
pub const FOOT_HEIGHT: f64 = LOWER_CHAMFER + STRAIGHT + UPPER_CHAMFER;

/// Corner radius of a foot at its widest, and of the bin above it.
pub(crate) const FOOT_RADIUS: f64 = 3.75;

// The profile from bottom to top. Both chamfers are at 45 degrees, so each
// one's height is also how far it steps in.
const LOWER_CHAMFER: f64 = 0.8;
const STRAIGHT: f64 = 1.8;
const UPPER_CHAMFER: f64 = 2.15;

/// A solid 1x1 foot, centred on the Z axis and standing on `z = 0`.
pub fn foot() -> Mesh {
    let mut surface = Surface::default();
    let grid = Grid::new(1, 1);
    add_feet(&mut surface, grid, None);
    let top = grid.outer_ring(&mut surface, FOOT_HEIGHT, FOOT_RADIUS);
    surface.fan([0.0, 0.0, FOOT_HEIGHT], top);
    surface.into_mesh()
}

/// Adds a foot with an open top on every grid square. Magnet holes go up from
/// the bottom of each foot.
pub(crate) fn add_feet(surface: &mut Surface, grid: Grid, magnet: Option<Magnet>) {
    const WAIST: f64 = FOOT_RADIUS - UPPER_CHAMFER;
    const BOTTOM: f64 = WAIST - LOWER_CHAMFER;
    let bottom = magnet.map(|magnet| (magnet, FaceWithHoles::new(BOTTOM, magnet_holes(magnet))));
    for cell in grid.cells() {
        let rings = [
            (0.0, BOTTOM),
            (LOWER_CHAMFER, WAIST),
            (LOWER_CHAMFER + STRAIGHT, WAIST),
            (FOOT_HEIGHT, FOOT_RADIUS),
        ]
        .map(|(z, radius)| grid.cell_ring(surface, cell, z, radius));

        let [x, y] = grid.centre(cell);
        if let Some((magnet, bottom)) = &bottom {
            for mouth in bottom.add(surface, &rings[0], [x, y], 0.0, Facing::Down) {
                add_magnet_hole(surface, &mouth, *magnet, Facing::Down);
            }
        } else {
            surface.fan([x, y, 0.0], rings[0].iter().rev().copied());
        }
        for pair in rings.windows(2) {
            surface.join(&pair[0], &pair[1]);
        }
    }
}
