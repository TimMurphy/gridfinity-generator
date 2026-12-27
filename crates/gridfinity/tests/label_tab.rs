//! Checks label tabs, and text on them, as exported.

mod common;

use common::*;
use gridfinity::{
    BinOptions, BinUnits, Font, LabelTab, Mesh, STACKING_LIP_HEIGHT, Side, TAB_DEPTH, TAB_EDGE,
    TAB_RECESS, TabPosition, TabText, TextStyle, deepest_text, hollow_bin, hollow_bin_parts,
    text_fit,
};

/// How far text stands out or goes in, unless a test changes it.
const TEXT_DEPTH: f64 = 0.6;

fn font() -> Font {
    Font::new(epaint_default_fonts::UBUNTU_LIGHT.to_vec(), 0).unwrap()
}

fn plain([length, width, height]: [u32; 3], stacking_lip: bool) -> BinOptions {
    BinOptions {
        units: BinUnits {
            length,
            width,
            height,
        },
        stacking_lip,
        label_tab: None,
        scoop: None,
        magnet: None,
    }
}

fn with_tab(units: [u32; 3], stacking_lip: bool, side: Side) -> BinOptions {
    BinOptions {
        label_tab: Some(LabelTab {
            side,
            position: TabPosition::Recessed,
            text: None,
        }),
        ..plain(units, stacking_lip)
    }
}

fn with_text(units: [u32; 3], side: Side, text: &str, style: TextStyle) -> BinOptions {
    let text = TabText {
        text: text.to_owned(),
        font: font(),
        size: 5.0,
        underlined: false,
        style,
        depth: TEXT_DEPTH,
    };
    BinOptions {
        label_tab: Some(LabelTab {
            side,
            position: TabPosition::Recessed,
            text: Some(text),
        }),
        ..plain(units, true)
    }
}

fn at_position(mut options: BinOptions, position: TabPosition) -> BinOptions {
    options.label_tab.as_mut().unwrap().position = position;
    options
}

const STYLES: [TextStyle; 2] = [TextStyle::Raised, TextStyle::Engraved];

fn check_solid(mesh: &Mesh) {
    check_closed(mesh);
    check_normals(mesh);
}

/// Makes a test for each position, so that they run at the same time.
macro_rules! for_each_position {
    ($check:ident: $recessed:ident, $top_aligned:ident, $bottom_aligned:ident) => {
        #[test]
        fn $recessed() {
            $check(TabPosition::Recessed);
        }
        #[test]
        fn $top_aligned() {
            $check(TabPosition::TopAligned);
        }
        #[test]
        fn $bottom_aligned() {
            $check(TabPosition::BottomAligned);
        }
    };
}

for_each_position!(check_tabs:
    recessed_tabs_make_a_closed_solid_of_the_right_size,
    top_aligned_tabs_make_a_closed_solid_of_the_right_size,
    bottom_aligned_tabs_make_a_closed_solid_of_the_right_size);

fn check_tabs(position: TabPosition) {
    // Under the tab, the slope ends at the floor in the first two and at the wall
    // in the others.
    for units in [[1, 1, 2], [2, 1, 3], [1, 2, 4], [3, 2, 7]] {
        for side in Side::ALL {
            for lip in [false, true] {
                let options = at_position(with_tab(units, lip, side), position);
                let mesh = hollow_bin(&options);
                check_solid(&mesh);
                check_size(&mesh, options.outside_size().map(|x| x as f32));
                assert_eq!(hollow_bin_parts(&options).text, None);
            }
        }
    }
}

