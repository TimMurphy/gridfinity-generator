use crate::Mesh;
use crate::baseplate::{BaseplateOptions, BaseplateUnits, Edging, baseplate_piece};
use crate::cut::cut as cut_mesh;
use crate::foot::FOOT_SIZE;
use crate::grid::GRID_PITCH;
use crate::hollow_bin::BinUnits;

/// Space between the pieces of a part, so that they stay apart in a file and the
/// cuts can be seen.
const GAP: f64 = 10.0;

/// How much less than its grid squares a bin takes up at each end.
const BIN_CLEARANCE: f64 = (GRID_PITCH - FOOT_SIZE) / 2.0;

/// How much too large a piece may be, for rounding errors.
const TOLERANCE: f64 = 1e-6;

/// The area that a printer can print on, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bed {
    /// Along X.
    pub length: f64,
    /// Along Y.
    pub width: f64,
}

/// Where to cut a part so that each piece fits on the bed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split {
    /// Grid squares along X in each column of pieces, from the left.
    pub columns: Vec<u32>,
    /// Grid squares along Y in each row of pieces, from the front.
    pub rows: Vec<u32>,
    /// Whether the pieces only fit on the bed after a quarter turn.
    pub turned: bool,
}

impl Bed {
    /// Cuts a baseplate between its grid squares, into as few pieces as fit on the bed
    /// and with sizes as even as they can be. All pieces are turned if that needs fewer.
    /// Returns `None` if not even one square with its edging fits.
    pub fn split(self, units: BaseplateUnits, edging: Edging) -> Option<Split> {
        self.split_squares(
            [units.length, units.width],
            [[edging.left, edging.right], [edging.front, edging.back]],
        )
    }

    /// Cuts a hollow bin or a shadow box in the same way.
    pub fn split_bin(self, units: BinUnits) -> Option<Split> {
        self.split_squares([units.length, units.width], [[-BIN_CLEARANCE; 2]; 2])
    }

    /// `ends` is how far the part goes past its grid squares, before and after them
    /// along X and then along Y.
    fn split_squares(self, units: [u32; 2], ends: [[f64; 2]; 2]) -> Option<Split> {
        let cut = |length, width, turned| {
            Some(Split {
                columns: cut(units[0], ends[0], length)?,
                rows: cut(units[1], ends[1], width)?,
                turned,
            })
        };
        let choices = [
            cut(self.length, self.width, false),
            cut(self.width, self.length, true),
        ];
        // The first one if both need as many.
        choices.into_iter().flatten().min_by_key(Split::count)
    }

    /// The smallest bed that [`Self::split`] can use for a baseplate, or this one turned.
    pub fn smallest(units: BaseplateUnits, edging: Edging) -> Self {
        let least = |units, [before, after]: [f64; 2]| {
            GRID_PITCH
                + if units == 1 {
                    before + after
                } else {
                    before.max(after)
                }
        };
        Self {
            length: least(units.length, [edging.left, edging.right]),
            width: least(units.width, [edging.front, edging.back]),
        }
    }
}

/// The grid squares in each piece along one side, which goes this far past them at its
/// ends.
fn cut(units: u32, [before, after]: [f64; 2], most: f64) -> Option<Vec<u32>> {
    (1..=units as usize).find_map(|count| {
        let mut pieces = vec![1; count];
        let mut sizes = vec![GRID_PITCH; count];
        sizes[0] += before;
        sizes[count - 1] += after;
        // If the smallest piece has no space for another square, none has.
        for _ in count..units as usize {
            let smallest = (0..count).min_by(|&a, &b| sizes[a].total_cmp(&sizes[b]))?;
            pieces[smallest] += 1;
            sizes[smallest] += GRID_PITCH;
        }
        let fits = |&size: &f64| size <= most + TOLERANCE;
        sizes.iter().all(fits).then_some(pieces)
    })
}

impl Split {
    /// How many pieces there are.
    pub fn count(&self) -> usize {
        self.columns.len() * self.rows.len()
    }

    /// Outside length, width and height of all pieces of a part, including the gaps.
    /// `whole` is the size of the part.
    pub fn outside_size(&self, whole: [f64; 3]) -> [f64; 3] {
        let [length, width, height] = whole;
        let gaps = |pieces: &[u32]| (pieces.len() - 1) as f64 * GAP;
        [
            length + gaps(&self.columns),
            width + gaps(&self.rows),
            height,
        ]
    }
}

