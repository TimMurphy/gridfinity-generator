//! Checks bins and baseplates with holes for magnets.

mod common;

use std::collections::HashMap;
use std::f64::consts::TAU;

use common::*;
use gridfinity::{
    BaseplateOptions, BaseplateUnits, BinOptions, BinUnits, Edging, LabelTab, MAGNET_HOLE_OFFSET,
    Magnet, Mesh, Side, TabPosition, baseplate, hollow_bin,
};

const SIZES: [(u32, u32); 5] = [(1, 1), (3, 1), (1, 2), (2, 2), (4, 3)];

const fn magnet(diameter: f64, thickness: f64) -> Magnet {
    Magnet {
        diameter,
        thickness,
    }
}

/// The usual size, and the smallest and largest holes there are.
const MAGNETS: [Magnet; 5] = [
    Magnet::STANDARD,
    magnet(2.0, 0.5),
    magnet(2.0, 5.0),
    magnet(8.0, 0.5),
    magnet(8.0, 5.0),
];

fn bin((length, width): (u32, u32), magnet: Option<Magnet>) -> BinOptions {
    BinOptions {
        units: BinUnits {
            length,
            width,
            height: 2,
        },
        stacking_lip: true,
        label_tab: None,
        scoop: None,
        magnet,
    }
}

fn plate((length, width): (u32, u32), magnet: Option<Magnet>) -> BaseplateOptions {
    BaseplateOptions {
        units: BaseplateUnits { length, width },
        edging: Edging::NONE,
        magnet,
        screw: None,
    }
}

/// Volume of the holes in one grid square, with 32 flat sides each.
fn holes(magnet: Magnet) -> f64 {
    let radius = magnet.hole_diameter() / 2.0;
    4.0 * 16.0 * radius * radius * (TAU / 32.0).sin() * magnet.hole_depth()
}

/// This check is slow for large parts. Every square is alike, so one magnet is
/// enough for those.
fn checks_normals((length, width): (u32, u32), magnet: Magnet) -> bool {
    length * width <= 2 || magnet == Magnet::STANDARD
}

fn assert_near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 0.01, "{actual} {expected}");
}

#[test]
fn dimensions_match_the_spec() {
    let standard = Magnet::STANDARD;
    assert_eq!((standard.diameter, standard.thickness), (6.0, 2.0));
    assert_eq!(
        (standard.hole_diameter(), standard.hole_depth()),
        (6.5, 2.4)
    );
    assert_eq!(MAGNET_HOLE_OFFSET, 13.0);
    let size = |magnet| plate((3, 2), magnet).outside_size();
    assert_eq!(size(None), [126.0, 84.0, 5.0]);
    assert_eq!(size(Some(standard)), [126.0, 84.0, 8.4]);
    assert_eq!(size(Some(magnet(8.0, 3.0))), [126.0, 84.0, 9.4]);
    let size = |magnet| bin((3, 2), magnet).outside_size();
    assert_eq!(size(Some(standard)), size(None));
}

#[test]
fn magnets_stay_within_the_limits() {
    assert_eq!(magnet(99.0, 99.0).hole_diameter(), 8.5);
    assert_eq!(magnet(99.0, 99.0).hole_depth(), 5.4);
    assert_eq!(magnet(0.0, -1.0).hole_diameter(), 2.5);
    assert_eq!(magnet(0.0, -1.0).hole_depth(), 0.9);
}

#[test]
fn bins_with_magnet_holes_are_closed_solids() {
    for size in SIZES {
        let plain = volume(&hollow_bin(&bin(size, None)));
        for magnet in MAGNETS {
            let options = bin(size, Some(magnet));
            let mesh = hollow_bin(&options);
            check_closed(&mesh);
            if checks_normals(size, magnet) {
                check_normals(&mesh);
            }
            check_size(&mesh, options.outside_size().map(|x| x as f32));
            let squares = f64::from(size.0 * size.1);
            assert_near(volume(&mesh), plain - squares * holes(magnet));
        }
    }
}

#[test]
fn magnet_holes_go_with_a_tab_and_a_scoop() {
    let options = |magnet| BinOptions {
        label_tab: Some(LabelTab {
            side: Side::Left,
            position: TabPosition::Recessed,
            text: None,
        }),
        scoop: Some(5.0),
        ..bin((2, 1), magnet)
    };
    let mesh = hollow_bin(&options(Some(Magnet::STANDARD)));
    check_closed(&mesh);
    check_normals(&mesh);
    let plain = volume(&hollow_bin(&options(None)));
    assert_near(volume(&mesh), plain - 2.0 * holes(Magnet::STANDARD));
}

#[test]
fn baseplates_with_magnet_holes_are_closed_solids() {
    for size in SIZES {
        let plain = volume(&baseplate(&plate(size, None)));
        for magnet in MAGNETS {
            let options = plate(size, Some(magnet));
            let mesh = baseplate(&options);
            check_closed(&mesh);
            if checks_normals(size, magnet) {
                check_normals(&mesh);
            }
            let [x, y, height] = options.outside_size();
            check_size(&mesh, [x, y, height].map(|x| x as f32));

            // A plain baseplate on a floor. The corners of the floor have a 4 mm
            // radius, in 16 flat segments each.
            let corners = 64.0 - 512.0 * (TAU / 64.0).sin();
            let radius = magnet.hole_diameter() / 2.0;
            let (near, far) = (11.0 - radius, 13.0 + radius);
            let cross = 4.0 * (2.0 * near * far - near * near);
            let squares = f64::from(size.0 * size.1);
            let floor = (x * y - corners - squares * cross) * (height - 5.0);
            assert_near(volume(&mesh), plain + floor - squares * holes(magnet));
        }
    }
}

/// The middle of the end of every hole, where 32 triangles meet.
fn hole_centres(mesh: &Mesh, z: f32) -> Vec<[f32; 2]> {
    let mut uses = HashMap::new();
    for corner in export(mesh).iter().flat_map(|facet| facet.corners) {
        if (corner[2] - z).abs() < 1e-5 {
            let key = [corner[0], corner[1]].map(|v| (v * 1000.0).round() as i32);
            *uses.entry(key).or_insert(0) += 1;
        }
    }
    let ends = uses.into_iter().filter(|&(_, count)| count == 32);
    let mut centres: Vec<_> = ends.map(|(centre, _)| centre).collect();
    centres.sort();
    centres
        .into_iter()
        .map(|centre| centre.map(|v| v as f32 / 1000.0))
        .collect()
}

#[test]
fn magnets_in_a_bin_meet_those_in_a_baseplate() {
    let magnet = Some(Magnet::STANDARD);
    // The bin's holes end 2.4 mm up, and the baseplate's 1 mm up.
    let in_bin = hole_centres(&hollow_bin(&bin((2, 1), magnet)), 2.4);
    let in_plate = hole_centres(&baseplate(&plate((2, 1), magnet)), 1.0);
    let expected: Vec<_> = [-34.0, -8.0, 8.0, 34.0]
        .into_iter()
        .flat_map(|x| [[x, -13.0], [x, 13.0]])
        .collect();
    assert_eq!(in_bin, expected);
    assert_eq!(in_plate, expected);
}

#[test]
fn bins_rest_on_the_slopes_of_a_baseplate_with_magnet_holes() {
    let magnet = Some(Magnet::STANDARD);
    let bin = hollow_bin(&bin((1, 1), magnet));
    let plate = baseplate(&plate((1, 1), magnet));
    assert!(fits(&bin, &plate, 3.41));
    assert!(!fits(&bin, &plate, 3.39));
}