#[test]
fn tabs_have_the_right_volume() {
    let slope = 36_f64.to_radians().tan();
    for (side, length) in [(Side::Back, 125.5), (Side::Left, 83.5)] {
        let [plain, tab] = [plain([3, 2, 7], false), with_tab([3, 2, 7], false, side)]
            .map(|options| volume(&hollow_bin(&options)));
        // A 1.4 mm edge on a triangle, from one inside wall to the other. The
        // round corners of the inside take off a little.
        let section = 15.85 * 1.4 + 15.85 * 15.85 * slope / 2.0;
        let expected = section * (length - 2.4);
        assert!(tab - plain < expected);
        assert!(tab - plain > 0.99 * expected);
    }
}

#[test]
fn tabs_are_at_the_chosen_height() {
    for lip in [false, true] {
        let top_of_bin = 21.0 + if lip { STACKING_LIP_HEIGHT } else { 0.0 };
        for (position, top) in [
            (TabPosition::Recessed, 21.0 - TAB_RECESS),
            (TabPosition::TopAligned, top_of_bin),
            (TabPosition::BottomAligned, top_of_bin + TAB_EDGE),
        ] {
            for side in Side::ALL {
                let mesh = hollow_bin(&at_position(with_tab([2, 2, 3], lip, side), position));
                // The front edge of the tab, which nothing else is level with.
                let front = 83.5 / 2.0 - 1.2 - TAB_DEPTH;
                let on_edge = mesh.vertices.iter().filter(|[x, y, _]| {
                    let inwards = match side {
                        Side::Back => *y,
                        Side::Front => -y,
                        Side::Left => -x,
                        Side::Right => *x,
                    };
                    (inwards - front).abs() < 1e-9
                });
                let heights: Vec<_> = on_edge.map(|point| point[2]).collect();
                let highest = heights.iter().copied().fold(f64::MIN, f64::max);
                assert!((highest - top).abs() < 1e-9, "{position:?} {lip} {side:?}");
                let has_bottom = heights.iter().any(|z| (z - (top - TAB_EDGE)).abs() < 1e-9);
                assert!(has_bottom, "{position:?} {lip} {side:?}");
            }
        }
    }
}

#[test]
fn raising_a_tab_moves_the_same_shape_up() {
    let added = |position| {
        let blank = volume(&hollow_bin(&plain([3, 2, 7], false)));
        let options = at_position(with_tab([3, 2, 7], false, Side::Back), position);
        volume(&hollow_bin(&options)) - blank
    };
    let recessed = added(TabPosition::Recessed);
    assert!((added(TabPosition::TopAligned) - recessed).abs() < 0.05);
    // Above the bin, the front edge also covers the tops of the walls.
    let walls = 1.4 * (125.5 * 17.05 - 123.1 * 15.85);
    let extra = added(TabPosition::BottomAligned) - recessed - walls;
    // The outside corners are rounder than the inside ones.
    let corners =
        1.4 * 2.0 * (1.0 - std::f64::consts::FRAC_PI_4) * (3.75_f64.powi(2) - 2.55_f64.powi(2));
    assert!((extra + corners).abs() < 0.1, "{extra} {corners}");
}

/// Lowest and highest corner of some text.
fn text_extents(options: &BinOptions) -> [[f32; 3]; 2] {
    let text = hollow_bin_parts(options).text.unwrap();
    extents(export(&text).iter().flat_map(|facet| facet.corners))
}

#[test]
fn text_is_a_separate_solid_on_the_chosen_side() {
    let rim = 3.0 * 7.0;
    for side in Side::ALL {
        for style in STYLES {
            let options = with_text([2, 2, 3], side, "Bolt g8", style);
            let parts = hollow_bin_parts(&options);
            check_solid(&parts.bin);
            check_solid(parts.text.as_ref().unwrap());

            let [min, max] = text_extents(&options);
            let (bottom, top) = match style {
                TextStyle::Raised => (0.0, TEXT_DEPTH),
                TextStyle::Engraved => (-TEXT_DEPTH, 0.0),
            };
            assert!((f64::from(min[2]) - (rim - TAB_RECESS + bottom)).abs() < 1e-4);
            assert!((f64::from(max[2]) - (rim - TAB_RECESS + top)).abs() < 1e-4);

            // Within the tab, and centred along the side.
            let (across, sign) = match side {
                Side::Back => (1, 1.0),
                Side::Front => (1, -1.0),
                Side::Left => (0, -1.0),
                Side::Right => (0, 1.0),
            };
            let wall = 83.5 / 2.0 - 1.2;
            let edges = [min[across] * sign, max[across] * sign].map(f64::from);
            assert!(
                edges
                    .iter()
                    .all(|&e| e > wall - TAB_DEPTH && e < wall - 1.4)
            );
            let along = 1 - across;
            assert!((min[along] + max[along]).abs() < 0.01);
            assert!(max[along] - min[along] > max[across] - min[across]);
        }
    }
}

