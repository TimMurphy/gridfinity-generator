//! Checks solid bins with pockets for items.

mod common;

use std::f64::consts::{PI, TAU};

use common::*;
use gridfinity::{
    BinOptions, BinUnits, FingerScoop, Item, Magnet, Mesh, ShadowBoxOptions, deepest_pocket,
    hollow_bin, shadow_box,
};

fn item(outline: &[[f64; 2]], position: [f64; 2], turn: f64, depth: f64) -> Item {
    Item {
        outline: outline.into(),
        scale: 1.0,
        position,
        turn,
        depth,
        finger_scoop: None,
    }
}

fn rectangle(x: f64, y: f64) -> Vec<[f64; 2]> {
    let (x, y) = (x / 2.0, y / 2.0);
    vec![[-x, -y], [x, -y], [x, y], [-x, y]]
}

/// A made-up shape with bays in it, different for every seed.
fn blob(seed: u32, size: f64) -> Vec<[f64; 2]> {
    let seed = f64::from(seed);
    let point = |i: u32| {
        let angle = TAU * f64::from(i) / 90.0;
        let wave = (3.0 * angle + seed).sin() * 0.3 + (7.0 * angle + seed * seed).sin() * 0.2;
        let radius = size * (1.0 + wave);
        [radius * angle.cos(), radius * angle.sin() * 0.6]
    };
    (0..90).map(point).collect()
}

fn options(
    [length, width, height]: [u32; 3],
    stacking_lip: bool,
    items: Vec<Item>,
) -> ShadowBoxOptions {
    ShadowBoxOptions {
        units: BinUnits {
            length,
            width,
            height,
        },
        stacking_lip,
        magnet: None,
        clearance: 0.0,
        items,
    }
}

fn check(options: &ShadowBoxOptions) -> Mesh {
    let mesh = shadow_box(options);
    check_closed(&mesh);
    check_size(&mesh, options.outside_size().map(|x| x as f32));
    mesh
}

/// Volume of the pockets.
fn cut_out(options: &ShadowBoxOptions) -> f64 {
    let solid = ShadowBoxOptions {
        items: Vec::new(),
        ..options.clone()
    };
    volume(&shadow_box(&solid)) - volume(&check(options))
}

fn assert_near(actual: f64, expected: f64, tolerance: f64) {
    let near = (actual - expected).abs() <= tolerance;
    assert!(near, "{actual} is not near {expected}");
}

#[test]
fn a_box_without_items_is_solid_up_to_just_below_the_rim() {
    for lip in [false, true] {
        let options = options([2, 1, 3], lip, Vec::new());
        let mesh = check(&options);
        check_normals(&mesh);
        let hollow = volume(&hollow_bin(&BinOptions { ..options.bin() }));
        // The inside of a hollow bin has corners with a 2.55 mm radius.
        let area = 83.5 * 41.5 - 2.4 * (83.5 + 41.5 - 2.4) - (4.0 - PI) * 2.55 * 2.55;
        let space = area * (21.0 - 1.2 - 7.0);
        // The slope under a lip takes up some of the same space.
        let slope = if lip {
            1.4 * 1.4 / 2.0 * 2.0 * (81.1 + 39.1)
        } else {
            0.0
        };
        assert_near(volume(&mesh) - hollow, space - slope, 10.0);
    }
}

#[test]
fn a_pocket_takes_out_the_shape_of_the_item() {
    for lip in [false, true] {
        for turn in [0.0, 30.0, 90.0, 200.0] {
            let item = item(&rectangle(30.0, 10.0), [1.0, -2.0], turn, 5.0);
            let options = options([1, 1, 3], lip, vec![item]);
            check_normals(&check(&options));
            assert!(options.fits(&options.items[0]));
            assert_near(cut_out(&options), 30.0 * 10.0 * 5.0, 1.0);
        }
    }
}

