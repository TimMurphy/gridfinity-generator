//! Turns a photo of items on paper into shapes.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use eframe::egui;
use gridfinity::{Corners, Paper, Photo, Shape};
use image::{DynamicImage, ImageDecoder, ImageReader};

use crate::preview::RepaintOnDrop;
use crate::widgets::{choices, main_button};

/// Photos are made smaller than this on their longer side. That still gives
/// several pixels for each millimetre of paper, and fits any graphics driver.
const MAX_SIZE: u32 = 2048;

/// A photo, and the corners of its paper if they were found.
pub struct Loaded {
    pub photo: Photo,
    pub corners: Option<Corners>,
}

/// Reads a photo the right way up. Returns a message to show the user if it
/// cannot be read.
pub fn load(path: &Path) -> Result<Loaded, String> {
    // Windows says that access to a folder is denied, and a pipe could wait for ever.
    if path.metadata().is_ok_and(|file| !file.is_file()) {
        return Err(format!(
            "{} is not a file. Photos can be JPEG, PNG or WebP.",
            path.display()
        ));
    }
    let read = || -> image::ImageResult<DynamicImage> {
        let reader = ImageReader::open(path)?.with_guessed_format()?;
        let mut decoder = reader.into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut image = DynamicImage::from_decoder(decoder)?;
        if image.width().max(image.height()) > MAX_SIZE {
            image = image.thumbnail(MAX_SIZE, MAX_SIZE);
        }
        image.apply_orientation(orientation);
        Ok(image)
    };
    let image = read().map_err(|error| {
        format!(
            "Could not read {}: {error}. Photos can be JPEG, PNG or WebP.",
            path.display()
        )
    })?;
    let image = image.into_rgb8();
    let (width, height) = image.dimensions();
    let pixels = image.pixels().map(|pixel| pixel.0).collect();
    let photo = Photo::new(width as usize, height as usize, pixels)
        .ok_or_else(|| format!("{} is empty.", path.display()))?;
    let corners = photo.find_paper();
    Ok(Loaded { photo, corners })
}

/// What the shapes depend on, apart from the photo.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Settings {
    corners: Corners,
    paper: Paper,
    /// From 0 to 100.
    sensitivity: f64,
}

/// What was found on the paper.
struct Found {
    shapes: Vec<Shape>,
    /// The paper on its own, straight and seen from right above.
    aligned: Arc<Photo>,
}

/// `None` if the corners do not go round a sheet of paper.
type Search = Option<Found>;

/// What the user did with a photo.
pub enum Choice {
    Cancel,
    Add(Vec<Shape>),
}

/// The screen for checking what was found in a photo.
pub struct PhotoImport {
    photo: Arc<Photo>,
    texture: Option<egui::TextureHandle>,
    aligned_texture: Option<egui::TextureHandle>,
    /// Shows the paper straight instead of the whole photo. Set if the paper was
    /// found, as its corners do not have to be moved then.
    align: bool,
    /// The corners that were found, or that the user has dragged.
    placed: [bool; 4],
    pub settings: PhotoSettings,
    corners: Corners,
    dragging: Option<usize>,
    /// The last shapes found.
    found: Option<(Settings, Search)>,
    /// Outlines of items that were clicked, and whether to leave them out. Later
    /// ones count over earlier ones.
    left_out: Vec<(Vec<[f64; 2]>, bool)>,
    tracing: Option<(Settings, Receiver<Search>)>,
}

/// The values that the sensitivity can have, in percent.
pub const SENSITIVITIES: std::ops::RangeInclusive<f64> = 0.0..=100.0;
/// The papers to choose from, with their names.
pub const PAPERS: [(Paper, &str, &str); 2] = [(Paper::A4, "A4", ""), (Paper::Letter, "Letter", "")];

/// Choices to keep for the next photo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhotoSettings {
    pub paper: Paper,
    pub sensitivity: f64,
}

impl Default for PhotoSettings {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            sensitivity: 50.0,
        }
    }
}

