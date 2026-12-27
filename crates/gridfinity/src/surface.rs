use crate::Mesh;

/// Vertex indices of a closed loop, anticlockwise when seen from above.
pub(crate) type Ring = Vec<u32>;

/// Builds a mesh from rings of vertices. Faces that share an edge must use the
/// same vertices, or the mesh will not be watertight.
#[derive(Default)]
pub(crate) struct Surface {
    mesh: Mesh,
}

impl Surface {
    pub fn into_mesh(self) -> Mesh {
        self.mesh
    }

    pub fn ring(&mut self, points: impl IntoIterator<Item = [f64; 3]>) -> Ring {
        points.into_iter().map(|point| self.vertex(point)).collect()
    }

    /// Joins two rings of the same length. The surface faces outwards when `to`
    /// is above `from`, upwards when it is inside it, and inwards when below.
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

    /// Adds a flat convex face, anticlockwise when seen from outside.
    pub fn face(&mut self, corners: &[u32]) {
        for pair in corners[1..].windows(2) {
            self.mesh.triangles.push([corners[0], pair[0], pair[1]]);
        }
    }

    fn vertex(&mut self, point: [f64; 3]) -> u32 {
        self.mesh.vertices.push(point);
        self.mesh.vertices.len() as u32 - 1
    }
}
