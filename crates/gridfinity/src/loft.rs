//! Solids made by joining rounded squares at different heights.

use std::f64::consts::FRAC_PI_2;

use crate::Mesh;

/// Straight segments used to approximate each 90 degree corner.
const CORNER_SEGMENTS: usize = 16;
const OUTLINE_POINTS: usize = 4 * (CORNER_SEGMENTS + 1);

/// A square with rounded corners, centred on the Z axis at height `z`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RoundedSquare {
    pub z: f64,
    pub size: f64,
    pub radius: f64,
}

impl RoundedSquare {
    /// The outline, anticlockwise when seen from above. Every outline has
    /// `OUTLINE_POINTS` points, so points at the same index can be joined.
    fn outline(self) -> impl Iterator<Item = [f64; 3]> {
        let centre = self.size / 2.0 - self.radius;
        let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
        corners
            .into_iter()
            .enumerate()
            .flat_map(move |(quarter, (sx, sy))| {
                (0..=CORNER_SEGMENTS).map(move |step| {
                    let turn = quarter as f64 + step as f64 / CORNER_SEGMENTS as f64;
                    let (sin, cos) = (turn * FRAC_PI_2).sin_cos();
                    [
                        sx * centre + self.radius * cos,
                        sy * centre + self.radius * sin,
                        self.z,
                    ]
                })
            })
    }
}

/// Joins each section to the next and caps the first and last, making a closed
/// solid.
///
/// The sections trace the surface from the centre of the underside to the
/// centre of the top. For a hollow shape, go up the outside, across the rim and
/// down the inside. The path must not cross itself.
pub(crate) fn loft(sections: &[RoundedSquare]) -> Mesh {
    assert!(sections.len() >= 2, "a loft needs at least two sections");

    let mut mesh = Mesh::default();
    for section in sections {
        mesh.vertices.extend(section.outline());
    }
    let first_centre = mesh.vertices.len() as u32;
    mesh.vertices.push([0.0, 0.0, sections[0].z]);
    let last_centre = mesh.vertices.len() as u32;
    mesh.vertices
        .push([0.0, 0.0, sections[sections.len() - 1].z]);

    let points = OUTLINE_POINTS as u32;
    let last_start = (sections.len() as u32 - 1) * points;
    for i in 0..points {
        let next = (i + 1) % points;
        mesh.triangles.push([first_centre, next, i]);
        mesh.triangles
            .push([last_centre, last_start + i, last_start + next]);

        for from in (0..last_start).step_by(OUTLINE_POINTS) {
            let to = from + points;
            mesh.triangles.push([from + i, from + next, to + next]);
            mesh.triangles.push([from + i, to + next, to + i]);
        }
    }
    mesh
}
