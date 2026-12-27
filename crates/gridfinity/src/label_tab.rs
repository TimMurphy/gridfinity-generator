use std::collections::HashSet;

use crate::Mesh;
use crate::flat::Flat;
use crate::grid::Grid;
use crate::surface::{Ring, Surface};
use crate::text::{Column, Contour, Font, Line};

/// How far a label tab sticks out from the inside of the wall.
pub const TAB_DEPTH: f64 = 15.85;
/// Slope of the underside, which lets it print without support.
const TAB_ANGLE_DEGREES: f64 = 36.0;

/// How far a recessed tab is below the rest of the bin. This leaves space for the
/// feet of a bin stacked on top, which go 0.35 mm below that, and for raised text.
pub const TAB_RECESS: f64 = 1.2;
/// Height of the front edge of the tab. Together with the recess, this reaches
/// the bottom of a stacking lip, where the wall is upright again.
pub const TAB_EDGE: f64 = 1.4;

/// The most that text can stand out from the tab or go into it. On a recessed
/// tab, raised text ends below the feet of a bin stacked on top if there is a
/// stacking lip, and level with the top of the bin if not.
pub fn deepest_text(position: TabPosition, style: TextStyle, stacking_lip: bool) -> f64 {
    match (style, position) {
        (TextStyle::Raised, TabPosition::Recessed) if stacking_lip => 0.8,
        (TextStyle::Raised, TabPosition::TopAligned | TabPosition::BottomAligned) => 1.0,
        _ => TAB_RECESS,
    }
}

/// The least, which is one thin layer.
pub const SHALLOWEST_TEXT: f64 = 0.1;

/// Space to leave round the text, across and along the tab.
const MARGIN_ACROSS: f64 = 1.0;
const MARGIN_ALONG: f64 = 1.5;

/// A side of a bin. The front is towards negative Y and the left is towards
/// negative X.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Back,
    Front,
    Left,
    Right,
}

impl Side {
    pub const ALL: [Self; 4] = [Self::Back, Self::Front, Self::Left, Self::Right];

    /// Turns a part so that this side is at the back. The turns are exact, so
    /// points still match after turning them back.
    fn to_back(self, [x, y]: [f64; 2]) -> [f64; 2] {
        match self {
            Self::Back => [x, y],
            Self::Front => [-x, -y],
            Self::Left => [y, -x],
            Self::Right => [-y, x],
        }
    }

    fn turn_back(self, [x, y]: [f64; 2]) -> [f64; 2] {
        match self {
            Self::Back => [x, y],
            Self::Front => [-x, -y],
            Self::Left => [-y, x],
            Self::Right => [y, -x],
        }
    }
}

/// How high up a tab is. The top of the bin includes any stacking lip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabPosition {
    /// Below the top of the bin by [`TAB_RECESS`], not counting a stacking lip,
    /// so that another bin can stack on top.
    Recessed,
    /// The top of the tab is level with the top of the bin.
    TopAligned,
    /// The bottom of the tab's front edge is level with the top of the bin, so
    /// the tab stands above it.
    BottomAligned,
}

impl TabPosition {
    pub const ALL: [Self; 3] = [Self::Recessed, Self::TopAligned, Self::BottomAligned];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    /// Stands out from the tab.
    Raised,
    /// Goes into the tab.
    Engraved,
}

/// A shelf along the top of one side of a bin.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelTab {
    pub side: Side,
    pub position: TabPosition,
    pub text: Option<TabText>,
}

/// Text in the middle of a tab, the right way up for someone at the front of the
/// bin. At the back and front it is one line. On the left and right it is a
/// column of upright letters, read from the back to the front.
#[derive(Debug, Clone, PartialEq)]
pub struct TabText {
    pub text: String,
    pub font: Font,
    /// Height of capital letters. Text that does not fit is made smaller.
    pub size: f64,
    pub underlined: bool,
    pub style: TextStyle,
    /// How far raised text stands out, or how deep engraved text goes. It is kept
    /// between [`SHALLOWEST_TEXT`] and [`deepest_text`].
    pub depth: f64,
}

/// How a text came out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextFit {
    /// Height of capital letters, or `None` if there is nothing to print.
    pub size: Option<f64>,
    /// Characters that the font does not have, which are left out.
    pub missing: Vec<char>,
}

/// What to do with text when making the surface of the bin.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Relief {
    /// Leave the tab flat under raised text, which is a part of its own.
    Separate,
    /// Make raised text part of the bin.
    Joined,
}

