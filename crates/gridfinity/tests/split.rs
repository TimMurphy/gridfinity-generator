//! Checks baseplates that are cut into pieces for the print bed.

mod common;

use common::*;
use gridfinity::{
    BaseplateOptions, BaseplateUnits, Bed, Edging, Magnet, Mesh, Screw, Split, baseplate,
    split_baseplate,
};

const EDGING: Edging = Edging {
    left: 12.5,
    right: 0.0,
    front: 0.05,
    back: 41.99,
};

const fn units(length: u32, width: u32) -> BaseplateUnits {
    BaseplateUnits { length, width }
}

const fn bed(length: f64, width: f64) -> Bed {
    Bed { length, width }
}

const fn plate(length: u32, width: u32, edging: Edging) -> BaseplateOptions {
    BaseplateOptions {
        units: units(length, width),
        edging,
        magnet: None,
        screw: None,
    }
}

fn split(columns: &[u32], rows: &[u32]) -> Split {
    Split {
        columns: columns.to_vec(),
        rows: rows.to_vec(),
        turned: false,
    }
}

/// The lowest and highest corner of a mesh, as exported.
fn ends(mesh: &Mesh) -> [Vector; 2] {
    extents(export(mesh).iter().flat_map(|facet| facet.corners))
}

fn size([min, max]: [Vector; 2]) -> Vector {
    std::array::from_fn(|i| max[i] - min[i])
}

#[test]
fn pieces_are_closed_solids_that_add_up_to_the_baseplate() {
    for edging in [Edging::NONE, EDGING] {
        for (magnet, screw) in [
            (None, None),
            (Some(Magnet::STANDARD), None),
            (Some(Magnet::STANDARD), Some(Screw::STANDARD)),
        ] {
            for (columns, rows) in [
                (&[1, 1][..], &[1][..]),
                (&[2], &[1, 2]),
                (&[2, 1, 1], &[2, 1]),
                (&[1, 2], &[1, 1, 1]),
            ] {
                let options = BaseplateOptions {
                    magnet,
                    screw,
                    ..plate(columns.iter().sum(), rows.iter().sum(), edging)
                };
                let split = split(columns, rows);
                let pieces = split_baseplate(&options, &split);
                assert_eq!(pieces.len(), split.count());
                for piece in &pieces {
                    check_closed(piece);
                    check_normals(piece);
                }
                // Nothing is lost or added at the cuts.
                let whole = volume(&baseplate(&options));
                let total: f64 = pieces.iter().map(volume).sum();
                assert!((total / whole - 1.0).abs() < 1e-5, "{total} {whole}");

                let joined = Mesh::joined(&pieces);
                check_closed(&joined);
                check_size(
                    &joined,
                    split.outside_size(options.outside_size()).map(|v| v as f32),
                );
            }
        }
    }
}

#[test]
fn pieces_are_apart_with_edging_only_on_the_outside() {
    let options = plate(5, 3, EDGING);
    let pieces = split_baseplate(&options, &split(&[2, 2, 1], &[2, 1]));
    let ends: Vec<_> = pieces.iter().map(ends).collect();
    // Row by row from the front left.
    let lengths = [84.0 + 12.5, 84.0, 42.0];
    let widths = [84.0 + 0.05, 42.0 + 41.99];
    for (i, piece) in ends.iter().enumerate() {
        assert_close(size(*piece), [lengths[i % 3], widths[i / 3], 5.0]);
        assert_eq!(piece[0][2], 0.0);
        if i % 3 > 0 {
            let left = ends[i - 1][1][0];
            assert!((piece[0][0] - left - 10.0).abs() < 1e-4);
            assert_eq!(piece[0][1], ends[i - 1][0][1]);
        }
        if i >= 3 {
            let front = ends[i - 3][1][1];
            assert!((piece[0][1] - front - 10.0).abs() < 1e-4);
        }
    }
}

#[test]
fn only_outside_corners_are_rounded() {
    let options = plate(3, 3, EDGING);
    let pieces = split_baseplate(&options, &split(&[1, 1, 1], &[1, 1, 1]));
    // The pieces with a round corner, and which one: front left, front right, back left
    // or back right.
    let round = [(0, 0), (2, 1), (6, 2), (8, 3)];
    for (i, piece) in pieces.iter().enumerate() {
        let [min, max] = ends(piece);
        let corners = [
            [min[0], min[1]],
            [max[0], min[1]],
            [min[0], max[1]],
            [max[0], max[1]],
        ];
        for (j, corner) in corners.into_iter().enumerate() {
            for z in [min[2], max[2]] {
                let has_corner =
                    export(piece)
                        .iter()
                        .flat_map(|facet| facet.corners)
                        .any(|[x, y, at]| {
                            (x - corner[0]).abs() < 1e-3 && (y - corner[1]).abs() < 1e-3 && at == z
                        });
                assert_eq!(has_corner, !round.contains(&(i, j)), "piece {i} corner {j}");
            }
        }
    }
}

