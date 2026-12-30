//! Checks the estimate of how a slicer fills a part against sizes that can be worked
//! out by hand. The shell is 1 mm thick.

use gridfinity::{BinOptions, BinUnits, Filling, Mesh, hollow_bin};

/// A closed block with a corner at the origin.
fn block([x, y, z]: [f64; 3]) -> Mesh {
    let corner = |i: u32| {
        let side = |bit: u32, size: f64| if i & bit == 0 { 0.0 } else { size };
        [side(1, x), side(2, y), side(4, z)]
    };
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    Mesh {
        vertices: (0..8).map(corner).collect(),
        triangles: faces
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
            .collect(),
    }
}

fn bin(height: u32) -> Mesh {
    hollow_bin(&BinOptions {
        units: BinUnits {
            length: 1,
            width: 1,
            height,
        },
        stacking_lip: false,
        label_tab: None,
        scoop: None,
        magnet: None,
    })
}

/// Checks a volume to within a percentage.
fn assert_near(actual: f64, expected: f64, percent: f64) {
    let near = (actual - expected).abs() <= expected * percent / 100.0;
    assert!(near, "{actual} is not near {expected}");
}

#[test]
fn the_shell_of_a_block_is_counted_once_at_edges_and_corners() {
    for size in [[10.0; 3], [100.0, 40.0, 5.0], [3.0, 3.0, 200.0]] {
        let volume: f64 = size.iter().product();
        let inside: f64 = size.iter().map(|x| x - 2.0).product();
        let filling = Filling::new(&block(size));
        assert_near(filling.shell, volume - inside, 1.0);
        assert_near(filling.shell + filling.inside, volume, 1e-6);
    }
}

#[test]
fn walls_thinner_than_two_shells_are_solid() {
    for thickness in [0.5, 1.2, 1.99] {
        let size = [80.0, thickness, 40.0];
        let filling = Filling::new(&block(size));
        assert_near(filling.shell, size.iter().product(), 1.0);
    }
}

#[test]
fn the_walls_of_a_bin_are_solid_and_its_floor_is_not() {
    let low = Filling::new(&bin(3));
    // The middle of the foot, from 1 mm up to 1 mm below the floor. It is 35.2 mm wide
    // at first, then goes out along the slope of the foot, and is 39.5 mm wide above it.
    let slope = (35.2 * 35.2 + 35.2 * 39.5 + 39.5 * 39.5) / 3.0;
    let inside = 2.01 * 35.2 * 35.2 + 2.16 * slope + 0.83 * 39.5 * 39.5;
    assert_near(low.inside, inside, 3.0);

    // More height only adds walls, 1.2 mm thick.
    let high = Filling::new(&bin(10));
    let round = std::f64::consts::PI * (3.75 * 3.75 - 2.55 * 2.55);
    let wall = 4.0 * (41.5 - 7.5) * 1.2 + round;
    assert_near(high.shell - low.shell, wall * 7.0 * 7.0, 2.0);
    assert_near(high.inside, inside, 5.0);
}

#[test]
fn infill_only_changes_the_inside() {
    let filling = Filling {
        shell: 300.0,
        inside: 200.0,
    };
    for (infill, volume) in [(0.0, 300.0), (0.15, 330.0), (1.0, 500.0)] {
        assert_near(filling.volume(infill), volume, 1e-6);
    }
}

#[test]
fn the_same_part_always_gives_the_same_estimate() {
    assert_eq!(Filling::new(&bin(3)), Filling::new(&bin(3)));
    let nothing = Filling::new(&Mesh::default());
    assert_eq!(nothing, Filling::default());
}
