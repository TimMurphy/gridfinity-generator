use std::f64::consts::TAU;
use std::ops::RangeInclusive;

use crate::flat::Flat;
use crate::grid::{Facing, Grid};
use crate::surface::{Ring, Surface};
use crate::text::Contour;

/// The size of a magnet. Its hole is a little larger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Magnet {
    /// Kept within [`Magnet::DIAMETERS`].
    pub diameter: f64,
    /// Kept within [`Magnet::THICKNESSES`].
    pub thickness: f64,
}

impl Magnet {
    /// The usual magnet for Gridfinity parts.
    pub const STANDARD: Self = Self {
        diameter: 6.0,
        thickness: 2.0,
    };
    /// Wider holes would leave too little of the foot around them.
    pub const DIAMETERS: RangeInclusive<f64> = 2.0..=8.0;
    /// Deeper holes would come too near the floor of a bin.
    pub const THICKNESSES: RangeInclusive<f64> = 0.5..=5.0;

    pub fn hole_diameter(self) -> f64 {
        self.diameter
            .clamp(*Self::DIAMETERS.start(), *Self::DIAMETERS.end())
            + EXTRA_DIAMETER
    }

    pub fn hole_depth(self) -> f64 {
        self.thickness
            .clamp(*Self::THICKNESSES.start(), *Self::THICKNESSES.end())
            + EXTRA_DEPTH
    }
}

/// How much wider than its magnet a hole is.
const EXTRA_DIAMETER: f64 = 0.5;
/// How much deeper than its magnet a hole is.
const EXTRA_DEPTH: f64 = 0.4;

/// Distance along X and Y from the middle of a grid square to its magnet holes.
pub const MAGNET_HOLE_OFFSET: f64 = 13.0;

/// Straight segments used to approximate each hole.
const SEGMENTS: usize = 32;

/// The outlines of the four magnet holes in a grid square centred on zero.
pub(crate) fn magnet_holes(magnet: Magnet) -> Vec<Contour> {
    let centres = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    let radius = magnet.hole_diameter() / 2.0;
    centres
        .into_iter()
        .map(|(x, y)| circle([x * MAGNET_HOLE_OFFSET, y * MAGNET_HOLE_OFFSET], radius))
        .collect()
}

/// The outline of a round hole, anticlockwise.
pub(crate) fn circle([x, y]: [f64; 2], radius: f64) -> Contour {
    let point = |i| {
        let (sin, cos) = (i as f64 / SEGMENTS as f64 * TAU).sin_cos();
        [x + radius * cos, y + radius * sin]
    };
    (0..SEGMENTS).map(point).collect()
}

/// A flat face with holes in it, to repeat on every grid square.
pub(crate) struct FaceWithHoles {
    flat: Flat,
    holes: Vec<Contour>,
}

impl FaceWithHoles {
    /// A face as big as a grid square's outline with this corner radius. The
    /// holes are anticlockwise, and clear of the outline and of each other.
    pub fn new(radius: f64, holes: Vec<Contour>) -> Self {
        // Start at the same corner as the rings that `add` is given.
        let mut square = Surface::default();
        let ring = Grid::new(1, 1).cell_ring(&mut square, [0, 0], 0.0, radius);
        let points = ring.iter().map(|&vertex| {
            let [x, y, _] = square.position(vertex);
            [x, y]
        });
        let outline: Vec<_> = points.collect();
        let count = outline.len();
        let edges: Vec<_> = (0..count).map(|i| [i, (i + 1) % count]).collect();
        Self {
            flat: Flat::new(&outline, &edges, &holes),
            holes,
        }
    }

    /// Adds the face inside `outline`, the ring of a square centred on `centre`.
    /// Returns the rings of the holes.
    pub fn add(
        &self,
        surface: &mut Surface,
        outline: &[u32],
        [x, y]: [f64; 2],
        z: f64,
        facing: Facing,
    ) -> Vec<Ring> {
        let ring = |hole: &Contour| surface.ring(hole.iter().map(|p| [x + p[0], y + p[1], z]));
        let rings: Vec<Ring> = self.holes.iter().map(ring).collect();
        // The outline's points come first, then those of each hole.
        let vertices: Vec<u32> = outline
            .iter()
            .chain(rings.iter().flatten())
            .copied()
            .collect();
        assert_eq!(
            vertices.len(),
            self.flat.points.len(),
            "outlines must match"
        );
        for &(mut corners) in &self.flat.outside {
            if facing == Facing::Down {
                corners.reverse();
            }
            surface.face(&corners.map(|i| vertices[i]));
        }
        rings
    }
}

/// Adds the sides and the end of a magnet hole, from the ring round its mouth.
/// `facing` is the way that the mouth faces.
pub(crate) fn add_magnet_hole(
    surface: &mut Surface,
    mouth: &[u32],
    magnet: Magnet,
    facing: Facing,
) {
    let depth = match facing {
        Facing::Up => -magnet.hole_depth(),
        Facing::Down => magnet.hole_depth(),
    };
    let points: Vec<_> = mouth
        .iter()
        .map(|&vertex| {
            let [x, y, z] = surface.position(vertex);
            [x, y, z + depth]
        })
        .collect();
    // The first point and the one opposite are either side of the middle.
    let [a, b] = [points[0], points[SEGMENTS / 2]];
    let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, a[2]];
    let mut end = surface.ring(points);
    match facing {
        Facing::Up => surface.join(mouth, &end),
        Facing::Down => {
            surface.join(&end, mouth);
            end.reverse();
        }
    }
    surface.fan(middle, end);
}