#[test]
fn items_are_not_mirrored() {
    // A triangle with its point at positive X and its square corner at the front.
    let outline = [[-10.0, -5.0], [10.0, -5.0], [-10.0, 5.0]];
    let options = options(
        [1, 1, 3],
        false,
        vec![item(&outline, [0.0, 0.0], 90.0, 5.0)],
    );
    let floor = export(&shadow_box(&options));
    let floor = floor.iter().filter(|facet| {
        let level = facet.corners.iter().all(|c| (c[2] - 14.8).abs() < 1e-4);
        level && facet.normal[2] > 0.9
    });
    let mut corners: Vec<_> = floor.flat_map(|f| f.corners).collect();
    corners.sort_by(|a, b| a.partial_cmp(b).unwrap());
    corners.dedup();
    let expected = [[-5.0, -10.0, 14.8], [5.0, -10.0, 14.8], [5.0, 10.0, 14.8]];
    assert_eq!(corners.len(), 3);
    for (actual, expected) in corners.into_iter().zip(expected) {
        assert_close(actual, expected);
    }
}

#[test]
fn clearance_and_scale_change_the_pocket() {
    let mut options = options(
        [1, 1, 3],
        true,
        vec![item(&rectangle(20.0, 10.0), [0.0; 2], 15.0, 4.0)],
    );
    options.clearance = 1.0;
    // The corners are rounded.
    let expected = (20.0 * 10.0 + 2.0 * 30.0 + PI) * 4.0;
    assert_near(cut_out(&options), expected, 2.0);
    options.clearance = 0.0;
    options.items[0].scale = 1.5;
    assert_near(cut_out(&options), 1.5 * 1.5 * 800.0, 2.0);
}

#[test]
fn a_finger_scoop_curves_up_on_all_sides() {
    for turn in [0.0, 33.0, 90.0] {
        let mut item = item(&rectangle(60.0, 6.0), [1.0, 2.0], turn, 5.0);
        let plain = cut_out(&options([2, 2, 3], true, vec![item.clone()]));
        let scoop = item.scoop_across(20.0, 10.0);
        assert_near(scoop.length, 26.0, 1e-9);
        assert_near(scoop.turn, turn + 90.0, 1e-9);
        item.finger_scoop = Some(scoop);
        let options = options([2, 2, 3], true, vec![item]);
        let mesh = check(&options);
        check_normals(&mesh);
        // The item covers the middle. Each round end is half of a bowl.
        assert_near(
            cut_out(&options) - plain,
            PI * 100.0 * 5.0 / 2.0,
            0.02 * 785.0,
        );
        // It only has sides where it meets the pocket, which has none that slope.
        let slopes = export(&mesh)
            .iter()
            .filter(|f| f.corners.iter().all(|c| c[2] > 14.0))
            .filter(|f| (0.1..0.99).contains(&f.normal[2]))
            .count();
        assert!(slopes > 100, "{slopes}");
    }
}

#[test]
fn a_long_finger_scoop_has_no_steps_at_its_edge() {
    let mut item = item(&rectangle(60.0, 6.0), [0.0; 2], 0.0, 5.0);
    let plain = cut_out(&options([2, 2, 3], false, vec![item.clone()]));
    item.finger_scoop = Some(FingerScoop {
        length: 60.0,
        ..item.scoop_across(20.0, 10.0)
    });
    let options = options([2, 2, 3], false, vec![item]);
    let mesh = check(&options);
    // Two half bowls, and the straight part beside the item.
    let expected = (PI * 100.0 / 2.0 + 34.0 * 20.0 * 2.0 / 3.0) * 5.0;
    assert_near(cut_out(&options) - plain, expected, 0.01 * expected);
    // The only upright sides near it are those of the item.
    for facet in export(&mesh) {
        let is_near = |c: &[f32; 3]| c[2] > 14.0 && c[0].abs() < 29.0 && c[1].abs() < 38.0;
        if facet.normal[2].abs() < 0.01 && facet.corners.iter().all(is_near) {
            let on_side = facet
                .corners
                .iter()
                .all(|c| (c[1].abs() - 3.0).abs() < 0.01);
            assert!(on_side, "{:?}", facet.corners);
        }
    }
}

