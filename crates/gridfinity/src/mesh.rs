/// An indexed triangle mesh, in millimetres.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<[f64; 3]>,
    /// Indices into `vertices`, anticlockwise when seen from outside the solid.
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    /// All of these as one mesh. They must not touch.
    pub fn joined(meshes: &[Self]) -> Self {
        let mut joined = Self::default();
        for mesh in meshes {
            let first = joined.vertices.len() as u32;
            joined.vertices.extend(&mesh.vertices);
            let triangles = mesh.triangles.iter();
            joined
                .triangles
                .extend(triangles.map(|triangle| triangle.map(|i| first + i)));
        }
        joined
    }

    /// Turns the mesh by a quarter around the Z axis, anticlockwise when seen from above.
    pub fn turn(&mut self) {
        for [x, y, _] in &mut self.vertices {
            (*x, *y) = (-*y, *x);
        }
    }

    pub(crate) fn move_by(&mut self, [x, y]: [f64; 2]) {
        for vertex in &mut self.vertices {
            vertex[0] += x;
            vertex[1] += y;
        }
    }
}
