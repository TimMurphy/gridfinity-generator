//! Checks baseplates with holes for screws.

mod common;

use std::f64::consts::TAU;

use common::*;
use gridfinity::{
    BaseplateOptions, BaseplateUnits, BinOptions, BinUnits, Edging, Magnet, Screw, baseplate,
    hollow_bin,
};

const SIZES: [(u32, u32); 4] = [(1, 1), (1, 2), (2, 2), (4, 3)];

const fn screw(diameter: f64, head_diameter: f64) -> Screw {
    Screw {
        diameter,
        head_diameter,
    }
}

/// The usual size, and the extremes of the holes, floor and openings.
const SCREWS: [Screw; 5] = [
    Screw::STANDARD,
    screw(2.0, 3.0),
    screw(2.0, 12.0),
    screw(5.0, 6.0),
    screw(5.0, 12.0),
];

fn magnets() -> [Option<Magnet>; 4] {
    let magnet = |diameter, thickness| {
        Some(Magnet {
            diameter,
            thickness,
        })
    };
    [
        None,
        Some(Magnet::STANDARD),
        magnet(2.0, 5.0),
        magnet(8.0, 0.5),
    ]
}

fn plate(
    (length, width): (u32, u32),
    magnet: Option<Magnet>,
    screw: Option<Screw>,
) -> BaseplateOptions {
    BaseplateOptions {
        units: BaseplateUnits { length, width },
        edging: Edging::NONE,
        magnet,
        screw,
    }
}

fn assert_near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 0.01, "{actual} {expected}");
}

#[test]
fn dimensions_match_the_spec() {
    let standard = Screw::STANDARD;
    assert_eq!((standard.diameter, standard.head_diameter), (3.0, 6.0));
    assert_eq!(standard.hole_diameter(), 3.4);
    assert_eq!(standard.countersink_diameter(), 6.5);
    assert_near(standard.countersink_depth(), 1.55);
    let height = |magnet, screw| plate((3, 2), magnet, screw).outside_size()[2];
    assert_near(height(None, Some(standard)), 7.55);
    assert_near(height(Some(Magnet::STANDARD), Some(standard)), 8.4);
    assert_near(
        height(Some(Magnet::STANDARD), Some(screw(2.0, 12.0))),
        11.05,
    );
}

#[test]
fn screws_stay_within_the_limits() {
    let largest = screw(99.0, 99.0);
    assert_eq!(largest.hole_diameter(), 5.4);
    assert_eq!(largest.countersink_diameter(), 12.5);
    let smallest = screw(0.0, 0.0);
    assert_eq!(smallest.hole_diameter(), 2.4);
    assert_eq!(smallest.countersink_diameter(), 3.5);
}

/// Area of a circle with 32 flat sides.
fn circle(diameter: f64) -> f64 {
    4.0 * diameter * diameter * (TAU / 32.0).sin()
}

/// Area of the openings in one grid square.
fn openings(magnet: Option<Magnet>, screw: Screw) -> f64 {
    let bar = screw.countersink_diameter() / 2.0 + 2.0;
    let Some(magnet) = magnet else {
        return 4.0 * 16.25 * (16.25 - bar);
    };
    let radius = magnet.hole_diameter() / 2.0;
    let (near, far) = (11.0 - radius, 13.0 + radius);
    // The arms to the sides are left out if they would be too narrow.
    let arms = if near - bar < 1.0 {
        0.0
    } else {
        (far - near) * (near - bar)
    };
    4.0 * (near * (far - bar) + arms)
}

#[test]
fn baseplates_with_screw_holes_are_closed_solids() {
    for size in SIZES {
        let plain = volume(&baseplate(&plate(size, None, None)));
        for magnet in magnets() {
            for screw in SCREWS {
                let options = plate(size, magnet, Some(screw));
                let mesh = baseplate(&options);
                check_closed(&mesh);
                // Slow for large parts, and every square is alike.
                if size.0 * size.1 <= 2 || (magnet, screw) == (None, Screw::STANDARD) {
                    check_normals(&mesh);
                }
                let [x, y, height] = options.outside_size();
                check_size(&mesh, [x, y, height].map(|x| x as f32));

                let thickness = height - 5.0;
                let depth = screw.countersink_depth();
                let (top, neck) = (screw.countersink_diameter(), screw.hole_diameter());
                let cone = depth * (circle(top) + circle(neck) + circle((top * neck).sqrt())) / 3.0;
                let hole = cone + (thickness - depth) * circle(neck);
                let magnet_holes = magnet.map_or(0.0, |magnet| {
                    4.0 * circle(magnet.hole_diameter()) * magnet.hole_depth()
                });
                let corners = 64.0 - 512.0 * (TAU / 64.0).sin();
                let squares = f64::from(size.0 * size.1);
                let floor = (x * y - corners) * thickness
                    - squares * (openings(magnet, screw) * thickness + hole + magnet_holes);
                assert_near(volume(&mesh), plain + floor);
            }
        }
    }
}

#[test]
fn screw_holes_are_in_the_middle_of_every_square() {
    let facets = export(&baseplate(&plate((2, 1), None, Some(Screw::STANDARD))));
    for x in [-21.0, 21.0] {
        // The top of the hole is at the floor of the socket, and the narrow part
        // goes from 1 mm up to the bottom.
        for (z, radius) in [(2.55, 3.25), (1.0, 1.7), (0.0, 1.7)] {
            let ring = facets
                .iter()
                .flat_map(|facet| facet.corners)
                .filter(|c| (c[2] - z).abs() < 1e-5 && (c[0] - x).hypot(c[1]) < 4.0);
            let [min, max] = extents(ring);
            assert_close(min, [x - radius, -radius, z]);
            assert_close(max, [x + radius, radius, z]);
        }
    }
}

#[test]
fn bins_rest_on_the_slopes_of_a_baseplate_with_screw_holes() {
    let bin = hollow_bin(&BinOptions {
        units: BinUnits::MIN,
        stacking_lip: false,
        label_tab: None,
        scoop: None,
        magnet: None,
    });
    let plate = baseplate(&plate((1, 1), None, Some(Screw::STANDARD)));
    assert!(fits(&bin, &plate, 2.56));
    assert!(!fits(&bin, &plate, 2.54));
}
