//! Checks that items are found in photos, using made-up photos of paper on a
//! table, seen at an angle in uneven light.

use gridfinity::{Corners, Paper, Photo, Shape};

const SIZE: [usize; 2] = [1600, 1200];
/// Corners of the paper from its own top left, clockwise.
const SEEN: Corners = [
    [260.0, 170.0],
    [1310.0, 120.0],
    [1420.0, 1010.0],
    [180.0, 940.0],
];

/// What is at a point on the paper, in millimetres from its top left.
type Scene = fn([f64; 2]) -> Option<[f64; 3]>;

/// Where a point in the photo is on a sheet of this size, by going back from the
/// corners: repeated guesses, as this is only a test.
fn on_paper(corners: &Corners, size: [f64; 2], [u, v]: [f64; 2]) -> [f64; 2] {
    // The camera sees straight lines as straight, so two pairs of opposite sides
    // meet at two points on the horizon. This is the usual closed form.
    let [a, b, c, d] = *corners;
    let sum = |i: usize| a[i] - b[i] + c[i] - d[i];
    let (dx1, dx2) = (b[0] - c[0], d[0] - c[0]);
    let (dy1, dy2) = (b[1] - c[1], d[1] - c[1]);
    let det = dx1 * dy2 - dx2 * dy1;
    let g = (sum(0) * dy2 - dx2 * sum(1)) / det;
    let h = (dx1 * sum(1) - sum(0) * dy1) / det;
    let m = [
        [b[0] - a[0] + g * b[0], d[0] - a[0] + h * d[0], a[0]],
        [b[1] - a[1] + g * b[1], d[1] - a[1] + h * d[1], a[1]],
        [g, h, 1.0],
    ];
    // Solve for x and y in m * (x, y, 1) ~ (u, v, 1).
    let row = |i: usize, w: f64| [0, 1, 2].map(|j| m[i][j] - w * m[2][j]);
    let (p, q) = (row(0, u), row(1, v));
    let det = p[0] * q[1] - p[1] * q[0];
    [
        (p[1] * q[2] - p[2] * q[1]) / det * size[0],
        (p[2] * q[0] - p[0] * q[2]) / det * size[1],
    ]
}

fn photo(corners: &Corners, paper: [f64; 2], scene: Scene) -> Photo {
    let mut noise: u32 = 1;
    let mut pixels = Vec::new();
    for y in 0..SIZE[1] {
        for x in 0..SIZE[0] {
            // Four samples in each pixel soften the edges, as a lens does.
            let mut colour = [0.0; 3];
            for (i, j) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let point = on_paper(corners, paper, [x as f64 + i, y as f64 + j]);
                let on_sheet = (0..2).all(|i| (0.0..paper[i]).contains(&point[i]));
                let seen = if on_sheet {
                    scene(point).unwrap_or([236.0, 234.0, 228.0])
                } else {
                    let grain = (y as f64 * 0.11 + (x as f64 * 0.01).sin() * 3.0).sin() * 14.0;
                    [168.0 + grain, 122.0 + grain, 78.0 + grain]
                };
                (0..3).for_each(|i| colour[i] += seen[i] / 4.0);
            }
            // Brighter on the left, with some noise.
            let light = 1.05 - 0.3 * x as f64 / SIZE[0] as f64;
            pixels.push(colour.map(|value| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let grain = f64::from(noise >> 16) / 65536.0 * 10.0 - 5.0;
                (value * light + grain).clamp(0.0, 255.0) as u8
            }));
        }
    }
    Photo::new(SIZE[0], SIZE[1], pixels).unwrap()
}

/// A dark bar 120 x 15 mm turned by 30 degrees, a red disc 40 mm wide with a hole
/// in it, and a steel L, 60 x 40 mm and 12 mm wide, with a soft shadow beside it.
fn tools([x, y]: [f64; 2]) -> Option<[f64; 3]> {
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let (dx, dy) = (x - 90.0, y - 60.0);
    let bar = [dx * cos + dy * sin, dy * cos - dx * sin];
    if bar[0].abs() < 60.0 && bar[1].abs() < 7.5 {
        return Some([40.0, 42.0, 45.0]);
    }
    let from_disc = (x - 220.0).hypot(y - 60.0);
    if from_disc < 20.0 && from_disc > 6.0 {
        return Some([190.0, 40.0, 35.0]);
    }
    let (dx, dy) = (x - 180.0, y - 130.0);
    if (0.0..60.0).contains(&dx) && (0.0..40.0).contains(&dy) && (dx < 12.0 || dy > 28.0) {
        // Shiny in places.
        let shine = ((x + y) * 0.4).sin() * 30.0;
        return Some([120.0 + shine, 124.0 + shine, 130.0 + shine]);
    }
    if (60.0..64.0).contains(&dx) && (0.0..40.0).contains(&dy) {
        return Some([212.0, 210.0, 206.0]);
    }
    None
}

