use crate::Mesh;
use crate::flat::Flat;
use crate::surface::{Ring, Surface};
use crate::text::{Column, Contour, Font, Line};
use crate::walls::{Point, Walls, cut, pairs};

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
    pub(crate) fn to_back(self, [x, y]: [f64; 2]) -> [f64; 2] {
        match self {
            Self::Back => [x, y],
            Self::Front => [-x, -y],
            Self::Left => [y, -x],
            Self::Right => [-y, x],
        }
    }

    pub(crate) fn turn_back(self, [x, y]: [f64; 2]) -> [f64; 2] {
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

/// A tab on the walls of a bin.
pub(crate) struct Tab<'a> {
    options: &'a LabelTab,
    /// Turned so that the tab is at the back. They start where the tab takes
    /// over from the wall.
    pub walls: Walls,
    /// The outline at the start of the walls, with extra points where the tab
    /// begins. The top of the tab is the part behind those.
    top: Vec<[f64; 2]>,
    /// Y of the front edge of the tab.
    pub front: f64,
    top_z: f64,
    /// How far the text stands out or goes in.
    text_depth: f64,
}

impl<'a> Tab<'a> {
    /// `rim` is the height that `TAB_RECESS` is measured from.
    pub fn new(options: &'a LabelTab, mut walls: Walls, rim: f64, stacking_lip: bool) -> Self {
        let top_of_bin = walls.profile[walls.highest].0;
        let top_z = match options.position {
            TabPosition::Recessed => {
                let top_z = rim - TAB_RECESS;
                let found = walls.profile.iter();
                let found = found.clone().position(|p| (p.0 - top_z).abs() < 1e-9);
                walls.start = found.unwrap_or_else(|| {
                    // Without a lip, the inside is one upright wall.
                    let place = walls.highest + 1;
                    walls.profile.insert(place, (top_z, walls.inside_radius()));
                    place
                });
                top_z
            }
            TabPosition::TopAligned => {
                walls.start = walls.highest;
                top_of_bin
            }
            TabPosition::BottomAligned => {
                // From the top of the outside wall.
                walls.start = 1;
                top_of_bin + TAB_EDGE
            }
        };

        let front = walls.back() - TAB_DEPTH;
        let text_depth = options.text.as_ref().map_or(0.0, |text| {
            let deepest = deepest_text(options.position, text.style, stacking_lip);
            text.depth.clamp(SHALLOWEST_TEXT, deepest)
        });
        let mut top = walls.outline(walls.profile[walls.start].1);
        cut(&mut top, front);
        Self {
            options,
            walls,
            top,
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
        self.top_z - self.walls.profile[self.walls.highest].0 + text
    }

    fn at(&self, point: [f64; 2], z: f64) -> Point {
        self.walls.at(point, z)
    }

    /// Below this, there is space under the tab. In front of the tab, it goes on
    /// level so that edges are cut the same way on both sides.
    pub fn under(&self, y: f64) -> f64 {
        let slope = TAB_ANGLE_DEGREES.to_radians().tan();
        self.top_z - TAB_EDGE - (y - self.front).max(0.0) * slope
    }

    /// Adds the tab to walls that end at `open` edges round its front and its
    /// underside. `start` is the ring that the walls start from.
    pub fn add(&self, surface: &mut Surface, start: &[u32], open: Vec<[u32; 2]>, relief: Relief) {
        let walls = &self.walls;
        let is_front = |id: u32| walls.seen(surface, id)[1] == self.front;
        let (mut front, mut under): (Vec<_>, Vec<_>) = open
            .into_iter()
            .partition(|edge| edge.iter().all(|&id| is_front(id)));

        // The two ends of the front edge, at the bottom and at the top.
        let on_front = under.iter().flatten().copied().filter(|&id| is_front(id));
        let bottom = walls.ends(surface, on_front);
        let top_edge = start.iter().copied().filter(|&id| is_front(id));
        let start_ends = walls.ends(surface, top_edge);
        under.push(bottom);
        front.push(bottom);

        // A tab above the rim carries the outside wall up with it.
        let is_behind = |id: u32| walls.seen(surface, id)[1] >= self.front;
        let sides: Vec<_> = pairs(start.len())
            .map(|(i, next)| [start[i], start[next]])
            .filter(|side| side.iter().all(|&id| is_behind(id)))
            .collect();
        let raise = |surface: &mut Surface, id: u32| {
            let [x, y, _] = surface.position(id);
            surface.ring([[x, y, self.top_z]])[0]
        };
        if self.top_z > walls.profile[walls.start].0 {
            for [from, to] in sides {
                let above = [to, from].map(|id| raise(surface, id));
                surface.face(&[from, to, above[0], above[1]]);
            }
        }
        let top_ends = start_ends.map(|id| raise(surface, id));
        front.push(top_ends);
        front.extend([0, 1].map(|i| [start_ends[i], top_ends[i]]));

        walls.fill(surface, &front, |[x, _, z]| [x, z], false);
        walls.fill(surface, &under, |[x, y, _]| [x, y], true);
        self.add_top(surface, relief);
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