type Point = [f64; 3];

/// A bin with a tab, seen with the tab at the back.
pub(crate) struct Tab<'a> {
    options: &'a LabelTab,
    grid: Grid,
    /// Heights and corner radii of the bin, up the outside and down the inside
    /// to the floor.
    profile: Vec<(f64, f64)>,
    /// The place in the profile where the tab takes over from the wall.
    start: usize,
    /// The place in the profile of the top of the bin. If that is flat, it is
    /// the inner edge.
    highest: usize,
    /// The outline at `start`, with extra points where the tab begins. The top
    /// of the tab is the part behind those.
    top: Vec<[f64; 2]>,
    /// Y of the front edge of the tab.
    front: f64,
    top_z: f64,
    /// How far the text stands out or goes in.
    text_depth: f64,
}

impl<'a> Tab<'a> {
    /// `rim` is the height that `TAB_RECESS` is measured from. The profile starts
    /// at the bottom of the outside wall and ends at the floor.
    pub fn new(
        options: &'a LabelTab,
        grid: Grid,
        rim: f64,
        stacking_lip: bool,
        mut profile: Vec<(f64, f64)>,
    ) -> Self {
        let top_of_bin = profile.iter().map(|p| p.0).fold(f64::MIN, f64::max);
        let highest = profile.iter().rposition(|p| p.0 == top_of_bin);
        let highest = highest.expect("a profile has points");
        let (_, inside_radius) = profile[profile.len() - 1];
        let (start, top_z) = match options.position {
            TabPosition::Recessed => {
                let top_z = rim - TAB_RECESS;
                let found = profile.iter().position(|p| (p.0 - top_z).abs() < 1e-9);
                let start = found.unwrap_or_else(|| {
                    // Without a lip, the inside is one upright wall.
                    profile.insert(highest + 1, (top_z, inside_radius));
                    highest + 1
                });
                (start, top_z)
            }
            TabPosition::TopAligned => (highest, top_of_bin),
            // From the top of the outside wall.
            TabPosition::BottomAligned => (1, top_of_bin + TAB_EDGE),
        };

        let outline = |radius| outline(options.side, grid, radius);
        let back = outline(inside_radius)
            .iter()
            .map(|p| p[1])
            .fold(f64::MIN, f64::max);
        let front = back - TAB_DEPTH;
        let text_depth = options.text.as_ref().map_or(0.0, |text| {
            let deepest = deepest_text(options.position, text.style, stacking_lip);
            text.depth.clamp(SHALLOWEST_TEXT, deepest)
        });
        Self {
            options,
            grid,
            top: cut(&outline(profile[start].1), front),
            profile,
            start,
            highest,
            front,
            top_z,
            text_depth,
        }
    }

    /// How far the tab and its text go above the rest of the bin.
    pub fn height_above_bin(&self) -> f64 {
        if self.options.position == TabPosition::Recessed {
            return 0.0;
        }
        let is_raised = self.style() == Some(TextStyle::Raised) && self.fit().size.is_some();
        let text = if is_raised { self.text_depth } else { 0.0 };
        self.top_z - self.profile[self.highest].0 + text
    }

    fn at(&self, point: [f64; 2], z: f64) -> Point {
        let [x, y] = self.options.side.turn_back(point);
        [x, y, z]
    }

