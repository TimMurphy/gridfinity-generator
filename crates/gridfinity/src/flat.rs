use spade::handles::FixedVertexHandle;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation as _};

use crate::text::Contour;

/// A flat area cut into triangles, all anticlockwise. The parts inside and
/// outside the holes use the same points along the edges between them.
#[derive(Default)]
pub(crate) struct Flat {
    pub points: Vec<[f64; 2]>,
    pub outside: Vec<[usize; 3]>,
    pub inside: Vec<[usize; 3]>,
    /// The edges between the two, with the inside on their left.
    pub edges: Vec<[usize; 2]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Area {
    /// Beyond the outline.
    Beyond,
    Outside,
    Inside,
}

impl Flat {
    /// Cuts up the area inside an outline, with holes that are clear of it and of
    /// each other. A hole inside a hole is outside again. The outline is given as
    /// different points, which come first in the result, and the edges between
    /// them in any order.
    pub fn new(points: &[[f64; 2]], outline: &[[usize; 2]], holes: &[Contour]) -> Self {
        let mut mesh = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
        let mut add = |points: &[[f64; 2]], edges: &mut dyn Iterator<Item = [usize; 2]>| {
            // Only a number that is infinite or not a number can fail.
            let handles: Vec<FixedVertexHandle> = points
                .iter()
                .filter_map(|&[x, y]| mesh.insert(Point2::new(x, y)).ok())
                .collect();
            for [from, to] in edges {
                let (from, to) = (handles[from], handles[to]);
                if from != to && mesh.can_add_constraint(from, to) {
                    mesh.add_constraint(from, to);
                }
            }
            mesh.num_vertices()
        };
        let on_outline = add(points, &mut outline.iter().copied());
        debug_assert_eq!(on_outline, points.len(), "the points must be different");
        for hole in holes {
            let count = hole.len();
            add(hole, &mut (0..count).map(|i| [i, (i + 1) % count]));
        }

        // Spread from beyond the outline, changing area at every edge that was
        // asked for. This works where rounding makes a side bend slightly, which
        // leaves triangles beyond the outline.
        let mut areas = vec![None; mesh.num_all_faces()];
        let mut queue = Vec::new();
        for edge in mesh.convex_hull() {
            let area = if edge.is_constraint_edge() {
                Area::Outside
            } else {
                Area::Beyond
            };
            let sides = [edge, edge.rev()];
            queue.extend(
                sides
                    .iter()
                    .filter_map(|e| Some((e.face().as_inner()?, area))),
            );
        }
        while let Some((face, area)) = queue.pop() {
            if areas[face.index()].replace(area).is_some() {
                continue;
            }
            for edge in face.adjacent_edges() {
                let Some(next) = edge.rev().face().as_inner() else {
                    continue;
                };
                let is_outline = edge.vertices().iter().all(|v| v.index() < on_outline);
                let across = match (edge.is_constraint_edge(), is_outline, area) {
                    (false, _, _) => area,
                    (true, true, Area::Beyond) => Area::Outside,
                    (true, true, _) => Area::Beyond,
                    (true, false, Area::Inside) => Area::Outside,
                    (true, false, _) => Area::Inside,
                };
                if areas[next.index()].is_none() {
                    queue.push((next, across));
                }
            }
        }

        let mut flat = Self {
            points: mesh
                .vertices()
                .map(|v| [v.position().x, v.position().y])
                .collect(),
            ..Self::default()
        };
        for face in mesh.inner_faces() {
            let corners = face.vertices().map(|v| v.index());
            match areas[face.index()] {
                None | Some(Area::Beyond) => {}
                Some(Area::Outside) => flat.outside.push(corners),
                Some(Area::Inside) => {
                    flat.inside.push(corners);
                    for edge in face.adjacent_edges() {
                        if areas[edge.rev().face().index()] == Some(Area::Outside) {
                            flat.edges.push([edge.from(), edge.to()].map(|v| v.index()));
                        }
                    }
                }
            }
        }
        flat
    }
}