/// Corners of some raised text, seen from above.
fn text_points(units: [u32; 3], side: Side, text: &str) -> Vec<[f64; 2]> {
    let options = with_text(units, side, text, TextStyle::Raised);
    let text = hollow_bin_parts(&options).text.unwrap();
    text.vertices.iter().map(|&[x, y, _]| [x, y]).collect()
}

/// Lowest and highest value along one axis.
fn range(points: &[[f64; 2]], axis: usize) -> [f64; 2] {
    [f64::min, f64::max].map(|pick| points.iter().map(|p| p[axis]).reduce(pick).unwrap())
}

#[test]
fn text_reads_from_left_to_right_at_the_back_and_front() {
    for side in [Side::Back, Side::Front] {
        // The first letter is taller than the dots after it.
        let points = text_points([2, 2, 3], side, "h.....");
        let (h, dots): (Vec<_>, Vec<_>) = points.iter().partition(|p| p[0] < 0.0);
        let [h, dots] = [h, dots].map(|points| range(&points, 1));
        assert!((h[0] - dots[0]).abs() < 0.2, "{side:?}");
        assert!(h[1] - h[0] > 3.0 * (dots[1] - dots[0]), "{side:?}");
    }
}

#[test]
fn text_is_a_column_of_upright_letters_on_the_left_and_right() {
    for side in [Side::Left, Side::Right] {
        // An L is upright and not mirrored if its foot is at the bottom right.
        let points = text_points([1, 1, 3], side, "L");
        let [[left, right], [bottom, top]] = [0, 1].map(|axis| range(&points, axis));
        assert!((top - bottom - 5.0).abs() < 0.01 && right - left < 4.0);
        let has = |x: f64, y: f64| {
            let near = |p: &&[f64; 2]| (p[0] - x).abs() < 0.01 && (p[1] - y).abs() < 0.01;
            points.iter().any(|p| near(&p))
        };
        assert!(has(left, top) && has(left, bottom) && has(right, bottom));
        assert!(!has(right, top));

        // Four letters from back to front, with a wider gap between words.
        let points = text_points([1, 3, 3], side, "LI IL");
        let mut heights: Vec<_> = points.iter().map(|p| p[1]).collect();
        heights.sort_by(|a, b| b.total_cmp(a));
        let gaps: Vec<_> = heights
            .windows(2)
            .map(|pair| pair[0] - pair[1])
            .filter(|gap| (1.0..4.3).contains(gap))
            .collect();
        for (gap, expected) in gaps.iter().zip([1.25, 4.25, 1.25]) {
            assert!((gap - expected).abs() < 0.01, "{gaps:?}");
        }
        assert_eq!(gaps.len(), 3, "{gaps:?}");
        // They share a centre line, and the whole column is centred.
        let [bottom, top] = range(&points, 1);
        assert!((bottom + top).abs() < 0.01);
    }
}

