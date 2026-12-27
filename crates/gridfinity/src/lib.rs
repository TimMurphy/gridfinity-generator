//! Geometry and mesh export for Gridfinity storage parts.
//!
//! All dimensions are in millimetres, with Z pointing up.

mod foot;
mod hollow_bin;
mod loft;
mod mesh;
mod stl;

pub use foot::{FOOT_HEIGHT, FOOT_SIZE, foot};
pub use hollow_bin::{MIN_BIN_UNITS, UNIT_HEIGHT, WALL_THICKNESS, hollow_bin};
pub use mesh::Mesh;
