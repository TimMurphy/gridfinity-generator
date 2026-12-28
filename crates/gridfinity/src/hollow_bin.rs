use crate::Mesh;
use crate::foot::{FOOT_HEIGHT, FOOT_RADIUS, FOOT_SIZE, add_feet};
use crate::grid::{Facing, GRID_PITCH, Grid};
use crate::label_tab::{LabelTab, Relief, Side, TAB_EDGE, TAB_RECESS, Tab, TextFit};
use crate::magnets::Magnet;
use crate::scoop::{SMALLEST_SCOOP, Scoop, largest_scoop};
use crate::stacking_lip::{EDGE, NARROWEST, STACKING_LIP_HEIGHT, stacking_lip};
use crate::surface::Surface;
use crate::walls::Walls;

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

    /// Panics if any size is less than in [`Self::MIN`].
    pub(crate) fn check(self) {
        let min = Self::MIN;
        assert!(
            self.length >= min.length && self.width >= min.width && self.height >= min.height,
            "a bin must be at least {}x{}x{} units",
            min.length,
            min.width,
            min.height
        );
    }
}

/// A choice of bin.
#[derive(Debug, Clone, PartialEq)]
pub struct BinOptions {
    pub units: BinUnits,
    /// Adds a rim that holds the feet of a bin stacked on top. It goes above
    /// the height given by `units`.
    pub stacking_lip: bool,
    pub label_tab: Option<LabelTab>,
    /// Radius of a curve from one wall to the floor, for sliding small parts out.
    /// It is on the side opposite the label tab, or at the front if there is no
    /// tab. It is kept between [`SMALLEST_SCOOP`] and [`largest_scoop`].
    pub scoop: Option<f64>,
    /// Adds four holes for magnets of this size to the bottom of every foot.
    pub magnet: Option<Magnet>,
}

impl BinOptions {
    /// Outside length, width and height in millimetres, including a label tab
    /// and raised text that go above the rest of the bin.
    pub fn outside_size(&self) -> [f64; 3] {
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
        let label = tab(self).map_or(0.0, |tab| tab.height_above_bin());
        [
            across(length),
            across(width),
            f64::from(height) * UNIT_HEIGHT + lip + label,
        ]
    }
}

/// A bin in the parts to print in different colours.
#[derive(Debug, Clone, PartialEq)]
pub struct BinParts {
    /// The bin, with holes for engraved text.
    pub bin: Mesh,
    /// The text on the label tab, which touches the bin but shares nothing with
    /// it. Engraved text fills its holes, level with the tab.
    pub text: Option<Mesh>,
}

/// A bin with an open top and a foot under every grid square, centred on the Z
/// axis and standing on `z = 0`.
///
/// The first height unit is solid, so the inside floor is at `z = UNIT_HEIGHT`.
/// Text on a label tab is part of the bin: it stands out or is a hole. See
/// [`hollow_bin_parts`] to print it in another colour.
///
/// # Panics
///
/// Panics if any size is less than in [`BinUnits::MIN`].
pub fn hollow_bin(options: &BinOptions) -> Mesh {
    build(options, Relief::Joined)
}

/// The same bin as [`hollow_bin`], with any text as a separate part.
///
/// # Panics
///
/// Panics if any size is less than in [`BinUnits::MIN`].
pub fn hollow_bin_parts(options: &BinOptions) -> BinParts {
    BinParts {
        bin: build(options, Relief::Separate),
        text: tab(options).and_then(|tab| tab.text()),
    }
}

/// How the text on the label tab comes out.
pub fn text_fit(options: &BinOptions) -> TextFit {
    tab(options).map(|tab| tab.fit()).unwrap_or_default()
}

/// Corner radius of the inside of the walls.
pub(crate) const INSIDE_RADIUS: f64 = FOOT_RADIUS - WALL_THICKNESS;

fn tab(options: &BinOptions) -> Option<Tab<'_>> {
    // The front edge of the tab must cover the slope under a stacking lip.
    const _: () = assert!(TAB_RECESS == EDGE);
    const _: () = assert!((TAB_EDGE - (INSIDE_RADIUS - NARROWEST)).abs() < 1e-9);

    let units = options.units;
    let label_tab = options.label_tab.as_ref()?;
    let grid = Grid::new(units.length, units.width);
    let rim = f64::from(units.height) * UNIT_HEIGHT;
    let lip = options.stacking_lip;
    let walls = Walls::new(label_tab.side, grid, profile(options));
    Some(Tab::new(label_tab, walls, rim, lip))
}

/// The scoop, on the opposite side to the one that `walls` have at the back.
fn scoop(options: &BinOptions, walls: &Walls) -> Option<Scoop> {
    let largest = largest_scoop(options.units);
    let radius = options.scoop?.clamp(SMALLEST_SCOOP, largest);
    // Level with the edge of the lip, so that nothing catches under it.
    let lip = if options.stacking_lip {
        INSIDE_RADIUS - NARROWEST
    } else {
        0.0
    };
    let ceiling = f64::from(options.units.height) * UNIT_HEIGHT - EDGE;
    Some(Scoop::new(lip - walls.back(), radius, ceiling, walls))
}

/// Heights and corner radii of a bin without a tab, from the bottom of the
/// outside wall, over the rim, then down the inside to the floor.
fn profile(options: &BinOptions) -> Vec<(f64, f64)> {
    let top = f64::from(options.units.height) * UNIT_HEIGHT;
    let mut profile = vec![(FOOT_HEIGHT, FOOT_RADIUS)];
    if options.stacking_lip {
        profile.extend(stacking_lip(top, INSIDE_RADIUS));
    } else {
        profile.extend([(top, FOOT_RADIUS), (top, INSIDE_RADIUS)]);
    }
    profile.push((UNIT_HEIGHT, INSIDE_RADIUS));
    profile
}

fn build(options: &BinOptions, relief: Relief) -> Mesh {
    let units = options.units;
    units.check();

    let mut surface = Surface::default();
    let grid = Grid::new(units.length, units.width);
    add_feet(&mut surface, grid, options.magnet);
    grid.fill_gaps(&mut surface, FOOT_HEIGHT, FOOT_RADIUS, Facing::Down);

    if let Some(tab) = tab(options) {
        let scoop = scoop(options, &tab.walls);
        tab.walls
            .add(&mut surface, Some(&tab), scoop.as_ref(), relief);
        return surface.into_mesh();
    }
    let walls = Walls::new(Side::Back, grid, profile(options));
    if let Some(scoop) = scoop(options, &walls) {
        walls.add(&mut surface, None, Some(&scoop), relief);
        return surface.into_mesh();
    }
    let rings: Vec<_> = walls
        .profile
        .iter()
        .map(|&(z, radius)| grid.outer_ring(&mut surface, z, radius))
        .collect();
    for pair in rings.windows(2) {
        surface.join(&pair[0], &pair[1]);
    }
    let floor = rings[rings.len() - 1].iter().copied();
    surface.fan([0.0, 0.0, UNIT_HEIGHT], floor);
    surface.into_mesh()
}
