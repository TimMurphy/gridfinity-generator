use std::io::{self, Write};

use crate::Mesh;

impl Mesh {
    /// Writes the mesh as binary STL. Each triangle is written separately, so
    /// wrap files in a [`BufWriter`](std::io::BufWriter).
    pub fn write_stl(&self, mut writer: impl Write) -> io::Result<()> {
        // The header must not start with "solid", which marks an ASCII STL.
        let mut header = [0u8; 80];
        let label = b"Gridfinity Generator, units: mm";
        header[..label.len()].copy_from_slice(label);
        writer.write_all(&header)?;

        let count = u32::try_from(self.triangles.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too many triangles"))?;
        writer.write_all(&count.to_le_bytes())?;

        for triangle in &self.triangles {
            let corners = triangle.map(|i| self.vertices[i as usize]);
            for vector in [normal(corners), corners[0], corners[1], corners[2]] {
                for value in vector {
                    writer.write_all(&(value as f32).to_le_bytes())?;
                }
            }
            writer.write_all(&[0; 2])?;
        }
        writer.flush()
    }
}

/// Unit normal by the right-hand rule, or zero for a degenerate triangle.
fn normal([a, b, c]: [[f64; 3]; 3]) -> [f64; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = cross.iter().map(|x| x * x).sum::<f64>().sqrt();
    if length == 0.0 {
        [0.0; 3]
    } else {
        cross.map(|x| x / length)
    }
}
