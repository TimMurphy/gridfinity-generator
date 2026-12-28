//! Finds the shapes of items in a photo of them on a sheet of white paper.

use std::collections::HashMap;

use crate::shadow_box::bounds;
use crate::text::Contour;

/// The paper that items are photographed on. Its size sets the scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    A4,
    Letter,
}

impl Paper {
    /// Longer and shorter side in millimetres.
    pub fn size(self) -> [f64; 2] {
        match self {
            Self::A4 => [297.0, 210.0],
            Self::Letter => [279.4, 215.9],
        }
    }
}

/// The corners of the paper in a photo, in pixels from its top left.
pub type Corners = [[f64; 2]; 4];

/// A photo as rows of red, green and blue pixels, from the top left.
#[derive(Clone, PartialEq, Eq)]
pub struct Photo {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 3]>,
}

/// The shape of an item in a photo.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// In millimetres, anticlockwise, with its middle at zero. Its longest straight
    /// part is along X or Y, and its longer side is along X.
    pub outline: Contour,
    /// The same line in the photo, in pixels.
    pub in_photo: Contour,
    /// The same line in the photo from [`Photo::align`], in pixels.
    pub in_aligned: Contour,
    /// Set if it reaches the edge of the paper, so some of it may be missing.
    pub cut_off: bool,
}

/// Distance from a phone's lens to its picture, for a picture with a longer side of
/// 1. This is the usual main camera, at about 26 mm for 35 mm film.
const FOCAL_LENGTH: f64 = 0.75;
/// How much of the paper has to be inside its four corners. This is a little under 1
/// for bent edges, but less than for paper with a corner covered.
const FOUR_SIDED: f64 = 0.975;
/// How far off the shape of a sheet can seem, as a logarithm, at a steep angle or with
/// a zoomed lens. Half a sheet taken for a whole one makes every item the wrong size,
/// so this is generous.
const SHEET_STRETCH: f64 = 0.35;
/// The most other bright areas that may be parts of the paper.
const MOST_PARTS: usize = 6;
/// Samples of the paper along each millimetre.
const RESOLUTION: f64 = 4.0;
/// Ignored round the edge of the paper, in millimetres. The edge may be bent or
/// its corners a little out.
const BORDER: f64 = 3.0;
/// How far to look for the full colour of an item and of the paper from the edge
/// between them, in samples.
const EDGE_REACH: usize = 3;
/// The smallest shape to look for, in square millimetres.
const SMALLEST: f64 = 25.0;
/// How far a simplified line may be from the original, in millimetres.
const TOLERANCE: f64 = 0.05;
/// How far a straight part of an item may be from a straight line, in millimetres.
const STRAIGHT: f64 = 0.2;

