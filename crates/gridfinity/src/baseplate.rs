use crate::Mesh;
use crate::grid::{Facing, GRID_PITCH, Grid};
use crate::magnets::{FaceWithHoles, MAGNET_HOLE_OFFSET, Magnet, add_magnet_hole, magnet_holes};
use crate::surface::Surface;

/// Height of a baseplate without magnet holes.
pub const BASEPLATE_HEIGHT: f64 = CLEARANCE + LOWER_CHAMFER + STRAIGHT + UPPER_CHAMFER;

/// Thickness of the floor under each magnet.
const UNDER_MAGNETS: f64 = 1.0;

/// Distance between the magnet holes and the opening in the floor.
const BESIDE_MAGNETS: f64 = 2.0;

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

/// A choice of baseplate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BaseplateOptions {
    pub units: BaseplateUnits,
    /// Adds a floor with four holes for magnets of this size in every socket,
    /// open at the top. This makes the baseplate higher.
    pub magnet: Option<Magnet>,
}

impl BaseplateOptions {
    /// Outside length, width and height in millimetres.
    pub fn outside_size(self) -> [f64; 3] {
        let across = |units| f64::from(units) * GRID_PITCH;
        let BaseplateUnits { length, width } = self.units;
        [
            across(length),
            across(width),
            self.floor() + BASEPLATE_HEIGHT,
        ]
    }

    /// Height of the bottom of the sockets.
    fn floor(self) -> f64 {
        self.magnet
            .map_or(0.0, |magnet| magnet.hole_depth() + UNDER_MAGNETS)
    }
}

/// A frame that holds bins in place, with a socket for every grid square. It is
/// centred on the Z axis and stands on `z = 0`. The sockets have no floor, unless
/// there are magnet holes.
///
/// # Panics
///
/// Panics if either size is zero.
pub fn baseplate(options: &BaseplateOptions) -> Mesh {
    let units = options.units;
    assert!(
        units.length >= 1 && units.width >= 1,
        "a baseplate must be at least 1x1 units"
    );
    const WAIST: f64 = RADIUS - UPPER_CHAMFER;
    const BOTTOM: f64 = WAIST - LOWER_CHAMFER;

    let mut surface = Surface::default();
    let grid = Grid::new(units.length, units.width);
    let floor = options.floor();
    let top = floor + BASEPLATE_HEIGHT;
    let faces = options.magnet.map(|magnet| {
        let mut holes = magnet_holes(magnet);
        holes.push(cross(magnet));
        (
            magnet,
            FaceWithHoles::new(BOTTOM, holes),
            FaceWithHoles::new(RADIUS, vec![cross(magnet)]),
        )
    });
    for cell in grid.cells() {
        // Down the inside of the socket.
        let rings = [
            (top, RADIUS),
            (top - UPPER_CHAMFER, WAIST),
            (floor + CLEARANCE + LOWER_CHAMFER, WAIST),
            (floor + CLEARANCE, BOTTOM),
            (floor, BOTTOM),
        ]
        .map(|(z, radius)| grid.cell_ring(&mut surface, cell, z, radius));
        for pair in rings.windows(2) {
            surface.join(&pair[0], &pair[1]);
        }
        let socket = &rings[rings.len() - 1];
        let underside = grid.cell_ring(&mut surface, cell, 0.0, RADIUS);
        let Some((magnet, upper, lower)) = &faces else {
            surface.join(socket, &underside);
            continue;
        };
        let centre = grid.centre(cell);
        let mut mouths = upper.add(&mut surface, socket, centre, floor, Facing::Up);
        let opening = mouths.pop().expect("the cross is the last hole");
        for mouth in mouths {
            add_magnet_hole(&mut surface, &mouth, *magnet, Facing::Up);
        }
        for below in lower.add(&mut surface, &underside, centre, 0.0, Facing::Down) {
            surface.join(&opening, &below);
        }
    }
    grid.fill_gaps(&mut surface, 0.0, RADIUS, Facing::Down);
    grid.fill_gaps(&mut surface, top, RADIUS, Facing::Up);

    let bottom = grid.outer_ring(&mut surface, 0.0, RADIUS);
    let top = grid.outer_ring(&mut surface, top, RADIUS);
    surface.join(&bottom, &top);
    surface.into_mesh()
}

/// The opening in the floor of a socket centred on zero, anticlockwise. It is a
/// cross, to save plastic. Its arms go between the magnet holes, as far out as
/// the holes do.
fn cross(magnet: Magnet) -> Vec<[f64; 2]> {
    let radius = magnet.hole_diameter() / 2.0;
    let near = MAGNET_HOLE_OFFSET - radius - BESIDE_MAGNETS;
    let far = MAGNET_HOLE_OFFSET + radius;
    let arm = [[far, -near], [far, near], [near, near]];
    let turns = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
    let turned = |(cos, sin): (f64, f64)| arm.map(|[x, y]| [x * cos - y * sin, x * sin + y * cos]);
    turns.into_iter().flat_map(turned).collect()
}