#[test]
fn finger_scoops_can_be_narrow_or_wide() {
    let bar = item(&rectangle(60.0, 6.0), [0.0; 2], 0.0, 5.0);
    let plain = cut_out(&options([2, 2, 3], false, vec![bar.clone()]));
    for width in [5.0, 12.0, 50.0] {
        let mut item = bar.clone();
        item.finger_scoop = Some(FingerScoop {
            length: width + 6.0,
            width,
            ..item.scoop_across(20.0, 10.0)
        });
        let options = options([2, 2, 3], false, vec![item]);
        let expected = PI * width * width / 4.0 * 5.0 / 2.0;
        assert_near(cut_out(&options) - plain, expected, 0.02 * expected);
    }
}

#[test]
fn a_finger_scoop_follows_the_item_but_keeps_its_direction() {
    let mut item = item(&rectangle(60.0, 6.0), [0.0; 2], 0.0, 5.0);
    item.finger_scoop = Some(FingerScoop {
        position: [20.0, 0.0],
        turn: 90.0,
        length: 40.0,
        width: 20.0,
    });
    let size = |item: &Item| {
        let outline = item.scoop_outline().unwrap();
        [0, 1].map(|axis| {
            let values = outline.iter().map(|p| p[axis]);
            values.clone().fold(f64::MIN, f64::max) - values.fold(f64::MAX, f64::min)
        })
    };
    for turn in [0.0, 90.0, 180.0] {
        item.turn = turn;
        item.position = [3.0, 4.0];
        let [x, y] = item.scoop_position().unwrap();
        let (sin, cos) = f64::to_radians(turn).sin_cos();
        assert_near(x, 3.0 + 20.0 * cos, 1e-9);
        assert_near(y, 4.0 + 20.0 * sin, 1e-9);
        assert_near(size(&item)[0], 20.0, 1e-9);
        assert_near(size(&item)[1], 40.0, 1e-9);
    }
    item.scale = 0.5;
    item.turn = 0.0;
    assert_near(item.scoop_position().unwrap()[0], 13.0, 1e-9);
    assert_near(size(&item)[1], 40.0, 1e-9);
}

#[test]
fn a_finger_scoop_meets_a_shallower_pocket() {
    // The far pocket covers one whole end of the scoop, and is half as deep.
    let mut deep = item(&rectangle(60.0, 6.0), [0.0; 2], 0.0, 8.0);
    deep.finger_scoop = Some(deep.scoop_across(20.0, 10.0));
    let shallow = item(&rectangle(40.0, 14.0), [0.0, 10.0], 0.0, 4.0);
    let both = options([2, 2, 3], false, vec![deep.clone(), shallow]);
    let one = options([2, 2, 3], false, vec![deep]);
    check_normals(&check(&both));
    // Where half a bowl is less than 4 mm deep, the pocket makes it 4 mm deep.
    let bowl_below = PI * 50.0 / 2.0 * 4.0 / 2.0;
    let expected = 40.0 * 14.0 * 4.0 - (PI * 100.0 * 8.0 / 4.0 - bowl_below);
    assert_near(cut_out(&both) - cut_out(&one), expected, 12.0);
}