impl Photo {
    /// Returns `None` if the photo is empty or the number of pixels is wrong.
    pub fn new(width: usize, height: usize, pixels: Vec<[u8; 3]>) -> Option<Self> {
        let is_right = !pixels.is_empty() && width.checked_mul(height) == Some(pixels.len());
        is_right.then_some(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn pixels(&self) -> &[[u8; 3]] {
        &self.pixels
    }

    /// Looks for a sheet of white paper: the largest bright area, if it has four
    /// corners.
    pub fn find_paper(&self) -> Option<Corners> {
        // Wood and other warm colours have little blue, so the darkest channel
        // tells them from paper better than the brightness does.
        let darkest = |pixel: &[u8; 3]| pixel.iter().copied().min().unwrap_or(0);
        let mut histogram = [0; 256];
        for pixel in &self.pixels {
            histogram[usize::from(darkest(pixel))] += 1;
        }
        let threshold = split(&histogram);
        let bright = |pixel: &[u8; 3]| usize::from(darkest(pixel)) > threshold;
        let mut waiting: Vec<bool> = self.pixels.iter().map(bright).collect();

        let mut areas: Vec<Vec<usize>> = Vec::new();
        for start in 0..waiting.len() {
            if !std::mem::take(&mut waiting[start]) {
                continue;
            }
            let mut area = vec![start];
            let mut next = 0;
            while let Some(&at) = area.get(next) {
                next += 1;
                let x = at % self.width;
                let beside = [
                    (x > 0).then(|| at - 1),
                    (x + 1 < self.width).then_some(at + 1),
                    at.checked_sub(self.width),
                    Some(at + self.width),
                ];
                for at in beside.into_iter().flatten() {
                    if waiting.get_mut(at).is_some_and(std::mem::take) {
                        area.push(at);
                    }
                }
            }
            areas.push(area);
        }
        areas.sort_by_key(|area| std::cmp::Reverse(area.len()));
        let largest = areas.first()?;
        let outside = self.outside(largest);
        let corners = four_corners(&outside)?;

        let whole = (self.width * self.height) as f64;
        let size = area(&corners);
        // All of its edges have to be in the photo.
        let [right, bottom] = [self.width, self.height].map(|v| v as f64 - 1.0);
        let is_at_edge = |[x, y]: &[f64; 2]| *x <= 1.0 || *y <= 1.0 || *x >= right || *y >= bottom;
        if size < 0.05 * whole || size > 0.97 * whole || corners.iter().any(is_at_edge) {
            return None;
        }
        // Dark items right across the paper leave parts that have four corners, and so
        // do some of them together. Other sheets in line with this one can as well, so
        // this is only certain if they are nowhere near the shape of a sheet.
        let others = areas[1..]
            .iter()
            .take_while(|other| 20 * other.len() > largest.len());
        let others: Vec<Contour> = others
            .take(MOST_PARTS)
            .map(|other| self.outside(other))
            .collect();
        let is_part = (1..1 << others.len()).any(|chosen: usize| {
            let mut points = outside.clone();
            for (i, other) in others.iter().enumerate() {
                if chosen >> i & 1 == 1 {
                    points.extend(other);
                }
            }
            four_corners(&hull(points)).is_some_and(|around| {
                area(&around) > 1.1 * size && self.stretch(around) < SHEET_STRETCH
            })
        });
        (!is_part).then(|| in_order(corners))
    }

    /// How far four corners are from those of any sheet of paper, or 0 if they fit.
    fn stretch(&self, corners: Corners) -> f64 {
        let sheets = [Paper::A4, Paper::Letter].map(|paper| Sheet::new(self, corners, paper));
        let stretches = sheets
            .iter()
            .flatten()
            .map(|sheet| sheet.view.stretch(self));
        stretches.fold(f64::INFINITY, f64::min)
    }

    /// The line round an area, given as places in `pixels`, without any bays.
    fn outside(&self, pixels: &[usize]) -> Contour {
        // Only the ends of each row can be corners.
        let mut rows: HashMap<usize, [usize; 2]> = HashMap::new();
        for at in pixels {
            let (x, y) = (at % self.width, at / self.width);
            let ends = rows.entry(y).or_insert([x, x]);
            *ends = [ends[0].min(x), ends[1].max(x)];
        }
        let points = rows.into_iter().flat_map(|(y, [left, right])| {
            // Pixels are squares, and these are their outside corners.
            [(left, y), (right + 1, y), (left, y + 1), (right + 1, y + 1)]
        });
        hull(points.map(|(x, y)| [x as f64, y as f64]).collect())
    }

    /// The paper on its own, straight and seen from right above. Returns `None` if
    /// the corners do not go round a sheet of paper.
    pub fn align(&self, corners: Corners, paper: Paper) -> Option<Photo> {
        let sheet = Sheet::new(self, corners, paper)?;
        let [width, height] = sheet.samples();
        let samples = self.flatten(&sheet).into_iter();
        let pixels = samples.map(|colour| colour.map(|v| v.round() as u8));
        Photo::new(width, height, pixels.collect())
    }

    /// Finds items on the paper, largest first. `sensitivity` goes from 0 to 1:
    /// higher values find items that are closer to the colour of the paper, but
    /// also more of their shadows. Returns `None` if the corners do not go round
    /// a sheet of paper.
    pub fn trace(&self, corners: Corners, paper: Paper, sensitivity: f64) -> Option<Vec<Shape>> {
        let sheet = Sheet::new(self, corners, paper)?;
        let Sheet { size, view } = &sheet;
        let [columns, rows] = sheet.samples();
        let samples = self.flatten(&sheet);
        let mut contrast = contrast_with_paper(&samples, columns, rows);
        // Evens out noise, and makes the line round an item smoother.
        for _ in 0..2 {
            blur(&mut contrast, columns, rows);
        }
        let mut histogram = [0; 256];
        for &value in &contrast {
            histogram[(value * 255.0) as usize] += 1;
        }
        // Clean paper has some contrast with itself, which is not an item. Shiny
        // items are not much darker than paper in places.
        let automatic = (split(&histogram) as f64 / 255.0).clamp(0.12, 0.25);
        let threshold = automatic * 4f64.powf(1.0 - 2.0 * sensitivity.clamp(0.0, 1.0));
        let threshold = threshold.clamp(0.03, 0.95) as f32;
        let border = (BORDER * RESOLUTION) as usize;
        for (i, value) in contrast.iter_mut().enumerate() {
            let (x, y) = (i % columns, i / columns);
            if x.min(y) < border || x + border >= columns || y + border >= rows {
                *value = 0.0;
            }
        }

        let contrast = with_sharp_edges(&contrast, columns, rows, threshold);
        let mut lines: Vec<(f64, Contour)> = level_lines(&contrast, columns, rows, threshold)
            .into_iter()
            .map(|line| simplify(&line.iter().map(|p| p.map(|v| v / RESOLUTION)).collect()))
            .map(|line| (area(&line), line))
            // Holes go the other way round. Pockets have none, so they are left out.
            .filter(|(area, _)| *area >= SMALLEST)
            .collect();
        lines.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut found: Vec<Contour> = Vec::new();
        for (_, line) in lines {
            // Part of another item, seen through a hole in it.
            if !found.iter().any(|other| is_inside(line[0], other)) {
                found.push(line);
            }
        }
        let shapes = found.into_iter().map(|line| {
            let [min, max] = bounds(&line);
            let edge = BORDER + 1.0;
            Shape {
                cut_off: (0..2).any(|i| min[i] < edge || max[i] > size[i] - edge),
                in_photo: line.iter().map(|&p| view.at(p)).collect(),
                in_aligned: line.iter().map(|p| p.map(|v| v * RESOLUTION)).collect(),
                // Y goes down in a photo and up in a bin.
                outline: straighten(line.iter().rev().map(|&[x, y]| [x, -y]).collect()),
            }
        });
        Some(shapes.collect())
    }

    /// The colours on a sheet, in rows from its top left.
    fn flatten(&self, sheet: &Sheet) -> Vec<[f32; 3]> {
        let [columns, rows] = sheet.samples();
        let at = |i: usize| (i as f64 + 0.5) / RESOLUTION;
        let mut samples = Vec::with_capacity(columns * rows);
        for row in 0..rows {
            let points = (0..columns).map(|column| [at(column), at(row)]);
            samples.extend(points.map(|point| self.sample(sheet.view.at(point))));
        }
        samples
    }

    /// The colour at a point, blended from the nearest pixels.
    fn sample(&self, point: [f64; 2]) -> [f32; 3] {
        let position = |value: f64, count: usize| {
            let value = (value - 0.5).clamp(0.0, (count - 1) as f64);
            let first = value as usize;
            (first, (first + 1).min(count - 1), value.fract() as f32)
        };
        let (left, right, across) = position(point[0], self.width);
        let (top, bottom, down) = position(point[1], self.height);
        let pixel = |x: usize, y: usize| self.pixels[y * self.width + x].map(f32::from);
        let corners = [(left, top), (right, top), (left, bottom), (right, bottom)];
        let [a, b, c, d] = corners.map(|(x, y)| pixel(x, y));
        std::array::from_fn(|i| {
            let above = a[i] + (b[i] - a[i]) * across;
            let below = c[i] + (d[i] - c[i]) * across;
            above + (below - above) * down
        })
    }
}

/// A sheet of paper in a photo.
struct Sheet {
    /// Width and height in millimetres, the way up that it is in the photo.
    size: [f64; 2],
    view: Perspective,
}

impl Sheet {
    /// Returns `None` if the corners do not go round a sheet of paper.
    fn new(photo: &Photo, corners: Corners, paper: Paper) -> Option<Self> {
        let corners = in_order(corners);
        let is_convex =
            (0..4).all(|i| turn(corners[i], corners[(i + 1) % 4], corners[(i + 2) % 4]) > 1.0);
        if !is_convex {
            return None;
        }
        // Seen at an angle, the longer side can look shorter. A step along either
        // side is the same length for the camera only the right way round.
        let [long, short] = paper.size();
        let sheets = [[long, short], [short, long]]
            .into_iter()
            .filter_map(|size| {
                let view = Perspective::new(size, corners)?;
                let stretch = view.stretch(photo);
                Some((stretch, size, view))
            });
        let (_, size, view) = sheets.min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(Self { size, view })
    }

    /// How many columns and rows of samples cover it.
    fn samples(&self) -> [usize; 2] {
        self.size.map(|side| (side * RESOLUTION).round() as usize)
    }
}

/// Maps points on a flat sheet to a photo of it taken at an angle.
struct Perspective([f64; 8]);

impl Perspective {
    /// `corners` are those of a sheet of this size, in the order that they are at
    /// (0, 0), (x, 0), (x, y) and (0, y).
    fn new([x, y]: [f64; 2], corners: Corners) -> Option<Self> {
        let sheet = [[0.0, 0.0], [x, 0.0], [x, y], [0.0, y]];
        let mut rows = [[0.0; 9]; 8];
        for (i, ([x, y], [u, v])) in sheet.into_iter().zip(corners).enumerate() {
            rows[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
            rows[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
        }
        solve(rows).map(Self)
    }

    /// How different steps along both sides of the sheet are for the camera, or 0
    /// if they are the same. This takes the camera to be in line with the middle of
    /// the photo, with about the field of view that phones have.
    fn stretch(&self, photo: &Photo) -> f64 {
        let [width, height] = [photo.width, photo.height].map(|v| v as f64);
        let focal_length = FOCAL_LENGTH * width.max(height);
        let m = &self.0;
        let [x, y] = [0, 1].map(|i| {
            let across = (m[i] - width / 2.0 * m[6 + i]) / focal_length;
            let down = (m[3 + i] - height / 2.0 * m[6 + i]) / focal_length;
            across.hypot(down).hypot(m[6 + i])
        });
        (x / y).ln().abs()
    }

    fn at(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let m = &self.0;
        let scale = m[6] * x + m[7] * y + 1.0;
        [
            (m[0] * x + m[1] * y + m[2]) / scale,
            (m[3] * x + m[4] * y + m[5]) / scale,
        ]
    }
}

/// Solves equations given as rows of factors, with the result at the end.
fn solve<const N: usize, const M: usize>(mut rows: [[f64; M]; N]) -> Option<[f64; N]> {
    for i in 0..N {
        let size = |row: usize| rows[row][i].abs();
        let largest = (i..N).max_by(|&a, &b| size(a).total_cmp(&size(b)))?;
        rows.swap(i, largest);
        let pivot = rows[i];
        if pivot[i].abs() < 1e-12 {
            return None;
        }
        for (j, row) in rows.iter_mut().enumerate() {
            if j != i {
                let factor = row[i] / pivot[i];
                for (value, pivot) in row.iter_mut().zip(pivot) {
                    *value -= factor * pivot;
                }
            }
        }
    }
    Some(std::array::from_fn(|i| rows[i][N] / rows[i][i]))
}

/// Changes the contrast so that it crosses the threshold at the edges of items. An
/// edge is blurred, and goes half way between the paper and the item. For a dark item
/// that is well above the threshold.
fn with_sharp_edges(contrast: &[f32], columns: usize, rows: usize, threshold: f32) -> Vec<f32> {
    let at = |x: f32, y: f32| {
        let column = (x.round().max(0.0) as usize).min(columns - 1);
        let row = (y.round().max(0.0) as usize).min(rows - 1);
        contrast[row * columns + column]
    };
    let sharpened = |i: usize| {
        let value = contrast[i];
        let (x, y) = ((i % columns) as f32, (i / columns) as f32);
        // Straight across the edge, so that it cannot be between two colours of the
        // same item.
        let across = at(x + 1.0, y) - at(x - 1.0, y);
        let down = at(x, y + 1.0) - at(x, y - 1.0);
        let slope = across.hypot(down);
        if slope == 0.0 {
            return value;
        }
        let step = |i: usize| {
            let step = i as f32 / slope;
            [step * across, step * down]
        };
        let steps = || (1..=EDGE_REACH).map(step);
        let palest = steps()
            .map(|[dx, dy]| at(x - dx, y - dy))
            .fold(value, f32::min);
        let darkest = steps()
            .map(|[dx, dy]| at(x + dx, y + dy))
            .fold(value, f32::max);
        if palest >= threshold {
            return value;
        }
        value * threshold / (darkest / 2.0).max(threshold)
    };
    (0..contrast.len()).map(sharpened).collect()
}

/// How different each sample is from the paper, from 0 to 1. The light on the
/// paper may change smoothly from one side to another.
fn contrast_with_paper(samples: &[[f32; 3]], columns: usize, rows: usize) -> Vec<f32> {
    const STEP: usize = 6;
    let terms = |i: usize| {
        let x = (i % columns) as f64 / columns as f64 - 0.5;
        let y = (i / columns) as f64 / rows as f64 - 0.5;
        [1.0, x, y, x * x, x * y, y * y]
    };
    let light = |curve: &[f64; 6], terms: &[f64; 6]| -> f64 {
        curve.iter().zip(terms).map(|(a, b)| a * b).sum()
    };
    let some: Vec<usize> = (0..rows)
        .step_by(STEP)
        .flat_map(|row| {
            (0..columns)
                .step_by(STEP)
                .map(move |column| row * columns + column)
        })
        .collect();

    // Start with a bright colour near the edge, where there is paper even round a
    // large item. Then fit a curve to whatever is close to it.
    let from_edge = |i: usize| {
        let (x, y) = (i % columns, i / columns);
        x.min(y).min(columns - 1 - x).min(rows - 1 - y)
    };
    let margin = 2 * (BORDER * RESOLUTION) as usize;
    let near_edge: Vec<usize> = some
        .iter()
        .copied()
        .filter(|&i| from_edge(i) < margin)
        .collect();
    let mut curves = [0, 1, 2].map(|channel| {
        let mut values: Vec<f32> = near_edge.iter().map(|&i| samples[i][channel]).collect();
        values.sort_by(f32::total_cmp);
        let bright = f64::from(values[values.len() * 4 / 5]).max(1.0);
        [bright, 0.0, 0.0, 0.0, 0.0, 0.0]
    });
    for limit in [0.25, 0.2, 0.15, 0.1, 0.08, 0.08] {
        let mut sums = [[[0.0; 7]; 6]; 3];
        for &i in &some {
            let terms = terms(i);
            let is_paper = (0..3).all(|channel| {
                let expected = light(&curves[channel], &terms);
                (f64::from(samples[i][channel]) / expected - 1.0).abs() < limit
            });
            if !is_paper {
                continue;
            }
            for (sums, &value) in sums.iter_mut().zip(&samples[i]) {
                for (row, a) in sums.iter_mut().zip(terms) {
                    for (sum, b) in row.iter_mut().zip(terms.into_iter().chain([value.into()])) {
                        *sum += a * b;
                    }
                }
            }
        }
        for (curve, sums) in curves.iter_mut().zip(sums) {
            *curve = solve(sums).unwrap_or(*curve);
        }
    }

    let contrast = |(i, sample): (usize, &[f32; 3])| {
        let terms = terms(i);
        let darker = (0..3).map(|channel| {
            let expected = light(&curves[channel], &terms).max(1.0);
            1.0 - f64::from(sample[channel]) / expected
        });
        darker.fold(0.0, f64::max).min(1.0) as f32
    };
    samples.iter().enumerate().map(contrast).collect()
}

/// Averages each value with its neighbours.
fn blur(values: &mut [f32], columns: usize, rows: usize) {
    const REACH: usize = 1;
    let mut line = Vec::new();
    let mut along = |start: usize, step: usize, count: usize| {
        line.clear();
        line.extend((0..count).map(|i| values[start + i * step]));
        for i in 0..count {
            let near = &line[i.saturating_sub(REACH)..(i + REACH + 1).min(count)];
            values[start + i * step] = near.iter().sum::<f32>() / near.len() as f32;
        }
    };
    for row in 0..rows {
        along(row * columns, 1, columns);
    }
    for column in 0..columns {
        along(column, columns, rows);
    }
}

/// The value that best splits a histogram in two (Otsu's method).
fn split(histogram: &[usize; 256]) -> usize {
    let count: f64 = histogram.iter().map(|&n| n as f64).sum();
    let total: f64 = histogram
        .iter()
        .enumerate()
        .map(|(i, &n)| (i * n) as f64)
        .sum();
    let (mut below, mut sum) = (0.0, 0.0);
    let mut best = (0.0, 0, 0);
    for (value, &n) in histogram.iter().enumerate() {
        below += n as f64;
        sum += (value * n) as f64;
        let above = count - below;
        if below == 0.0 || above == 0.0 {
            continue;
        }
        let apart = sum / below - (total - sum) / above;
        let score = below * above * apart * apart;
        if score > best.0 {
            best = (score, value, value);
        } else if score == best.0 {
            best.2 = value;
        }
    }
    // Every value in a gap between the two groups is as good.
    (best.1 + best.2) / 2
}

/// Lines round everything above a level, in samples. Seen in the photo, they go
/// clockwise round high areas and anticlockwise round holes in them, so the area
/// of the first is positive with Y going down.
fn level_lines(values: &[f32], columns: usize, rows: usize, level: f32) -> Vec<Contour> {
    // Between the samples at (x, y) and (x + 1, y), or (x, y) and (x, y + 1).
    type Side = (usize, usize, bool);
    let value = |x: usize, y: usize| values[y * columns + x];
    let mut next: HashMap<Side, Side> = HashMap::new();
    for y in 0..rows - 1 {
        for x in 0..columns - 1 {
            let corners = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
            let corners = corners.map(|(x, y)| value(x, y));
            let high = corners.map(|v| v > level);
            let sides: [Side; 4] = [
                (x, y, false),
                (x + 1, y, true),
                (x, y + 1, false),
                (x, y, true),
            ];
            // Going round the square, a line comes in where it goes from high to
            // low, and leaves where it goes back to high.
            let mut ins = Vec::new();
            let mut outs = Vec::new();
            for i in 0..4 {
                match (high[i], high[(i + 1) % 4]) {
                    (true, false) => ins.push(i),
                    (false, true) => outs.push(i),
                    _ => {}
                }
            }
            let is_joined = corners.iter().sum::<f32>() / 4.0 > level;
            for &start in &ins {
                // With two high corners opposite each other, the lines either
                // join them or keep them apart.
                let end = if outs.len() == 1 {
                    outs[0]
                } else if is_joined {
                    (start + 1) % 4
                } else {
                    (start + 3) % 4
                };
                next.insert(sides[start], sides[end]);
            }
        }
    }

    let point = |(x, y, down): Side| {
        let (a, b) = (
            value(x, y),
            if down {
                value(x, y + 1)
            } else {
                value(x + 1, y)
            },
        );
        let along = f64::from((level - a) / (b - a)) + 0.5;
        if down {
            [x as f64 + 0.5, y as f64 + along]
        } else {
            [x as f64 + along, y as f64 + 0.5]
        }
    };
    let mut starts: Vec<Side> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut lines = Vec::new();
    for start in starts {
        let mut line = Vec::new();
        let mut side = start;
        while let Some(after) = next.remove(&side) {
            line.push(point(side));
            side = after;
        }
        if line.len() > 2 {
            lines.push(line);
        }
    }
    lines
}

/// Leaves out points that are close to the line between others.
fn simplify(line: &Contour) -> Contour {
    if line.len() < 4 {
        return line.clone();
    }
    // Two points that are far apart, to work between.
    let distance = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let farthest = |from: usize| {
        let apart = |&i: &usize| distance(line[from], line[i]);
        (0..line.len())
            .max_by(|a, b| apart(a).total_cmp(&apart(b)))
            .unwrap_or(0)
    };
    let first = farthest(0);
    let second = farthest(first);
    let count = line.len();
    let mut keep = vec![false; count];
    keep[first] = true;
    keep[second] = true;
    let mut spans = vec![
        (first, (second + count - first) % count),
        (second, (first + count - second) % count),
    ];
    while let Some((start, length)) = spans.pop() {
        let (a, b) = (line[start], line[(start + length) % count]);
        let gap = distance(a, b);
        let away = |i: usize| {
            let p = line[(start + i) % count];
            if gap == 0.0 {
                distance(a, p)
            } else {
                turn(a, b, p).abs() / gap
            }
        };
        let Some(most) = (1..length).max_by(|&i, &j| away(i).total_cmp(&away(j))) else {
            continue;
        };
        if away(most) > TOLERANCE {
            keep[(start + most) % count] = true;
            spans.extend([(start, most), ((start + most) % count, length - most)]);
        }
    }
    line.iter()
        .zip(keep)
        .filter(|(_, keep)| *keep)
        .map(|(p, _)| *p)
        .collect()
}

/// Turns a line so that its longest straight part is along X or Y, and its longer
/// side is along X, with its middle at zero.
fn straighten(line: Contour) -> Contour {
    let along = longest_straight_part(&line).unwrap_or_else(|| along_smallest_rectangle(&line));
    let mut line = turned(&line, along);
    let [min, max] = bounds(&line);
    if max[1] - min[1] > max[0] - min[0] {
        line = turned(&line, [0.0, 1.0]);
    }
    let [min, max] = bounds(&line);
    let middle = [0, 1].map(|i| (min[i] + max[i]) / 2.0);
    line.iter()
        .map(|p| [p[0] - middle[0], p[1] - middle[1]])
        .collect()
}

/// Turns points so that a direction, with a length of 1, ends up along X.
fn turned(line: &Contour, [cos, sin]: [f64; 2]) -> Contour {
    line.iter()
        .map(|&[x, y]| [x * cos + y * sin, y * cos - x * sin])
        .collect()
}

/// The direction of the longest straight part of a line. Returns `None` if that is
/// short for the size of the line, as it is for round items.
fn longest_straight_part(line: &Contour) -> Option<[f64; 2]> {
    let count = line.len();
    let at = |i: usize| line[i % count];
    let direction = |a: [f64; 2], b: [f64; 2]| {
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        (length, [(b[0] - a[0]) / length, (b[1] - a[1]) / length])
    };
    let mut longest = (0.0, 0, 0);
    for start in 0..count {
        for end in start + 1..start + count {
            let (length, [cos, sin]) = direction(at(start), at(end));
            let from = at(start);
            let is_straight = (start + 1..end).all(|i| {
                let [x, y] = [at(i)[0] - from[0], at(i)[1] - from[1]];
                (y * cos - x * sin).abs() <= STRAIGHT
            });
            if !is_straight {
                break;
            }
            if length > longest.0 {
                longest = (length, start, end);
            }
        }
    }
    let (length, start, end) = longest;
    let [min, max] = bounds(line);
    if length < 0.25 * (max[0] - min[0]).max(max[1] - min[1]) {
        return None;
    }

    // The ends may be the start of a bend, so the best line through the rest gives
    // the direction.
    let (_, along) = direction(at(start), at(end));
    let part: Contour = (start..=end).map(at).collect();
    let part = turned(&part, along);
    let first = part[0][0];
    let samples = (10..=90).filter_map(|percent| {
        let x = first + length * f64::from(percent) / 100.0;
        let mut pairs = part.windows(2);
        let pair = pairs.find(|pair| pair[0][0] <= x && x < pair[1][0])?;
        let part = (x - pair[0][0]) / (pair[1][0] - pair[0][0]);
        Some([x, pair[0][1] + (pair[1][1] - pair[0][1]) * part])
    });
    let samples: Contour = samples.collect();
    let mean = [0, 1].map(|i| samples.iter().map(|p| p[i]).sum::<f64>() / samples.len() as f64);
    let sum = |axis: usize| -> f64 {
        let products = samples
            .iter()
            .map(|p| (p[0] - mean[0]) * (p[axis] - mean[axis]));
        products.sum()
    };
    let (sin, cos) = (sum(1) / sum(0)).atan().sin_cos();
    Some([
        along[0] * cos - along[1] * sin,
        along[1] * cos + along[0] * sin,
    ])
}

/// The direction of one side of the smallest rectangle round a line.
fn along_smallest_rectangle(line: &Contour) -> [f64; 2] {
    let outside = hull(line.clone());
    let mut best = (f64::MAX, [1.0, 0.0]);
    for i in 0..outside.len() {
        let (a, b) = (outside[i], outside[(i + 1) % outside.len()]);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let along = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
        let [min, max] = bounds(&turned(&outside, along));
        let area = (max[0] - min[0]) * (max[1] - min[1]);
        if area < best.0 {
            best = (area, along);
        }
    }
    best.1
}

/// Positive if the line from `a` to `b` turns towards the Y axis at `b`.
fn turn(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn area(line: &[[f64; 2]]) -> f64 {
    let sides = (0..line.len()).map(|i| (line[i], line[(i + 1) % line.len()]));
    sides.map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>() / 2.0
}

fn is_inside([x, y]: [f64; 2], line: &Contour) -> bool {
    let crossings = (0..line.len()).filter(|&i| {
        let (a, b) = (line[i], line[(i + 1) % line.len()]);
        (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    });
    crossings.count() % 2 == 1
}

/// The smallest convex outline round some points, with a positive area.
fn hull(mut points: Contour) -> Contour {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let half = |points: &mut dyn Iterator<Item = [f64; 2]>| {
        let mut line: Contour = Vec::new();
        for point in points {
            while let [.., a, b] = line[..]
                && turn(a, b, point) <= 0.0
            {
                line.pop();
            }
            line.push(point);
        }
        line.pop();
        line
    };
    let mut line = half(&mut points.iter().copied());
    line.extend(half(&mut points.iter().rev().copied()));
    line
}

/// The largest shape with four of these corners, which go round a convex outline.
fn largest_quadrilateral(outline: &Contour) -> Option<Corners> {
    // Few enough to try every pair of opposite corners.
    const MOST: usize = 150;
    let mut points = outline.clone();
    while points.len() > MOST {
        let count = points.len();
        let size = |i: usize| {
            turn(
                points[(i + count - 1) % count],
                points[i],
                points[(i + 1) % count],
            )
        };
        let least = (0..count).min_by(|&i, &j| size(i).total_cmp(&size(j)))?;
        points.remove(least);
    }
    let count = points.len();
    let mut best: Option<(f64, Corners)> = None;
    for i in 0..count {
        for j in i + 2..count {
            let (a, c) = (points[i], points[j]);
            let farthest = |range: &mut dyn Iterator<Item = usize>| {
                let away = |k: usize| (turn(a, c, points[k]).abs(), k);
                range.map(away).max_by(|a, b| a.0.total_cmp(&b.0))
            };
            let one = farthest(&mut (i + 1..j));
            let other = farthest(&mut (j + 1..count).chain(0..i));
            if let (Some((s, b)), Some((t, d))) = (one, other)
                && best.is_none_or(|(size, _)| s + t > size)
            {
                best = Some((s + t, [a, points[b], c, points[d]]));
            }
        }
    }
    best.map(|(_, corners)| corners)
}

/// The corners of an outline without bays, if it has four.
fn four_corners(outside: &Contour) -> Option<Corners> {
    let corners = largest_quadrilateral(outside)?;
    (area(&corners) > FOUR_SIDED * area(outside)).then_some(corners)
}

/// Puts corners in order from the top left, clockwise as seen in the photo.
fn in_order(mut corners: Corners) -> Corners {
    let middle = [0, 1].map(|axis| corners.iter().map(|p| p[axis]).sum::<f64>() / 4.0);
    let angle = |p: &[f64; 2]| (p[1] - middle[1]).atan2(p[0] - middle[0]);
    corners.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
    let nearest = |&i: &usize| corners[i][0] + corners[i][1];
    let first = (0..4)
        .min_by(|a, b| nearest(a).total_cmp(&nearest(b)))
        .unwrap_or(0);
    corners.rotate_left(first);
    corners
}