fn size(shape: &Shape) -> [f64; 2] {
    [0, 1].map(|i| {
        let values = shape.outline.iter().map(|p| p[i]);
        values.clone().fold(f64::MIN, f64::max) - values.fold(f64::MAX, f64::min)
    })
}

fn area(outline: &[[f64; 2]]) -> f64 {
    let sides = (0..outline.len()).map(|i| (outline[i], outline[(i + 1) % outline.len()]));
    sides.map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>() / 2.0
}

fn assert_near<const N: usize>(actual: [f64; N], expected: [f64; N], tolerance: f64) {
    let near = (0..N).all(|i| (actual[i] - expected[i]).abs() <= tolerance);
    assert!(near, "{actual:?} is not near {expected:?}");
}

#[test]
fn finds_the_corners_of_the_paper() {
    let found = photo(&SEEN, Paper::A4.size(), tools).find_paper().unwrap();
    for (found, seen) in found.into_iter().zip(SEEN) {
        assert_near(found, seen, 2.0);
    }
}

#[test]
fn finds_items_at_their_real_size() {
    let photo = photo(&SEEN, Paper::A4.size(), tools);
    let corners = photo.find_paper().unwrap();
    let shapes = photo.trace(corners, Paper::A4, 0.5).unwrap();
    assert_eq!(shapes.len(), 3);
    let [bar, disc, l] = &shapes[..] else {
        panic!("expected three items");
    };
    // The largest first, lying along X, with any holes filled in.
    assert_near(size(bar), [120.0, 15.0], 0.25);
    assert_near([area(&bar.outline)], [1800.0], 30.0);
    assert_near(size(disc), [40.0, 40.0], 0.25);
    assert_near([area(&disc.outline)], [400.0 * std::f64::consts::PI], 15.0);
    assert_near([area(&l.outline)], [60.0 * 12.0 + 28.0 * 12.0], 20.0);
    for shape in &shapes {
        assert!(!shape.cut_off);
        // The middle is at zero.
        let low = shape.outline.iter().map(|p| p[0]).fold(f64::MAX, f64::min);
        assert_near([low], [-size(shape)[0] / 2.0], 1e-9);
        // Simple enough to work with.
        assert!(shape.outline.len() < 600, "{}", shape.outline.len());
    }
    // The line in the photo is round the disc, whose middle is at (220, 60) mm.
    let middle = [0, 1]
        .map(|i| disc.in_photo.iter().map(|p| p[i]).sum::<f64>() / disc.in_photo.len() as f64);
    let middle = on_paper(&SEEN, Paper::A4.size(), middle);
    assert_near(middle, [220.0, 60.0], 1.0);
}