#[test]
fn overlapping_pockets_keep_their_own_depths() {
    let cross = |a: f64, b: f64| {
        let items = vec![
            item(&rectangle(30.0, 10.0), [0.0; 2], 0.0, a),
            item(&rectangle(30.0, 10.0), [0.0; 2], 90.0, b),
        ];
        cut_out(&options([1, 1, 3], true, items))
    };
    assert_near(cross(4.0, 4.0), 500.0 * 4.0, 0.5);
    assert_near(cross(4.0, 9.0), 200.0 * 4.0 + 300.0 * 9.0, 0.5);
    // Sides that line up exactly.
    let items = vec![
        item(&rectangle(20.0, 10.0), [0.0; 2], 0.0, 3.0),
        item(&rectangle(10.0, 10.0), [5.0, 0.0], 0.0, 6.0),
        item(&rectangle(10.0, 5.0), [5.0, 2.5], 0.0, 9.0),
    ];
    let options = options([1, 1, 3], true, items);
    check_normals(&check(&options));
    assert_near(cut_out(&options), 600.0 + 300.0 + 150.0, 0.5);
}

#[test]
fn pockets_that_touch_at_a_corner_are_joined() {
    for depths in [[3.0, 3.0], [3.0, 6.0]] {
        let items = vec![
            item(&rectangle(10.0, 10.0), [-5.0, -5.0], 0.0, depths[0]),
            item(&rectangle(10.0, 10.0), [5.0, 5.0], 0.0, depths[1]),
        ];
        check(&options([1, 1, 3], true, items));
    }
}

#[test]
fn pockets_stay_in_the_bin() {
    for lip in [false, true] {
        let outline = rectangle(500.0, 10.0);
        let mut options = options([2, 1, 2], lip, vec![item(&outline, [0.0; 2], 20.0, 99.0)]);
        options.magnet = Some(Magnet::STANDARD);
        assert!(!options.fits(&options.items[0]));
        let mesh = check(&options);
        check_normals(&mesh);
        assert_eq!(deepest_pocket(options.units), 5.8);
        // The deepest pocket leaves the first height unit solid.
        let lowest = export(&mesh)
            .iter()
            .filter(|facet| facet.normal[2] > 0.9)
            .map(|facet| facet.corners[0][2])
            .fold(f32::MAX, f32::min);
        assert!((lowest - 7.0).abs() < 1e-4);
    }
}

#[test]
fn long_pockets_can_cross_in_the_largest_box() {
    let long = rectangle(800.0, 20.0);
    for turn in [0.0, 10.0] {
        let items = [turn, turn + 90.0].map(|turn| item(&long, [3.0, 5.0], turn, 10.0));
        let options = options([23, 23, 3], false, items.into());
        let expected = (2.0 * 800.0 * 20.0 - 20.0 * 20.0) * 10.0;
        assert_near(cut_out(&options), expected, 0.001 * expected);
    }
}

#[test]
fn the_direction_of_an_outline_does_not_matter() {
    let mut outline = rectangle(20.0, 10.0);
    let mut volumes = [0.0; 2];
    for volume in &mut volumes {
        let mut options = options([1, 1, 3], false, vec![item(&outline, [0.0; 2], 0.0, 5.0)]);
        options.clearance = 0.5;
        *volume = cut_out(&options);
        outline.reverse();
    }
    assert!(volumes[0] > 1100.0);
    assert_near(volumes[1], volumes[0], 1.0);
}

#[test]
fn many_different_pockets_are_closed() {
    for seed in 0..40 {
        let count = 1 + seed % 5;
        let items = (0..count).map(|i| {
            let n = f64::from(seed * 7 + i * 13);
            let mut item = item(
                &blob(seed + i, 12.0),
                [(n * 1.7).sin() * 30.0, (n * 2.3).cos() * 14.0],
                n * 31.0,
                2.0 + f64::from((seed + i) % 4) * 3.0,
            );
            item.finger_scoop = (i % 2 == 0).then_some(FingerScoop {
                position: [n % 9.0, n % 5.0],
                turn: n * 47.0,
                length: 15.0 + n % 30.0,
                width: 5.0 + n % 21.0,
            });
            item
        });
        let mut options = options([2, 1, 3], seed % 2 == 0, items.collect());
        options.clearance = f64::from(seed % 3) * 0.4;
        check(&options);
    }
}
