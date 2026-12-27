//! Shared by the tests of solids. They check the exported STL rather than the
//! in-memory mesh, so they cover what a slicer will actually read.

// Each test file uses only some of these.
#![allow(dead_code)]

use std::collections::HashMap;

use gridfinity::Mesh;

pub type Vector = [f32; 3];

pub struct Facet {
    pub normal: Vector,
    pub corners: [Vector; 3],
}

pub fn export(mesh: &Mesh) -> Vec<Facet> {
    let mut stl = Vec::new();
    mesh.write_stl(&mut stl).unwrap();

    assert!(!stl.starts_with(b"solid"));
    let count = u32::from_le_bytes(stl[80..84].try_into().unwrap()) as usize;
    assert!(count > 0);
    assert_eq!(stl.len(), 84 + 50 * count);

    stl[84..]
        .as_chunks::<50>()
        .0
        .iter()
        .map(|record| {
            let vector = |start: usize| -> Vector {
                std::array::from_fn(|axis| {
                    let at = start + 4 * axis;
                    f32::from_le_bytes(record[at..at + 4].try_into().unwrap())
                })
            };
            Facet {
                normal: vector(0),
                corners: [vector(12), vector(24), vector(36)],
            }
        })
        .collect()
}

/// True if every edge is used once in each direction, which means there are no
/// holes and neighbouring triangles agree on which side is outside.
pub fn is_watertight(facets: &[Facet]) -> bool {
    let mut edges = HashMap::new();
    for Facet { corners, .. } in facets {
        // Adding 0.0 turns -0.0 into 0.0, so equal points have equal bits.
        let [a, b, c] = corners.map(|corner| corner.map(|x| (x + 0.0).to_bits()));
        for edge in [(a, b), (b, c), (c, a)] {
            *edges.entry(edge).or_insert(0) += 1;
        }
    }
    edges
        .iter()
        .all(|(&(a, b), &uses)| a != b && uses == 1 && edges.get(&(b, a)) == Some(&1))
}

pub fn cross_product([a, b, c]: [Vector; 3]) -> [f64; 3] {
    let u: [f64; 3] = std::array::from_fn(|i| f64::from(b[i]) - f64::from(a[i]));
    let v: [f64; 3] = std::array::from_fn(|i| f64::from(c[i]) - f64::from(a[i]));
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn check_closed(mesh: &Mesh) {
    let mut facets = export(mesh);
    assert!(is_watertight(&facets));

    // Prove that the check notices a hole.
    facets.pop();
    assert!(!is_watertight(&facets));
}

pub fn check_normals(mesh: &Mesh) {
    let facets = export(mesh);
    let solid = Solid::new(&facets);
    for Facet { normal, corners } in &facets {
        let normal = normal.map(f64::from);
        assert!((dot(normal, normal) - 1.0).abs() < 1e-6);

        // The stored normal must agree with the order of the corners.
        let cross = cross_product(*corners);
        assert!(dot(normal, cross) > 0.999 * dot(cross, cross).sqrt());

        // Just in front of the facet must be air, and just behind it solid.
        let beside = |distance: f64| -> [f64; 3] {
            std::array::from_fn(|i| {
                let centre = corners.iter().map(|c| f64::from(c[i])).sum::<f64>() / 3.0;
                centre + distance * normal[i]
            })
        };
        assert!(!solid.contains(beside(0.001)), "{corners:?}");
        assert!(solid.contains(beside(-0.001)), "{corners:?}");
    }
}

pub struct Triangle {
    corners: [[f64; 3]; 3],
    min: [f64; 2],
    max: [f64; 2],
}

/// Tells solid from air by counting how often a ray crosses the surface.
pub struct Solid {
    /// Triangles slanted so that the ray points straight up, which lets most of
    /// them be ruled out by their extent in X and Y.
    triangles: Vec<Triangle>,
}

impl Solid {
    fn new(facets: &[Facet]) -> Self {
        let triangles = facets.iter().map(|facet| {
            let corners = facet.corners.map(|corner| slant(corner.map(f64::from)));
            let [min, max] = [f64::min, f64::max]
                .map(|pick| [0, 1].map(|i| corners.iter().map(|c| c[i]).reduce(pick).unwrap()));
            Triangle { corners, min, max }
        });
        Self {
            triangles: triangles.collect(),
        }
    }

    fn contains(&self, point: [f64; 3]) -> bool {
        let [x, y, z] = slant(point);
        let crossings = self
            .triangles
            .iter()
            .filter(|Triangle { corners, min, max }| {
                if x < min[0] || x > max[0] || y < min[1] || y > max[1] {
                    return false;
                }
                let [a, b, c] = corners;
                // Twice the area of the triangle from an edge to the point.
                let area =
                    |p: &[f64; 3], q: &[f64; 3]| (p[0] - x) * (q[1] - y) - (p[1] - y) * (q[0] - x);
                let areas = [area(b, c), area(c, a), area(a, b)];
                let hits = areas.iter().all(|&s| s > 0.0) || areas.iter().all(|&s| s < 0.0);
                let total: f64 = areas.iter().sum();
                hits && (areas[0] * a[2] + areas[1] * b[2] + areas[2] * c[2]) / total > z
            });
        crossings.count() % 2 == 1
    }
}

/// An arbitrary slant, so that the ray does not run along any edges.
pub fn slant([x, y, z]: [f64; 3]) -> [f64; 3] {
    [x - 0.2470 * z, y - 0.1555 * z, z]
}

pub fn check_size(mesh: &Mesh, expected: [f32; 3]) {
    let [min, max] = extents(export(mesh).iter().flat_map(|facet| facet.corners));
    let [x, y, z] = expected;
    assert_close(min, [-x / 2.0, -y / 2.0, 0.0]);
    assert_close(max, [x / 2.0, y / 2.0, z]);
}

pub fn extents(points: impl Iterator<Item = Vector>) -> [Vector; 2] {
    let start = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
    points.fold(start, |[min, max], point| {
        [
            std::array::from_fn(|i| min[i].min(point[i])),
            std::array::from_fn(|i| max[i].max(point[i])),
        ]
    })
}

pub fn assert_close(actual: Vector, expected: Vector) {
    let close = (0..3).all(|i| (actual[i] - expected[i]).abs() < 1e-4);
    assert!(close, "{actual:?} != {expected:?}");
}

/// Volume enclosed by the mesh.
pub fn volume(mesh: &Mesh) -> f64 {
    export(mesh)
        .iter()
        .map(|facet| {
            dot(
                facet.corners[0].map(f64::from),
                cross_product(facet.corners),
            ) / 6.0
        })
        .sum()
}

/// True if no corner of either part, with the bin raised by `lift`, is inside
/// the other.
pub fn fits(bin: &Mesh, plate: &Mesh, lift: f64) -> bool {
    let (bin, plate) = (export(bin), export(plate));
    let (bin_solid, plate_solid) = (Solid::new(&bin), Solid::new(&plate));
    let corners = |facets: &[Facet]| -> Vec<[f64; 3]> {
        let corners = facets.iter().flat_map(|facet| facet.corners);
        corners.map(|corner| corner.map(f64::from)).collect()
    };
    let bin_is_clear = corners(&bin)
        .iter()
        .all(|&[x, y, z]| !plate_solid.contains([x, y, z + lift]));
    let plate_is_clear = corners(&plate)
        .iter()
        .all(|&[x, y, z]| !bin_solid.contains([x, y, z - lift]));
    bin_is_clear && plate_is_clear
}
