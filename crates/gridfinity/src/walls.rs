use std::collections::HashSet;

use crate::flat::Flat;
use crate::grid::Grid;
use crate::label_tab::{Relief, Side, Tab};
use crate::scoop::Scoop;
use crate::surface::Surface;

pub(crate) type Point = [f64; 3];
/// The corners of a flat convex face, anticlockwise from outside.
type Face = Vec<Point>;

/// The walls and floor of a bin, before anything is added inside. They are seen
/// with one side turned to the back.
pub(crate) struct Walls {
    side: Side,
    grid: Grid,
    /// Heights and corner radii, from the bottom of the outside wall, over the
    /// rim, then down the inside to the floor.
    pub profile: Vec<(f64, f64)>,
    /// The place in the profile of the top of the bin. If that is flat, it is
    /// the inner edge.
    pub highest: usize,
    /// The place in the profile where the part that can be cut away starts.
    pub start: usize,
}

impl Walls {
    pub fn new(side: Side, grid: Grid, profile: Vec<(f64, f64)>) -> Self {
        let top = profile.iter().map(|p| p.0).fold(f64::MIN, f64::max);
        let highest = profile.iter().rposition(|p| p.0 == top);
        let highest = highest.expect("a profile has points");
        Self {
            side,
            grid,
            profile,
            highest,
            start: highest,
        }
    }

    /// Y of every corner in the outlines that can be cut away.
    pub fn lines(&self) -> impl Iterator<Item = f64> {
        let rings = self.profile[self.start..].iter();
        rings.flat_map(|&(_, radius)| self.outline(radius).into_iter().map(|p| p[1]))
    }

    /// Height and corner radius of the inside floor.
    pub fn floor(&self) -> (f64, f64) {
        self.profile[self.profile.len() - 1]
    }

    pub fn inside_radius(&self) -> f64 {
        self.floor().1
    }

    /// The outline of the bin with this corner radius.
    pub fn outline(&self, radius: f64) -> Vec<[f64; 2]> {
        let points = self.grid.outer_points(radius).into_iter();
        points.map(|point| self.side.to_back(point)).collect()
    }

    /// Y of the inside of the back wall. The front wall is as far the other way.
    pub fn back(&self) -> f64 {
        let outline = self.outline(self.inside_radius());
        outline.iter().map(|p| p[1]).fold(f64::MIN, f64::max)
    }

    /// Turns a point to where it is in the bin.
    pub fn at(&self, point: [f64; 2], z: f64) -> Point {
        let [x, y] = self.side.turn_back(point);
        [x, y, z]
    }

    /// The opposite of [`Self::at`], for a point of the surface.
    pub fn seen(&self, surface: &Surface, id: u32) -> Point {
        let [x, y, z] = surface.position(id);
        let [x, y] = self.side.to_back([x, y]);
        [x, y, z]
    }

    /// The points furthest to the left and to the right.
    pub fn ends(&self, surface: &Surface, ids: impl Iterator<Item = u32>) -> [u32; 2] {
        let mut ids: Vec<_> = ids.collect();
        let x = |id| self.seen(surface, id)[0];
        ids.sort_by(|&a, &b| x(a).total_cmp(&x(b)));
        [ids[0], ids[ids.len() - 1]]
    }

    /// Fills the flat area inside some edges, which `flatten` turns into a plane.
    pub fn fill(
        &self,
        surface: &mut Surface,
        edges: &[[u32; 2]],
        flatten: impl Fn(Point) -> [f64; 2],
        reverse: bool,
    ) {
        let mut ids: Vec<_> = edges.iter().flatten().copied().collect();
        ids.sort_unstable();
        ids.dedup();
        let points: Vec<_> = ids
            .iter()
            .map(|&id| flatten(self.seen(surface, id)))
            .collect();
        let edges = edges.iter().filter(|[from, to]| from != to);
        let edges: Vec<_> = edges
            .map(|edge| edge.map(|id| ids.partition_point(|&other| other < id)))
            .collect();
        for mut corners in Flat::new(&points, &edges, &[]).outside {
            if reverse {
                corners.reverse();
            }
            surface.face(&corners.map(|i| ids[i]));
        }
    }