impl PhotoImport {
    pub fn new(loaded: Loaded, settings: PhotoSettings) -> Self {
        let Loaded { photo, corners } = loaded;
        let (x, y) = (photo.width() as f64, photo.height() as f64);
        // Somewhere to start dragging from.
        let inside = [[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]];
        Self {
            photo: Arc::new(photo),
            texture: None,
            aligned_texture: None,
            align: corners.is_some(),
            placed: [corners.is_some(); 4],
            settings,
            corners: corners.unwrap_or(inside.map(|[u, v]| [u * x, v * y])),
            dragging: None,
            found: None,
            left_out: Vec::new(),
            tracing: None,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<Choice> {
        let mut choice = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("Paper");
            choices(ui, &mut self.settings.paper, &PAPERS);
            let label = ui.label("Sensitivity");
            let number = egui::DragValue::new(&mut self.settings.sensitivity)
                .range(SENSITIVITIES)
                .max_decimals(0)
                .suffix("%");
            ui.add(number).labelled_by(label.id).on_hover_text(
                "Higher finds paler items, and lower leaves out more of the shadows",
            );
        });
        self.update(ui.ctx());

        let settings = self.wanted();
        let current = self.found.as_ref().filter(|(found, _)| *found == settings);
        let found = self.found.as_ref().and_then(|(_, found)| found.as_ref());
        let shapes = found.map(|found| found.shapes.as_slice());
        let chosen: Vec<&Shape> = shapes
            .unwrap_or_default()
            .iter()
            .filter(|shape| !self.is_left_out(shape))
            .collect();
        let is_placed = self.placed == [true; 4];
        let warning = if !is_placed {
            Some("Could not find the paper. Drag the circles to its corners.")
        } else if matches!(current, Some((_, None))) {
            Some("The circles have to go round the paper.")
        } else if chosen.iter().any(|shape| shape.cut_off) {
            Some("An item reaches the edge of the paper, so part of it may be missing.")
        } else {
            None
        };
        let count = chosen.len();
        let status = match (current, count) {
            (None, _) => "Looking for items…".to_owned(),
            (_, 0) => "No items chosen".to_owned(),
            (_, 1) => "1 item. Click it to leave it out.".to_owned(),
            _ => format!("{count} items. Click any to leave them out."),
        };
        let can_add = is_placed && current.is_some() && count > 0;
        ui.horizontal_wrapped(|ui| {
            if main_button(ui, can_add, "Add items", egui::Vec2::ZERO).clicked() {
                choice = Some(Choice::Add(chosen.into_iter().cloned().collect()));
            }
            if ui.button("Cancel photo").clicked() {
                choice = Some(Choice::Cancel);
            }
            ui.label(status);
        });
        if let Some(warning) = warning {
            ui.colored_label(ui.visuals().error_fg_color, warning);
        }
        self.show_photo(ui);
        choice
    }

    /// What was last decided about an item, even if its outline has changed since.
    fn choice(&self, shape: &Shape) -> Option<bool> {
        let point = point_inside(&shape.in_photo);
        let mut choices = self.left_out.iter().rev();
        choices
            .find(|(outline, _)| is_inside(point, outline))
            .map(|(_, left_out)| *left_out)
    }

    fn is_left_out(&self, shape: &Shape) -> bool {
        self.choice(shape).unwrap_or(false)
    }

    /// Follows the items that were clicked as their outlines change. The older
    /// outlines stay, for items that are not found at the moment.
    fn keep_choices(&mut self) {
        let found = self.found.as_ref().and_then(|(_, found)| found.as_ref());
        let shapes = found.map(|found| found.shapes.as_slice());
        let choices: Vec<_> = shapes
            .unwrap_or_default()
            .iter()
            .filter_map(|shape| Some((shape.in_photo.clone(), self.choice(shape)?)))
            .collect();
        self.left_out.retain(|old| !choices.contains(old));
        self.left_out.extend(choices);
    }

    fn wanted(&self) -> Settings {
        Settings {
            corners: self.corners,
            paper: self.settings.paper,
            sensitivity: self.settings.sensitivity,
        }
    }