/// The pieces of a baseplate, row by row from the front left. They are where they
/// belong but for the gaps between them, not turned, and centred on the Z axis
/// together. Cut edges are flat with square corners, so that the pieces meet.
///
/// # Panics
///
/// Panics if the split is not for a baseplate of this size, or for the same reasons as
/// [`baseplate`](crate::baseplate).
pub fn split_baseplate(options: &BaseplateOptions, split: &Split) -> Vec<Mesh> {
    let sums = [&split.columns, &split.rows].map(|pieces| pieces.iter().sum::<u32>());
    assert_eq!(
        sums,
        [options.units.length, options.units.width],
        "the pieces must add up to the baseplate"
    );
    let [length, width, _] = split.outside_size(options.outside_size());
    let (last_column, last_row) = (split.columns.len() - 1, split.rows.len() - 1);
    let mut meshes = Vec::with_capacity(split.count());
    let mut front = -width / 2.0;
    for (row, &width) in split.rows.iter().enumerate() {
        let mut left = -length / 2.0;
        let mut deep = 0.0;
        for (column, &length) in split.columns.iter().enumerate() {
            let edging = options.edging;
            let outside = Outside {
                left: column == 0,
                right: column == last_column,
                front: row == 0,
                back: row == last_row,
            };
            let only = |is_outside, strip| if is_outside { strip } else { 0.0 };
            let piece = BaseplateOptions {
                units: BaseplateUnits { length, width },
                edging: Edging {
                    left: only(outside.left, edging.left),
                    right: only(outside.right, edging.right),
                    front: only(outside.front, edging.front),
                    back: only(outside.back, edging.back),
                },
                ..*options
            };
            let mut mesh = baseplate_piece(&piece, outside);
            let [size_x, size_y, _] = piece.outside_size();
            mesh.move_by([left + size_x / 2.0, front + size_y / 2.0]);
            meshes.push(mesh);
            left += size_x + GAP;
            deep = size_y;
        }
        front += deep + GAP;
    }
    meshes
}

/// The pieces of a hollow bin, a shadow box or the text on a bin, row by row from the
/// front left. They are where they belong but for the gaps between them, not turned, and
/// centred on the Z axis together. The cuts are flat and closed, and go straight through
/// whatever is in their way. A piece without any text is empty.
///
/// The split has to be for a bin of this size.
pub fn split_bin(mesh: &Mesh, split: &Split) -> Vec<Mesh> {
    let columns = strips(mesh, 0, &split.columns);
    let columns: Vec<_> = columns
        .iter()
        .map(|column| strips(column, 1, &split.rows))
        .collect();
    let from_middle = |i: usize, count: usize| (i as f64 - (count as f64 - 1.0) / 2.0) * GAP;
    let mut meshes = Vec::with_capacity(split.count());
    for row in 0..split.rows.len() {
        for (column, pieces) in columns.iter().enumerate() {
            let mut piece = pieces[row].clone();
            piece.move_by([
                from_middle(column, split.columns.len()),
                from_middle(row, split.rows.len()),
            ]);
            meshes.push(piece);
        }
    }
    meshes
}

/// Cuts a mesh along one axis, into strips of this many grid squares.
fn strips(mesh: &Mesh, axis: usize, squares: &[u32]) -> Vec<Mesh> {
    let mut at = -f64::from(squares.iter().sum::<u32>()) * GRID_PITCH / 2.0;
    let mut rest = mesh.clone();
    let mut strips = Vec::with_capacity(squares.len());
    for &count in &squares[..squares.len() - 1] {
        at += f64::from(count) * GRID_PITCH;
        let [strip, after] = cut_mesh(&rest, axis, at);
        strips.push(strip);
        rest = after;
    }
    strips.push(rest);
    strips
}

/// Which sides of a piece are on the outside of the baseplate, and not cut.
#[derive(Clone, Copy)]
pub(crate) struct Outside {
    pub left: bool,
    pub right: bool,
    pub front: bool,
    pub back: bool,
}

impl Outside {
    pub const ALL: Self = Self {
        left: true,
        right: true,
        front: true,
        back: true,
    };
}