#[test]
fn one_piece_is_the_same_as_the_whole_baseplate() {
    let options = plate(3, 2, EDGING);
    let pieces = split_baseplate(&options, &split(&[3], &[2]));
    assert_eq!(pieces, [baseplate(&options)]);
}

#[test]
fn baseplates_are_cut_into_few_even_pieces() {
    for (length, width, bed, columns, rows) in [
        // It fits, even exactly.
        (5, 5, bed(210.0, 220.0), &[5][..], &[5][..]),
        (5, 1, bed(209.99, 209.99), &[3, 2], &[1]),
        // Not five and then one.
        (6, 11, bed(220.0, 220.0), &[3, 3], &[4, 4, 3]),
        (23, 23, bed(256.0, 256.0), &[6, 6, 6, 5], &[6, 6, 6, 5]),
        (3, 1, bed(42.0, 42.0), &[1, 1, 1], &[1]),
    ] {
        let expected = split(columns, rows);
        let actual = bed.split(units(length, width), Edging::NONE);
        assert_eq!(actual, Some(expected));
    }
}

#[test]
fn edging_counts_towards_the_size_of_a_piece() {
    let sides = |left, right| Edging {
        left,
        right,
        ..Edging::NONE
    };
    for (length, edging, columns) in [
        (5, sides(5.0, 5.0), &[5][..]),
        (5, sides(5.0, 5.1), &[3, 2]),
        // The piece with the wide edging gets fewer squares.
        (6, sides(41.0, 0.0), &[3, 3]),
        (7, sides(41.99, 0.0), &[3, 4]),
        (9, sides(41.99, 0.0), &[4, 5]),
        (10, sides(20.0, 20.0), &[3, 4, 3]),
    ] {
        let actual = bed(220.0, 220.0).split(units(length, 1), edging);
        assert_eq!(actual, Some(split(columns, &[1])), "{length} {edging:?}");
    }
}

#[test]
fn every_piece_fits_on_the_bed() {
    for bed in [bed(120.0, 120.0), bed(84.0, 200.0), bed(220.0, 90.0)] {
        for edging in [Edging::NONE, EDGING] {
            for (length, width) in [(1, 1), (4, 3), (7, 2), (3, 9)] {
                let options = plate(length, width, edging);
                let split = bed.split(options.units, edging).unwrap();
                for mut piece in split_baseplate(&options, &split) {
                    if split.turned {
                        piece.turn();
                    }
                    let [x, y, _] = size(ends(&piece));
                    let fits =
                        f64::from(x) <= bed.length + 1e-3 && f64::from(y) <= bed.width + 1e-3;
                    assert!(fits, "{x} {y} {bed:?}");
                }
            }
        }
    }
}

#[test]
fn pieces_are_turned_only_if_that_needs_fewer() {
    let long = bed(300.0, 100.0);
    let turned = Split {
        turned: true,
        ..split(&[2], &[7])
    };
    assert_eq!(long.split(units(2, 7), Edging::NONE), Some(turned));
    let upright = split(&[7], &[2]);
    assert_eq!(long.split(units(7, 2), Edging::NONE), Some(upright));
    // Two pieces either way.
    let even = split(&[1, 1], &[2]);
    let bed = bed(42.0, 84.0);
    assert_eq!(bed.split(units(2, 2), Edging::NONE), Some(even));
}

#[test]
fn turning_a_piece_keeps_it_closed() {
    let options = plate(2, 1, EDGING);
    let mut mesh = baseplate(&options);
    mesh.turn();
    check_closed(&mesh);
    check_normals(&mesh);
    let [x, y, z] = options.outside_size().map(|v| v as f32);
    check_size(&mesh, [y, x, z]);
}

#[test]
fn a_bed_can_be_too_small() {
    assert_eq!(bed(41.9, 300.0).split(units(1, 1), Edging::NONE), None);
    for (length, width, smallest) in [(1, 1, bed(54.5, 84.04)), (2, 2, bed(54.5, 83.99))] {
        let units = units(length, width);
        let actual = Bed::smallest(units, EDGING);
        assert!((actual.length - smallest.length).abs() < 1e-9);
        assert!((actual.width - smallest.width).abs() < 1e-9);
        assert!(smallest.split(units, EDGING).is_some());
        // It can also be the other way round.
        let turned = bed(smallest.width, smallest.length);
        assert!(turned.split(units, EDGING).unwrap().turned);
        for less in [
            bed(smallest.length - 0.01, smallest.width),
            bed(smallest.length, smallest.width - 0.01),
        ] {
            assert_eq!(less.split(units, EDGING), None);
        }
    }
}

#[test]
#[should_panic(expected = "the pieces must add up to the baseplate")]
fn a_split_must_be_for_the_same_size() {
    split_baseplate(&plate(3, 2, Edging::NONE), &split(&[1, 1], &[2]));
}
