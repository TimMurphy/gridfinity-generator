//! Geometry and mesh export for Gridfinity storage parts.
//!
//! All dimensions are in millimetres, with Z pointing up.

mod baseplate;
mod foot;
mod grid;
mod hollow_bin;
mod mesh;
mod stacking_lip;
mod stl;
mod surface;
mod three_mf;

pub use baseplate::{BASEPLATE_HEIGHT, BaseplateUnits, baseplate};
pub use foot::{FOOT_HEIGHT, FOOT_SIZE, foot};
pub use grid::GRID_PITCH;
pub use hollow_bin::{BinOptions, BinUnits, UNIT_HEIGHT, WALL_THICKNESS, hollow_bin};
pub use mesh::Mesh;
pub use stacking_lip::STACKING_LIP_HEIGHT;