#[test]
fn the_way_round_is_right_at_steep_angles() {
    for (paper, name) in [(Paper::A4, "A4"), (Paper::Letter, "Letter")] {
        let [long, short] = paper.size();
        for is_upright in [false, true] {
            let [x, y] = if is_upright {
                [short, long]
            } else {
                [long, short]
            };
            for tilt in [0.0, 30.0, 50.0] {
                // Tilted away from the camera, along either side.
                for axis in [0, 1] {
                    let (sin, cos) = f64::to_radians(tilt).sin_cos();
                    let sheet = [[0.0, 0.0], [x, 0.0], [x, y], [0.0, y]];
                    // Phones have slightly different lenses.
                    for focal_length in [0.65, 0.75, 0.9] {
                        let corners = sheet.map(|p| {
                            let mut p = [p[0] - x / 2.0, p[1] - y / 2.0];
                            let away = 600.0 - p[axis] * sin;
                            p[axis] *= cos;
                            let scale = focal_length * SIZE[0] as f64 / away;
                            [800.0 + p[0] * scale, 600.0 + p[1] * scale]
                        });
                        let blank = Photo::new(SIZE[0], SIZE[1], vec![[200; 3]; SIZE[0] * SIZE[1]]);
                        let aligned = blank.unwrap().align(corners, paper).unwrap();
                        assert_eq!(
                            aligned.height() > aligned.width(),
                            is_upright,
                            "{name}, tilted {tilt} along {axis}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn an_aligned_photo_shows_the_paper_straight() {
    let photo = photo(&SEEN, Paper::A4.size(), tools);
    let corners = photo.find_paper().unwrap();
    let aligned = photo.align(corners, Paper::A4).unwrap();
    // Four pixels for each millimetre.
    assert_eq!((aligned.width(), aligned.height()), (1188, 840));
    let at = |[x, y]: [f64; 2]| aligned.pixels()[(y * 4.0) as usize * 1188 + (x * 4.0) as usize];
    // Paper in every corner, and none of the table.
    for corner in [[3.0, 3.0], [294.0, 3.0], [294.0, 207.0], [3.0, 207.0]] {
        assert!(at(corner)[2] > 140, "{:?}", at(corner));
    }
    // The lines are round the same items there.
    let shapes = photo.trace(corners, Paper::A4, 0.5).unwrap();
    let line = &shapes[1].in_aligned;
    let middle = [0, 1].map(|i| line.iter().map(|p| p[i]).sum::<f64>() / line.len() as f64);
    assert_near(middle, [220.0 * 4.0, 60.0 * 4.0], 4.0);

    let line = [[0.0, 0.0], [10.0, 10.0], [20.0, 20.0], [30.0, 30.0]];
    assert!(photo.align(line, Paper::A4).is_none());
}

#[test]
fn upright_letter_paper_works_too() {
    let corners = [
        [400.0, 60.0],
        [1180.0, 90.0],
        [1220.0, 1120.0],
        [360.0, 1090.0],
    ];
    let photo = photo(&corners, [215.9, 279.4], |[x, y]| {
        let is_bar = (x - 100.0).abs() < 10.0 && (y - 140.0).abs() < 90.0;
        is_bar.then_some([30.0, 60.0, 150.0])
    });
    let found = photo.find_paper().unwrap();
    let shapes = photo.trace(found, Paper::Letter, 0.5).unwrap();
    assert_eq!(shapes.len(), 1);
    assert_near(size(&shapes[0]), [180.0, 20.0], 0.25);
}

#[test]
fn items_line_up_with_their_longest_straight_part() {
    // A bar turned by 20 degrees, with a knob on each side at opposite ends. The
    // smallest rectangle round it is 12 degrees out.
    let photo = photo(&SEEN, Paper::A4.size(), |[x, y]| {
        let (sin, cos) = 20f64.to_radians().sin_cos();
        let (x, y) = (x - 150.0, y - 105.0);
        let (x, y) = (x * cos + y * sin, y * cos - x * sin);
        let is_bar = x.abs() < 60.0 && y.abs() < 5.0;
        let is_knob = (45.0..60.0).contains(&x.abs()) && (0.0..17.0).contains(&(y * x.signum()));
        (is_bar || is_knob).then_some([40.0; 3])
    });
    let shapes = photo.trace(SEEN, Paper::A4, 0.5).unwrap();
    assert_eq!(shapes.len(), 1);
    assert_near(size(&shapes[0]), [120.0, 34.0], 0.35);
}

#[test]
fn shapes_are_not_mirrored() {
    // Seen from above, the short arm of this L is at the right end and points up.
    let photo = photo(&SEEN, Paper::A4.size(), |[x, y]| {
        let is_long = (100.0..200.0).contains(&x) && (120.0..130.0).contains(&y);
        let is_short = (180.0..200.0).contains(&x) && (100.0..130.0).contains(&y);
        (is_long || is_short).then_some([20.0; 3])
    });
    let shapes = photo.trace(SEEN, Paper::A4, 0.5).unwrap();
    let outline = &shapes[0].outline;
    assert!(area(outline) > 0.0);
    // The arm is on the same side whichever way round the L was turned.
    let is_filled = |x: f64, y: f64| {
        let sides = (0..outline.len()).map(|i| (outline[i], outline[(i + 1) % outline.len()]));
        let crossings = sides.filter(|(a, b)| {
            (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        });
        crossings.count() % 2 == 1
    };
    let corners = [(1.0, 1.0), (-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0)];
    let filled = corners.map(|(x, y)| is_filled(x * 45.0, y * 10.0));
    // As it is or half way round. The empty corner of a mirrored L is one of the
    // other two.
    assert!(
        filled == [true, true, false, true] || filled == [true, true, true, false],
        "{filled:?}"
    );
}

#[test]
fn clean_paper_has_no_items() {
    let photo = photo(&SEEN, Paper::A4.size(), |_| None);
    let corners = photo.find_paper().unwrap();
    assert_eq!(photo.trace(corners, Paper::A4, 0.5), Some(Vec::new()));
}

#[test]
fn items_at_the_edge_are_marked() {
    let photo = photo(&SEEN, Paper::A4.size(), |[x, y]| {
        (x > 250.0 && (y - 100.0).abs() < 10.0).then_some([20.0; 3])
    });
    let shapes = photo.trace(SEEN, Paper::A4, 0.5).unwrap();
    assert_eq!(shapes.len(), 1);
    assert!(shapes[0].cut_off);
}

/// Whether something dark covers the paper there.
fn paper_is_found(scene: Scene) -> bool {
    photo(&SEEN, Paper::A4.size(), scene).find_paper().is_some()
}

#[test]
fn paper_that_is_partly_hidden_is_not_guessed() {
    assert!(paper_is_found(|_| None));
    // A ruler right across either way leaves half a sheet on each side.
    assert!(!paper_is_found(|[x, _]| (120.0..150.0)
        .contains(&x)
        .then_some([30.0; 3])));
    assert!(!paper_is_found(|[_, y]| (80.0..110.0)
        .contains(&y)
        .then_some([30.0; 3])));
    // Something on a corner.
    assert!(!paper_is_found(
        |[x, y]| (x < 47.0 && y < 40.0).then_some([30.0; 3])
    ));
    // An item inside does not matter, however large.
    assert!(paper_is_found(|[x, y]| {
        ((20.0..277.0).contains(&x) && (20.0..190.0).contains(&y)).then_some([30.0; 3])
    }));
    // Edges outside the photo.
    for past in [20.0, 100.0] {
        let mut corners = SEEN;
        corners[0][0] = -past;
        corners[3][0] = -past;
        let photo = photo(&corners, Paper::A4.size(), |_| None);
        assert_eq!(photo.find_paper(), None, "{past}");
    }
}

#[test]
fn the_size_does_not_depend_on_the_colour() {
    let scenes: [Scene; 3] = [
        |p| is_bar(p).then_some([20.0; 3]),
        |p| is_bar(p).then_some([100.0; 3]),
        |p| is_bar(p).then_some([150.0; 3]),
    ];
    for scene in scenes {
        let photo = photo(&SEEN, Paper::A4.size(), scene);
        let shapes = photo.trace(SEEN, Paper::A4, 0.5).unwrap();
        assert_eq!(shapes.len(), 1);
        assert_near(size(&shapes[0]), [100.0, 20.0], 0.25);
    }
}

#[test]
fn an_item_with_two_colours_stays_whole() {
    let scenes: [Scene; 3] = [
        // A dark handle on a steel shaft, and the other way round.
        |p| is_bar(p).then(|| if p[0] < 140.0 { [30.0; 3] } else { [165.0; 3] }),
        |p| is_bar(p).then(|| if p[0] < 140.0 { [165.0; 3] } else { [30.0; 3] }),
        // A dark stripe.
        |p| {
            is_bar(p).then(|| {
                if (140.0..145.0).contains(&p[0]) {
                    [30.0; 3]
                } else {
                    [165.0; 3]
                }
            })
        },
    ];
    for scene in scenes {
        let photo = photo(&SEEN, Paper::A4.size(), scene);
        let shapes = photo.trace(SEEN, Paper::A4, 0.5).unwrap();
        assert_eq!(shapes.len(), 1);
        assert_near(size(&shapes[0]), [100.0, 20.0], 0.25);
        // The edge of a pale part beside a dark one is up to 0.25 mm inside.
        assert_near([area(&shapes[0].outline)], [2000.0], 50.0);
    }
    // A thin shaft does not come off its handle.
    let photo = photo(&SEEN, Paper::A4.size(), |[x, y]| {
        let half = if x < 140.0 { 10.0 } else { 1.0 };
        let is_item = (100.0..200.0).contains(&x) && (y - 100.0).abs() < half;
        is_item.then_some(if x < 140.0 { [30.0; 3] } else { [140.0; 3] })
    });
    let shapes = photo.trace(SEEN, Paper::A4, 0.5).unwrap();
    assert_eq!(shapes.len(), 1);
    assert_near(size(&shapes[0]), [100.0, 20.0], 0.5);
}

/// White rectangles on a dark table, given as left, top, right and bottom.
fn sheets(places: &[[usize; 4]]) -> Photo {
    let is_white = |x: usize, y: usize| {
        let is_in = |&[left, top, right, bottom]: &[usize; 4]| {
            (left..right).contains(&x) && (top..bottom).contains(&y)
        };
        places.iter().any(is_in)
    };
    let pixels = (0..SIZE[1]).flat_map(|y| (0..SIZE[0]).map(move |x| (x, y)));
    let pixels = pixels.map(|(x, y)| if is_white(x, y) { [235; 3] } else { [60; 3] });
    Photo::new(SIZE[0], SIZE[1], pixels.collect()).unwrap()
}

#[test]
fn other_bright_things_do_not_confuse_the_paper() {
    // Two sheets end to end, and something small.
    let places = [
        [50, 150, 750, 645],
        [800, 150, 1498, 645],
        [900, 800, 1100, 950],
    ];
    let found = sheets(&places).find_paper();
    let expected = [[50.0, 150.0], [750.0, 150.0], [750.0, 645.0], [50.0, 645.0]];
    for (found, expected) in found.unwrap().into_iter().zip(expected) {
        assert_near(found, expected, 1.0);
    }
    // One sheet with two rulers across it, whose middle has the shape of a sheet.
    let strips = [
        [100, 100, 340, 940],
        [380, 100, 980, 940],
        [1020, 100, 1288, 940],
    ];
    assert_eq!(sheets(&strips).find_paper(), None);
    // One sheet with a ruler across it, alone and with something else on the table.
    let halves = [[100, 100, 600, 948], [700, 100, 1300, 948]];
    assert_eq!(sheets(&halves).find_paper(), None);
    let [left, right] = halves;
    assert_eq!(
        sheets(&[left, right, [1400, 1000, 1550, 1150]]).find_paper(),
        None
    );
}

fn is_bar([x, y]: [f64; 2]) -> bool {
    (100.0..200.0).contains(&x) && (90.0..110.0).contains(&y)
}

#[test]
fn an_item_can_cover_most_of_the_paper() {
    let photo = photo(&SEEN, Paper::A4.size(), |[x, y]| {
        let is_item = (10.0..287.0).contains(&x) && (10.0..200.0).contains(&y);
        is_item.then_some([90.0; 3])
    });
    let shapes = photo.trace(SEEN, Paper::A4, 0.5).unwrap();
    assert_eq!(shapes.len(), 1);
    assert_near(size(&shapes[0]), [277.0, 190.0], 0.4);
}

#[test]
fn sensitivity_brings_out_pale_items() {
    let photo = photo(&SEEN, Paper::A4.size(), |[x, y]| {
        let is_item = (x - 150.0).abs() < 30.0 && (y - 100.0).abs() < 20.0;
        is_item.then_some([214.0, 213.0, 208.0])
    });
    let count = |sensitivity| photo.trace(SEEN, Paper::A4, sensitivity).unwrap().len();
    assert_eq!(count(0.5), 0);
    assert_eq!(count(0.85), 1);
}

#[test]
fn a_photo_without_paper_is_noticed() {
    let grey = Photo::new(200, 100, vec![[90, 90, 90]; 20_000]).unwrap();
    assert_eq!(grey.find_paper(), None);
    let line = [[0.0, 0.0], [50.0, 0.0], [100.0, 0.0], [150.0, 0.0]];
    assert_eq!(grey.trace(line, Paper::A4, 0.5), None);
    assert!(Photo::new(10, 10, vec![[0; 3]; 99]).is_none());
    assert!(Photo::new(0, 0, Vec::new()).is_none());
}
