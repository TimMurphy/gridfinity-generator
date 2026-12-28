use std::f64::consts::FRAC_PI_2;

use crate::hollow_bin::BinUnits;
use crate::surface::Surface;
use crate::walls::Walls;

/// The smallest radius of a scoop.
pub const SMALLEST_SCOOP: f64 = 2.0;
/// The most that leaves space between a scoop and a label tab one grid square
/// apart.
const LARGEST_SCOOP: f64 = 20.0;

/// The largest radius of a scoop in a bin of this size. It ends below the rim,
/// where a stacking lip has its upright edge.
pub fn largest_scoop(units: BinUnits) -> f64 {
    let space = f64::from(units.height.saturating_sub(1)) * crate::UNIT_HEIGHT;
    (space - crate::stacking_lip::EDGE).min(LARGEST_SCOOP)
}

/// Straight segments used for the curve.
const SEGMENTS: usize = 16;

/// How far a point on the curve can move to line up with a corner of the wall.
/// The points are further apart than this.
const SNAP: f64 = 0.004;

/// A quarter of a circle that goes from the front wall to the floor.
pub(crate) struct Scoop {
    /// Y and Z of the curve, from the wall to the floor.
    curve: Vec<[f64; 2]>,
    /// Below this, everything in front of the curve is solid.
    ceiling: f64,
}

/// Whether two numbers are the same but for rounding.
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

impl Scoop {
    /// `wall` is Y of the upright face that the curve comes down from. The curve
    /// ends at the floor of `walls`.
    pub fn new(wall: f64, radius: f64, ceiling: f64, walls: &Walls) -> Self {
        let corners: Vec<_> = walls.lines().collect();
        let floor = walls.floor().0;
        let curve = (0..=SEGMENTS).map(|step| {
            let (sin, cos) = (step as f64 / SEGMENTS as f64 * FRAC_PI_2).sin_cos();
            let y = wall + radius * (1.0 - cos);
            let exact = [y, floor + radius * (1.0 - sin)];
            if step == 0 || step == SEGMENTS {
                return exact;
            }
            // Move along the curve to a corner of the wall that is nearly there,
            // as the space between would be too thin for a mesh.
            let gap = |corner: f64| (corner - y).abs();
            let nearest = corners.iter().copied();
            let nearest = nearest.min_by(|&a, &b| gap(a).total_cmp(&gap(b)));
            nearest.filter(|&y| gap(y) < SNAP).map_or(exact, |y| {
                let across = wall + radius - y;
                [
                    y,
                    floor + radius - (radius * radius - across * across).sqrt(),
                ]
            })
        });
        Self {
            curve: curve.collect(),
            ceiling,
        }
    }

    /// Y of each point on the curve.
    pub fn lines(&self) -> impl Iterator<Item = f64> {
        self.curve.iter().map(|point| point[0])
    }

    /// Height of the curve. It goes on level beyond both ends.
    pub fn height(&self, y: f64) -> f64 {
        let next = self.curve.partition_point(|point| point[0] <= y);
        if next == 0 || next > SEGMENTS {
            return self.curve[next.min(SEGMENTS)][1];
        }
        let ([from_y, from_z], [to_y, to_z]) = (self.curve[next - 1], self.curve[next]);
        from_z + (to_z - from_z) * (y - from_y) / (to_y - from_y)
    }

    /// Whether a point is inside the solid part, and not on its surface.
    pub fn covers(&self, y: f64, z: f64) -> bool {
        const ROUNDING: f64 = 1e-9;
        let is_behind_wall = y < self.curve[0][0] - ROUNDING;
        z < self.ceiling - ROUNDING && (is_behind_wall || z < self.height(y) - ROUNDING)
    }

    /// Adds the curve, and any upright face above it, to walls that end at `open`
    /// edges round them.
    pub fn add(&self, surface: &mut Surface, walls: &Walls, open: Vec<[u32; 2]>) {
        let [wall, top] = self.curve[0];
        let mut upright = Vec::new();
        let mut strips = vec![Vec::new(); SEGMENTS];
        let mut points: Vec<_> = open.iter().flatten().copied().collect();
        points.sort_unstable();
        points.dedup();
        for edge in open {
            let [from, to] = edge.map(|id| walls.seen(surface, id));
            let is_on_wall = near(from[1], wall) && near(to[1], wall);
            if is_on_wall && !(near(from[2], top) && near(to[2], top)) {
                upright.push(edge);
            } else {
                let middle = (from[1] + to[1]) / 2.0;
                let next = self.curve.partition_point(|point| point[0] <= middle);
                strips[next.clamp(1, SEGMENTS) - 1].push(edge);
            }
        }

        // The creases between them. If there is no upright face, the wall already
        // has an edge along the top of the curve.
        for (i, &[y, z]) in self.curve.iter().enumerate().take(SEGMENTS) {
            if i == 0 && upright.is_empty() {
                continue;
            }
            let on_crease = points.iter().copied().filter(|&id| {
                let point = walls.seen(surface, id);
                near(point[1], y) && near(point[2], z)
            });
            let crease = walls.ends(surface, on_crease);
            strips[i].push(crease);
            match i {
                0 => upright.push(crease),
                _ => strips[i - 1].push(crease),
            }
        }

        walls.fill(surface, &upright, |[x, _, z]| [x, z], true);
        for (strip, ends) in strips.iter().zip(self.curve.windows(2)) {
            // Seen from whichever way shows more of it.
            let is_steep = ends[0][1] - ends[1][1] > ends[1][0] - ends[0][0];
            if is_steep {
                walls.fill(surface, strip, |[x, _, z]| [x, z], true);
            } else {
                walls.fill(surface, strip, |[x, y, _]| [x, y], false);
            }
        }
    }
}
