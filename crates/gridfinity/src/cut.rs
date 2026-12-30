use std::collections::{BTreeMap, HashMap};

use crate::Mesh;
use crate::flat::Flat;

/// Points this near a cut are moved onto it, as a triangle that sticks out less would
/// have corners that a file cannot tell apart.
const NEAR: f64 = 1e-3;

/// Points on a cut are rounded to this many places in a millimetre, for the same reason.
const PLACES: f64 = 1e4;

/// How far a cut may move, in the order to try. Right where a cut meets the corner of a
/// pocket, the halves can touch themselves along a line, which is not a proper solid.
const MOVES: [f64; 5] = [0.0, 0.01, -0.01, 0.02, -0.02];

/// Cuts a closed mesh straight down where X (axis 0) or Y (axis 1) is `at`. Returns the
/// part below that and the part above it, both closed. Either can be empty. The cut can
/// be up to 0.02 mm further if that is what it takes, and the halves still fit together.
pub(crate) fn cut(mesh: &Mesh, axis: usize, at: f64) -> [Mesh; 2] {
    let mut cuts = MOVES.iter().map(|by| try_cut(mesh, axis, at + by));
    // Slicers can repair the first one if none are closed.
    let halves = cuts.find_map(Result::ok);
    halves.unwrap_or_else(|| try_cut(mesh, axis, at).unwrap_or_else(|halves| halves))
}

/// Returns the halves as an error if they are not both closed.
fn try_cut(mesh: &Mesh, axis: usize, at: f64) -> Result<[Mesh; 2], [Mesh; 2]> {
    let mut plane = Plane::new(mesh, axis, at);
    let mut halves = [Vec::new(), Vec::new()];
    for corners in &mesh.triangles {
        let corners = corners.map(|i| i as usize);
        let sides = corners.map(|i| plane.sides[i]);
        if sides.iter().all(|&side| side == 0) {
            // It lies in the cut, which is filled below.
            continue;
        }
        // The part of the triangle on each side, which has up to four corners.
        let mut parts = [Vec::with_capacity(4), Vec::with_capacity(4)];
        for i in 0..3 {
            let next = (i + 1) % 3;
            let corner = plane.ids[corners[i]];
            if sides[i] <= 0 {
                parts[0].push(corner);
            }
            if sides[i] >= 0 {
                parts[1].push(corner);
            }
            if sides[i] * sides[next] < 0 {
                let crossing = plane.crossing(corners[i], corners[next]);
                parts[0].push(crossing);
                parts[1].push(crossing);
            }
        }
        for (half, part) in halves.iter_mut().zip(parts) {
            for i in 2..part.len() {
                let [a, b, c] = [part[0], part[i - 1], part[i]];
                if a != b && b != c && c != a {
                    half.push([a, b, c]);
                }
            }
        }
    }
    let [mut below, mut above] = halves;
    let are_closed = [
        plane.close(&mut below, false),
        plane.close(&mut above, true),
    ];
    let halves = [below, above].map(|triangles| with_used(&plane.vertices, triangles));
    if are_closed == [true; 2] {
        Ok(halves)
    } else {
        Err(halves)
    }
}

/// The points of a mesh and where a cut crosses its edges.
struct Plane {
    axis: usize,
    at: f64,
    vertices: Vec<[f64; 3]>,
    /// Whether each point of the mesh is below the cut (-1), on it (0) or above it (1).
    sides: Vec<i8>,
    /// Which of `vertices` each point of the mesh is now. Points that meet on the cut
    /// are one.
    ids: Vec<u32>,
    /// The points on the cut, by place.
    on_cut: HashMap<[i64; 2], u32>,
    /// Where edges cross the cut, by the points at their ends.
    crossings: HashMap<[usize; 2], u32>,
}

impl Plane {
    fn new(mesh: &Mesh, axis: usize, at: f64) -> Self {
        let mut plane = Self {
            axis,
            at,
            vertices: mesh.vertices.clone(),
            sides: Vec::with_capacity(mesh.vertices.len()),
            ids: Vec::with_capacity(mesh.vertices.len()),
            on_cut: HashMap::new(),
            crossings: HashMap::new(),
        };
        for (i, &point) in mesh.vertices.iter().enumerate() {
            let past = point[axis] - at;
            let (side, id) = if past.abs() <= NEAR {
                (0, plane.add(point))
            } else {
                (if past < 0.0 { -1 } else { 1 }, i as u32)
            };
            plane.sides.push(side);
            plane.ids.push(id);
        }
        plane
    }