    /// Adds the bin from the bottom of the outside wall up, over the rim and down
    /// to the floor, with the tab.
    pub fn add(&self, surface: &mut Surface, relief: Relief) {
        let rings: Vec<_> = self.profile[..self.start]
            .iter()
            .map(|&(z, radius)| self.grid.outer_ring(surface, z, radius))
            .collect();
        for pair in rings.windows(2) {
            surface.join(&pair[0], &pair[1]);
        }
        let start_z = self.profile[self.start].0;
        let start = surface.ring(self.top.iter().map(|&p| self.at(p, start_z)));
        join_with_extra(surface, &rings[rings.len() - 1], &start, |i| {
            self.top[i][1] == self.front
        });

        // The rest of the bin, less what the tab covers. That leaves open edges
        // round the front of the tab and round its underside.
        let mut open = HashSet::new();
        for triangle in self.uncovered() {
            let corners = surface.ring(triangle.map(|[x, y, z]| self.at([x, y], z)));
            surface.face(&corners);
            for (i, next) in pairs(3) {
                let (from, to) = (corners[i], corners[next]);
                if from != to && !open.remove(&[to, from]) {
                    open.insert([from, to]);
                }
            }
        }
        let on_start: HashSet<_> = start.iter().copied().collect();
        open.retain(|edge| !edge.iter().all(|point| on_start.contains(point)));
        // In a fixed order, so that the same bin always gives the same file.
        let mut open: Vec<_> = open.into_iter().collect();
        open.sort_unstable();

        let seen = |surface: &Surface, id: u32| {
            let [x, y, z] = surface.position(id);
            let [x, y] = self.options.side.to_back([x, y]);
            [x, y, z]
        };
        let is_front = |id: u32| seen(surface, id)[1] == self.front;
        let (mut front, mut under): (Vec<_>, Vec<_>) = open
            .into_iter()
            .partition(|edge| edge.iter().all(|&id| is_front(id)));

        // The two ends of the front edge, at the bottom and at the top.
        let ends = |mut ids: Vec<u32>| {
            ids.sort_by(|&a, &b| seen(surface, a)[0].total_cmp(&seen(surface, b)[0]));
            [ids[0], ids[ids.len() - 1]]
        };
        let bottom = ends(
            under
                .iter()
                .flatten()
                .copied()
                .filter(|&id| is_front(id))
                .collect(),
        );
        let start_ends = ends(start.iter().copied().filter(|&id| is_front(id)).collect());
        under.push(bottom);
        front.push(bottom);

        // A tab above the rim carries the outside wall up with it.
        let top = surface.ring(self.top.iter().map(|&p| self.at(p, self.top_z)));
        if self.top_z > start_z {
            for (i, next) in pairs(top.len()) {
                if self.top[i][1] >= self.front && self.top[next][1] >= self.front {
                    surface.face(&[start[i], start[next], top[next], top[i]]);
                }
            }
        }
        let top_ends = start_ends.map(|id| {
            let place = start.iter().position(|&other| other == id);
            top[place.expect("the ends are in the ring")]
        });
        front.push(top_ends);
        front.extend([0, 1].map(|i| [start_ends[i], top_ends[i]]));

        self.fill(surface, &front, |[x, _, z]| [x, z], false);
        self.fill(surface, &under, |[x, y, _]| [x, y], true);
        self.add_top(surface, relief);
    }

    /// Fills the flat area inside some edges, which `flatten` turns into a plane.
    fn fill(
        &self,
        surface: &mut Surface,
        edges: &[[u32; 2]],
        flatten: impl Fn(Point) -> [f64; 2],
        reverse: bool,
    ) {
        let mut ids: Vec<_> = edges.iter().flatten().copied().collect();
        ids.sort_unstable();
        ids.dedup();
        let points: Vec<_> = ids
            .iter()
            .map(|&id| {
                let [x, y, z] = surface.position(id);
                let [x, y] = self.options.side.to_back([x, y]);
                flatten([x, y, z])
            })
            .collect();
        let edges = edges.iter().filter(|[from, to]| from != to);
        let edges: Vec<_> = edges
            .map(|edge| edge.map(|id| ids.partition_point(|&other| other < id)))
            .collect();
        for mut corners in Flat::new(&points, &edges, &[]).outside {
            if reverse {
                corners.reverse();
            }
            surface.face(&corners.map(|i| ids[i]));
        }
    }

    /// The surface from where the tab takes over down to the floor, without the
    /// parts that the tab covers.
    fn uncovered(&self) -> Vec<[Point; 3]> {
        let outline = |radius| outline(self.options.side, self.grid, radius);
        let slope = TAB_ANGLE_DEGREES.to_radians().tan();
        // Below this, there is space under the tab. In front of the tab, it goes
        // on level so that edges are cut the same way on both sides.
        let under = |[_, y, _]: Point| self.top_z - TAB_EDGE - (y - self.front).max(0.0) * slope;

        let mut kept = Vec::new();
        let mut keep = |triangles: Vec<[Point; 3]>, over_rim: bool| {
            let pieces = split(
                triangles,
                |point| point[1] - self.front,
                |point| {
                    point[1] = self.front;
                },
            );
            let pieces = split(pieces, |point| point[2] - under(*point), |_| {});
            kept.extend(pieces.into_iter().filter(|corners| {
                let centre = [0, 1, 2].map(|i| corners.iter().map(|c| c[i]).sum::<f64>() / 3.0);
                centre[1] < self.front || (!over_rim && centre[2] < under(centre))
            }));
        };

        let points = |(z, radius): (f64, f64)| -> Vec<Point> {
            outline(radius)
                .into_iter()
                .map(|[x, y]| [x, y, z])
                .collect()
        };
        for i in self.start..self.profile.len() - 1 {
            let [from, to] = [i, i + 1].map(|i| points(self.profile[i]));
            let triangles = pairs(from.len()).flat_map(|(i, next)| {
                [[from[i], from[next], to[next]], [from[i], to[next], to[i]]]
            });
            keep(triangles.collect(), i < self.highest);
        }
        let floor = self.profile[self.profile.len() - 1];
        let edge = points(floor);
        let triangles =
            pairs(edge.len()).map(|(i, next)| [[0.0, 0.0, floor.0], edge[i], edge[next]]);
        keep(triangles.collect(), false);
        kept
    }

