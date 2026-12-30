use std::f64::consts::FRAC_PI_2;

use crate::baseplate::Edging;
use crate::split::Outside;
use crate::surface::{Ring, Surface};

/// Distance between the centres of neighbouring grid squares.
pub const GRID_PITCH: f64 = 42.0;

/// Straight segments used to approximate each 90 degree corner.
const CORNER_SEGMENTS: usize = 16;

/// Distance from the middle of a grid square to the centres of its rounded
/// corners. Every outline shares these, and only its corner radius differs.
const CORNER_CENTRE: f64 = 17.0;

/// Width of a grid square's outline with this corner radius.
pub(crate) const fn outline_width(radius: f64) -> f64 {
    2.0 * (CORNER_CENTRE + radius)
}

// Corners of a grid square, in the order an outline visits them.
const BACK_RIGHT: usize = 0;
const BACK_LEFT: usize = 1;
const FRONT_LEFT: usize = 2;
const FRONT_RIGHT: usize = 3;

/// The direction of each corner, by sign of X and Y.
const CORNERS: [(f64, f64); 4] = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];

/// Column and row of a grid square.
type Cell = [usize; 2];

/// A point on the outline of a grid square, before choosing how big the outline
/// is. `step` goes anticlockwise round the corner.
#[derive(Clone, Copy)]
pub(crate) struct OutlinePoint {
    cell: Cell,
    corner: usize,
    step: usize,
}

/// Which way a flat face points.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Facing {
    Up,
    Down,
}

/// The grid squares under a part, centred on the Z axis.
#[derive(Clone, Copy)]
pub(crate) struct Grid {
    columns: usize,
    rows: usize,
}

impl Grid {
    pub fn new(length: u32, width: u32) -> Self {
        Self {
            columns: length as usize,
            rows: width as usize,
        }
    }

    /// Every square, row by row.
    pub fn cells(self) -> impl Iterator<Item = Cell> {
        (0..self.rows).flat_map(move |row| (0..self.columns).map(move |column| [column, row]))
    }

    pub fn centre(self, [column, row]: Cell) -> [f64; 2] {
        let position = |index, count| (index as f64 - (count as f64 - 1.0) / 2.0) * GRID_PITCH;
        [position(column, self.columns), position(row, self.rows)]
    }

    pub fn point(self, point: OutlinePoint, z: f64, radius: f64) -> [f64; 3] {
        let [centre_x, centre_y] = self.centre(point.cell);
        let (x, y) = CORNERS[point.corner];
        let turn = point.corner as f64 + point.step as f64 / CORNER_SEGMENTS as f64;
        let (sin, cos) = (turn * FRAC_PI_2).sin_cos();
        [
            centre_x + x * CORNER_CENTRE + radius * cos,
            centre_y + y * CORNER_CENTRE + radius * sin,
            z,
        ]
    }

    /// Adds the outline of one square.
    pub fn cell_ring(self, surface: &mut Surface, cell: Cell, z: f64, radius: f64) -> Ring {
        let points = (0..CORNERS.len()).flat_map(|corner| {
            (0..=CORNER_SEGMENTS).map(move |step| OutlinePoint { cell, corner, step })
        });
        surface.ring(points.map(|point| self.point(point, z, radius)))
    }

    /// Adds the outline of the whole grid.
    pub fn outer_ring(self, surface: &mut Surface, z: f64, radius: f64) -> Ring {
        let outline = self.outline();
        surface.ring(
            outline
                .into_iter()
                .map(|point| self.point(point, z, radius)),
        )
    }

    /// Adds the outline of the whole grid, and the same outline moved out by the
    /// edging. Where a side of the edging ends beside one without any, both rings have
    /// the end of the grid's corner, so that the side stays in one line. The moved one
    /// has square corners, unless both sides are on the outside.
    pub fn edged_rings(
        self,
        surface: &mut Surface,
        z: f64,
        radius: f64,
        edging: Edging,
        outside: Outside,
    ) -> [Ring; 2] {
        // How far each side moves out, in the order of `sides`.
        let moves = [
            [0.0, -edging.front],
            [edging.right, 0.0],
            [0.0, edging.back],
            [-edging.left, 0.0],
        ];
        let is_outside = [outside.front, outside.right, outside.back, outside.left];
        let mut inner = Vec::new();
        let mut outer = Vec::new();
        let mut add = |point, [x, y]: [f64; 2]| {
            let [at_x, at_y, z] = self.point(point, z, radius);
            inner.push([at_x, at_y, z]);
            outer.push([at_x + x, at_y + y, z]);
        };
        for (i, (corner, cells)) in self.sides().into_iter().enumerate() {
            let (before, after) = (moves[(i + 3) % 4], moves[i]);
            let both = [before[0] + after[0], before[1] + after[1]];
            let at = |cell, corner, step| OutlinePoint { cell, corner, step };
            // The corner is moved out by both sides, and its ends by one as well.
            add(at(cells[0], corner, 0), before);
            let is_round = is_outside[(i + 3) % 4] && is_outside[i];
            for step in 0..=CORNER_SEGMENTS {
                let point = at(cells[0], corner, step);
                let to_square = if is_round {
                    [0.0; 2]
                } else {
                    self.to_square(point, radius)
                };
                add(point, [both[0] + to_square[0], both[1] + to_square[1]]);
            }
            add(at(cells[0], corner, CORNER_SEGMENTS), after);
            for pair in cells.windows(2) {
                add(at(pair[0], (corner + 1) % 4, 0), after);
                add(at(pair[1], corner, CORNER_SEGMENTS), after);
            }
        }
        [inner, outer].map(|points| surface.ring(points))
    }

