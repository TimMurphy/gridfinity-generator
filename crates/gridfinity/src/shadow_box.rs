use std::sync::Arc;

use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};

use crate::Mesh;
use crate::foot::{FOOT_HEIGHT, FOOT_RADIUS, add_feet};
use crate::grid::{Facing, Grid};
use crate::hollow_bin::{BinOptions, BinUnits, INSIDE_RADIUS, UNIT_HEIGHT};
use crate::magnets::Magnet;
use crate::pockets::{Hole, Trough, add_top_with_holes};
use crate::stacking_lip::{EDGE, NARROWEST, stacking_lip};
use crate::surface::Surface;
use crate::text::Contour;

/// The shallowest pocket for an item.
pub const SHALLOWEST_POCKET: f64 = 1.0;
/// Width of a new finger scoop.
pub const FINGER_SCOOP_WIDTH: f64 = 20.0;
/// The narrowest finger scoop.
pub const NARROWEST_FINGER_SCOOP: f64 = 5.0;

/// How far the solid top is below the height in units, which keeps items clear
/// of a bin stacked on top.
const RECESS: f64 = EDGE;
/// The least space between a pocket and the edge of the solid top.
const MARGIN: f64 = 0.5;

/// The deepest pocket in a bin of this height. It leaves the bin's first height
/// unit solid.
pub fn deepest_pocket(units: BinUnits) -> f64 {
    f64::from(units.height.saturating_sub(1)) * UNIT_HEIGHT - RECESS
}

/// An item, and the pocket it goes in.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The shape seen from above, as a line round zero.
    pub outline: Arc<[[f64; 2]]>,
    /// Makes the shape larger or smaller. 1 is the size of the outline. It has to be
    /// more than 0.
    pub scale: f64,
    /// Where zero goes in the bin, from its middle.
    pub position: [f64; 2],
    /// Anticlockwise, in degrees.
    pub turn: f64,
    /// Kept between [`SHALLOWEST_POCKET`] and [`deepest_pocket`].
    pub depth: f64,
    pub finger_scoop: Option<FingerScoop>,
}

/// Space for fingers beside an item: a trough that curves up to the top at both
/// ends and along both sides. It is as deep as the pocket.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FingerScoop {
    /// Where its middle is on the item's outline. It stays there when the item is
    /// moved, turned or scaled.
    pub position: [f64; 2],
    /// Which way it runs in the bin, anticlockwise from X in degrees. This does
    /// not depend on how the item is turned.
    pub turn: f64,
    /// From end to end, and at least `width`.
    pub length: f64,
    /// It curves down over half of this from its edge. At least
    /// [`NARROWEST_FINGER_SCOOP`].
    pub width: f64,
}

impl Item {
    /// Length of the outline along X, before it is scaled.
    pub fn outline_length(&self) -> f64 {
        let [min, max] = bounds(&self.outline);
        max[0] - min[0]
    }

    /// The shape as it is in the bin, without any space round it.
    pub fn placed(&self) -> Contour {
        self.outline
            .iter()
            .map(|&p| self.place(p.map(|v| v * self.scale)))
            .collect()
    }

    /// The outlines of the pocket as it is in the bin, with this much space round
    /// the shape. A finger scoop is separate, and overlaps the rest.
    pub fn pocket(&self, clearance: f64) -> Vec<Contour> {
        let mut outlines = self.sides(clearance);
        outlines.extend(self.scoop_outline());
        outlines
    }

    /// The edge of the finger scoop as it is in the bin.
    pub fn scoop_outline(&self) -> Option<Contour> {
        self.trough(1.0).map(|trough| trough.outline())
    }

    /// The middle of the finger scoop as it is in the bin.
    pub fn scoop_position(&self) -> Option<[f64; 2]> {
        let scoop = self.finger_scoop?;
        Some(self.place(scoop.position.map(|v| v * self.scale)))
    }

    /// A finger scoop straight across the middle of the item as it is now, which
    /// goes this far past it on both sides. It is at least as long as it is wide.
    pub fn scoop_across(&self, width: f64, past_item: f64) -> FingerScoop {
        let radius = width / 2.0;
        // How far the item reaches on both sides, within the width of the scoop.
        let mut reach: Option<[f64; 2]> = None;
        for i in 0..self.outline.len() {
            let next = (i + 1) % self.outline.len();
            let [a, b] = [i, next].map(|i| self.outline[i].map(|v| v * self.scale));
            if a[0].max(b[0]) < -radius || a[0].min(b[0]) > radius {
                continue;
            }
            for [x, y] in [a, b] {
                // Where the line meets the side of the scoop, if it ends outside.
                let past = x - x.clamp(-radius, radius);
                let y = if past == 0.0 {
                    y
                } else {
                    y - past / (b[0] - a[0]) * (b[1] - a[1])
                };
                let [low, high] = reach.unwrap_or([y, y]);
                reach = Some([low.min(y), high.max(y)]);
            }
        }
        let [low, high] = reach.unwrap_or_default();
        FingerScoop {
            position: [0.0, (low + high) / 2.0 / self.scale],
            turn: (self.turn + 90.0).rem_euclid(360.0),
            length: (high - low + 2.0 * past_item).max(width),
            width,
        }
    }

    fn trough(&self, depth: f64) -> Option<Trough> {
        let [x, y] = self.scoop_position()?;
        let scoop = self.finger_scoop?;
        let radius = scoop.width.max(NARROWEST_FINGER_SCOOP) / 2.0;
        let half = (scoop.length / 2.0 - radius).max(0.0);
        let (sin, cos) = scoop.turn.to_radians().sin_cos();
        Some(Trough {
            ends: [-half, half].map(|along| [x + along * cos, y + along * sin]),
            radius,
            depth,
        })
    }

