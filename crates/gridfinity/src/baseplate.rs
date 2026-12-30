use crate::Mesh;
use crate::grid::{Facing, GRID_PITCH, Grid};
use crate::magnets::{
    FaceWithHoles, MAGNET_HOLE_OFFSET, Magnet, add_magnet_hole, circle, magnet_holes,
};
use crate::screws::Screw;
use crate::split::Outside;
use crate::surface::Surface;

/// Height of a baseplate without holes for magnets or screws.
pub const BASEPLATE_HEIGHT: f64 = CLEARANCE + LOWER_CHAMFER + STRAIGHT + UPPER_CHAMFER;

/// Thickness of the floor under each magnet and each countersink.
const UNDER_HOLES: f64 = 1.0;

/// Distance between the holes and the openings in the floor.
const BESIDE_HOLES: f64 = 2.0;

/// Distance from the middle of a square to the far edges of its openings, if
/// there are no magnet holes. This leaves a rim round the bottom of the socket.
const OPENING_REACH: f64 = 16.25;

/// The narrowest arm worth adding to an opening.
const NARROWEST_ARM: f64 = 1.0;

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

/// Solid strips along the sides of a baseplate, as wide as given in millimetres and
/// as high as the baseplate. They fill a drawer that is not a whole number of grid
/// squares.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edging {
    pub left: f64,
    pub right: f64,
    pub front: f64,
    pub back: f64,
}

impl Edging {
    pub const NONE: Self = Self {
        left: 0.0,
        right: 0.0,
        front: 0.0,
        back: 0.0,
    };
}

/// A choice of baseplate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BaseplateOptions {
    pub units: BaseplateUnits,
    /// Added outside the grid squares.
    pub edging: Edging,
    /// Adds a floor with four holes for magnets of this size in every socket,
    /// open at the top. This makes the baseplate higher.
    pub magnet: Option<Magnet>,
    /// Adds a floor with a countersunk hole for a screw of this size in the
    /// middle of every socket. This makes the baseplate higher.
    pub screw: Option<Screw>,
}

impl BaseplateOptions {
    /// Outside length, width and height in millimetres.
    pub fn outside_size(self) -> [f64; 3] {
        let across = |units| f64::from(units) * GRID_PITCH;
        let BaseplateUnits { length, width } = self.units;
        let Edging {
            left,
            right,
            front,
            back,
        } = self.edging;
        [
            left + across(length) + right,
            front + across(width) + back,
            self.floor() + BASEPLATE_HEIGHT,
        ]
    }

    /// Height of the bottom of the sockets.
    fn floor(self) -> f64 {
        let magnet = self.magnet.map(Magnet::hole_depth);
        let screw = self.screw.map(Screw::countersink_depth);
        let deepest = magnet.into_iter().chain(screw).reduce(f64::max);
        deepest.map_or(0.0, |depth| depth + UNDER_HOLES)
    }
}

/// A frame that holds bins in place, with a socket for every grid square and any
/// edging round them. All of it together is centred on the Z axis, and it stands on
/// `z = 0`. The sockets have no floor, unless
/// there are holes for magnets or screws.
///
/// # Panics
///
/// Panics if either size is zero, or if any edging is less than zero.
pub fn baseplate(options: &BaseplateOptions) -> Mesh {
    baseplate_piece(options, Outside::ALL)
}