    /// The two directions along the cut, so that a loop that is anticlockwise in them
    /// faces up the axis.
    fn along(&self) -> [usize; 2] {
        [(self.axis + 1) % 3, (self.axis + 2) % 3]
    }

    /// Adds a point on the cut, or finds the one in the same place.
    fn add(&mut self, mut point: [f64; 3]) -> u32 {
        let place = self.along().map(|i| (point[i] * PLACES).round());
        point[self.axis] = self.at;
        for (i, value) in self.along().into_iter().zip(place) {
            point[i] = value / PLACES;
        }
        let vertices = &mut self.vertices;
        *self
            .on_cut
            .entry(place.map(|value| value as i64))
            .or_insert_with(|| {
                vertices.push(point);
                vertices.len() as u32 - 1
            })
    }

    /// Where the edge between two points of the mesh crosses the cut.
    fn crossing(&mut self, from: usize, to: usize) -> u32 {
        // The triangle on the other side of the edge has it the other way round.
        let edge = [from.min(to), from.max(to)];
        if let Some(&id) = self.crossings.get(&edge) {
            return id;
        }
        let [a, b] = edge.map(|i| self.vertices[i]);
        let part = (self.at - a[self.axis]) / (b[self.axis] - a[self.axis]);
        let id = self.add(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part));
        self.crossings.insert(edge, id);
        id
    }

    /// Fills the hole that the cut leaves in one half. `faces_down` is for the half
    /// above the cut. Returns whether every edge on the cut then has one triangle on each
    /// side.
    fn close(&self, triangles: &mut Vec<[u32; 3]>, faces_down: bool) -> bool {
        let mut edges = BTreeMap::new();
        self.count_edges(triangles, &mut edges);
        let open: Vec<_> = edges
            .iter()
            .filter(|(_, uses)| uses[0] != uses[1])
            .map(|(&edge, _)| edge)
            .collect();
        if open.is_empty() {
            return edges.values().all(|&uses| uses == [1, 1]);
        }
        let mut ids: Vec<_> = open.iter().flatten().copied().collect();
        ids.sort_unstable();
        ids.dedup();
        let along = self.along();
        let points: Vec<_> = ids
            .iter()
            .map(|&id| along.map(|i| self.vertices[id as usize][i]))
            .collect();
        let outline: Vec<_> = open
            .iter()
            .map(|edge| edge.map(|id| ids.partition_point(|&other| other < id)))
            .collect();
        let first = triangles.len();
        for mut corners in Flat::new(&points, &outline, &[]).outside {
            if faces_down {
                corners.reverse();
            }
            triangles.push(corners.map(|i| ids[i]));
        }
        self.count_edges(&triangles[first..], &mut edges);
        edges.values().all(|&uses| uses == [1, 1])
    }

    /// Counts how often each edge on the cut is used, in both directions. The edges have
    /// the lower number first.
    fn count_edges(&self, triangles: &[[u32; 3]], edges: &mut BTreeMap<[u32; 2], [u32; 2]>) {
        let is_on_cut = |id: u32| self.vertices[id as usize][self.axis] == self.at;
        for &[a, b, c] in triangles {
            for [from, to] in [[a, b], [b, c], [c, a]] {
                if is_on_cut(from) && is_on_cut(to) {
                    let uses = edges.entry([from.min(to), from.max(to)]).or_default();
                    uses[usize::from(from > to)] += 1;
                }
            }
        }
    }
}

/// A mesh with only the points that its triangles use.
fn with_used(vertices: &[[f64; 3]], mut triangles: Vec<[u32; 3]>) -> Mesh {
    let mut used = Vec::new();
    let mut ids = vec![None; vertices.len()];
    for corner in triangles.iter_mut().flatten() {
        let old = *corner as usize;
        *corner = *ids[old].get_or_insert_with(|| {
            used.push(vertices[old]);
            used.len() as u32 - 1
        });
    }
    Mesh {
        vertices: used,
        triangles,
    }
}
