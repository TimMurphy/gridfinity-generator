//! Checks scoops, as exported.

mod common;

use common::*;
use gridfinity::{
    BinOptions, BinUnits, LabelTab, SMALLEST_SCOOP, Side, TabPosition, hollow_bin, largest_scoop,
};

fn bin([length, width, height]: [u32; 3], stacking_lip: bool, scoop: Option<f64>) -> BinOptions {
    BinOptions {
        units: BinUnits {
            length,
            width,
            height,
        },
        stacking_lip,
        label_tab: None,
        scoop,
        magnet: None,
    }
}

fn check(options: &BinOptions) {
    let mesh = hollow_bin(options);
    check_closed(&mesh);
    check_normals(&mesh);
    check_size(&mesh, options.outside_size().map(|x| x as f32));
}

#[test]
fn scoops_make_a_closed_solid_of_the_same_size() {
    for units in [[1, 1, 2], [2, 1, 3], [1, 2, 7]] {
        for lip in [false, true] {
            for radius in [0.0, 5.0, 99.0] {
                check(&bin(units, lip, Some(radius)));
            }
        }
    }
}

/// Every side and position of tab, with a scoop that comes as near as it can.
fn check_with_tabs(stacking_lip: bool, units: [u32; 3]) {
    for side in Side::ALL {
        for position in TabPosition::ALL {
            let mut options = bin(units, stacking_lip, Some(99.0));
            options.label_tab = Some(LabelTab {
                side,
                position,
                text: None,
            });
            check(&options);
        }
    }
}

#[test]
fn scoops_go_with_every_tab() {
    check_with_tabs(false, [1, 1, 5]);
}

#[test]
fn scoops_go_with_every_tab_and_a_lip() {
    check_with_tabs(true, [1, 1, 5]);
}

#[test]
fn scoops_go_with_every_tab_on_larger_bins() {
    check_with_tabs(true, [2, 3, 2]);
}

#[test]
fn scoops_are_limited_by_the_height() {
    let largest = |height| {
        largest_scoop(BinUnits {
            length: 1,
            width: 1,
            height,
        })
    };
    assert!((largest(2) - 5.8).abs() < 1e-9);
    assert!((largest(3) - 12.8).abs() < 1e-9);
    assert_eq!(largest(4), 19.8);
    assert_eq!(largest(142), 20.0);
    assert!(largest(2) > SMALLEST_SCOOP);
    let volume = |radius| volume(&hollow_bin(&bin([1, 1, 2], true, Some(radius))));
    assert_eq!(volume(99.0), volume(largest(2)));
    assert_eq!(volume(0.0), volume(SMALLEST_SCOOP));
}

#[test]
fn scoops_have_the_right_volume() {
    for radius in [4.0, 12.0] {
        let [plain, scooped] =
            [None, Some(radius)].map(|scoop| volume(&hollow_bin(&bin([3, 2, 4], false, scoop))));
        // Add up thin slices from the front wall to the floor. The corners of the
        // inside have a radius of 2.55 mm.
        let slices = 100_000;
        let step = radius / f64::from(slices);
        let expected: f64 = (0..slices)
            .map(|i| {
                let y = (f64::from(i) + 0.5) * step;
                let height = radius - (radius * radius - (radius - y).powi(2)).sqrt();
                let into_corner = (2.55 - y).max(0.0);
                let corner = 2.55 - (2.55_f64.powi(2) - into_corner.powi(2)).sqrt();
                height * (123.1 - 2.0 * corner) * step
            })
            .sum();
        // The curve is made of straight lines, which are nearer its centre.
        let actual = scooped - plain;
        assert!(
            actual > expected && actual < 1.02 * expected,
            "{actual} {expected}"
        );
    }
}

#[test]
fn nothing_catches_under_the_lip_above_a_scoop() {
    // Faces that look down above the floor, along the straight part of a wall.
    let overhangs = |options: &BinOptions, sign: f32| {
        let facets = export(&hollow_bin(options));
        let is_overhang = |facet: &&Facet| {
            facet.normal[2] < -0.1
                && facet
                    .corners
                    .iter()
                    .all(|c| c[2] > 7.0 && c[1] * sign > 15.0 && c[0].abs() <= 17.0)
        };
        facets.iter().filter(is_overhang).count()
    };
    let options = bin([1, 1, 4], true, Some(8.0));
    assert_eq!(overhangs(&options, -1.0), 0);
    assert!(overhangs(&options, 1.0) > 0);
}

#[test]
fn the_scoop_is_opposite_the_tab() {
    for (side, axis, sign) in [
        (None, 1, -1.0),
        (Some(Side::Back), 1, -1.0),
        (Some(Side::Front), 1, 1.0),
        (Some(Side::Left), 0, 1.0),
        (Some(Side::Right), 0, -1.0),
    ] {
        let mut options = bin([1, 1, 4], false, Some(10.0));
        options.label_tab = side.map(|side| LabelTab {
            side,
            position: TabPosition::Recessed,
            text: None,
        });
        // The flat floor stops 10 mm from the wall.
        let facets = export(&hollow_bin(&options));
        let floor = facets
            .iter()
            .filter(|facet| facet.corners.iter().all(|c| c[2] == 7.0))
            .flat_map(|facet| facet.corners);
        let furthest = floor.map(|c| c[axis] * sign).reduce(f32::max).unwrap();
        assert!((furthest - 9.55).abs() < 1e-4, "{side:?} {furthest}");
    }
}
