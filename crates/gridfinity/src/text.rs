use std::collections::HashSet;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use harfrust::{Buffer, Direction, ShapeOptions, ShaperFont, shape};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{IntOverlayOptions, Overlay};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::core::solver::Solver;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::i_shape::int::shape::IntContour;
use skrifa::instance::{Location, Size};
use skrifa::metrics::Metrics;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider, Tag};
use unicode_bidi::BidiInfo;
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

/// How far a straight segment may be from the curve it stands for.
const TOLERANCE: f64 = 0.01;

/// Outlines are rounded to this, which is more than a slicer can notice and
/// still exact enough to stay separate in the single precision of STL.
const STEPS_PER_MM: f64 = 1000.0;

/// A closed loop of points.
pub(crate) type Contour = Vec<[f64; 2]>;

/// A font for text on a label. Copies share the same data.
#[derive(Clone)]
pub struct Font(Arc<FontData>);

struct FontData {
    bytes: Arc<Vec<u8>>,
    index: u32,
    shaper: harfrust::Font,
    /// Where a variable font is set to, such as how bold it is.
    location: Location,
    /// How far the top of a letter leans over, as a part of its height.
    slant: f64,
}

/// Weights of regular and bold letters.
const REGULAR: f32 = 400.0;
const BOLD: f32 = 700.0;

/// The slant that browsers use for fonts without italics, about 11 degrees.
const SLANT: f64 = 0.2;

/// The thinnest underline, as a part of the height of capitals. Fonts are made
/// for screens and paper, and many ask for less than a printer can manage.
const THINNEST_UNDERLINE: f64 = 0.1;

impl Font {
    /// Reads a TrueType or OpenType font. `index` picks one from a collection,
    /// and is otherwise 0. Variable fonts are set to a regular weight, as some
    /// start much thinner. Returns `None` if the data is not a font.
    pub fn new(bytes: Vec<u8>, index: u32) -> Option<Self> {
        let bytes = Arc::new(bytes);
        FontRef::from_index(&bytes, index).ok()?;
        let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = bytes.clone();
        let shaper = harfrust::Font::new(harfrust::font::Blob::from(shared), index)?;
        let font = Self(Arc::new(FontData {
            bytes,
            index,
            shaper,
            location: Location::default(),
            slant: 0.0,
        }));
        Some(font.with_weight(REGULAR, REGULAR).unwrap_or(font))
    }

    /// The same font in bold, if it is a variable font that goes that far.
    pub fn bold(&self) -> Option<Self> {
        self.with_weight(BOLD, 600.0)
    }

    /// Sets the weight of a variable font, or gets as near as it goes. Returns
    /// `None` if it cannot be varied, or not as far as `least`.
    fn with_weight(&self, wanted: f32, least: f32) -> Option<Self> {
        let FontData {
            bytes,
            index,
            shaper,
            slant,
            ..
        } = &*self.0;
        let axes = FontRef::from_index(bytes, *index).ok()?.axes();
        let weight = axes.get_by_tag(Tag::new(b"wght"))?;
        (weight.max_value() >= least).then(|| {
            let setting = [("wght", wanted)];
            Self(Arc::new(FontData {
                bytes: Arc::clone(bytes),
                index: *index,
                shaper: shaper.instance_builder().variations(setting).build(),
                location: axes.location(setting),
                slant: *slant,
            }))
        })
    }

    /// The same font leaning over, for fonts that have no italics.
    pub fn slanted(&self) -> Self {
        let data = &*self.0;
        Self(Arc::new(FontData {
            bytes: Arc::clone(&data.bytes),
            index: data.index,
            shaper: data.shaper.clone(),
            location: data.location.clone(),
            slant: SLANT,
        }))
    }
}

impl PartialEq for Font {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for Font {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Font({} bytes)", self.0.bytes.len())
    }
}

/// A line of text at 1 mm high capitals, with its baseline on the X axis.
pub(crate) struct Line {
    curves: Vec<Curve>,
    /// Lowest and highest corner.
    underline: Option<[[f64; 2]; 2]>,
    /// Characters that the font cannot draw.
    pub missing: Vec<char>,
}

/// Space between the letters of a column, as a part of the height of capitals.
const COLUMN_GAP: f64 = 0.25;
/// Extra space between words in a column.
const COLUMN_SPACE: f64 = 0.6;

/// Upright letters one below another, centred on the origin. The unit is the
/// height of a capital letter.
pub(crate) struct Column {
    /// Each letter, and where to place it.
    pub letters: Vec<(Line, [f64; 2])>,
    pub width: f64,
    pub height: f64,
    /// Characters that the font cannot draw.
    pub missing: Vec<char>,
}