    /// Adds the top of the tab, with any text that belongs to it.
    fn add_top(&self, surface: &mut Surface, relief: Relief) {
        let flat = self.flat_top();
        let text_z = match (self.style(), relief) {
            (Some(TextStyle::Engraved), _) => self.top_z - self.text_depth,
            (Some(TextStyle::Raised), Relief::Joined) => self.top_z + self.text_depth,
            _ => self.top_z,
        };
        let [tab, text] =
            [self.top_z, text_z].map(|z| surface.ring(flat.points.iter().map(|&p| self.at(p, z))));
        for [a, b, c] in flat.outside {
            surface.face(&[tab[a], tab[b], tab[c]]);
        }
        for [a, b, c] in flat.inside {
            surface.face(&[text[a], text[b], text[c]]);
        }
        if text_z != self.top_z {
            for [a, b] in flat.edges {
                surface.face(&[tab[a], tab[b], text[b], text[a]]);
            }
        }
    }

    /// The text as a solid of its own. It stands on the tab if it is raised, and
    /// fills the hole level with the tab if it is engraved.
    pub fn text(&self) -> Option<Mesh> {
        let bottom_z = match self.style()? {
            TextStyle::Raised => self.top_z,
            TextStyle::Engraved => self.top_z - self.text_depth,
        };
        let flat = self.flat_top();
        if flat.inside.is_empty() {
            return None;
        }
        let mut surface = Surface::default();
        // Only the points of the text, so that the solid has no others.
        let mut face = |corners: &[(usize, f64)]| {
            let ring: Ring = corners
                .iter()
                .flat_map(|&(i, z)| surface.ring([self.at(flat.points[i], z)]))
                .collect();
            surface.face(&ring);
        };
        let top_z = bottom_z + self.text_depth;
        for &[a, b, c] in &flat.inside {
            face(&[(a, top_z), (b, top_z), (c, top_z)]);
            face(&[(c, bottom_z), (b, bottom_z), (a, bottom_z)]);
        }
        for &[a, b] in &flat.edges {
            face(&[(a, bottom_z), (b, bottom_z), (b, top_z), (a, top_z)]);
        }
        Some(surface.into_mesh())
    }

    fn style(&self) -> Option<TextStyle> {
        self.options.text.as_ref().map(|text| text.style)
    }

    fn flat_top(&self) -> Flat {
        let is_on_tab = |p: &&[f64; 2]| p[1] >= self.front;
        let outline: Vec<_> = self.top.iter().filter(is_on_tab).copied().collect();
        let edges: Vec<_> = pairs(outline.len()).map(Into::into).collect();
        Flat::new(&outline, &edges, &self.layout().1)
    }

    pub fn fit(&self) -> TextFit {
        self.layout().0
    }

