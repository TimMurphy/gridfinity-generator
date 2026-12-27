use crate::Mesh;
use crate::foot::{CORNER_SEGMENTS, FOOT_HEIGHT, FOOT_SIZE, add_foot, foot_index, foot_point};
use crate::surface::{Ring, Surface};

/// Distance between the centres of neighbouring grid squares.
pub const GRID_PITCH: f64 = 42.0;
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
    /// Total height, including the foot.
    pub height: u32,
}

impl BinUnits {
    /// The smallest bin with any space inside, as the first height unit is solid.
    pub const MIN: Self = Self {
        length: 1,
        width: 1,
        height: 2,
    };

    /// Outside length, width and height in millimetres.
    pub fn outside_size(self) -> [f64; 3] {
        let across = |units: u32| f64::from(units - 1) * GRID_PITCH + FOOT_SIZE;
        [
            across(self.length),
            across(self.width),
            f64::from(self.height) * UNIT_HEIGHT,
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
pub fn hollow_bin(units: BinUnits) -> Mesh {
    let min = BinUnits::MIN;
    assert!(
        units.length >= min.length && units.width >= min.width && units.height >= min.height,
        "a hollow bin must be at least {}x{}x{} units",
        min.length,
        min.width,
        min.height
    );

    let mut surface = Surface::default();
    let feet = Feet::add(&mut surface, units);
    feet.join_undersides(&mut surface);

    // Up the outside, across the rim, then down the inside to the floor.
    let outline = feet.outline();
    let top = f64::from(units.height) * UNIT_HEIGHT;
    let mut previous: Ring = outline.iter().map(|&point| feet.vertex(point)).collect();
    for (z, inset) in [
        (top, 0.0),
        (top, WALL_THICKNESS),
        (UNIT_HEIGHT, WALL_THICKNESS),
    ] {
        let next =
            surface.ring(outline.iter().map(|point| {
                foot_point(feet.centre(point.cell), point.corner, point.step, z, inset)
            }));
        surface.join(&previous, &next);
        previous = next;
    }
    surface.fan([0.0, 0.0, UNIT_HEIGHT], previous);
    surface.into_mesh()
}

/// Column and row of a grid square.
type Cell = [usize; 2];

// Corners of a foot, in anticlockwise order.
const BACK_RIGHT: usize = 0;
const BACK_LEFT: usize = 1;
const FRONT_LEFT: usize = 2;
const FRONT_RIGHT: usize = 3;

/// A point on the top edge of a foot. See [`foot_point`].
#[derive(Clone, Copy)]
struct TopPoint {
    cell: Cell,
    corner: usize,
    step: usize,
}

/// The feet of a bin, with their top edges ready to join to the rest of it.
struct Feet {
    columns: usize,
    rows: usize,
    /// The top ring of each foot, row by row.
    rings: Vec<Ring>,
}

impl Feet {
    fn add(surface: &mut Surface, units: BinUnits) -> Self {
        let mut feet = Self {
            columns: units.length as usize,
            rows: units.width as usize,
            rings: Vec::new(),
        };
        for row in 0..feet.rows {
            for column in 0..feet.columns {
                let ring = add_foot(surface, feet.centre([column, row]));
                feet.rings.push(ring);
            }
        }
        feet
    }

    fn centre(&self, [column, row]: Cell) -> [f64; 2] {
        let position = |index, count| (index as f64 - (count as f64 - 1.0) / 2.0) * GRID_PITCH;
        [position(column, self.columns), position(row, self.rows)]
    }

    fn vertex(&self, TopPoint { cell, corner, step }: TopPoint) -> u32 {
        let [column, row] = cell;
        self.rings[row * self.columns + column][foot_index(corner, step)]
    }

    /// The squares along each side, anticlockwise from the front left. Each side
    /// comes with the corner it starts at.
    fn sides(&self) -> [(usize, Vec<Cell>); 4] {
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

    /// The outline of the whole bin, anticlockwise from above. It includes every
    /// foot corner that touches it, so that the walls share the feet's edges.
    fn outline(&self) -> Vec<TopPoint> {
        let mut outline = Vec::new();
        for (corner, cells) in self.sides() {
            outline.extend((0..=CORNER_SEGMENTS).map(|step| TopPoint {
                cell: cells[0],
                corner,
                step,
            }));
            for pair in cells.windows(2) {
                outline.push(TopPoint {
                    cell: pair[0],
                    corner: (corner + 1) % 4,
                    step: 0,
                });
                outline.push(TopPoint {
                    cell: pair[1],
                    corner,
                    step: CORNER_SEGMENTS,
                });
            }
        }
        outline
    }

    /// Fills the gaps between the tops of the feet, facing down.
    fn join_undersides(&self, surface: &mut Surface) {
        let last = CORNER_SEGMENTS;
        let vertex = |cell, corner, step| self.vertex(TopPoint { cell, corner, step });

        // The straight strips between neighbouring feet.
        for row in 0..self.rows {
            for column in 0..self.columns {
                let cell = [column, row];
                if column + 1 < self.columns {
                    let right = [column + 1, row];
                    surface.face(&[
                        vertex(cell, FRONT_RIGHT, last),
                        vertex(cell, BACK_RIGHT, 0),
                        vertex(right, BACK_LEFT, last),
                        vertex(right, FRONT_LEFT, 0),
                    ]);
                }
                if row + 1 < self.rows {
                    let behind = [column, row + 1];
                    surface.face(&[
                        vertex(behind, FRONT_LEFT, last),
                        vertex(behind, FRONT_RIGHT, 0),
                        vertex(cell, BACK_RIGHT, last),
                        vertex(cell, BACK_LEFT, 0),
                    ]);
                }
            }
        }

        // Where the corners of four feet meet.
        for row in 1..self.rows {
            for column in 1..self.columns {
                let corners = [
                    ([column - 1, row - 1], BACK_RIGHT),
                    ([column - 1, row], FRONT_RIGHT),
                    ([column, row], FRONT_LEFT),
                    ([column, row - 1], BACK_LEFT),
                ];
                let [x, y] = self.centre([column, row]);
                surface.fan(
                    [x - GRID_PITCH / 2.0, y - GRID_PITCH / 2.0, FOOT_HEIGHT],
                    corners.into_iter().flat_map(|(cell, corner)| {
                        (0..=last).map(move |step| vertex(cell, corner, step))
                    }),
                );
            }
        }

        // Where the corners of two feet meet the outside of the bin.
        for (corner, cells) in self.sides() {
            for pair in cells.windows(2) {
                let before = |step| vertex(pair[0], (corner + 1) % 4, step);
                let after = |step| vertex(pair[1], corner, last - step);
                for step in 0..last {
                    surface.face(&[before(step), before(step + 1), after(step + 1), after(step)]);
                }
            }
        }
    }
}