    /// The outlines of the pocket without a finger scoop.
    fn sides(&self, clearance: f64) -> Vec<Contour> {
        let scaled: Contour = self
            .outline
            .iter()
            .map(|p| p.map(|v| v * self.scale))
            .collect();
        let mut outlines = grow(&scaled, clearance);
        for outline in &mut outlines {
            for point in outline {
                *point = self.place(*point);
            }
        }
        outlines
    }

    fn place(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (sin, cos) = self.turn.to_radians().sin_cos();
        [
            self.position[0] + x * cos - y * sin,
            self.position[1] + x * sin + y * cos,
        ]
    }
}

/// A solid bin with a pocket for each of some items.
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowBoxOptions {
    pub units: BinUnits,
    pub stacking_lip: bool,
    pub magnet: Option<Magnet>,
    /// Space round every item.
    pub clearance: f64,
    /// Pockets may overlap. Where they do, the deepest one counts.
    pub items: Vec<Item>,
}

impl ShadowBoxOptions {
    /// The bin that this is made from.
    pub fn bin(&self) -> BinOptions {
        BinOptions {
            units: self.units,
            stacking_lip: self.stacking_lip,
            label_tab: None,
            scoop: None,
            magnet: self.magnet,
        }
    }

    /// Outside length, width and height in millimetres.
    pub fn outside_size(&self) -> [f64; 3] {
        self.bin().outside_size()
    }

    /// The area that pockets have to stay in, as an anticlockwise outline.
    pub fn space(&self) -> Contour {
        self.grid().outer_points(self.top_radius() - MARGIN)
    }

    /// Whether the whole pocket for an item is inside [`Self::space`]. Any part
    /// that is not is left out of the bin.
    pub fn fits(&self, item: &Item) -> bool {
        let space = self.space();
        let is_inside = |p: &[f64; 2]| {
            (0..space.len()).all(|i| {
                let (a, b) = (space[i], space[(i + 1) % space.len()]);
                let side = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
                side >= -1e-9
            })
        };
        item.pocket(self.clearance).iter().flatten().all(is_inside)
    }

    fn grid(&self) -> Grid {
        Grid::new(self.units.length, self.units.width)
    }

    /// Corner radius of the solid top.
    fn top_radius(&self) -> f64 {
        if self.stacking_lip {
            NARROWEST
        } else {
            INSIDE_RADIUS
        }
    }
}

/// A bin that is solid up to just below the rim, with pockets for items. It is
/// centred on the Z axis and stands on `z = 0`.
///
/// # Panics
///
/// Panics if any size is less than in [`BinUnits::MIN`].
pub fn shadow_box(options: &ShadowBoxOptions) -> Mesh {
    let units = options.units;
    units.check();
    let mut surface = Surface::default();
    let grid = options.grid();
    add_feet(&mut surface, grid, options.magnet);
    grid.fill_gaps(&mut surface, FOOT_HEIGHT, FOOT_RADIUS, Facing::Down);

    let rim = f64::from(units.height) * UNIT_HEIGHT;
    let top = (rim - RECESS, options.top_radius());
    let mut profile = vec![(FOOT_HEIGHT, FOOT_RADIUS)];
    if options.stacking_lip {
        let lip = stacking_lip(rim, INSIDE_RADIUS);
        // Without the slope under the lip, which would be inside the solid.
        profile.extend(lip.take_while(|&step| step != top));
    } else {
        profile.extend([(rim, FOOT_RADIUS), (rim, INSIDE_RADIUS)]);
    }
    profile.push(top);
    let rings: Vec<_> = profile
        .into_iter()
        .map(|(z, radius)| grid.outer_ring(&mut surface, z, radius))
        .collect();
    for pair in rings.windows(2) {
        surface.join(&pair[0], &pair[1]);
    }

    let deepest = deepest_pocket(units);
    let holes = options.items.iter().flat_map(|item| {
        let depth = item.depth.clamp(SHALLOWEST_POCKET, deepest);
        let outlines = item.sides(options.clearance).into_iter();
        let flat = outlines.map(move |outline| Hole::Flat { outline, depth });
        flat.chain(item.trough(depth).map(Hole::Trough))
    });
    let holes: Vec<_> = holes.collect();
    add_top_with_holes(
        &mut surface,
        &rings[rings.len() - 1],
        &options.space(),
        &holes,
    );
    surface.into_mesh()
}

pub(crate) fn bounds(outline: &[[f64; 2]]) -> [[f64; 2]; 2] {
    let edge = |pick: fn(f64, f64) -> f64| {
        [0, 1].map(|axis| outline.iter().map(|p| p[axis]).reduce(pick).unwrap_or(0.0))
    };
    [edge(f64::min), edge(f64::max)]
}

/// Moves an outline out by some distance, with round corners. Any holes that
/// this closes up are left out, as they would be thin pillars.
fn grow(outline: &Contour, distance: f64) -> Vec<Contour> {
    if distance <= 0.0 {
        return vec![outline.clone()];
    }
    // A clockwise line would be taken for a hole.
    let next = outline.iter().cycle().skip(1);
    let twice_area: f64 = outline
        .iter()
        .zip(next)
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum();
    let mut outline = outline.clone();
    if twice_area < 0.0 {
        outline.reverse();
    }
    let style = OutlineStyle::new(distance).line_join(LineJoin::Round(0.2));
    let shapes = outline.outline(&style).into_iter();
    shapes
        .filter_map(|shape| shape.into_iter().next())
        .collect()
}
