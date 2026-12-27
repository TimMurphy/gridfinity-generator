//! Geometry and mesh export for Gridfinity storage parts.
//!
//! All dimensions are in millimetres, with Z pointing up.

mod foot;
mod hollow_bin;
mod mesh;
mod stl;
mod surface;

pub use foot::{FOOT_HEIGHT, FOOT_SIZE, foot};
pub use hollow_bin::{BinUnits, GRID_PITCH, UNIT_HEIGHT, WALL_THICKNESS, hollow_bin};
pub use mesh::Mesh;
