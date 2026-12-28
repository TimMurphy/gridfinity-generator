//! Cuts pockets of different depths into a flat top. The pockets may overlap.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::f64::consts::{PI, TAU};

use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation as _};

use crate::surface::Surface;
use crate::text::Contour;

/// Outlines are rounded to this many steps, so that lines can be cut where they
/// cross without any points ending up almost in the same place.
const STEPS_PER_MM: f64 = 100.0;
/// Half the width of a square that joins outlines that touch at a point.
const BRIDGE: i64 = 5;

/// A point on the top, in steps.
type Point = [i64; 2];

pub(crate) enum Hole {
    /// A flat bottom inside an outline, which is anticlockwise. The area inside
    /// is what the line goes round.
    Flat {
        outline: Contour,
        depth: f64,
    },
    Trough(Trough),
}

/// A round-ended hole that curves up to the top on all sides.
#[derive(Debug, Clone)]
pub(crate) struct Trough {
    /// The ends of the line along the bottom.
    pub ends: [[f64; 2]; 2],
    /// Distance from that line to the edge.
    pub radius: f64,
    pub depth: f64,
}

impl Trough {
    /// Flat pieces round both ends together.
    const SEGMENTS: usize = 48;
    /// Flat pieces from the bottom line to the edge.
    const LEVELS: usize = 8;

    /// The edge, anticlockwise.
    pub fn outline(&self) -> Contour {
        self.ring(1.0)
    }

    /// The line at this part of the way from the bottom line to the edge.
    fn ring(&self, part: f64) -> Contour {
        let [[ax, ay], [bx, by]] = self.ends;
        let start = (by - ay).atan2(bx - ax) - PI / 2.0;
        let half = Self::SEGMENTS / 2;
        let round = |[x, y]: [f64; 2], first: usize| {
            (first..=first + half).map(move |i| {
                let (sin, cos) = (start + TAU * i as f64 / Self::SEGMENTS as f64).sin_cos();
                [x + part * self.radius * cos, y + part * self.radius * sin]
            })
        };
        round([bx, by], 0).chain(round([ax, ay], half)).collect()
    }

    /// Which [`Self::ring`] a point is on. More than 1 is outside.
    fn part(&self, [x, y]: [f64; 2]) -> f64 {
        let [a, b] = self.ends;
        let direction = (b[1] - a[1]).atan2(b[0] - a[0]);
        let (sin, cos) = direction.sin_cos();
        let along = |end: [f64; 2]| (x - end[0]) * cos + (y - end[1]) * sin;
        let end = if along(a) < 0.0 {
            a
        } else if along(b) > 0.0 {
            b
        } else {
            // Beside the straight part.
            return ((y - a[1]) * cos - (x - a[0]) * sin).abs() / self.radius;
        };
        // Distance towards the middle of the flat piece on that side.
        let [x, y] = [x - end[0], y - end[1]];
        let step = TAU / Self::SEGMENTS as f64;
        let start = direction - PI / 2.0;
        let piece = ((y.atan2(x) - start).rem_euclid(TAU) / step).floor();
        let (sin, cos) = (start + step * (piece + 0.5)).sin_cos();
        (x * cos + y * sin) / (self.radius * (step / 2.0).cos())
    }

    /// Part of the full depth on ring `level` of [`Self::LEVELS`].
    fn level(level: usize) -> f64 {
        1.0 - (level as f64 / Self::LEVELS as f64).powi(2)
    }

    /// Depth of the flat pieces at a point.
    fn depth_at(&self, point: [f64; 2]) -> f64 {
        let part = self.part(point);
        // Rounding must not leave a tiny step at the edge.
        if part > 1.0 - 0.02 / self.radius {
            return 0.0;
        }
        let level = part * Self::LEVELS as f64;
        let (from, along) = (level.floor(), level.fract());
        let [from, to] = [0, 1].map(|i| Self::level(from as usize + i));
        self.depth * (from + (to - from) * along)
    }

    /// The ring at some depth, which is between 0 and the full depth.
    fn ring_at(&self, depth: f64) -> Contour {
        let wanted = depth / self.depth;
        let next = (1..=Self::LEVELS).find(|&i| Self::level(i) <= wanted);
        let next = next.unwrap_or(Self::LEVELS);
        let [from, to] = [Self::level(next - 1), Self::level(next)];
        let along = (from - wanted) / (from - to);
        self.ring((next as f64 - 1.0 + along) / Self::LEVELS as f64)
    }
}

struct Area {
    outline: Vec<Point>,
    min: Point,
    max: Point,
    /// In steps. The most, for a trough.
    depth: i64,
    /// Sets the depth at each point, instead of a flat bottom.
    trough: Option<Trough>,
    /// Lines on the bottom where it bends.
    bends: Vec<Vec<Point>>,
}