    /// Adds the walls and floor, with a tab at the back and a scoop at the front.
    pub fn add(
        &self,
        surface: &mut Surface,
        tab: Option<&Tab>,
        scoop: Option<&Scoop>,
        relief: Relief,
    ) {
        let rings: Vec<_> = self.profile[..self.start]
            .iter()
            .map(|&(z, radius)| self.grid.outer_ring(surface, z, radius))
            .collect();
        for pair in rings.windows(2) {
            surface.join(&pair[0], &pair[1]);
        }
        // Everything below is cut along these lines, so this ring is too.
        let mut lines: Vec<_> = tab.iter().map(|tab| tab.front).collect();
        lines.extend(scoop.iter().flat_map(|scoop| scoop.lines()));
        let (start_z, radius) = self.profile[self.start];
        let mut outline = self.outline(radius);
        let mut is_extra = vec![false; outline.len()];
        for &line in &lines {
            for place in cut(&mut outline, line) {
                is_extra.insert(place, true);
            }
        }
        let start = surface.ring(outline.iter().map(|&p| self.at(p, start_z)));
        join_with_extra(surface, &rings[rings.len() - 1], &start, &is_extra);

        // The rest of the bin, less what is covered. That leaves open edges to
        // close, which include any part of the ring with nothing below it.
        let mut open: HashSet<_> = pairs(start.len())
            .map(|(i, next)| [start[next], start[i]])
            .collect();
        for face in self.uncovered(tab, scoop, &lines) {
            let ids = surface.ring(face.iter().map(|&[x, y, z]| self.at([x, y], z)));
            for corners in triangles(&face) {
                surface.face(&corners.map(|i| ids[i]));
            }
            for (i, next) in pairs(ids.len()) {
                let (from, to) = (ids[i], ids[next]);
                if from != to && !open.remove(&[to, from]) {
                    open.insert([from, to]);
                }
            }
        }
        // In a fixed order, so that the same bin always gives the same file.
        let mut open: Vec<_> = open.into_iter().filter(|[from, to]| from != to).collect();
        open.sort_unstable();
        let (mut at_tab, at_scoop): (Vec<_>, Vec<_>) = open.into_iter().partition(|edge| {
            let is_behind = |tab: &&Tab| {
                let mut points = edge.iter().map(|&id| self.seen(surface, id));
                points.all(|point| point[1] >= tab.front)
            };
            tab.as_ref().is_some_and(is_behind)
        });
        if let Some(tab) = tab {
            // The top of the tab starts from the ring, so it closes that part.
            let on_start: HashSet<_> = start.iter().copied().collect();
            at_tab.retain(|edge| !edge.iter().all(|point| on_start.contains(point)));
            tab.add(surface, &start, at_tab, relief);
        }
        if let Some(scoop) = scoop {
            scoop.add(surface, self, at_scoop);
        }
    }

    /// The faces from the start down to the floor, without the parts that are
    /// covered. They are cut along `lines` of constant Y.
    fn uncovered(&self, tab: Option<&Tab>, scoop: Option<&Scoop>, lines: &[f64]) -> Vec<Face> {
        let points = |(z, radius): (f64, f64)| -> Face {
            let outline = self.outline(radius).into_iter();
            outline.map(|[x, y]| [x, y, z]).collect()
        };
        let mut kept = Vec::new();
        let mut keep = |mut pieces: Vec<Face>, over_rim: bool| {
            for &line in lines {
                pieces = split(pieces, |point| point[1] - line, |point| point[1] = line);
            }
            if let Some(tab) = tab {
                pieces = split(pieces, |point| point[2] - tab.under(point[1]), |_| {});
            }
            if let Some(scoop) = scoop {
                pieces = split(pieces, |point| point[2] - scoop.height(point[1]), |_| {});
            }
            kept.extend(pieces.into_iter().filter(|corners| {
                let count = corners.len() as f64;
                let middle = |i: usize| corners.iter().map(|c| c[i]).sum::<f64>() / count;
                let (y, z) = (middle(1), middle(2));
                let in_tab =
                    tab.is_some_and(|tab| y >= tab.front && (over_rim || z >= tab.under(y)));
                !in_tab && !scoop.is_some_and(|scoop| scoop.covers(y, z))
            }));
        };
        for i in self.start..self.profile.len() - 1 {
            let [from, to] = [i, i + 1].map(|i| points(self.profile[i]));
            let faces =
                pairs(from.len()).map(|(i, next)| vec![from[i], from[next], to[next], to[i]]);
            keep(faces.collect(), i < self.highest);
        }
        keep(vec![points(self.floor())], false);
        kept
    }
}

pub(crate) fn pairs(count: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..count).map(move |i| (i, (i + 1) % count))
}