#[test]
fn columns_are_made_smaller_to_fit() {
    for side in [Side::Left, Side::Right] {
        for (text, size) in [("A very long label", 5.0), ("W", 30.0)] {
            for style in STYLES {
                let options = with_text([1, 1, 3], side, text, style);
                let options = edit(options, |text| {
                    text.size = size;
                    text.underlined = true;
                });
                assert!(text_fit(&options).size.unwrap() < size);
                let [min, max] = text_extents(&options);
                assert!(max[1] - min[1] < 39.1 && max[0] - min[0] < 14.45);
                check_solid(&hollow_bin(&options));
            }
        }
        let options = with_text([1, 1, 3], side, "\u{4e2d}A\u{4e2d}", TextStyle::Raised);
        assert_eq!(text_fit(&options).missing, ['\u{4e2d}']);
        let blank = with_text([1, 1, 3], side, " \u{4e2d} ", TextStyle::Raised);
        assert_eq!(hollow_bin_parts(&blank).text, None);
        check_solid(&hollow_bin(&blank));
    }
}

#[test]
fn one_piece_and_separate_parts_have_the_same_volume() {
    for style in STYLES {
        let options = with_text([2, 1, 3], Side::Back, "Ø 8 mm & %", style);
        let whole = hollow_bin(&options);
        check_solid(&whole);
        let parts = hollow_bin_parts(&options);
        let (bin, text) = (volume(&parts.bin), volume(&parts.text.unwrap()));
        assert!(text > 5.0);
        let blank = volume(&hollow_bin(&with_tab([2, 1, 3], true, Side::Back)));
        let (expected_whole, expected_bin) = match style {
            TextStyle::Raised => (blank + text, blank),
            TextStyle::Engraved => (blank - text, blank - text),
        };
        assert!((volume(&whole) - expected_whole).abs() < 0.05);
        assert!((bin - expected_bin).abs() < 0.05);
    }
}

#[test]
fn text_has_the_chosen_size_unless_it_does_not_fit() {
    let options = |units, text: &str, size: f64| {
        let options = with_text(units, Side::Back, text, TextStyle::Raised);
        edit(options, |text| text.size = size)
    };
    let height = |options: &BinOptions| {
        let [min, max] = text_extents(options);
        max[1] - min[1]
    };
    let fits = options([1, 1, 3], "HI", 6.0);
    assert_eq!(text_fit(&fits).size, Some(6.0));
    assert!((height(&fits) - 6.0).abs() < 0.05);

    // Too tall, then too long.
    for (text, size) in [("HI", 50.0), ("A very long label for a small bin", 6.0)] {
        let options = options([1, 1, 3], text, size);
        let actual = text_fit(&options).size.unwrap();
        assert!(actual > 0.5 && actual < size);
        let [min, max] = text_extents(&options);
        assert!(max[0] - min[0] < 39.1 && max[1] - min[1] < 14.45);
        check_solid(&hollow_bin(&options));
    }
}

#[test]
fn reports_characters_that_the_font_does_not_have() {
    let options = with_text(
        [2, 1, 3],
        Side::Back,
        "A \u{4e2d}\u{4e2d}",
        TextStyle::Raised,
    );
    let fit = text_fit(&options);
    assert_eq!(fit.missing, ['\u{4e2d}']);
    assert_eq!(fit.size, Some(5.0));

    for text in ["", "  ", "\u{4e2d}"] {
        for style in STYLES {
            let options = with_text([1, 1, 3], Side::Back, text, style);
            assert_eq!(text_fit(&options).size, None);
            assert_eq!(hollow_bin_parts(&options).text, None);
            check_solid(&hollow_bin(&options));
        }
    }
    assert!(Font::new(b"not a font".to_vec(), 0).is_none());
}

fn edit(mut options: BinOptions, change: impl FnOnce(&mut TabText)) -> BinOptions {
    change(options.label_tab.as_mut().unwrap().text.as_mut().unwrap());
    options
}