    /// Looks for items on another thread, once at a time. The last ones stay on
    /// show until then.
    fn update(&mut self, ctx: &egui::Context) {
        if let Some((settings, receiver)) = &self.tracing {
            let found = match receiver.try_recv() {
                Ok(found) => found,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => None,
            };
            self.found = Some((*settings, found));
            self.keep_choices();
            self.aligned_texture = None;
            self.tracing = None;
        }
        let wanted = self.wanted();
        let is_found = self
            .found
            .as_ref()
            .is_some_and(|(found, _)| *found == wanted);
        // Wait until a corner is let go.
        if is_found || self.dragging.is_some() {
            return;
        }
        let (sender, receiver) = channel();
        self.tracing = Some((wanted, receiver));
        let photo = Arc::clone(&self.photo);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _repaint = RepaintOnDrop(ctx);
            let sender = sender;
            let sensitivity = wanted.sensitivity / 100.0;
            let shapes = photo.trace(wanted.corners, wanted.paper, sensitivity);
            let aligned = photo.align(wanted.corners, wanted.paper);
            let found = shapes.zip(aligned).map(|(shapes, aligned)| Found {
                shapes,
                aligned: Arc::new(aligned),
            });
            // Sending only fails if the photo has been closed.
            let _ = sender.send(found);
        });
    }

    /// Fills the rest of `ui` with the photo, and what was found on it.
    fn show_photo(&mut self, ui: &mut egui::Ui) {
        let space = ui.available_size();
        let found = self.found.as_ref().and_then(|(_, found)| found.as_ref());
        let aligned = found.filter(|_| self.align).map(|found| &found.aligned);
        let is_aligned = aligned.is_some();
        let (photo, texture) = match aligned {
            Some(aligned) => (aligned, &mut self.aligned_texture),
            None => (&self.photo, &mut self.texture),
        };
        let size = egui::vec2(photo.width() as f32, photo.height() as f32);
        let (rect, response) = ui.allocate_exact_size(space, egui::Sense::click_and_drag());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), "Photo"));
        // Leave space for the circles at the very edge.
        let inner = rect.shrink(RADIUS);
        if !inner.is_positive() {
            return;
        }
        let scale = (inner.size() / size).min_elem();
        let picture = egui::Rect::from_center_size(inner.center(), size * scale);
        let texture = texture.get_or_insert_with(|| {
            let bytes: Vec<u8> = photo.pixels().iter().flatten().copied().collect();
            let image = egui::ColorImage::from_rgb([photo.width(), photo.height()], &bytes);
            ui.ctx()
                .load_texture("photo", image, egui::TextureOptions::LINEAR)
        });
        let painter = ui.painter_at(rect);
        let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(texture.id(), picture, whole, egui::Color32::WHITE);

        let to_screen = |[x, y]: [f64; 2]| picture.min + egui::vec2(x as f32, y as f32) * scale;
        let to_photo = |point: egui::Pos2| {
            let point = (point - picture.min) / scale;
            [point.x.clamp(0.0, size.x), point.y.clamp(0.0, size.y)].map(f64::from)
        };

        if !is_aligned
            && response.drag_started()
            && let Some(start) = ui.input(|i| i.pointer.press_origin())
        {
            let distance = |i: &usize| to_screen(self.corners[*i]).distance(start);
            let nearest = (0..4).min_by(|a, b| distance(a).total_cmp(&distance(b)));
            self.dragging = nearest.filter(|i| distance(i) < 2.0 * RADIUS);
        }
        if let (Some(corner), Some(pointer)) = (self.dragging, response.interact_pointer_pos()) {
            self.corners[corner] = to_photo(pointer);
        }
        if !response.dragged()
            && let Some(corner) = self.dragging.take()
        {
            self.placed[corner] = true;
            // Starts looking again.
            ui.ctx().request_repaint();
        }

        let shapes = found.map(|found| found.shapes.as_slice());
        let clicked = response
            .clicked()
            .then(|| response.interact_pointer_pos())
            .flatten();
        let mut toggled = None;
        for shape in shapes.unwrap_or_default().iter() {
            let line = if is_aligned {
                &shape.in_aligned
            } else {
                &shape.in_photo
            };
            let is_clicked = clicked.is_some_and(|p| is_inside(to_photo(p), line));
            if is_clicked {
                toggled = Some((shape.in_photo.clone(), !self.is_left_out(shape)));
            }
            let line: Vec<_> = line.iter().map(|&p| to_screen(p)).collect();
            let colour = if self.is_left_out(shape) != is_clicked {
                LEFT_OUT
            } else {
                CHOSEN
            };
            draw_line(&painter, &line, colour, 2.0);
        }
        let corners = self.corners.map(to_screen);
        if !is_aligned {
            draw_line(&painter, &corners, PAPER, 1.5);
            for corner in corners {
                for (width, colour) in [(5.0, egui::Color32::BLACK), (2.0, PAPER)] {
                    painter.circle_stroke(corner, RADIUS, egui::Stroke::new(width, colour));
                }
            }
        }
        if let Some(choice) = toggled {
            self.left_out.push(choice);
            // The controls come before the photo.
            ui.ctx().request_repaint();
        }
    }
}