/// Where the line between two points crosses a plane, given how far each is from
/// it. The order of the points makes no difference, not even to the rounding.
fn crossing<const N: usize>(a: ([f64; N], f64), b: ([f64; N], f64)) -> [f64; N] {
    let ((a, from), (b, to)) = if a.0 < b.0 { (a, b) } else { (b, a) };
    let t = from / (from - to);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Points on a plane can be slightly off because of rounding.
fn settled(distance: f64) -> f64 {
    if distance.abs() < 1e-9 { 0.0 } else { distance }
}

/// Cuts faces where they cross a plane, so that each piece is on one side.
/// `distance` is from the plane, and `settle` tidies up points on the cut.
fn split(
    faces: Vec<Face>,
    distance: impl Fn(&Point) -> f64,
    settle: impl Fn(&mut Point),
) -> Vec<Face> {
    let mut pieces = Vec::with_capacity(faces.len());
    for corners in faces {
        let distances: Vec<_> = corners.iter().map(|c| settled(distance(c))).collect();
        let is_across = [1.0, -1.0].map(|sign| distances.iter().any(|d| d * sign > 0.0));
        if is_across != [true; 2] {
            pieces.push(corners);
            continue;
        }
        for sign in [1.0, -1.0] {
            let mut piece = Vec::with_capacity(corners.len() + 1);
            for (i, next) in pairs(corners.len()) {
                let (from, to) = (distances[i], distances[next]);
                if from * sign >= 0.0 {
                    piece.push(corners[i]);
                }
                if from * to < 0.0 {
                    let mut point = crossing((corners[i], from), (corners[next], to));
                    settle(&mut point);
                    piece.push(point);
                }
            }
            pieces.push(piece);
        }
    }
    pieces
}

/// Cuts a face into triangles, given as places in it. Some corners can be along
/// a straight edge, so the triangles are chosen to be as thick as possible.
fn triangles(face: &[Point]) -> Vec<[usize; 3]> {
    let area = |corners: [usize; 3]| {
        let [a, b, c] = corners.map(|i| face[i]);
        let [u, v] = [b, c].map(|p| [p[0] - a[0], p[1] - a[1], p[2] - a[2]]);
        length([
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ]) / 2.0
    };
    let distance = |a: usize, b: usize| length([0, 1, 2].map(|i| face[a][i] - face[b][i]));

    let mut left: Vec<_> = (0..face.len()).collect();
    let mut found = Vec::with_capacity(face.len());
    let mut total: f64 = (2..face.len()).map(|i| area([0, i - 1, i])).sum();
    while left.len() > 3 {
        let count = left.len();
        let corner = |i: usize| {
            [
                left[(i + count - 1) % count],
                left[i],
                left[(i + 1) % count],
            ]
        };
        // Cutting off a corner must leave some area for the rest.
        let thickness = |i: usize| {
            let [a, b, c] = corner(i);
            let cut = area([a, b, c]);
            let longest = distance(a, b).max(distance(b, c)).max(distance(c, a));
            (cut / longest.max(1e-12)).min((total - cut) / distance(a, c).max(1e-12))
        };
        let best = (0..count).map(|i| (thickness(i), i));
        let best = best.max_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |b| b.1);
        found.push(corner(best));
        total -= area(corner(best));
        left.remove(best);
    }
    found.extend(<[usize; 3]>::try_from(left).ok());
    found
}

fn length(vector: Point) -> f64 {
    vector.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Adds points where an outline crosses a line of constant Y. Returns their
/// places, in the order to insert them.
pub(crate) fn cut(outline: &mut Vec<[f64; 2]>, y: f64) -> Vec<usize> {
    let mut places = Vec::new();
    let mut points = Vec::with_capacity(outline.len() + 2);
    for (i, next) in pairs(outline.len()) {
        let (from, to) = (outline[i], outline[next]);
        points.push(from);
        let distances = [from, to].map(|point| settled(point[1] - y));
        if distances[0] * distances[1] < 0.0 {
            let [x, _] = crossing((from, distances[0]), (to, distances[1]));
            places.push(points.len());
            points.push([x, y]);
        }
    }
    *outline = points;
    places
}

/// Joins rings like [`Surface::join`], where `to` has extra points.
fn join_with_extra(surface: &mut Surface, from: &[u32], to: &[u32], is_extra: &[bool]) {
    let starts: Vec<_> = (0..to.len()).filter(|&i| !is_extra[i]).collect();
    assert_eq!(from.len(), starts.len(), "joined rings must match");
    for (i, next) in pairs(from.len()) {
        let mut face = vec![from[i], from[next], to[starts[next]]];
        let mut at = starts[next];
        while at != starts[i] {
            at = (at + to.len() - 1) % to.len();
            face.push(to[at]);
        }
        surface.face(&face);
    }
}
