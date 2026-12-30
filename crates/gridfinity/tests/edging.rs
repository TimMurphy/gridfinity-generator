//! Checks baseplates with edging, and how they fit in drawers.

mod common;

use common::*;
use gridfinity::{
    BaseplateOptions, BaseplateUnits, BinOptions, BinUnits, Drawer, Edging, LengthEdging, Magnet,
    Screw, WidthEdging, baseplate, hollow_bin,
};

const SIZES: [(u32, u32); 4] = [(1, 1), (3, 1), (1, 2), (3, 2)];

const fn edging([left, right, front, back]: [f64; 4]) -> Edging {
    Edging {
        left,
        right,
        front,
        back,
    }
}

/// Every choice of sides, with widths that are all different.
fn edgings() -> impl Iterator<Item = Edging> {
    (0..16).map(|sides| {
        let widths = [(1, 0.05), (2, 12.5), (4, 2.0), (8, 41.99)];
        edging(widths.map(|(side, width)| if sides & side == 0 { 0.0 } else { width }))
    })
}

const fn plate((length, width): (u32, u32), edging: Edging) -> BaseplateOptions {
    BaseplateOptions {
        units: BaseplateUnits { length, width },
        edging,
        magnet: None,
        screw: None,
    }
}

const MOST: BaseplateUnits = BaseplateUnits {
    length: 23,
    width: 23,
};

/// A drawer with 1 mm to spare and edging on all sides.
const fn drawer(length: f64, width: f64) -> Drawer {
    Drawer {
        length,
        width,
        space: 1.0,
        length_edging: LengthEdging::Both,
        width_edging: WidthEdging::Both,
    }
}

#[test]
fn baseplates_with_edging_are_closed_solids_of_the_right_size() {
    for size in SIZES {
        let plain = plate(size, Edging::NONE);
        let [plain_x, plain_y, height] = plain.outside_size();
        let plain_volume = volume(&baseplate(&plain));
        for edging in edgings() {
            let options = plate(size, edging);
            let mesh = baseplate(&options);
            check_closed(&mesh);
            check_normals(&mesh);
            let [x, y, z] = options.outside_size();
            assert_eq!(x, edging.left + plain_x + edging.right);
            assert_eq!(y, edging.front + plain_y + edging.back);
            assert_eq!(z, height);
            check_size(&mesh, [x, y, z].map(|v| v as f32));
            // The corners are rounded in the same way, so only the strips differ.
            let expected = plain_volume + (x * y - plain_x * plain_y) * height;
            let actual = volume(&mesh);
            assert!(
                (actual / expected - 1.0).abs() < 1e-5,
                "{actual} {expected}"
            );
        }
    }
}

#[test]
fn edging_goes_with_magnet_and_screw_holes() {
    let edging = edging([0.0, 3.0, 20.0, 1.5]);
    for (magnet, screw) in [
        (Some(Magnet::STANDARD), None),
        (None, Some(Screw::STANDARD)),
        (Some(Magnet::STANDARD), Some(Screw::STANDARD)),
    ] {
        let with = |edging| BaseplateOptions {
            magnet,
            screw,
            ..plate((3, 2), edging)
        };
        let (plain, options) = (with(Edging::NONE), with(edging));
        let mesh = baseplate(&options);
        check_closed(&mesh);
        check_normals(&mesh);
        let ([x, y, z], [plain_x, plain_y, _]) = (options.outside_size(), plain.outside_size());
        check_size(&mesh, [x, y, z].map(|v| v as f32));
        let expected = volume(&baseplate(&plain)) + (x * y - plain_x * plain_y) * z;
        assert!((volume(&mesh) / expected - 1.0).abs() < 1e-5);
    }
}

#[test]
fn bins_fit_beside_the_edging() {
    let mut bin = hollow_bin(&BinOptions {
        units: BinUnits {
            length: 1,
            width: 1,
            height: 2,
        },
        stacking_lip: false,
        label_tab: None,
        scoop: None,
        magnet: None,
    });
    let plate = baseplate(&plate((1, 1), edging([30.0, 0.0, 0.0, 10.0])));
    // The socket is right of the middle and in front of it.
    for [x, y, _] in &mut bin.vertices {
        *x += 15.0;
        *y -= 5.0;
    }
    assert!(fits(&bin, &plate, 0.01));
    assert!(!fits(&bin, &plate, -0.01));
}

#[test]
fn a_drawer_is_filled_with_units_and_edging() {
    let (units, all) = drawer(200.0, 150.0).fill(MOST);
    assert_eq!((units.length, units.width), (4, 3));
    assert_eq!(all, edging([15.5, 15.5, 11.5, 11.5]));
    assert_eq!(
        plate((4, 3), all).outside_size(),
        [199.0, 149.0, plate((4, 3), all).outside_size()[2]]
    );

    let one_side = |length_edging, width_edging| {
        let drawer = Drawer {
            length_edging,
            width_edging,
            ..drawer(200.0, 150.0)
        };
        drawer.fill(MOST).1
    };
    assert_eq!(
        one_side(LengthEdging::Left, WidthEdging::Back),
        edging([31.0, 0.0, 0.0, 23.0])
    );
    assert_eq!(
        one_side(LengthEdging::Right, WidthEdging::Front),
        edging([0.0, 31.0, 23.0, 0.0])
    );
}

#[test]
fn an_exact_fit_needs_no_edging() {
    // 43.3 - 1.3 is a little less than 42 for a computer.
    let exact = Drawer {
        space: 1.3,
        ..drawer(43.3, 85.3)
    };
    let (units, edging) = exact.fill(MOST);
    assert_eq!((units.length, units.width), (1, 2));
    assert_eq!(edging, Edging::NONE);
}

#[test]
fn drawers_can_be_too_small_or_too_large() {
    let small = drawer(42.9, 200.0);
    assert_eq!(small.units().length, 0);
    let (units, all) = small.fill(MOST);
    assert_eq!((units.length, units.width), (1, 4));
    assert_eq!(all, edging([0.0, 0.0, 15.5, 15.5]));
    assert_eq!(drawer(0.5, 43.0).units().length, 0);

    // One more than the most units is where the edging stops.
    let (units, all) = drawer(1008.0, 1009.0).fill(MOST);
    assert_eq!((units.length, units.width), (23, 23));
    assert_eq!(all, edging([20.5, 20.5, 0.0, 0.0]));
    assert_eq!(drawer(1008.0, 1009.0).units().width, 24);
}

#[test]
#[should_panic(expected = "edging cannot be less than zero")]
fn edging_must_not_be_negative() {
    baseplate(&plate((1, 1), edging([0.0, -1.0, 0.0, 0.0])));
}