impl Column {
    pub fn new(text: &str, font: &Font, underlined: bool) -> Self {
        let mut column = Self {
            letters: Vec::new(),
            width: 0.0,
            height: 0.0,
            missing: Vec::new(),
        };
        let mut gap = 0.0;
        // Accents stay with their letters.
        for letter in text.graphemes(true) {
            if letter.chars().all(|c| c.is_whitespace() || c.is_control()) {
                if !column.letters.is_empty() {
                    gap = COLUMN_GAP + COLUMN_SPACE;
                }
                continue;
            }
            let line = Line::new(letter, font, underlined);
            for &character in &line.missing {
                if !column.missing.contains(&character) {
                    column.missing.push(character);
                }
            }
            let Some([[left, bottom], [right, top]]) = line.bounds() else {
                continue;
            };
            // Spaced by what can be seen, so that the gaps look even.
            let y = -column.height - gap - top;
            column.letters.push((line, [-(left + right) / 2.0, y]));
            column.width = column.width.max(right - left);
            column.height = -(y + bottom);
            gap = COLUMN_GAP;
        }
        for (_, [_, y]) in &mut column.letters {
            *y += column.height / 2.0;
        }
        column
    }
}

/// Splits part of a text where the script changes. Spaces, digits and marks belong
/// to the script before them.
fn split_by_script(text: &str, run: Range<usize>) -> Vec<Range<usize>> {
    let mut parts = Vec::new();
    let mut start = run.start;
    let mut current = None;
    for (i, character) in text[run.clone()].char_indices() {
        let script = character.script();
        if matches!(script, Script::Common | Script::Inherited | Script::Unknown) {
            continue;
        }
        if current.is_some_and(|current| current != script) {
            parts.push(start..run.start + i);
            start = run.start + i;
        }
        current = Some(script);
    }
    parts.push(start..run.end);
    parts
}

/// Part of an outline, ending at the last point.
enum Curve {
    Start([f64; 2]),
    To([f64; 2]),
    Quadratic([[f64; 2]; 2]),
    Cubic([[f64; 2]; 3]),
}