impl Area {
    fn new(outline: Vec<Point>, depth: i64) -> Self {
        let edge = |pick: fn(i64, i64) -> i64| {
            [0, 1].map(|axis| outline.iter().map(|p| p[axis]).reduce(pick).unwrap_or(0))
        };
        Self {
            min: edge(i64::min),
            max: edge(i64::max),
            outline,
            depth,
            trough: None,
            bends: Vec::new(),
        }
    }

    fn of_hole(hole: &Hole) -> Self {
        let line = |points: Contour| points.into_iter().map(to_steps).collect::<Vec<_>>();
        let steps = |depth: f64| (depth * STEPS_PER_MM).round() as i64;
        match hole {
            Hole::Flat { outline, depth } => Self::new(line(outline.clone()), steps(*depth)),
            Hole::Trough(trough) => {
                let rings = 1..Trough::LEVELS;
                let rings = rings.map(|i| line(trough.ring(i as f64 / Trough::LEVELS as f64)));
                Self {
                    bends: rings.chain([line(trough.ends.to_vec())]).collect(),
                    trough: Some(trough.clone()),
                    ..Self::new(line(trough.outline()), steps(trough.depth))
                }
            }
        }
    }

    /// Adds a line to a trough where it meets the bottom of a flat hole.
    fn meet(&mut self, depth: i64, min: Point, max: Point) {
        let is_apart = (0..2).any(|i| max[i] < self.min[i] || min[i] > self.max[i]);
        if let Some(trough) = &self.trough
            && (1..self.depth).contains(&depth)
            && !is_apart
        {
            let ring = trough.ring_at(depth as f64 / STEPS_PER_MM);
            self.bends.push(ring.into_iter().map(to_steps).collect());
        }
    }

    /// Depth at a point that is inside or on the edge.
    fn depth_at(&self, point: Point) -> i64 {
        let Some(trough) = &self.trough else {
            return self.depth;
        };
        let depth = trough.depth_at(point.map(|v| v as f64 / STEPS_PER_MM));
        (depth * STEPS_PER_MM).round() as i64
    }

    fn lines(&self) -> impl Iterator<Item = [Point; 2]> {
        let bends = self.bends.iter().flat_map(|line| edges(line));
        edges(&self.outline).chain(bends)
    }

    /// Whether the middle of a triangle is inside. `sum` is three times that.
    fn contains(&self, sum: Point) -> bool {
        if (0..2).any(|i| sum[i] < 3 * self.min[i] || sum[i] > 3 * self.max[i]) {
            return false;
        }
        let mut turns = 0;
        for [a, b] in edges(&self.outline) {
            let (a, b) = (a.map(|v| v * 3), b.map(|v| v * 3));
            if (a[1] <= sum[1]) != (b[1] <= sum[1]) {
                let side = cross(a, b, sum);
                if b[1] > a[1] && side > 0 {
                    turns += 1;
                } else if b[1] < a[1] && side < 0 {
                    turns -= 1;
                }
            }
        }
        turns != 0
    }

    /// Whether a point is inside a convex outline, or only just outside it.
    fn is_near(&self, point: Point) -> bool {
        const STEPS: f64 = 3.0;
        edges(&self.outline).all(|[a, b]| {
            let length = ((b[0] - a[0]) as f64).hypot((b[1] - a[1]) as f64);
            cross(a, b, point) as f64 >= -STEPS * length
        })
    }
}

