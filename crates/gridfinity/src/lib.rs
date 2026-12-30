//! Geometry and mesh export for Gridfinity storage parts.
//!
//! All dimensions are in millimetres, with Z pointing up.

mod baseplate;
mod cut;
mod drawer;
mod filament;
mod flat;
mod foot;
mod grid;
mod hollow_bin;
mod label_tab;
mod magnets;
mod mesh;
mod photo;
mod pockets;
mod scoop;
mod screws;
mod shadow_box;
mod split;
mod stacking_lip;
mod stl;
mod surface;
mod text;
mod three_mf;
mod walls;

pub use baseplate::{BASEPLATE_HEIGHT, BaseplateOptions, BaseplateUnits, Edging, baseplate};
pub use drawer::{Drawer, LengthEdging, WidthEdging};
pub use filament::Filling;
pub use foot::{FOOT_HEIGHT, FOOT_SIZE, foot};
pub use grid::GRID_PITCH;
pub use hollow_bin::{
    BinOptions, BinParts, BinUnits, UNIT_HEIGHT, WALL_THICKNESS, hollow_bin, hollow_bin_parts,
    text_fit,
};
pub use label_tab::{
    LabelTab, SHALLOWEST_TEXT, Side, TAB_DEPTH, TAB_EDGE, TAB_RECESS, TabPosition, TabText,
    TextFit, TextStyle, deepest_text,
};
pub use magnets::{MAGNET_HOLE_OFFSET, Magnet};
pub use mesh::Mesh;
pub use photo::{Corners, Paper, Photo, Shape};
pub use scoop::{SMALLEST_SCOOP, largest_scoop};
pub use screws::Screw;
pub use shadow_box::{
    FINGER_SCOOP_WIDTH, FingerScoop, Item, NARROWEST_FINGER_SCOOP, SHALLOWEST_POCKET,
    ShadowBoxOptions, deepest_pocket, shadow_box,
};
pub use split::{Bed, Split, split_baseplate, split_bin};
pub use stacking_lip::STACKING_LIP_HEIGHT;
pub use text::Font;
pub use three_mf::{NamedMesh, write_3mf, write_3mf_objects};
