//! Checks the exported STL rather than the in-memory mesh, so these tests
//! cover what a slicer will actually read.

use std::collections::HashMap;
use std::f64::consts::PI;

use gridfinity::{
    FOOT_HEIGHT, FOOT_SIZE, MIN_BIN_UNITS, Mesh, UNIT_HEIGHT, WALL_THICKNESS, foot, hollow_bin,
};

type Vector = [f32; 3];

struct Facet {
    normal: Vector,
    corners: [Vector; 3],
}

fn export(mesh: &Mesh) -> Vec<Facet> {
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
fn is_watertight(facets: &[Facet]) -> bool {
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

fn cross_product([a, b, c]: [Vector; 3]) -> [f64; 3] {
    let u: [f64; 3] = std::array::from_fn(|i| f64::from(b[i]) - f64::from(a[i]));
    let v: [f64; 3] = std::array::from_fn(|i| f64::from(c[i]) - f64::from(a[i]));
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn check_closed(mesh: &Mesh) {
    let mut facets = export(mesh);
    assert!(is_watertight(&facets));

    // Prove that the check notices a hole.
    facets.pop();
    assert!(!is_watertight(&facets));
}

/// Inside walls are above the first unit, with a corner radius of 2.55 mm
/// rather than the 3.75 mm of the outside.
fn is_inside_wall(corners: &[Vector; 3]) -> bool {
    corners.iter().all(|&[x, y, z]| {
        let radius = (x.abs() - 17.0).max(0.0).hypot((y.abs() - 17.0).max(0.0));
        z >= 7.0 && radius < 3.0
    })
}

fn check_normals(mesh: &Mesh) {
    for Facet { normal, corners } in export(mesh) {
        let normal = normal.map(f64::from);
        assert!((dot(normal, normal) - 1.0).abs() < 1e-6);

        // The stored normal must agree with the order of the corners.
        let cross = cross_product(corners);
        assert!(dot(normal, cross) > 0.999 * dot(cross, cross).sqrt());

        // Flat faces point down underneath and up everywhere else. Outside walls
        // point away from the Z axis and inside walls point towards it.
        let centre: [f64; 3] =
            std::array::from_fn(|i| corners.iter().map(|c| f64::from(c[i])).sum::<f64>() / 3.0);
        if corners.iter().all(|c| c[2] == corners[0][2]) {
            let up = if corners[0][2] == 0.0 { -1.0 } else { 1.0 };
            assert_eq!(normal, [0.0, 0.0, up]);
        } else {
            let outwards = normal[0] * centre[0] + normal[1] * centre[1];
            assert!(if is_inside_wall(&corners) {
                outwards < 0.0
            } else {
                outwards > 0.0
            });
        }
    }
}

fn check_size(mesh: &Mesh, height: f32) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for corner in export(mesh).iter().flat_map(|facet| facet.corners) {
        for axis in 0..3 {
            min[axis] = min[axis].min(corner[axis]);
            max[axis] = max[axis].max(corner[axis]);
        }
    }

    for (actual, expected) in min.into_iter().zip([-20.75, -20.75, 0.0]) {
        assert!((actual - expected).abs() < 1e-5, "{actual} != {expected}");
    }
    for (actual, expected) in max.into_iter().zip([20.75, 20.75, height]) {
        assert!((actual - expected).abs() < 1e-5, "{actual} != {expected}");
    }
}

/// The overall size would not notice a wrong profile, but the volume does.
fn check_volume(mesh: &Mesh, body_height: f64, cavity_depth: f64) {
    let volume: f64 = export(mesh)
        .iter()
        .map(|facet| {
            dot(
                facet.corners[0].map(f64::from),
                cross_product(facet.corners),
            ) / 6.0
        })
        .sum();

    // Every section is a 34 mm square grown outwards by its corner radius r,
    // so its area is 34^2 + 4 * 34 * r + PI * r^2. Integrate that over height.
    let integral = |r: f64| 34.0 * 34.0 * r + 68.0 * r * r + PI * r.powi(3) / 3.0;
    let area = |r: f64| 34.0 * 34.0 + 136.0 * r + PI * r * r;
    let foot = (integral(1.6) - integral(0.8)) + 1.8 * area(1.6) + (integral(3.75) - integral(1.6));
    let expected = foot + body_height * area(3.75) - cavity_depth * area(2.55);

    // The flat corner segments cut off a little volume.
    assert!(volume < expected);
    assert!(volume > 0.999 * expected, "{volume} is not near {expected}");
}

#[test]
fn dimensions_match_the_spec() {
    assert_eq!((FOOT_SIZE, FOOT_HEIGHT, UNIT_HEIGHT), (41.5, 4.75, 7.0));
    assert_eq!((WALL_THICKNESS, MIN_BIN_UNITS), (1.2, 2));
}

#[test]
fn foot_is_closed() {
    check_closed(&foot());
}

#[test]
fn foot_normals_face_outwards() {
    check_normals(&foot());
}

#[test]
fn foot_has_the_right_overall_size() {
    check_size(&foot(), 4.75);
}

#[test]
fn foot_has_the_right_volume() {
    check_volume(&foot(), 0.0, 0.0);
}

#[test]
fn bin_is_closed() {
    check_closed(&hollow_bin(2));
    check_closed(&hollow_bin(3));
}

#[test]
fn bin_normals_face_outwards() {
    check_normals(&hollow_bin(2));
    check_normals(&hollow_bin(3));
}

#[test]
fn bin_has_the_right_overall_size() {
    check_size(&hollow_bin(2), 14.0);
    check_size(&hollow_bin(3), 21.0);
}

#[test]
fn bin_has_the_right_volume() {
    check_volume(&hollow_bin(2), 9.25, 7.0);
    check_volume(&hollow_bin(3), 16.25, 14.0);
}

#[test]
fn bin_has_the_right_inside_size() {
    let facets = export(&hollow_bin(3));
    let inside: Vec<_> = facets
        .iter()
        .filter(|facet| is_inside_wall(&facet.corners))
        .flat_map(|facet| facet.corners)
        .collect();
    let max = |axis: usize| inside.iter().map(|c| c[axis]).fold(f32::MIN, f32::max);
    let floor = inside.iter().map(|c| c[2]).fold(f32::MAX, f32::min);

    // 41.5 mm less a 1.2 mm wall on each side, halved.
    assert!((max(0) - 19.55).abs() < 1e-5);
    assert!((max(1) - 19.55).abs() < 1e-5);
    assert_eq!((floor, max(2)), (7.0, 21.0));
}

#[test]
#[should_panic(expected = "at least 2 units")]
fn bin_must_have_space_inside() {
    hollow_bin(1);
}