/// Size of the circles on the corners.
const RADIUS: f32 = 9.0;
const PAPER: egui::Color32 = egui::Color32::from_rgb(255, 221, 0);
const CHOSEN: egui::Color32 = egui::Color32::from_rgb(0, 255, 120);
const LEFT_OUT: egui::Color32 = egui::Color32::from_gray(160);

/// Draws a closed line with a dark edge, so that it shows on any photo.
fn draw_line(painter: &egui::Painter, line: &[egui::Pos2], colour: egui::Color32, width: f32) {
    for (width, colour) in [(width + 2.0, egui::Color32::BLACK), (width, colour)] {
        let stroke = egui::Stroke::new(width, colour);
        painter.add(egui::Shape::closed_line(line.to_vec(), stroke));
    }
}

pub fn is_inside([x, y]: [f64; 2], outline: &[[f64; 2]]) -> bool {
    let crossings = (0..outline.len()).filter(|&i| {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    });
    crossings.count() % 2 == 1
}

/// A point well inside an outline, whatever its shape.
fn point_inside(outline: &[[f64; 2]]) -> [f64; 2] {
    let heights = || outline.iter().map(|p| p[1]);
    let y = (heights().fold(f64::MAX, f64::min) + heights().fold(f64::MIN, f64::max)) / 2.0;
    let ends = (0..outline.len()).filter_map(|i| {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        let crosses = (a[1] > y) != (b[1] > y);
        crosses.then(|| a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))
    });
    let mut ends: Vec<f64> = ends.collect();
    ends.sort_by(f64::total_cmp);
    // The middle of the widest part at half its height.
    let parts = ends.as_chunks::<2>().0.iter().copied();
    let widest = parts.max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])));
    let [left, right] = widest.unwrap_or_default();
    [(left + right) / 2.0, y]
}

