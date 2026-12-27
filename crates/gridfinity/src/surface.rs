use std::collections::HashMap;

use crate::Mesh;

/// Vertex indices of a closed loop, anticlockwise when seen from above.
pub(crate) type Ring = Vec<u32>;

/// Builds a mesh from rings of vertices. Points in the same place become one
/// vertex, so faces that meet along an edge are joined.
#[derive(Default)]
pub(crate) struct Surface {
    mesh: Mesh,
    /// Vertices by position, in millionths of a millimetre.
    vertices: HashMap<[i64; 3], u32>,
}

impl Surface {
    pub fn into_mesh(self) -> Mesh {
        self.mesh
    }

    pub fn ring(&mut self, points: impl IntoIterator<Item = [f64; 3]>) -> Ring {
        points.into_iter().map(|point| self.vertex(point)).collect()
    }

    pub fn position(&self, vertex: u32) -> [f64; 3] {
        self.mesh.vertices[vertex as usize]
    }

    /// Joins two rings of the same length. The surface faces outwards when `to`
    /// is above `from`, upwards when it is inside it, inwards when it is below
    /// and downwards when it is outside.
    pub fn join(&mut self, from: &[u32], to: &[u32]) {
        assert_eq!(from.len(), to.len(), "joined rings must match");
        for i in 0..from.len() {
            let next = (i + 1) % from.len();
            self.face(&[from[i], from[next], to[next], to[i]]);
        }
    }

    /// Fills a loop with triangles that meet at `centre`, which must have a
    /// clear line to every edge. The loop is anticlockwise from outside.
    pub fn fan(&mut self, centre: [f64; 3], outline: impl IntoIterator<Item = u32>) {
        let outline: Vec<_> = outline.into_iter().collect();
        let centre = self.vertex(centre);
        for i in 0..outline.len() {
            let next = outline[(i + 1) % outline.len()];
            self.face(&[centre, outline[i], next]);
        }
    }

    /// Adds a flat convex face, anticlockwise when seen from outside. Corners in
    /// the same place are allowed, and leave out the triangles with no area.
    pub fn face(&mut self, corners: &[u32]) {
        for pair in corners[1..].windows(2) {
            let [a, b, c] = [corners[0], pair[0], pair[1]];
            if a != b && b != c && c != a {
                self.mesh.triangles.push([a, b, c]);
            }
        }
    }

    fn vertex(&mut self, point: [f64; 3]) -> u32 {
        let key = point.map(|value| (value * 1e6).round() as i64);
        *self.vertices.entry(key).or_insert_with(|| {
            self.mesh.vertices.push(point);
            self.mesh.vertices.len() as u32 - 1
        })
    }
}
