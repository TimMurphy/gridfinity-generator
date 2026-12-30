//! Checks hollow bins and shadow boxes that are cut into pieces for the print bed.

mod common;

use std::f64::consts::TAU;

use common::*;
use gridfinity::{
    Bed, BinOptions, BinUnits, FingerScoop, Font, Item, LabelTab, Magnet, Mesh, ShadowBoxOptions,
    Side, Split, TabPosition, TabText, TextStyle, hollow_bin, hollow_bin_parts, shadow_box,
    split_bin,
};

const fn units(length: u32, width: u32, height: u32) -> BinUnits {
    BinUnits {
        length,
        width,
        height,
    }
}

const fn bed(length: f64, width: f64) -> Bed {
    Bed { length, width }
}

fn plain(units: BinUnits, stacking_lip: bool) -> BinOptions {
    BinOptions {
        units,
        stacking_lip,
        label_tab: None,
        scoop: None,
        magnet: None,
    }
}

fn split(columns: &[u32], rows: &[u32]) -> Split {
    Split {
        columns: columns.to_vec(),
        rows: rows.to_vec(),
        turned: false,
    }
}

/// Checks that the pieces are closed, add up to the whole and are as far apart as they
/// should be.
fn check_pieces(whole: &Mesh, size: [f64; 3], split: &Split) -> Vec<Mesh> {
    let pieces = split_bin(whole, split);
    assert_eq!(pieces.len(), split.count());
    for piece in &pieces {
        check_closed(piece);
    }
    let (whole, total) = (volume(whole), pieces.iter().map(volume).sum::<f64>());
    assert!((total / whole - 1.0).abs() < 1e-5, "{total} {whole}");
    let joined = Mesh::joined(&pieces);
    check_size(&joined, split.outside_size(size).map(|v| v as f32));
    pieces
}

fn size(mesh: &Mesh) -> [f64; 2] {
    let [min, max] = extents(export(mesh).iter().flat_map(|facet| facet.corners));
    [0, 1].map(|i| f64::from(max[i] - min[i]))
}

#[test]
fn pieces_of_a_bin_are_closed_solids_that_add_up_to_it() {
    for (columns, rows) in [
        (&[1, 1][..], &[1][..]),
        (&[2], &[1, 2]),
        (&[2, 1, 1], &[2, 1]),
    ] {
        let units = units(columns.iter().sum(), rows.iter().sum(), 3);
        for lip in [false, true] {
            for (scoop, magnet) in [(None, None), (Some(10.0), Some(Magnet::STANDARD))] {
                let options = BinOptions {
                    scoop,
                    magnet,
                    ..plain(units, lip)
                };
                let split = split(columns, rows);
                let bin = hollow_bin(&options);
                for piece in check_pieces(&bin, options.outside_size(), &split) {
                    check_normals(&piece);
                }
            }
        }
    }
}

#[test]
fn labels_are_cut_with_the_bin() {
    let font = Font::new(epaint_default_fonts::UBUNTU_LIGHT.to_vec(), 0).unwrap();
    for side in Side::ALL {
        for position in [
            TabPosition::Recessed,
            TabPosition::TopAligned,
            TabPosition::BottomAligned,
        ] {
            for style in [TextStyle::Raised, TextStyle::Engraved] {
                let text = TabText {
                    text: "MO8&%@ x3 gjS".to_owned(),
                    font: font.clone(),
                    size: 5.0,
                    underlined: true,
                    style,
                    depth: 0.6,
                };
                let options = BinOptions {
                    label_tab: Some(LabelTab {
                        side,
                        position,
                        text: Some(text),
                    }),
                    scoop: Some(8.0),
                    ..plain(units(2, 2, 3), true)
                };
                let split = split(&[1, 1], &[1, 1]);
                check_pieces(&hollow_bin(&options), options.outside_size(), &split);

                // In parts, the text is on the two pieces along that side.
                let parts = hollow_bin_parts(&options);
                let text = parts.text.unwrap();
                let texts = split_bin(&text, &split);
                let has_text: Vec<_> = texts.iter().map(|t| !t.triangles.is_empty()).collect();
                let expected = match side {
                    Side::Back => [false, false, true, true],
                    Side::Front => [true, true, false, false],
                    Side::Left => [true, false, true, false],
                    Side::Right => [false, true, false, true],
                };
                assert_eq!(has_text, expected, "{side:?}");
                let mut total = 0.0;
                for text in texts.iter().filter(|text| !text.triangles.is_empty()) {
                    check_closed(text);
                    total += volume(text);
                }
                assert!((total / volume(&text) - 1.0).abs() < 1e-3, "{total}");
                for piece in split_bin(&parts.bin, &split) {
                    check_closed(&piece);
                }
            }
        }
    }
}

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