    /// How far a point on a rounded corner is from where the corner would be if it were
    /// square.
    fn to_square(self, point: OutlinePoint, radius: f64) -> [f64; 2] {
        let [x, y, _] = self.point(point, 0.0, radius);
        let [centre_x, centre_y] = self.centre(point.cell);
        let (sign_x, sign_y) = CORNERS[point.corner];
        let reach = CORNER_CENTRE + radius;
        [centre_x + sign_x * reach - x, centre_y + sign_y * reach - y]
    }

    /// The points of [`Self::outer_ring`], seen from above.
    pub fn outer_points(self, radius: f64) -> Vec<[f64; 2]> {
        let points = self.outline().into_iter();
        points
            .map(|point| {
                let [x, y, _] = self.point(point, 0.0, radius);
                [x, y]
            })
            .collect()
    }

    /// The outline of the whole grid. It includes every corner that touches it,
    /// so that walls share the edges of the squares.
    fn outline(self) -> Vec<OutlinePoint> {
        let mut outline = Vec::new();
        for (corner, cells) in self.sides() {
            outline.extend((0..=CORNER_SEGMENTS).map(|step| OutlinePoint {
                cell: cells[0],
                corner,
                step,
            }));
            for pair in cells.windows(2) {
                outline.push(OutlinePoint {
                    cell: pair[0],
                    corner: (corner + 1) % 4,
                    step: 0,
                });
                outline.push(OutlinePoint {
                    cell: pair[1],
                    corner,
                    step: CORNER_SEGMENTS,
                });
            }
        }
        outline
    }

    /// The squares along each side, anticlockwise from the front left. Each side
    /// comes with the corner it starts at.
    fn sides(self) -> [(usize, Vec<Cell>); 4] {
        let (last_column, last_row) = (self.columns - 1, self.rows - 1);
        let columns = 0..self.columns;
        let rows = 0..self.rows;
        [
            (FRONT_LEFT, columns.clone().map(|c| [c, 0]).collect()),
            (
                FRONT_RIGHT,
                rows.clone().map(|r| [last_column, r]).collect(),
            ),
            (BACK_RIGHT, columns.rev().map(|c| [c, last_row]).collect()),
            (BACK_LEFT, rows.rev().map(|r| [0, r]).collect()),
        ]
    }

    /// Fills the flat gaps between the outlines of neighbouring squares, out to
    /// the outline of the whole grid.
    pub fn fill_gaps(self, surface: &mut Surface, z: f64, radius: f64, facing: Facing) {
        let last = CORNER_SEGMENTS;
        let at = |cell, corner, step| self.point(OutlinePoint { cell, corner, step }, z, radius);
        // Loops below are written anticlockwise from underneath.
        let ordered = |mut ring: Ring| {
            if facing == Facing::Up {
                ring.reverse();
            }
            ring
        };

        // The straight strips between neighbours.
        for [column, row] in self.cells() {
            let cell = [column, row];
            if column + 1 < self.columns {
                let right = [column + 1, row];
                let strip = surface.ring([
                    at(cell, FRONT_RIGHT, last),
                    at(cell, BACK_RIGHT, 0),
                    at(right, BACK_LEFT, last),
                    at(right, FRONT_LEFT, 0),
                ]);
                surface.face(&ordered(strip));
            }
            if row + 1 < self.rows {
                let behind = [column, row + 1];
                let strip = surface.ring([
                    at(behind, FRONT_LEFT, last),
                    at(behind, FRONT_RIGHT, 0),
                    at(cell, BACK_RIGHT, last),
                    at(cell, BACK_LEFT, 0),
                ]);
                surface.face(&ordered(strip));
            }
        }

        // Where the corners of four squares meet.
        for row in 1..self.rows {
            for column in 1..self.columns {
                let corners = [
                    ([column - 1, row - 1], BACK_RIGHT),
                    ([column - 1, row], FRONT_RIGHT),
                    ([column, row], FRONT_LEFT),
                    ([column, row - 1], BACK_LEFT),
                ];
                let gap =
                    surface.ring(corners.into_iter().flat_map(|(cell, corner)| {
                        (0..=last).map(move |step| at(cell, corner, step))
                    }));
                let [x, y] = self.centre([column, row]);
                surface.fan(
                    [x - GRID_PITCH / 2.0, y - GRID_PITCH / 2.0, z],
                    ordered(gap),
                );
            }
        }

        // Where the corners of two squares meet the outside.
        for (corner, cells) in self.sides() {
            for pair in cells.windows(2) {
                let before = |step| at(pair[0], (corner + 1) % 4, step);
                let after = |step| at(pair[1], corner, last - step);
                for step in 0..last {
                    let slice = surface.ring([
                        before(step),
                        before(step + 1),
                        after(step + 1),
                        after(step),
                    ]);
                    surface.face(&ordered(slice));
                }
            }
        }
    }
}
