//! Checks the exported STL rather than the in-memory mesh, so these tests
//! cover what a slicer will actually read.

use std::collections::HashMap;
use std::f64::consts::PI;

use gridfinity::{
    BASEPLATE_HEIGHT, BaseplateUnits, BinOptions, BinUnits, FOOT_HEIGHT, FOOT_SIZE, GRID_PITCH,
    Mesh, STACKING_LIP_HEIGHT, UNIT_HEIGHT, WALL_THICKNESS, baseplate, foot, hollow_bin,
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

fn check_normals(mesh: &Mesh) {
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

struct Triangle {
    corners: [[f64; 3]; 3],
    min: [f64; 2],
    max: [f64; 2],
}

/// Tells solid from air by counting how often a ray crosses the surface.
struct Solid {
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
fn slant([x, y, z]: [f64; 3]) -> [f64; 3] {
    [x - 0.2470 * z, y - 0.1555 * z, z]
}

fn check_size(mesh: &Mesh, expected: [f32; 3]) {
    let [min, max] = extents(export(mesh).iter().flat_map(|facet| facet.corners));
    let [x, y, z] = expected;
    assert_close(min, [-x / 2.0, -y / 2.0, 0.0]);
    assert_close(max, [x / 2.0, y / 2.0, z]);
}

fn extents(points: impl Iterator<Item = Vector>) -> [Vector; 2] {
    let start = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
    points.fold(start, |[min, max], point| {
        [
            std::array::from_fn(|i| min[i].min(point[i])),
            std::array::from_fn(|i| max[i].max(point[i])),
        ]
    })
}

fn assert_close(actual: Vector, expected: Vector) {
    let close = (0..3).all(|i| (actual[i] - expected[i]).abs() < 1e-4);
    assert!(close, "{actual:?} != {expected:?}");
}

/// Volume enclosed by the mesh.
fn volume(mesh: &Mesh) -> f64 {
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

/// Volume of one foot with perfectly round corners.
fn foot_volume() -> f64 {
    // Every section is a 34 mm square grown outwards by its corner radius r,
    // so its area is 34^2 + 4 * 34 * r + PI * r^2. Integrate that over height.
    let integral = |r: f64| 34.0 * 34.0 * r + 68.0 * r * r + PI * r.powi(3) / 3.0;
    let area = |r: f64| 34.0 * 34.0 + 136.0 * r + PI * r * r;
    (integral(1.6) - integral(0.8)) + 1.8 * area(1.6) + (integral(3.75) - integral(1.6))
}

fn assert_volume(actual: f64, expected: f64) {
    // The flat corner segments cut off a little volume.
    assert!(actual < expected);
    assert!(actual > 0.999 * expected, "{actual} is not near {expected}");
}

const fn bin(length: u32, width: u32, height: u32) -> BinOptions {
    BinOptions {
        units: BinUnits {
            length,
            width,
            height,
        },
        stacking_lip: false,
    }
}

const fn bin_with_lip(length: u32, width: u32, height: u32) -> BinOptions {
    BinOptions {
        stacking_lip: true,
        ..bin(length, width, height)
    }
}

/// One square, a single row each way, and grids with feet that touch no wall.
const BINS: [BinOptions; 9] = [
    bin(1, 1, 2),
    bin(1, 1, 3),
    bin(3, 1, 2),
    bin(1, 2, 3),
    bin(2, 2, 2),
    bin(4, 3, 3),
    bin_with_lip(1, 1, 2),
    bin_with_lip(1, 2, 3),
    bin_with_lip(3, 2, 2),
];

#[test]
fn dimensions_match_the_spec() {
    assert_eq!((FOOT_SIZE, FOOT_HEIGHT), (41.5, 4.75));
    assert_eq!((GRID_PITCH, UNIT_HEIGHT, WALL_THICKNESS), (42.0, 7.0, 1.2));
    assert_eq!(BinUnits::MIN, bin(1, 1, 2).units);
    assert_eq!(bin(3, 2, 4).outside_size(), [125.5, 83.5, 28.0]);
    // A 4.4 mm tip, rounded off with a radius of 0.6 mm.
    assert!((STACKING_LIP_HEIGHT - 3.5515).abs() < 1e-4);
    let [length, width, height] = bin_with_lip(3, 2, 4).outside_size();
    assert_eq!((length, width), (125.5, 83.5));
    assert_eq!(height, 28.0 + STACKING_LIP_HEIGHT);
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
    check_size(&foot(), [41.5, 41.5, 4.75]);
}

/// The overall size would not notice a wrong profile, but the volume does.
#[test]
fn foot_has_the_right_volume() {
    assert_volume(volume(&foot()), foot_volume());
}

#[test]
fn bins_are_closed() {
    for units in BINS {
        check_closed(&hollow_bin(units));
    }
}

#[test]
fn bin_normals_face_outwards() {
    for units in BINS {
        check_normals(&hollow_bin(units));
    }
}

#[test]
fn bins_have_the_right_overall_size() {
    for units in BINS {
        check_size(&hollow_bin(units), units.outside_size().map(|x| x as f32));
    }
}

#[test]
fn bins_have_the_right_volume() {
    for options in BINS {
        // The straight part of each side is the outside less two 3.75 mm corners.
        let [x, y, _] = options.outside_size();
        let (x, y) = (x - 7.5, y - 7.5);
        let area = |r: f64| x * y + 2.0 * (x + y) * r + PI * r * r;

        let units = options.units;
        let height = f64::from(units.height) * 7.0;
        let feet = f64::from(units.length * units.width) * foot_volume();
        let body = (height - 4.75) * area(3.75);
        let cavity = (height - 7.0) * area(2.55);
        let lip = if options.stacking_lip {
            lip_volume(area)
        } else {
            0.0
        };
        assert_volume(volume(&hollow_bin(options)), feet + body - cavity + lip);
    }
}

/// What a lip adds to a plain bin, by adding up thin slices. Heights are from
/// the top of the plain bin.
fn lip_volume(area: impl Fn(f64) -> f64) -> f64 {
    // Half the width of the rounded tip at this height.
    let tip = |z: f64| (0.36 - (z - 2.9515_f64).powi(2)).max(0.0).sqrt();
    let outside = |z: f64| match z {
        ..2.9515 => 3.75,
        _ => 3.15 + tip(z),
    };
    let inside = |z: f64| match z {
        ..-1.2 => 1.15 + (-1.2 - z),
        ..0.0 => 1.15,
        ..0.7 => 1.15 + z,
        ..2.5 => 1.85,
        ..3.3757 => 1.85 + (z - 2.5),
        _ => 3.15 - tip(z),
    };
    let slices = 100_000;
    let (bottom, top) = (-2.6, 3.5515);
    let slice = (top - bottom) / f64::from(slices);
    (0..slices)
        .map(|i| {
            let z = bottom + (f64::from(i) + 0.5) * slice;
            // Below the top, the plain bin already has a 1.2 mm wall.
            let already = if z < 0.0 {
                area(3.75) - area(2.55)
            } else {
                0.0
            };
            (area(outside(z)) - area(inside(z)) - already) * slice
        })
        .sum()
}

#[test]
fn bins_have_a_foot_on_every_grid_square() {
    let facets = export(&hollow_bin(bin(3, 2, 2)));
    for x in [-42.0, 0.0, 42.0] {
        for y in [-21.0, 21.0] {
            let under_foot = facets
                .iter()
                .flat_map(|facet| facet.corners)
                .filter(|c| c[2] == 0.0 && (c[0] - x).abs() < 21.0 && (c[1] - y).abs() < 21.0);
            let [min, max] = extents(under_foot);
            assert_close(min, [x - 17.8, y - 17.8, 0.0]);
            assert_close(max, [x + 17.8, y + 17.8, 0.0]);
        }
    }
}

#[test]
fn bins_have_the_right_inside_size() {
    let facets = export(&hollow_bin(bin(2, 1, 3)));
    // The only flat facets at 7 mm are the inside floor.
    let floor = facets
        .iter()
        .filter(|facet| facet.corners.iter().all(|corner| corner[2] == 7.0))
        .flat_map(|facet| facet.corners);
    let [min, max] = extents(floor);
    // 83.5 x 41.5 mm less a 1.2 mm wall on each side, halved.
    assert_close(min, [-40.55, -19.55, 7.0]);
    assert_close(max, [40.55, 19.55, 7.0]);
}

#[test]
#[should_panic(expected = "at least 1x1x2 units")]
fn bins_must_have_space_inside() {
    hollow_bin(bin(1, 1, 1));
}

const fn plate(length: u32, width: u32) -> BaseplateUnits {
    BaseplateUnits { length, width }
}

const PLATES: [BaseplateUnits; 5] = [
    plate(1, 1),
    plate(3, 1),
    plate(1, 2),
    plate(2, 2),
    plate(4, 3),
];

#[test]
fn baseplates_are_closed() {
    for units in PLATES {
        check_closed(&baseplate(units));
    }
}

#[test]
fn baseplate_normals_face_outwards() {
    for units in PLATES {
        check_normals(&baseplate(units));
    }
}

#[test]
fn baseplates_have_the_right_overall_size() {
    assert_eq!(BASEPLATE_HEIGHT, 5.0);
    assert_eq!(plate(3, 2).outside_size(), [126.0, 84.0, 5.0]);
    for units in PLATES {
        check_size(&baseplate(units), units.outside_size().map(|x| x as f32));
    }
}

#[test]
fn baseplates_have_the_right_volume() {
    // As for a foot, a socket's sections are 34 mm squares grown by a radius.
    let integral = |r: f64| 34.0 * 34.0 * r + 68.0 * r * r + PI * r.powi(3) / 3.0;
    let area = |r: f64| 34.0 * 34.0 + 136.0 * r + PI * r * r;
    let socket = 0.35 * area(1.15)
        + (integral(1.85) - integral(1.15))
        + 1.8 * area(1.85)
        + (integral(4.0) - integral(1.85));
    for units in PLATES {
        let [x, y, height] = units.outside_size();
        let outline = x * y - (4.0 - PI) * 4.0 * 4.0;
        let sockets = f64::from(units.length * units.width) * socket;
        let expected = outline * height - sockets;
        let actual = volume(&baseplate(units));
        assert!(
            (actual / expected - 1.0).abs() < 0.001,
            "{actual} is not near {expected}"
        );
    }
}

/// True if no corner of either part, with the bin raised by `lift`, is inside
/// the other.
fn fits(bin: &Mesh, plate: &Mesh, lift: f64) -> bool {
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

#[test]
fn bins_rest_on_the_slopes_of_a_baseplate() {
    let (bin, plate) = (hollow_bin(bin(1, 1, 2)), baseplate(plate(1, 1)));
    assert!(fits(&bin, &plate, 0.01));
    assert!(!fits(&bin, &plate, -0.01));
}

/// The sharp ridge between two sockets is 0.25 mm taller than the space between
/// two feet. That part of it is too thin for most printers to print.
#[test]
fn larger_bins_rest_on_the_ridges_of_a_baseplate() {
    let (bin, plate) = (hollow_bin(bin(2, 2, 2)), baseplate(plate(2, 2)));
    assert!(fits(&bin, &plate, 0.26));
    assert!(!fits(&bin, &plate, 0.24));
}

#[test]
#[should_panic(expected = "at least 1x1 units")]
fn baseplates_must_have_a_socket() {
    baseplate(plate(0, 1));
}

#[test]
fn bins_rest_on_the_slopes_of_a_stacking_lip() {
    for (length, width) in [(1, 1), (2, 2)] {
        let lower = hollow_bin(bin_with_lip(length, width, 2));
        let upper = hollow_bin(bin(length, width, 2));
        // The feet go 0.35 mm below the 14 mm that the lower bin's units add up to.
        assert!(fits(&upper, &lower, 13.66));
        assert!(!fits(&upper, &lower, 13.64));
    }
}