impl Line {
    pub fn new(text: &str, font: &Font, underlined: bool) -> Self {
        let mut line = Self {
            curves: Vec::new(),
            underline: None,
            missing: Vec::new(),
        };
        let Ok(font_ref) = FontRef::from_index(&font.0.bytes, font.0.index) else {
            return line;
        };
        // A line break would come out as a missing character.
        let text = text.replace(char::is_control, " ");
        // Numbers and Latin letters read from left to right within Hebrew and
        // Arabic, so each stretch in one direction is shaped by itself. So is each
        // script, as they have their own rules for joining letters.
        let directions = BidiInfo::new(&text, None);
        let runs = directions.paragraphs.iter().flat_map(|paragraph| {
            let (levels, runs) = directions.visual_runs(paragraph, paragraph.range.clone());
            let with_direction = runs.into_iter().map(|run| {
                let is_leftwards = levels[run.start].is_rtl();
                let mut parts = split_by_script(&text, run);
                if is_leftwards {
                    parts.reverse();
                }
                parts.into_iter().map(move |part| (part, is_leftwards))
            });
            with_direction.flatten().collect::<Vec<_>>()
        });
        let shaper = ShaperFont::new(&font.0.shaper);

        let size = Size::unscaled();
        let metrics = font_ref.metrics(size, &font.0.location);
        let capitals = capital_height(&metrics);
        let glyphs = font_ref.outline_glyphs();
        let (mut x, mut y) = (0.0, 0.0);
        for (run, is_leftwards) in runs {
            let text = &text[run];
            let mut buffer = Buffer::new();
            buffer.push_str(text);
            buffer.set_direction(if is_leftwards {
                Direction::RightToLeft
            } else {
                Direction::LeftToRight
            });
            buffer.guess_segment_properties();
            if shape(&shaper, &mut buffer, ShapeOptions::new()).is_err() {
                continue;
            }
            for (info, position) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
                let mut pen = Pen {
                    curves: &mut line.curves,
                    offset: [
                        x + f64::from(position.x_offset),
                        y + f64::from(position.y_offset),
                    ],
                    scale: 1.0 / capitals,
                    slant: font.0.slant,
                };
                // Glyph 0 stands for a missing character.
                let glyph = (info.glyph_id != 0)
                    .then(|| glyphs.get(GlyphId::new(info.glyph_id)))
                    .flatten();
                let settings = DrawSettings::unhinted(size, &font.0.location);
                let drawn = glyph.is_some_and(|glyph| glyph.draw(settings, &mut pen).is_ok());
                let character = text
                    .get(info.cluster as usize..)
                    .and_then(|rest| rest.chars().next());
                if let Some(character) = character
                    && !drawn
                    && !character.is_whitespace()
                    && !character.is_control()
                    && !line.missing.contains(&character)
                {
                    line.missing.push(character);
                }
                x += f64::from(position.x_advance);
                y += f64::from(position.y_advance);
            }
        }
        if underlined && !line.curves.is_empty() {
            let stated = metrics.underline.unwrap_or_default();
            let thickness = (f64::from(stated.thickness) / capitals).max(THINNEST_UNDERLINE);
            // Clear of the letters above it, whatever the font says.
            let top = (f64::from(stated.offset) / capitals).min(-THINNEST_UNDERLINE);
            line.underline = Some([[0.0, top - thickness], [x / capitals, top]]);
        }
        line
    }

    /// Lowest and highest X and Y of the outlines, or `None` if there are none.
    pub fn bounds(&self) -> Option<[[f64; 2]; 2]> {
        let points = self.contours(0.05).into_iter().flatten();
        let points = points.chain(self.underline.into_iter().flatten());
        points.map(|point| [point; 2]).reduce(|[min, max], [p, _]| {
            [
                [min[0].min(p[0]), min[1].min(p[1])],
                [max[0].max(p[0]), max[1].max(p[1])],
            ]
        })
    }

    /// The outlines as straight segments that stay this close to the curves.
    fn contours(&self, tolerance: f64) -> Vec<Contour> {
        let mut contours: Vec<Contour> = Vec::new();
        let mut from = [0.0; 2];
        for curve in &self.curves {
            let (points, bend): (&[[f64; 2]], f64) = match curve {
                Curve::Start(point) => {
                    contours.push(vec![*point]);
                    from = *point;
                    continue;
                }
                Curve::To(point) => (std::slice::from_ref(point), 0.0),
                Curve::Quadratic([a, b]) => (&[*a, *b], bend(from, *a, *b) / 4.0),
                Curve::Cubic([a, b, c]) => (
                    &[*a, *b, *c],
                    bend(from, *a, *b).max(bend(*a, *b, *c)) * 0.75,
                ),
            };
            // The error falls with the square of the number of segments.
            let segments = (bend / tolerance).sqrt().ceil().clamp(1.0, 100.0) as u32;
            if let Some(contour) = contours.last_mut() {
                for i in 1..=segments {
                    let t = f64::from(i) / f64::from(segments);
                    contour.push(point_on(from, points, t));
                }
            }
            if let Some(&last) = points.last() {
                from = last;
            }
        }
        contours
    }

    /// The outlines at this size, moved to `origin`. Letters that overlap are
    /// joined, and no two edges cross.
    pub fn place(&self, size: f64, origin: [f64; 2]) -> Vec<Contour> {
        let to_steps = |value: f64| (value * STEPS_PER_MM).round() as i32;
        let place = |[x, y]: [f64; 2]| IntPoint {
            x: to_steps(x * size + origin[0]),
            y: to_steps(y * size + origin[1]),
        };
        let contours: Vec<IntContour<i32>> = self
            .contours(TOLERANCE / size)
            .into_iter()
            .map(|contour| contour.into_iter().map(place).collect())
            .collect();
        let underline = self
            .underline
            .iter()
            .map(|&[[left, bottom], [right, top]]| {
                [[left, bottom], [right, bottom], [right, top], [left, top]]
                    .map(place)
                    .to_vec()
            });
        let underline: Vec<IntContour<i32>> = underline.collect();
        // Kept apart from the letters until here, as fonts differ in which way
        // round outlines go, and opposite ways would cut holes in each other.
        let mut shapes = union(&contours, &underline);
        // Bridging one place could make another, but hardly ever does.
        for _ in 0..4 {
            let bridges = bridges(&shapes);
            if bridges.is_empty() {
                break;
            }
            shapes = union(&shapes, &bridges);
        }
        shapes
            .into_iter()
            .map(|contour| {
                let to_mm = |steps: i32| f64::from(steps) / STEPS_PER_MM;
                contour
                    .into_iter()
                    .map(|p| [to_mm(p.x), to_mm(p.y)])
                    .collect()
            })
            .collect()
    }
}

/// Joins outlines that overlap. Points where they only touch are kept.
fn union(a: &[IntContour<i32>], b: &[IntContour<i32>]) -> Vec<IntContour<i32>> {
    let options = IntOverlayOptions::keep_output_points();
    Overlay::from_subj_and_clip_custom(a, b, options, Solver::default())
        .overlay(OverlayRule::Union, FillRule::NonZero)
        .into_iter()
        .flatten()
        .collect()
}

/// A small square over every point where outlines only touch. A solid cannot
/// hang together by a point, so it needs a little width there.
fn bridges(contours: &[IntContour<i32>]) -> Vec<IntContour<i32>> {
    const REACH: i32 = 10;
    let mut seen = HashSet::new();
    let points = contours.iter().flatten();
    let shared = points.filter(|point| !seen.insert((point.x, point.y)));
    shared
        .map(|point| {
            [(-1, -1), (1, -1), (1, 1), (-1, 1)]
                .map(|(x, y)| IntPoint {
                    x: point.x + x * REACH,
                    y: point.y + y * REACH,
                })
                .to_vec()
        })
        .collect()
}