#[test]
fn pockets_are_cut_wherever_they_are() {
    let round: Vec<_> = (0..90)
        .map(|i| {
            let (sin, cos) = (TAU * f64::from(i) / 90.0).sin_cos();
            [17.0 * cos, 9.0 * sin]
        })
        .collect();
    let mut with_scoop = item(&rectangle(60.0, 12.0), [3.0, 2.0], 25.0, 9.0);
    with_scoop.finger_scoop = Some(FingerScoop {
        position: [-4.0, 0.0],
        turn: 100.0,
        length: 50.0,
        width: 20.0,
    });
    for items in [
        // Across both cuts.
        vec![item(&rectangle(50.0, 30.0), [0.0; 2], 0.0, 5.0)],
        vec![item(&round, [0.0; 2], 0.0, 5.0)],
        // With a corner or a side right on a cut, or almost.
        vec![item(&rectangle(20.0, 20.0), [10.0; 2], 0.0, 5.0)],
        vec![item(&rectangle(20.0, 20.0), [-10.0, 3.0], 0.0, 5.0)],
        vec![item(&rectangle(20.0, 20.0), [10.01, -9.99], 0.0, 5.0)],
        vec![item(&rectangle(20.0, 20.0), [14.142_135, 0.0], 45.0, 5.0)],
        // On both sides of a cut, with nothing left between them.
        vec![
            item(&rectangle(20.0, 20.0), [10.0, 0.0], 0.0, 5.0),
            item(&rectangle(20.0, 20.0), [-10.0, 0.0], 0.0, 9.0),
        ],
        vec![with_scoop, item(&round, [20.0, 15.0], 77.0, 4.0)],
    ] {
        for clearance in [0.0, 0.5] {
            let options = ShadowBoxOptions {
                units: units(2, 2, 3),
                stacking_lip: true,
                magnet: None,
                clearance,
                items: items.clone(),
            };
            let split = split(&[1, 1], &[1, 1]);
            check_pieces(&shadow_box(&options), options.outside_size(), &split);
        }
    }
}

#[test]
fn a_box_with_many_pockets_can_be_cut_many_times() {
    let items = (0u32..60).map(|i| {
        let seed = f64::from(i);
        let outline: Vec<_> = (0..90)
            .map(|step| {
                let angle = TAU * f64::from(step) / 90.0;
                let radius = 14.0 * (1.0 + 0.3 * (3.0 * angle + seed).sin());
                [radius * angle.cos(), radius * angle.sin() * 0.6]
            })
            .collect();
        let place = |step: f64| (seed * step) % 180.0 - 90.0;
        let mut item = item(
            &outline,
            [place(37.3), place(59.9)],
            seed * 31.0,
            5.0 + seed / 10.0,
        );
        item.finger_scoop = (i % 2 == 0).then(|| item.scoop_across(15.0, 6.0));
        item
    });
    let options = ShadowBoxOptions {
        units: units(5, 5, 4),
        stacking_lip: false,
        magnet: Some(Magnet::STANDARD),
        clearance: 0.5,
        items: items.collect(),
    };
    let whole = shadow_box(&options);
    check_closed(&whole);
    let split = split(&[1; 5], &[1; 5]);
    check_pieces(&whole, options.outside_size(), &split);
}

#[test]
fn one_piece_is_the_same_as_the_whole_bin() {
    let bin = hollow_bin(&plain(units(3, 2, 3), true));
    assert_eq!(split_bin(&bin, &split(&[3], &[2])), [bin]);
}

#[test]
fn bins_are_a_little_smaller_than_their_grid_squares() {
    for (length, width, bed, columns, rows) in [
        // Half a millimetre less than five squares.
        (5, 1, bed(209.5, 41.5), &[5][..], &[1][..]),
        (5, 1, bed(209.4, 41.5), &[3, 2], &[1]),
        (6, 1, bed(220.0, 220.0), &[3, 3], &[1]),
        // Only the pieces at the ends are smaller.
        (4, 1, bed(83.75, 83.75), &[2, 2], &[1]),
        (6, 1, bed(83.75, 83.75), &[2, 1, 1, 2], &[1]),
        (3, 1, bed(42.0, 42.0), &[1, 1, 1], &[1]),
    ] {
        let actual = bed.split_bin(units(length, width, 3));
        assert_eq!(actual, Some(split(columns, rows)), "{length} {bed:?}");
    }
    assert_eq!(bed(41.4, 300.0).split_bin(units(1, 1, 3)), None);
}

#[test]
fn every_piece_fits_on_the_bed() {
    for bed in [bed(120.0, 120.0), bed(83.75, 200.0), bed(220.0, 90.0)] {
        for (length, width) in [(1, 1), (4, 3), (7, 2), (3, 9)] {
            let options = plain(units(length, width, 2), true);
            let split = bed.split_bin(options.units).unwrap();
            for mut piece in split_bin(&hollow_bin(&options), &split) {
                if split.turned {
                    piece.turn();
                }
                let [x, y] = size(&piece);
                assert!(
                    x <= bed.length + 1e-3 && y <= bed.width + 1e-3,
                    "{x} {y} {bed:?}"
                );
            }
        }
    }
}

#[test]
fn pieces_of_a_tall_bin_are_where_they_belong() {
    let options = plain(units(5, 3, 20), true);
    let pieces = split_bin(&hollow_bin(&options), &split(&[2, 2, 1], &[2, 1]));
    let sizes: Vec<_> = pieces.iter().map(size).collect();
    for (i, size) in sizes.iter().enumerate() {
        let expected = [[83.75, 84.0, 41.75][i % 3], [83.75, 41.75][i / 3]];
        for (actual, expected) in size.iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-3, "{i} {size:?}");
        }
    }
}