/// Fills the area inside `ring`, which is level and anticlockwise, with a top
/// that has `holes` in it. Holes stop at `limit`, a
/// convex outline that is well inside the ring.
pub(crate) fn add_top_with_holes(
    surface: &mut Surface,
    ring: &[u32],
    limit: &[[f64; 2]],
    holes: &[Hole],
) {
    let top_z = surface.position(ring[0])[2];
    let corners: Vec<Point> = ring
        .iter()
        .map(|&id| {
            let [x, y, _] = surface.position(id);
            to_steps([x, y])
        })
        .collect();
    let rim: HashMap<Point, u32> = corners.iter().copied().zip(ring.iter().copied()).collect();
    let limit = Area::new(limit.iter().map(|&p| to_steps(p)).collect(), 0);
    let mut areas: Vec<Area> = holes.iter().map(Area::of_hole).collect();
    let flat = areas.iter().filter(|area| area.trough.is_none());
    let flat: Vec<_> = flat.map(|area| (area.depth, area.min, area.max)).collect();
    for area in &mut areas {
        for &(depth, min, max) in &flat {
            area.meet(depth, min, max);
        }
    }

    let top = Area::new(corners, 0);
    let mut cut = Cut::new(&top, &limit, &areas);
    // Adding squares moves the outlines, which could make them touch elsewhere.
    for _ in 0..8 {
        let pinches = cut.pinches();
        if pinches.is_empty() {
            break;
        }
        areas.extend(pinches.into_iter().map(|([x, y], depth)| {
            let square = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
            let square = square.map(|(i, j)| [x + i * BRIDGE, y + j * BRIDGE]);
            Area::new(square.to_vec(), depth)
        }));
        cut = Cut::new(&top, &limit, &areas);
    }

    let at = |surface: &mut Surface, [x, y]: Point, depth: i64| match rim.get(&[x, y]) {
        Some(&id) if depth == 0 => id,
        _ => {
            let [x, y, depth] = [x, y, depth].map(|v| v as f64 / STEPS_PER_MM);
            surface.ring([[x, y, top_z - depth]])[0]
        }
    };
    for (triangle, depths) in &cut.triangles {
        let face = [0, 1, 2].map(|i| at(surface, cut.points[triangle[i]], depths[i]));
        surface.face(&face);
    }
    // The sides, from the depth on one side of an edge to that on the other. They
    // also use any depth in between that meets either end, to share its corners.
    for wall in &cut.walls {
        let [left, right] = wall.map(|(i, shallow, deep)| -> Vec<(i64, u32)> {
            let depths = cut.depths[i].range(shallow.min(deep)..=shallow.max(deep));
            let corners = depths.map(|&depth| (depth, at(surface, cut.points[i], depth)));
            let mut corners: Vec<_> = corners.collect();
            // Two sloping holes can swap which is the deeper one along an edge.
            if shallow > deep {
                corners.reverse();
            }
            corners
        });
        let (mut i, mut j) = (0, 0);
        while i + 1 < left.len() || j + 1 < right.len() {
            let next = |chain: &[(i64, u32)], i: usize| chain.get(i + 1).map_or(i64::MAX, |c| c.0);
            let (from, to) = (left[i].1, right[j].1);
            if next(&right, j) <= next(&left, i) {
                j += 1;
                surface.face(&[from, to, right[j].1]);
            } else {
                i += 1;
                surface.face(&[from, to, left[i].1]);
            }
        }
    }
}

/// The top cut into triangles that each have a flat bottom, level or sloping.
struct Cut {
    points: Vec<Point>,
    /// Anticlockwise from above.
    triangles: Vec<([usize; 3], [i64; 3])>,
    /// Edges between different depths. Each end has its point, and the depths on
    /// the right and on the left of the edge. The left is the deeper side.
    walls: Vec<[(usize, i64, i64); 2]>,
    /// The depths that meet at each point.
    depths: Vec<BTreeSet<i64>>,
    /// The depths in order round each point.
    around: Vec<Vec<i64>>,
}

impl Cut {
    fn new(top: &Area, limit: &Area, areas: &[Area]) -> Self {
        let areas_and_limit = [limit].into_iter().chain(areas);
        let mut lines = separate(areas_and_limit.flat_map(Area::lines).collect());
        // Lines beyond the limit could cut the edge of the top, which has to keep
        // its corners.
        lines.retain(|line| line.iter().all(|&point| limit.is_near(point)));
        lines.extend(edges(&top.outline));

        let mut mesh = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
        let mut points = Vec::new();
        let mut handles = HashMap::new();
        for [from, to] in lines {
            let [from, to] = [from, to].map(|point: Point| {
                *handles.entry(point).or_insert_with(|| {
                    points.push(point);
                    let [x, y] = point.map(|v| v as f64);
                    mesh.insert(Point2::new(x, y)).expect("a finite point")
                })
            });
            if mesh.can_add_constraint(from, to) {
                mesh.add_constraint(from, to);
            }
        }

        // The corners of each triangle with their depths. `None` is beyond the top.
        let mut depths_of = vec![None; mesh.num_all_faces()];
        let mut triangles = Vec::new();
        for face in mesh.inner_faces() {
            let corners = face.vertices().map(|v| v.index());
            let sum = [0, 1].map(|axis| corners.iter().map(|&i| points[i][axis]).sum());
            if !top.contains(sum) {
                continue;
            }
            let mut depths = [0; 3];
            if limit.contains(sum) {
                for area in areas.iter().filter(|area| area.contains(sum)) {
                    for (depth, &corner) in depths.iter_mut().zip(&corners) {
                        *depth = area.depth_at(points[corner]).max(*depth);
                    }
                }
            }
            depths_of[face.index()] = Some((corners, depths));
            triangles.push((corners, depths));
        }
        let depth_of = |face: usize, point: usize| {
            let (corners, depths) = depths_of[face]?;
            let corner = corners.iter().position(|&corner| corner == point)?;
            Some(depths[corner])
        };

        let mut walls = Vec::new();
        for edge in mesh.directed_edges() {
            let ends = [edge.from().index(), edge.to().index()];
            let [left, right] =
                [edge, edge.rev()].map(|e| ends.map(|end| depth_of(e.face().index(), end)));
            if let ([Some(a), Some(b)], [Some(c), Some(d)]) = (left, right)
                // The ends decide if neither side is deeper, so that only one of
                // the two directions counts.
                && (a + b > c + d || (a + b == c + d && a > c))
            {
                walls.push([(ends[0], c, a), (ends[1], d, b)]);
            }
        }
        let around: Vec<Vec<i64>> = mesh
            .vertices()
            .map(|vertex| {
                let faces = vertex.out_edges().map(|edge| edge.face().index());
                faces
                    .filter_map(|face| depth_of(face, vertex.index()))
                    .collect()
            })
            .collect();
        Self {
            points,
            triangles,
            walls,
            depths: around.iter().map(|d| d.iter().copied().collect()).collect(),
            around,
        }
    }