/// How far a curve with these control points is from being straight.
fn bend(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (a[0] - 2.0 * b[0] + c[0]).hypot(a[1] - 2.0 * b[1] + c[1])
}

/// The point at `t`, from 0 to 1, on a curve given by its control points.
fn point_on(from: [f64; 2], points: &[[f64; 2]], t: f64) -> [f64; 2] {
    let mut row = [[0.0; 2]; 4];
    row[0] = from;
    row[1..=points.len()].copy_from_slice(points);
    for count in (1..=points.len()).rev() {
        for i in 0..count {
            row[i] = [0, 1].map(|axis| row[i][axis] * (1.0 - t) + row[i + 1][axis] * t);
        }
    }
    row[0]
}

/// Height of capital letters in font units.
fn capital_height(metrics: &Metrics) -> f64 {
    let stated = metrics.cap_height.map(f64::from).filter(|&h| h > 0.0);
    // Close to right for most fonts that do not state it.
    stated.unwrap_or(0.7 * f64::from(metrics.units_per_em))
}

struct Pen<'a> {
    curves: &'a mut Vec<Curve>,
    /// In font units.
    offset: [f64; 2],
    scale: f64,
    slant: f64,
}

impl Pen<'_> {
    fn point(&self, x: f32, y: f32) -> [f64; 2] {
        // Slanted by the height in the line, so that accents stay over letters.
        let y = f64::from(y) + self.offset[1];
        let x = f64::from(x) + self.offset[0] + self.slant * y;
        [x * self.scale, y * self.scale]
    }
}

impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.curves.push(Curve::Start(self.point(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.curves.push(Curve::To(self.point(x, y)));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let points = [self.point(cx, cy), self.point(x, y)];
        self.curves.push(Curve::Quadratic(points));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let points = [self.point(cx0, cy0), self.point(cx1, cy1), self.point(x, y)];
        self.curves.push(Curve::Cubic(points));
    }

    // Every contour is treated as closed.
    fn close(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(left: i32, bottom: i32) -> IntContour<i32> {
        [(0, 0), (1000, 0), (1000, 1000), (0, 1000)]
            .map(|(x, y)| IntPoint {
                x: left + x,
                y: bottom + y,
            })
            .to_vec()
    }

    #[test]
    fn outlines_that_touch_at_a_point_are_bridged() {
        // Corner to corner, and a corner on the middle of a side.
        let diamond = [(500, 1000), (1000, 1500), (500, 2000), (0, 1500)];
        let diamond = diamond.map(|(x, y)| IntPoint { x, y }).to_vec();
        for other in [square(1000, 1000), diamond] {
            let touching = union(&[square(0, 0)], &[other]);
            let bridges = bridges(&touching);
            assert_eq!(bridges.len(), 1);
            let joined = union(&touching, &bridges);
            assert_eq!(joined.len(), 1);
            assert!(super::bridges(&joined).is_empty());
        }
    }

    #[test]
    fn scripts_are_split() {
        let split = |text: &str| {
            let parts = split_by_script(text, 0..text.len());
            parts
                .iter()
                .map(|part| text[part.clone()].to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(split("M3 x 10"), ["M3 x 10"]);
        assert_eq!(split("3 \u{939}\u{93f}"), ["3 \u{939}\u{93f}"]);
        assert_eq!(
            split("USB \u{939}\u{93f} 2 A"),
            ["USB ", "\u{939}\u{93f} 2 ", "A"]
        );
        // An accent is not a script of its own.
        assert_eq!(split("e\u{301}a"), ["e\u{301}a"]);
        assert_eq!(split(""), [""]);
    }

    #[test]
    fn latin_letters_keep_their_order_after_hebrew() {
        let font = Font::new(epaint_default_fonts::UBUNTU_LIGHT.to_vec(), 0).unwrap();
        // Relative to the first point. The font has no Hebrew, so only the L and
        // the I are drawn.
        let shape = |text| {
            let points = Line::new(text, &font, false).contours(0.01).concat();
            let [x, y] = points[0];
            let steps = |value: f64| (value * 1000.0).round();
            let moved = points.iter().map(|p| [steps(p[0] - x), steps(p[1] - y)]);
            moved.collect::<Vec<_>>()
        };
        assert_eq!(shape("\u{5d0}\u{5d1} LI"), shape("LI"));
        assert_eq!(shape("LI \u{5d0}\u{5d1}"), shape("LI"));
        let line = Line::new("\u{5d0}\u{5d1} LI", &font, false);
        assert_eq!(line.missing.len(), 2);
    }
}