#[cfg(test)]
pub mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use image::{ImageEncoder, Rgb, RgbImage};

    use super::*;
    use crate::temp_dir::TempDir;

    /// A4 paper at 2 pixels for each millimetre, on a dark table, with a bar 100 mm
    /// long and a square 30 mm wide.
    fn picture() -> RgbImage {
        RgbImage::from_fn(700, 520, |x, y| {
            let (x, y) = (f64::from(x) / 2.0 - 26.0, f64::from(y) / 2.0 - 25.0);
            let is_paper = (0.0..297.0).contains(&x) && (0.0..210.0).contains(&y);
            let is_bar = (50.0..150.0).contains(&x) && (60.0..72.0).contains(&y);
            let is_square = (200.0..230.0).contains(&x) && (100.0..130.0).contains(&y);
            Rgb(match (is_paper, is_bar || is_square) {
                (true, false) => [240; 3],
                (true, true) => [50; 3],
                (false, _) => [90, 60, 40],
            })
        })
    }

    /// Writes a photo that can be read.
    pub fn save_picture(path: &Path) {
        picture().save(path).unwrap();
    }

    pub fn loaded() -> Loaded {
        let picture = picture();
        let pixels = picture.pixels().map(|p| p.0).collect();
        let photo = Photo::new(700, 520, pixels).unwrap();
        let corners = photo.find_paper();
        Loaded { photo, corners }
    }

    struct Screen {
        import: PhotoImport,
        choice: Option<Choice>,
    }

    fn harness(loaded: Loaded) -> Harness<'static, Screen> {
        let screen = Screen {
            import: PhotoImport::new(loaded, PhotoSettings::default()),
            choice: None,
        };
        let mut harness = Harness::builder().with_max_steps(100_000).build_ui_state(
            |ui, screen: &mut Screen| {
                if let Some(choice) = screen.import.show(ui) {
                    screen.choice = Some(choice);
                }
            },
            screen,
        );
        wait(&mut harness);
        harness
    }

    fn wait(harness: &mut Harness<'_, Screen>) {
        for _ in 0..1000 {
            harness.run();
            let import = &harness.state().import;
            if import
                .found
                .as_ref()
                .is_some_and(|(found, _)| *found == import.wanted())
            {
                harness.run();
                return;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the items were not found in time");
    }

    fn left_out(harness: &Harness<'_, Screen>) -> Vec<bool> {
        let import = &harness.state().import;
        let found = import.found.as_ref().and_then(|(_, found)| found.as_ref());
        let shapes = &found.unwrap().shapes;
        shapes
            .iter()
            .map(|shape| import.is_left_out(shape))
            .collect()
    }

    fn toggle(harness: &mut Harness<'_, Screen>, i: usize) {
        let left_out = left_out(harness)[i];
        let import = &mut harness.state_mut().import;
        let found = import.found.as_ref().and_then(|(_, found)| found.as_ref());
        let outline = found.unwrap().shapes[i].in_photo.clone();
        import.left_out.push((outline, !left_out));
    }

    #[test]
    fn items_can_be_left_out() {
        let mut harness = harness(loaded());
        harness.get_by_label("2 items. Click any to leave them out.");
        toggle(&mut harness, 1);
        harness.run();
        harness.get_by_label("1 item. Click it to leave it out.");
        harness.get_by_label("Add items").click();
        harness.run();
        let Some(Choice::Add(shapes)) = harness.state_mut().choice.take() else {
            panic!("expected shapes");
        };
        assert_eq!(shapes.len(), 1);
        let longest = shapes[0].outline.iter().map(|p| p[0]).fold(0.0, f64::max);
        assert!((longest - 50.0).abs() < 0.5, "{longest}");
    }

    #[test]
    fn photos_are_aligned_once_the_paper_is_found() {
        let mut harness = harness(loaded());
        let click = |harness: &mut Harness<'_, Screen>, [x, y]: [f64; 2], size: [f32; 2]| {
            let inner = harness.get_by_label("Photo").rect().shrink(RADIUS);
            let scale = (inner.size() / egui::Vec2::from(size)).min_elem();
            let from_middle = egui::vec2(x as f32 - size[0] / 2.0, y as f32 - size[1] / 2.0);
            let at = inner.center() + from_middle * scale;
            harness.drag_at(at);
            harness.drop_at(at);
            harness.run();
        };
        // The middle of the square, at four pixels for each millimetre of paper.
        assert!(harness.state().import.align);
        click(&mut harness, [215.0 * 4.0, 115.0 * 4.0], [1188.0, 840.0]);
        assert_eq!(left_out(&harness), [false, true]);
        // The same place in the whole photo, at two.
        harness.state_mut().import.align = false;
        harness.run();
        let square = [(215.0 + 26.0) * 2.0, (115.0 + 25.0) * 2.0];
        click(&mut harness, square, [700.0, 520.0]);
        assert_eq!(left_out(&harness), [false, false]);
    }

    #[test]
    fn items_stay_left_out_when_looking_again() {
        let mut harness = harness(loaded());
        toggle(&mut harness, 0);
        harness.state_mut().import.settings.sensitivity = 60.0;
        wait(&mut harness);
        assert_eq!(left_out(&harness), [true, false]);

        // Even when there was nothing to find for a while.
        let corners = harness.state().import.corners;
        harness.state_mut().import.corners = [corners[0]; 4];
        wait(&mut harness);
        assert!(matches!(harness.state().import.found, Some((_, None))));
        harness.state_mut().import.corners = corners;
        wait(&mut harness);
        assert_eq!(left_out(&harness), [true, false]);
        toggle(&mut harness, 0);
        assert_eq!(left_out(&harness), [false, false]);
    }

    #[test]
    fn choices_follow_items_that_change() {
        let bar = |left: f64, right: f64| Shape {
            outline: Vec::new(),
            in_photo: vec![[left, 0.0], [right, 0.0], [right, 9.0], [left, 9.0]],
            in_aligned: Vec::new(),
            cut_off: false,
        };
        let mut import = PhotoImport::new(loaded(), PhotoSettings::default());
        let settings = import.wanted();
        let aligned = Arc::clone(&import.photo);
        let find = |import: &mut PhotoImport, shapes: &[Shape]| {
            let (shapes, aligned) = (shapes.to_vec(), Arc::clone(&aligned));
            import.found = Some((settings, Some(Found { shapes, aligned })));
            import.keep_choices();
        };
        // It grows until its middle is outside the first outline.
        import.left_out.push((bar(0.0, 40.0).in_photo, true));
        for right in [40.0, 70.0, 100.0] {
            find(&mut import, &[bar(0.0, right)]);
            assert!(import.is_left_out(&bar(0.0, right)), "{right}");
        }
        // Only one half is found, and is put back.
        find(&mut import, &[bar(0.0, 48.0)]);
        import.left_out.push((bar(0.0, 48.0).in_photo, false));
        find(&mut import, &[bar(0.0, 48.0), bar(52.0, 100.0)]);
        assert!(!import.is_left_out(&bar(0.0, 48.0)));
        assert!(import.is_left_out(&bar(52.0, 100.0)));
    }

    #[test]
    fn a_point_inside_is_found_for_any_shape() {
        let l = [
            [0.0, 0.0],
            [60.0, 0.0],
            [60.0, 5.0],
            [5.0, 5.0],
            [5.0, 40.0],
            [0.0, 40.0],
        ];
        let u = [
            [0.0, 0.0],
            [5.0, 0.0],
            [5.0, 30.0],
            [40.0, 30.0],
            [40.0, 0.0],
            [48.0, 0.0],
            [48.0, 35.0],
            [0.0, 35.0],
        ];
        for outline in [l.as_slice(), &u] {
            let point = point_inside(outline);
            assert!(is_inside(point, outline), "{point:?}");
        }
    }

    #[test]
    fn missing_paper_is_reported_and_can_be_put_right() {
        let mut loaded = loaded();
        let corners = loaded.corners.take().unwrap();
        let mut harness = harness(loaded);
        let warning = "Could not find the paper. Drag the circles to its corners.";
        harness.get_by_label(warning);
        // The circles are only on the whole photo.
        assert!(!harness.state().import.align);
        let import = &mut harness.state_mut().import;
        import.corners = corners;
        // Three are not enough.
        import.placed = [true, true, true, false];
        wait(&mut harness);
        harness.get_by_label(warning);
        harness.get_by_label("Add items").click();
        harness.run();
        assert!(harness.state().choice.is_none());
        harness.state_mut().import.placed = [true; 4];
        harness.run();
        assert!(harness.query_by_label(warning).is_none());
        harness.get_by_label("2 items. Click any to leave them out.");
    }

    #[test]
    fn reads_photos_the_right_way_up() {
        let folder = TempDir::new("photo");
        let path = folder.0.join("photo.png");
        // A tag that says the camera was turned by 90 degrees.
        let exif = [
            b"MM\0\x2a\0\0\0\x08\0\x01".as_slice(),
            b"\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0",
        ]
        .concat();
        let file = std::fs::File::create(&path).unwrap();
        let mut encoder = image::codecs::png::PngEncoder::new(file);
        encoder.set_exif_metadata(exif).unwrap();
        encoder
            .write_image(&picture(), 700, 520, image::ExtendedColorType::Rgb8)
            .unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!((loaded.photo.width(), loaded.photo.height()), (520, 700));
        assert!(loaded.corners.is_some());
    }

    #[test]
    fn large_photos_are_made_smaller() {
        let folder = TempDir::new("large-photo");
        let path = folder.0.join("photo.jpg");
        let image = image::imageops::resize(&picture(), 2800, 2080, image::imageops::Nearest);
        image.save(&path).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.photo.width(), 2048);
        let shapes = loaded.photo.trace(loaded.corners.unwrap(), Paper::A4, 0.5);
        assert_eq!(shapes.unwrap().len(), 2);
    }

    #[test]
    fn other_files_are_refused() {
        let folder = TempDir::new("not-a-photo");
        let path = folder.0.join("photo.heic");
        std::fs::write(&path, b"not a photo").unwrap();
        for (path, reason) in [(&path, "Could not read"), (&folder.0, "is not a file")] {
            let message = load(path).err().unwrap();
            assert!(message.contains(reason), "{message}");
            assert!(
                message.contains("Photos can be JPEG, PNG or WebP."),
                "{message}"
            );
        }
    }
}
