/// An indexed triangle mesh, in millimetres.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<[f64; 3]>,
    /// Indices into `vertices`, anticlockwise when seen from outside the solid.
    pub triangles: Vec<[u32; 3]>,
}