#[test]
fn underlines_join_the_letters_that_cross_them() {
    for style in STYLES {
        let plain = with_text([2, 1, 3], Side::Back, "gjpqy", style);
        let underlined = edit(plain.clone(), |text| text.underlined = true);
        check_solid(&hollow_bin(&underlined));
        let parts = hollow_bin_parts(&underlined);
        check_solid(parts.text.as_ref().unwrap());

        // The line adds its own area, less where letters cross it.
        let [without, with] =
            [&plain, &underlined].map(|options| volume(&hollow_bin_parts(options).text.unwrap()));
        let [min, max] = text_extents(&underlined);
        let line = f64::from(max[0] - min[0]) * 0.5 * TEXT_DEPTH;
        assert!(with > without + 0.5 * line, "{with} {without} {line}");
        assert!(with < without + 1.1 * line, "{with} {without} {line}");
    }
}

#[test]
fn slanted_letters_lean_to_the_right() {
    let upright = with_text([2, 1, 3], Side::Back, "I", TextStyle::Raised);
    let slanted = edit(upright.clone(), |text| text.font = text.font.slanted());
    check_solid(&hollow_bin(&slanted));
    let width = |options: &BinOptions| {
        let [min, max] = text_extents(options);
        max[0] - min[0]
    };
    assert!(width(&slanted) > width(&upright) + 0.8);

    let text = hollow_bin_parts(&slanted).text.unwrap();
    let by_height = |a: &&[f64; 3], b: &&[f64; 3]| a[1].total_cmp(&b[1]);
    let lowest = text.vertices.iter().min_by(by_height).unwrap();
    let highest = text.vertices.iter().max_by(by_height).unwrap();
    assert!(highest[0] > lowest[0]);
}

for_each_position!(check_text_depth:
    recessed_text_is_as_deep_as_asked_within_limits,
    top_aligned_text_is_as_deep_as_asked_within_limits,
    bottom_aligned_text_is_as_deep_as_asked_within_limits);

fn check_text_depth(position: TabPosition) {
    for style in STYLES {
        for lip in [false, true] {
            let deepest = deepest_text(position, style, lip);
            for (asked, expected) in [(0.4, 0.4), (0.0, 0.1), (9.0, deepest)] {
                let options = with_text([1, 1, 2], Side::Back, "Hi", style);
                let options = edit(options, |text| text.depth = asked);
                let mut options = at_position(options, position);
                options.stacking_lip = lip;
                let [min, max] = text_extents(&options);
                assert!((f64::from(max[2] - min[2]) - expected).abs() < 1e-4);
                let mesh = hollow_bin(&options);
                check_solid(&mesh);
                check_size(&mesh, options.outside_size().map(|x| x as f32));
                let parts = hollow_bin_parts(&options);
                check_solid(&parts.bin);
                check_solid(&parts.text.unwrap());
            }
        }
    }
}

#[test]
fn only_variable_fonts_can_be_made_bold() {
    assert!(font().bold().is_none());
}

#[test]
fn bins_still_stack_on_raised_text() {
    // As high as raised text can go.
    let lower = with_text([1, 1, 3], Side::Back, "HHHHHH", TextStyle::Raised);
    let lower = hollow_bin(&edit(lower, |text| text.depth = 9.0));
    let upper = hollow_bin(&plain([1, 1, 2], true));
    // The upper bin rests 0.35 mm below the lower bin's height in units, on the
    // slopes of the lip and not on the text.
    let resting = 21.0 - 0.35;
    assert!(fits(&upper, &lower, resting + 0.01));
    let highest_text =
        21.0 - TAB_RECESS + deepest_text(TabPosition::Recessed, TextStyle::Raised, true);
    assert!(highest_text < resting - 0.04);

    // Only a recessed tab leaves space for the feet.
    for position in [TabPosition::TopAligned, TabPosition::BottomAligned] {
        let lower = hollow_bin(&at_position(
            with_tab([1, 1, 3], true, Side::Back),
            position,
        ));
        assert!(!fits(&upper, &lower, resting + 0.01));
    }
}
