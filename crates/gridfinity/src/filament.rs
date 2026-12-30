use crate::Mesh;

/// How deep slicers usually print solid plastic under every surface, in millimetres:
/// two lines along the sides, and four or five layers at the top and bottom.
const SHELL: f64 = 1.0;
/// Points to try. This many give the shell to within about 1%.
const SAMPLES: usize = 40_000;
/// The most triangles in a box that is not divided any further.
const FEWEST: usize = 8;

type Point = [f64; 3];

/// Roughly how a slicer fills a solid, in cubic millimetres.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Filling {
    /// Always solid, as it is near a surface.
    pub shell: f64,
    /// The rest, which is only partly filled.
    pub inside: f64,
}

impl Filling {
    /// Estimates how a closed mesh is filled.
    pub fn new(mesh: &Mesh) -> Self {
        let triangles: Vec<_> = mesh
            .triangles
            .iter()
            .map(|corners| corners.map(|i| mesh.vertices[i as usize]))
            .collect();
        let volume = triangles.iter().map(|[a, b, c]| dot(*a, cross(*b, *c)));
        let volume = volume.sum::<f64>() / 6.0;
        let shell = shell(triangles).min(volume);
        Self {
            shell,
            inside: volume - shell,
        }
    }

    /// The volume of filament, with the inside filled this much from 0 to 1.
    pub fn volume(self, infill: f64) -> f64 {
        self.shell + self.inside * infill
    }
}

/// The volume of everything less than [`SHELL`] below the surface.
///
/// Surface area times depth would count the inside of thin walls and sharp edges more
/// than once. So this takes points at random depths under the surface, and only counts
/// those that are not nearer to another part of it.
fn shell(triangles: Vec<[Point; 3]>) -> f64 {
    let normals = triangles
        .iter()
        .map(|[a, b, c]| cross(sub(*b, *a), sub(*c, *a)));
    // Twice the area of each triangle.
    let normals: Vec<_> = normals.map(|n| (n, dot(n, n).sqrt())).collect();
    let total: f64 = normals.iter().map(|(_, area)| area).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let step = total / SAMPLES as f64;
    let mut points = Vec::with_capacity(SAMPLES);
    let mut passed = 0.0;
    for ([a, b, c], (normal, area)) in triangles.iter().zip(normals) {
        passed += area;
        // Large triangles get many points, and most small ones none.
        while (points.len() as f64 + 0.5) * step < passed {
            let [mut u, mut v, depth] = spread(points.len());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let depth = depth * SHELL;
            let point = std::array::from_fn(|i| {
                a[i] + u * (b[i] - a[i]) + v * (c[i] - a[i]) - depth * normal[i] / area
            });
            points.push((point, depth));
        }
    }
    let surface = Boxes::new(triangles);
    // Its own triangle is exactly this far away, but for rounding.
    let counts = |&&(point, depth): &&(Point, f64)| !surface.is_within(point, depth - 1e-6);
    let share = points.iter().filter(counts).count() as f64 / points.len() as f64;
    share * SHELL * total / 2.0
}

/// Numbers from 0 to 1 that are spread evenly, and always the same, so that a part
/// always weighs the same.
fn spread(index: usize) -> [f64; 3] {
    // Powers of the solution of x⁴ = x + 1, as in the R3 sequence.
    const STEP: f64 = 0.819_172_513_396_164_4;
    [STEP, STEP * STEP, STEP * STEP * STEP].map(|step| (0.5 + index as f64 * step).fract())
}

/// Triangles in boxes within boxes, for finding those near a point.
struct Boxes {
    triangles: Vec<[Point; 3]>,
    root: Node,
}

struct Node {
    min: Point,
    max: Point,
    content: Content,
}

enum Content {
    Triangles(std::ops::Range<usize>),
    Halves(Box<[Node; 2]>),
}

impl Boxes {
    fn new(mut triangles: Vec<[Point; 3]>) -> Self {
        let root = Node::new(&mut triangles, 0);
        Self { triangles, root }
    }

    /// Whether any triangle is nearer to a point than this.
    fn is_within(&self, point: Point, distance: f64) -> bool {
        distance > 0.0
            && self
                .root
                .is_within(&self.triangles, point, distance * distance)
    }
}

impl Node {
    /// Sorts the triangles into boxes. `start` is where they are in the whole list.
    fn new(triangles: &mut [[Point; 3]], start: usize) -> Self {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for corner in triangles.iter().flatten() {
            for i in 0..3 {
                min[i] = min[i].min(corner[i]);
                max[i] = max[i].max(corner[i]);
            }
        }
        let content = if triangles.len() <= FEWEST {
            Content::Triangles(start..start + triangles.len())
        } else {
            let size = sub(max, min);
            let longest = (0..3).max_by(|&a, &b| size[a].total_cmp(&size[b]));
            let axis = longest.unwrap_or(0);
            let middle = triangles.len() / 2;
            let place = |[a, b, c]: &[Point; 3]| a[axis] + b[axis] + c[axis];
            triangles.select_nth_unstable_by(middle, |a, b| place(a).total_cmp(&place(b)));
            let (low, high) = triangles.split_at_mut(middle);
            Content::Halves(Box::new([
                Self::new(low, start),
                Self::new(high, start + middle),
            ]))
        };
        Self { min, max, content }
    }

    fn is_within(&self, triangles: &[[Point; 3]], point: Point, squared: f64) -> bool {
        let beside: Point =
            std::array::from_fn(|i| point[i] - point[i].clamp(self.min[i], self.max[i]));
        if dot(beside, beside) >= squared {
            return false;
        }
        match &self.content {
            Content::Triangles(range) => triangles[range.clone()]
                .iter()
                .any(|triangle| squared_distance(point, triangle) < squared),
            Content::Halves(halves) => halves
                .iter()
                .any(|half| half.is_within(triangles, point, squared)),
        }
    }
}

/// The square of the distance from a point to the nearest part of a triangle.
fn squared_distance(point: Point, corners: &[Point; 3]) -> f64 {
    let [a, b, c] = *corners;
    let normal = cross(sub(b, a), sub(c, a));
    let mut nearest = f64::INFINITY;
    let mut is_over = true;
    for (from, to) in [(a, b), (b, c), (c, a)] {
        let (edge, offset) = (sub(to, from), sub(point, from));
        is_over &= dot(cross(edge, offset), normal) >= 0.0;
        let along = (dot(offset, edge) / dot(edge, edge)).clamp(0.0, 1.0);
        let beside: Point = std::array::from_fn(|i| offset[i] - along * edge[i]);
        nearest = nearest.min(dot(beside, beside));
    }
    if is_over {
        let height = dot(sub(point, a), normal);
        nearest = nearest.min(height * height / dot(normal, normal));
    }
    nearest
}

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
