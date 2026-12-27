use std::f64::consts::FRAC_PI_2;

use crate::Mesh;
use crate::surface::{Ring, Surface};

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

/// Straight segments used to approximate each 90 degree corner.
pub(crate) const CORNER_SEGMENTS: usize = 16;

/// The four corners in the order an outline visits them, by sign of X and Y.
const CORNERS: [(f64, f64); 4] = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];

/// A solid 1x1 foot, centred on the Z axis and standing on `z = 0`.
pub fn foot() -> Mesh {
    let mut surface = Surface::default();
    let top = add_foot(&mut surface, [0.0, 0.0]);
    surface.fan([0.0, 0.0, FOOT_HEIGHT], top);
    surface.into_mesh()
}

/// Adds a foot with an open top, and returns the ring around the opening.
/// Use [`foot_index`] to find a point on the ring.
pub(crate) fn add_foot(surface: &mut Surface, centre: [f64; 2]) -> Ring {
    let mut ring = |z, inset| {
        surface.ring((0..CORNERS.len()).flat_map(|corner| {
            (0..=CORNER_SEGMENTS).map(move |step| foot_point(centre, corner, step, z, inset))
        }))
    };
    let rings = [
        ring(0.0, UPPER_CHAMFER + LOWER_CHAMFER),
        ring(LOWER_CHAMFER, UPPER_CHAMFER),
        ring(LOWER_CHAMFER + STRAIGHT, UPPER_CHAMFER),
        ring(FOOT_HEIGHT, 0.0),
    ];

    surface.fan([centre[0], centre[1], 0.0], rings[0].iter().rev().copied());
    for pair in rings.windows(2) {
        surface.join(&pair[0], &pair[1]);
    }
    let [.., top] = rings;
    top
}

/// Position of a corner point in a foot's ring.
pub(crate) fn foot_index(corner: usize, step: usize) -> usize {
    corner * (CORNER_SEGMENTS + 1) + step
}

/// A point on the outline of the foot at `centre`, moved in by `inset`.
/// `corner` is an index into `CORNERS`, and `step` goes anticlockwise round it.
pub(crate) fn foot_point(
    centre: [f64; 2],
    corner: usize,
    step: usize,
    z: f64,
    inset: f64,
) -> [f64; 3] {
    let (x, y) = CORNERS[corner];
    let turn = corner as f64 + step as f64 / CORNER_SEGMENTS as f64;
    let (sin, cos) = (turn * FRAC_PI_2).sin_cos();
    let straight = FOOT_SIZE / 2.0 - CORNER_RADIUS;
    let radius = CORNER_RADIUS - inset;
    [
        centre[0] + x * straight + radius * cos,
        centre[1] + y * straight + radius * sin,
        z,
    ]
}