    /// Centres the text on the tab, making it smaller if it does not fit.
    fn layout(&self) -> (TextFit, Vec<Contour>) {
        let Some(TabText {
            text,
            font,
            size,
            underlined,
            ..
        }) = &self.options.text
        else {
            return Default::default();
        };
        let widest = self.top.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
        let back = self.top.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        let half_length = widest - MARGIN_ALONG;
        let half_depth = (back - self.front) / 2.0 - MARGIN_ACROSS;
        // The middle of the tab, before turning it to the back.
        let side = self.options.side;
        let middle = side.turn_back([0.0, (self.front + back) / 2.0]);

        let mut fit = TextFit::default();
        let (letters, largest) = match side {
            Side::Back | Side::Front => {
                let line = Line::new(text, font, *underlined);
                fit.missing.clone_from(&line.missing);
                let Some([[left, bottom], [right, top]]) = line.bounds() else {
                    return (fit, Vec::new());
                };
                // Centred on the capitals, so that labels line up whatever they
                // say.
                let above = (top - 0.5).max(0.5 - bottom);
                let largest = (2.0 * half_length / (right - left)).min(half_depth / above);
                (vec![(line, [-(left + right) / 2.0, -0.5])], largest)
            }
            Side::Left | Side::Right => {
                let column = Column::new(text, font, *underlined);
                let largest =
                    (2.0 * half_length / column.height).min(2.0 * half_depth / column.width);
                fit.missing = column.missing;
                (column.letters, largest)
            }
        };
        let size = size.min(largest);
        if letters.is_empty() || !(size.is_finite() && size > 0.0) {
            return (fit, Vec::new());
        }
        let mut contours = Vec::new();
        for (line, [x, y]) in letters {
            contours.extend(line.place(size, [middle[0] + x * size, middle[1] + y * size]));
        }
        for point in contours.iter_mut().flatten() {
            *point = side.to_back(*point);
        }
        if !contours.is_empty() {
            fit.size = Some(size);
        }
        (fit, contours)
    }
}

fn pairs(count: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..count).map(move |i| (i, (i + 1) % count))
}

/// The outline of a bin, turned so that `side` is at the back.
fn outline(side: Side, grid: Grid, radius: f64) -> Vec<[f64; 2]> {
    let points = grid.outer_points(radius).into_iter();
    points.map(|point| side.to_back(point)).collect()
}

/// Where the line between two points crosses a plane, given how far each is from
/// it. The order of the points makes no difference, not even to the rounding.
fn crossing<const N: usize>(a: ([f64; N], f64), b: ([f64; N], f64)) -> [f64; N] {
    let ((a, from), (b, to)) = if a.0 < b.0 { (a, b) } else { (b, a) };
    let t = from / (from - to);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Cuts triangles where they cross a plane, so that each piece is on one side.
/// `distance` is from the plane, and `settle` tidies up points on the cut.
fn split(
    triangles: Vec<[Point; 3]>,
    distance: impl Fn(&Point) -> f64,
    settle: impl Fn(&mut Point),
) -> Vec<[Point; 3]> {
    let mut pieces = Vec::with_capacity(triangles.len());
    for corners in triangles {
        let distances = corners.map(|corner| {
            let distance = distance(&corner);
            // Points on the plane can be slightly off because of rounding.
            if distance.abs() < 1e-9 { 0.0 } else { distance }
        });
        for sign in [1.0, -1.0] {
            let mut piece = Vec::with_capacity(4);
            for (i, next) in pairs(3) {
                let (from, to) = (distances[i] * sign, distances[next] * sign);
                if from >= 0.0 {
                    piece.push(corners[i]);
                }
                if from * to < 0.0 {
                    let mut point =
                        crossing((corners[i], distances[i]), (corners[next], distances[next]));
                    settle(&mut point);
                    piece.push(point);
                }
            }
            // A triangle that only touches the plane is all on the other side.
            if distances.iter().any(|d| d * sign > 0.0) {
                pieces.extend((2..piece.len()).map(|i| [piece[0], piece[i - 1], piece[i]]));
            } else if sign > 0.0 && distances == [0.0; 3] {
                pieces.push(corners);
            }
        }
    }
    pieces
}

/// Adds points where an outline crosses a line of constant Y.
fn cut(outline: &[[f64; 2]], y: f64) -> Vec<[f64; 2]> {
    let mut points = Vec::with_capacity(outline.len() + 2);
    for (i, next) in pairs(outline.len()) {
        let (from, to) = (outline[i], outline[next]);
        points.push(from);
        if (from[1] < y && y < to[1]) || (to[1] < y && y < from[1]) {
            let [x, _] = crossing((from, from[1] - y), (to, to[1] - y));
            points.push([x, y]);
        }
    }
    points
}

/// Joins rings like [`Surface::join`], where `to` has extra points.
fn join_with_extra(
    surface: &mut Surface,
    from: &[u32],
    to: &[u32],
    is_extra: impl Fn(usize) -> bool,
) {
    let starts: Vec<_> = (0..to.len()).filter(|&i| !is_extra(i)).collect();
    assert_eq!(from.len(), starts.len(), "joined rings must match");
    for (i, next) in pairs(from.len()) {
        let mut face = vec![from[i], from[next], to[starts[next]]];
        let mut at = starts[next];
        while at != starts[i] {
            at = (at + to.len() - 1) % to.len();
            face.push(to[at]);
        }
        surface.face(&face);
    }
}