/// Like [`baseplate`], with square corners at the ends of every side that is not on the
/// outside.
pub(crate) fn baseplate_piece(options: &BaseplateOptions, outside: Outside) -> Mesh {
    let units = options.units;
    assert!(
        units.length >= 1 && units.width >= 1,
        "a baseplate must be at least 1x1 units"
    );
    let edging = options.edging;
    let strips = [edging.left, edging.right, edging.front, edging.back];
    assert!(
        strips.iter().all(|&strip| strip >= 0.0),
        "edging cannot be less than zero"
    );
    const WAIST: f64 = RADIUS - UPPER_CHAMFER;
    const BOTTOM: f64 = WAIST - LOWER_CHAMFER;

    let mut surface = Surface::default();
    let grid = Grid::new(units.length, units.width);
    let floor = options.floor();
    let top = floor + BASEPLATE_HEIGHT;
    let faces = (options.magnet.is_some() || options.screw.is_some()).then(|| {
        let mut upper = options.magnet.map(magnet_holes).unwrap_or_default();
        let mut lower = Vec::new();
        if let Some(screw) = options.screw {
            upper.push(circle([0.0; 2], screw.countersink_diameter() / 2.0));
            lower.push(circle([0.0; 2], screw.hole_diameter() / 2.0));
        }
        let openings = openings(options);
        upper.extend(openings.iter().cloned());
        lower.extend(openings);
        (
            FaceWithHoles::new(BOTTOM, upper),
            FaceWithHoles::new(RADIUS, lower),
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
        let Some((upper, lower)) = &faces else {
            surface.join(socket, &underside);
            continue;
        };
        let centre = grid.centre(cell);
        let mouths = upper.add(&mut surface, socket, centre, floor, Facing::Up);
        let ends = lower.add(&mut surface, &underside, centre, 0.0, Facing::Down);
        // In the order they were added above: magnets, screw, openings.
        let (mut mouths, mut ends) = (mouths.into_iter(), ends.into_iter());
        if let Some(magnet) = options.magnet {
            for mouth in mouths.by_ref().take(4) {
                add_magnet_hole(&mut surface, &mouth, magnet, Facing::Up);
            }
        }
        if let Some(screw) = options.screw {
            let z = floor - screw.countersink_depth();
            let neck = circle(centre, screw.hole_diameter() / 2.0);
            let neck = surface.ring(neck.into_iter().map(|[x, y]| [x, y, z]));
            for (mouth, end) in mouths.by_ref().zip(ends.by_ref()).take(1) {
                surface.join(&mouth, &neck);
                surface.join(&neck, &end);
            }
        }
        for (mouth, end) in mouths.zip(ends) {
            surface.join(&mouth, &end);
        }
    }
    grid.fill_gaps(&mut surface, 0.0, RADIUS, Facing::Down);
    grid.fill_gaps(&mut surface, top, RADIUS, Facing::Up);

    let [bottom, outer_bottom] = grid.edged_rings(&mut surface, 0.0, RADIUS, edging, outside);
    let [top, outer_top] = grid.edged_rings(&mut surface, top, RADIUS, edging, outside);
    surface.join(&bottom, &outer_bottom);
    surface.join(&outer_bottom, &outer_top);
    surface.join(&outer_top, &top);

    let mut mesh = surface.into_mesh();
    // The grid is centred so far, which is not the middle if the edging differs.
    mesh.move_by([
        (edging.left - edging.right) / 2.0,
        (edging.front - edging.back) / 2.0,
    ]);
    mesh
}

/// The openings in the floor of a socket centred on zero, anticlockwise. They
/// save plastic. Between magnet holes they are a cross, and otherwise a square. A
/// screw hole is in a bar across the middle, which cuts that in two.
fn openings(options: &BaseplateOptions) -> Vec<Vec<[f64; 2]>> {
    let (near, far) = options
        .magnet
        .map_or((OPENING_REACH, OPENING_REACH), |magnet| {
            let radius = magnet.hole_diameter() / 2.0;
            (
                MAGNET_HOLE_OFFSET - radius - BESIDE_HOLES,
                MAGNET_HOLE_OFFSET + radius,
            )
        });
    let Some(screw) = options.screw else {
        let arm = [[far, -near], [far, near], [near, near]];
        let turns = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
        let turned =
            |(cos, sin): (f64, f64)| arm.map(|[x, y]| [x * cos - y * sin, x * sin + y * cos]);
        return vec![turns.into_iter().flat_map(turned).collect()];
    };
    let bar = screw.countersink_diameter() / 2.0 + BESIDE_HOLES;
    let mut right = vec![[near, far]];
    if near < far && near - bar >= NARROWEST_ARM {
        // What the bar leaves of the arms to the sides.
        right.splice(0..0, [[far, bar], [far, near], [near, near]]);
    } else {
        right.insert(0, [near, bar]);
    }
    let left = right.iter().rev().map(|&[x, y]| [-x, y]);
    let behind: Vec<_> = right.iter().copied().chain(left).collect();
    let in_front = behind.iter().map(|&[x, y]| [-x, -y]).collect();
    vec![behind, in_front]
}
