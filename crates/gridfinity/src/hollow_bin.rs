use crate::Mesh;
use crate::foot::{FOOT_HEIGHT, FOOT_RADIUS, FOOT_SIZE, add_feet};
use crate::grid::{Facing, GRID_PITCH, Grid};
use crate::stacking_lip::{STACKING_LIP_HEIGHT, stacking_lip};
use crate::surface::Surface;

/// Height of one Gridfinity height unit.
pub const UNIT_HEIGHT: f64 = 7.0;
/// Thickness of the bin walls.
pub const WALL_THICKNESS: f64 = 1.2;

/// Size of a bin in Gridfinity units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BinUnits {
    /// Grid squares along X.
    pub length: u32,
    /// Grid squares along Y.
    pub width: u32,
    /// Height, including the foot but not a stacking lip.
    pub height: u32,
}

impl BinUnits {
    /// The smallest bin with any space inside, as the first height unit is solid.
    pub const MIN: Self = Self {
        length: 1,
        width: 1,
        height: 2,
    };
}

/// A choice of bin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BinOptions {
    pub units: BinUnits,
    /// Adds a rim that holds the feet of a bin stacked on top. It goes above
    /// the height given by `units`.
    pub stacking_lip: bool,
}

impl BinOptions {
    /// Outside length, width and height in millimetres.
    pub fn outside_size(self) -> [f64; 3] {
        let across = |units: u32| f64::from(units - 1) * GRID_PITCH + FOOT_SIZE;
        let BinUnits {
            length,
            width,
            height,
        } = self.units;
        let lip = if self.stacking_lip {
            STACKING_LIP_HEIGHT
        } else {
            0.0
        };
        [
            across(length),
            across(width),
            f64::from(height) * UNIT_HEIGHT + lip,
        ]
    }
}

/// A bin with an open top and a foot under every grid square, centred on the Z
/// axis and standing on `z = 0`.
///
/// The first height unit is solid, so the inside floor is at `z = UNIT_HEIGHT`.
///
/// # Panics
///
/// Panics if any size is less than in [`BinUnits::MIN`].
pub fn hollow_bin(options: BinOptions) -> Mesh {
    let units = options.units;
    let min = BinUnits::MIN;
    assert!(
        units.length >= min.length && units.width >= min.width && units.height >= min.height,
        "a hollow bin must be at least {}x{}x{} units",
        min.length,
        min.width,
        min.height
    );

    let mut surface = Surface::default();
    let grid = Grid::new(units.length, units.width);
    add_feet(&mut surface, grid);
    grid.fill_gaps(&mut surface, FOOT_HEIGHT, FOOT_RADIUS, Facing::Down);

    // Up the outside, over the rim, then down the inside to the floor.
    let top = f64::from(units.height) * UNIT_HEIGHT;
    let inside = FOOT_RADIUS - WALL_THICKNESS;
    let mut profile = vec![(FOOT_HEIGHT, FOOT_RADIUS)];
    if options.stacking_lip {
        profile.extend(stacking_lip(top, inside));
    } else {
        profile.extend([(top, FOOT_RADIUS), (top, inside)]);
    }
    profile.push((UNIT_HEIGHT, inside));

    let rings: Vec<_> = profile
        .into_iter()
        .map(|(z, radius)| grid.outer_ring(&mut surface, z, radius))
        .collect();
    for pair in rings.windows(2) {
        surface.join(&pair[0], &pair[1]);
    }
    let floor = rings.last().into_iter().flatten().copied();
    surface.fan([0.0, 0.0, UNIT_HEIGHT], floor);
    surface.into_mesh()
}