    /// Points where the solid would only hang together by an upright line, with
    /// the depth to join them at.
    fn pinches(&self) -> Vec<(Point, i64)> {
        let mut pinches = Vec::new();
        for ((point, around), depths) in self.points.iter().zip(&self.around).zip(&self.depths) {
            let deepest = depths.iter().rev().find(|&&depth| {
                let is_open = |i: usize| around[i % around.len()] >= depth;
                let starts = (0..around.len()).filter(|&i| !is_open(i) && is_open(i + 1));
                starts.count() > 1
            });
            pinches.extend(deepest.map(|&depth| (*point, depth)));
        }
        pinches
    }
}

fn to_steps(point: [f64; 2]) -> Point {
    point.map(|v| (v * STEPS_PER_MM).round() as i64)
}

fn edges(outline: &[Point]) -> impl Iterator<Item = [Point; 2]> {
    (0..outline.len()).map(|i| [outline[i], outline[(i + 1) % outline.len()]])
}

/// Positive if `c` is on the left of the line from `a` to `b`.
fn cross(a: Point, b: Point, c: Point) -> i64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Cuts lines where they cross or pass within a step of the end of another, so
/// that they only meet at their ends.
fn separate(mut lines: Vec<[Point; 2]>) -> Vec<[Point; 2]> {
    // Rounding a crossing moves the lines a little, so they can cross again.
    for _ in 0..20 {
        let mut seen = HashSet::new();
        for line in &mut lines {
            line.sort_unstable();
        }
        lines.retain(|line| line[0] != line[1] && seen.insert(*line));
        lines.sort_unstable();

        let mut cuts: Vec<Vec<Point>> = vec![Vec::new(); lines.len()];
        for (i, &[a, b]) in lines.iter().enumerate() {
            // Lines are in order of their left ends.
            let others = lines.iter().enumerate().skip(i + 1);
            for (j, &[c, d]) in others.take_while(|(_, line)| line[0][0] <= b[0] + 1) {
                if c[1].max(d[1]) < a[1].min(b[1]) - 1 || c[1].min(d[1]) > a[1].max(b[1]) + 1 {
                    continue;
                }
                cuts[i].extend([c, d].into_iter().filter(|&p| is_on(p, [a, b])));
                cuts[j].extend([a, b].into_iter().filter(|&p| is_on(p, [c, d])));
                let [s, t] = [cross(a, b, c), cross(a, b, d)];
                let [u, v] = [cross(c, d, a), cross(c, d, b)];
                if s.signum() * t.signum() < 0 && u.signum() * v.signum() < 0 {
                    let along = s as f64 / (s - t) as f64;
                    let at =
                        |axis: usize| c[axis] + ((d[axis] - c[axis]) as f64 * along).round() as i64;
                    let point = [at(0), at(1)];
                    cuts[i].push(point);
                    cuts[j].push(point);
                }
            }
        }

        let mut changed = false;
        let mut separate = Vec::with_capacity(lines.len());
        for (&[a, b], mut cuts) in lines.iter().zip(cuts) {
            let along = |p: &Point| (b[0] - a[0]) * (p[0] - a[0]) + (b[1] - a[1]) * (p[1] - a[1]);
            cuts.retain(|&p| p != a && p != b);
            cuts.sort_by_key(along);
            cuts.dedup();
            changed |= !cuts.is_empty();
            let mut from = a;
            for to in cuts.into_iter().chain([b]) {
                separate.push([from, to]);
                from = to;
            }
        }
        lines = separate;
        if !changed {
            break;
        }
    }
    lines
}

/// Whether a point is less than a step from the inside of a line.
fn is_on(p: Point, [a, b]: [Point; 2]) -> bool {
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    let length = dx * dx + dy * dy;
    let along = dx * (p[0] - a[0]) + dy * (p[1] - a[1]);
    // The square is too large for 64 bits when a long line is far from the point.
    let is_near = || i128::from(cross(a, b, p)).pow(2) < i128::from(length);
    p != a && p != b && along > 0 && along < length && is_near()
}
