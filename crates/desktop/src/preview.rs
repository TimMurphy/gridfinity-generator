use std::f32::consts::FRAC_PI_2;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use eframe::egui;
use eframe::egui::epaint::ViewportInPixels;
use eframe::egui_wgpu::{self, wgpu};
use gridfinity::Filling;

use crate::part::{Colours, Part};
use crate::renderer::{Camera, Renderer, Scene, Triangles};

/// An interactive 3D view of a part.
#[derive(Default)]
pub struct Preview {
    view: View,
    /// Where the view starts, and goes back to.
    start: View,
    /// The last part asked for.
    wanted: Option<Part>,
    shown: Option<Model>,
    /// The part being built on another thread, so that the window keeps
    /// responding.
    building: Option<(Part, Receiver<Model>)>,
    /// A part that could not be built, so that it is not tried again.
    failed: Option<Part>,
    renderer: Arc<Mutex<Renderer>>,
    /// The format of the window's pixels, once there is a window.
    window: Option<wgpu::TextureFormat>,
    /// Size of the picture when last shown.
    size: egui::Vec2,
}

struct Model {
    part: Part,
    triangles: Arc<Triangles>,
    /// Empty until it is worked out, which can take longer than building the part.
    filling: Arc<OnceLock<Filling>>,
}

impl Preview {
    /// Fills the rest of `ui` with a view of the part.
    pub fn show(&mut self, ui: &mut egui::Ui, part: &Part, colours: Colours) {
        self.update_model(ui.ctx(), part);

        // Not focusable, as it does nothing with the keyboard.
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::DRAG);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), "3D preview")
        });
        if !rect.is_positive() {
            return;
        }
        // Pinching also counts as a drag by the first finger.
        if ui.input(|i| i.multi_touch().is_none()) {
            self.view.rotate(response.drag_delta());
        }
        if response.contains_pointer() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            self.view.zoom_by((scroll * 0.004).exp() * pinch);
        }

        let mut renderer = self.renderer.lock().unwrap();
        if self.size != rect.size() {
            // Running out of graphics memory may be cured by a smaller picture.
            self.size = rect.size();
            renderer.error = None;
        }
        let error = renderer.error.clone();
        drop(renderer);
        let message = if let Some(error) = error {
            Some(format!("Could not show the 3D preview: {error}"))
        } else if self.failed.as_ref() == Some(part) {
            Some("Could not build the 3D preview.".to_owned())
        } else {
            None
        };
        if let Some(message) = message {
            let colour = ui.visuals().error_fg_color;
            ui.put(
                rect,
                egui::Label::new(egui::RichText::new(message).color(colour)),
            );
        } else if let (Some(model), Some(window)) = (&self.shown, self.window) {
            let camera = self.view.camera(&model.part, rect.aspect_ratio());
            let picture = Picture {
                rect,
                scene: Scene {
                    triangles: Arc::clone(&model.triangles),
                    camera,
                    colours,
                },
                renderer: Arc::clone(&self.renderer),
                window,
                ctx: ui.ctx().clone(),
            };
            ui.painter()
                .add(egui_wgpu::Callback::new_paint_callback(rect, picture));
        }
    }

    /// Roughly how a slicer fills the part, or `None` while that is worked out.
    pub fn filling(&mut self, ctx: &egui::Context, part: &Part) -> Option<Filling> {
        self.update_model(ctx, part);
        let model = self.shown.as_ref().filter(|model| model.part == *part)?;
        model.filling.get().copied()
    }

    pub fn reset_view(&mut self) {
        self.view = self.start;
    }

    /// Sets the turn and tilt in degrees that [`Self::reset_view`] goes to.
    pub fn set_start(&mut self, view: [f64; 2]) {
        let [yaw, pitch] = view.map(|angle| angle.to_radians() as f32);
        self.start = View {
            yaw,
            pitch,
            zoom: 1.0,
        };
    }

    /// Sets the format of the window's pixels.
    pub fn set_window(&mut self, format: wgpu::TextureFormat) {
        self.window = Some(format);
    }

    /// Builds the wanted part, one at a time. The last one stays on show until
    /// the next is ready.
    fn update_model(&mut self, ctx: &egui::Context, wanted: &Part) {
        let last = self.wanted.as_ref();
        if last != Some(wanted) {
            // Changing only the label or items keeps the zoom.
            if last.map(Part::without_details) != Some(wanted.without_details()) {
                self.view.zoom = 1.0;
            }
            self.wanted = Some(wanted.clone());
        }
        let is_wanted = |model: &Model| model.part == *wanted;
        if let Some((part, receiver)) = &self.building {
            match receiver.try_recv() {
                Ok(model) => {
                    // The choice may have changed back while this was built.
                    if !self.shown.as_ref().is_some_and(is_wanted) {
                        self.shown = Some(model);
                    }
                    self.building = None;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.failed = Some(part.clone());
                    self.building = None;
                }
            }
        }

        if self.shown.as_ref().is_some_and(is_wanted) || self.failed.as_ref() == Some(wanted) {
            return;
        }
        let (sender, receiver) = channel();
        self.building = Some((wanted.clone(), receiver));
        let part = wanted.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            // Repaints even if building the part panics. The sender is dropped
            // first, so that the window then sees that it has gone.
            let _repaint = RepaintOnDrop(ctx.clone());
            let sender = sender;
            let pieces = part.pieces();
            let filling = Arc::default();
            let when_done = Arc::downgrade(&filling);
            let model = Model {
                part,
                triangles: Arc::new(Triangles::new(&pieces)),
                filling,
            };
            // Sending only fails if the app has closed.
            let _ = sender.send(model);
            ctx.request_repaint();
            // Nothing is left to fill in if another part has replaced this one.
            if when_done.strong_count() > 0 {
                let filling = pieces.filling();
                if let Some(when_done) = when_done.upgrade() {
                    let _ = when_done.set(filling);
                }
            }
        });
    }
}

/// Draws the part when egui draws the window.
struct Picture {
    rect: egui::Rect,
    scene: Scene,
    renderer: Arc<Mutex<Renderer>>,
    window: wgpu::TextureFormat,
    ctx: egui::Context,
}

impl egui_wgpu::CallbackTrait for Picture {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        _resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        // The same rounding as egui does for the viewport.
        let area = ViewportInPixels::from_points(
            &self.rect,
            screen.pixels_per_point,
            screen.size_in_pixels,
        );
        let size = [area.width_px, area.height_px].map(|v| v.max(0) as u32);
        let mut renderer = self.renderer.lock().unwrap();
        renderer.draw(device, queue, self.window, size, &self.scene);
        if renderer.error.is_some() {
            // The next frame shows the error instead.
            self.ctx.request_repaint();
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        _resources: &egui_wgpu::CallbackResources,
    ) {
        self.renderer.lock().unwrap().paint(pass);
    }
}

/// Shows what a thread has done, however it ends.
pub struct RepaintOnDrop(pub egui::Context);

impl Drop for RepaintOnDrop {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}

/// The angle and distance that the part is seen from.
#[derive(Debug, Clone, Copy, PartialEq)]
struct View {
    /// Turn around the Z axis, in radians.
    yaw: f32,
    /// Height of the viewer, from level at 0 to straight above at 90 degrees.
    pitch: f32,
    /// 1 fits the whole part in view at any angle.
    zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            yaw: 0.6,
            pitch: 0.75,
            zoom: 1.0,
        }
    }
}

impl View {
    /// Half the vertical field of view, in radians.
    const HALF_ANGLE: f32 = 0.26;

    /// Turns the part so that it follows the pointer.
    fn rotate(&mut self, drag: egui::Vec2) {
        const RADIANS_PER_POINT: f32 = 0.01;
        self.yaw += drag.x * RADIANS_PER_POINT;
        self.pitch = (self.pitch + drag.y * RADIANS_PER_POINT).clamp(-FRAC_PI_2, FRAC_PI_2);
    }

    fn zoom_by(&mut self, factor: f32) {
        // Two fingers at the same point give a pinch that is not a number.
        if factor.is_finite() {
            self.zoom = (self.zoom * factor).clamp(0.5, 8.0);
        }
    }

    /// `aspect` is the width of the picture divided by its height.
    fn camera(self, part: &Part, aspect: f32) -> Camera {
        let size = part.preview_size().map(|x| x as f32);
        // A sphere round the part fits, so the part does too however it is turned.
        let radius = size.iter().map(|x| x * x).sum::<f32>().sqrt() / 2.0;
        let tangent = Self::HALF_ANGLE.tan();
        let narrowest = (tangent * aspect.min(1.0)).atan();
        let distance = radius / narrowest.sin();
        let near = distance - radius;
        let far = distance + radius;
        // Zoom like a camera lens. Moving closer would end up inside the part.
        let tangent = tangent / self.zoom;

        // Rows of the rotation: right, up and towards the viewer.
        let (yaw_sin, yaw_cos) = self.yaw.sin_cos();
        let (pitch_sin, pitch_cos) = self.pitch.sin_cos();
        let right = [yaw_cos, -yaw_sin, 0.0];
        let up = [yaw_sin * pitch_sin, yaw_cos * pitch_sin, pitch_cos];
        let towards = [-yaw_sin * pitch_cos, -yaw_cos * pitch_cos, pitch_sin];

        // Each row of the transform is a direction and an offset. The part turns
        // around its middle, which is half its height above z = 0.
        let middle = size[2] / 2.0;
        let row = |direction: [f32; 3], scale: f32, offset: f32| {
            let [x, y, z] = direction.map(|d| d * scale);
            [x, y, z, offset - z * middle]
        };
        let depth_scale = (far + near) / (far - near);
        let depth_offset = 2.0 * far * near / (far - near);
        let rows = [
            row(right, 1.0 / (tangent * aspect), 0.0),
            row(up, 1.0 / tangent, 0.0),
            row(towards, -depth_scale, distance * depth_scale - depth_offset),
            row(towards, -1.0, distance),
        ];
        let rotation = [right, up, towards];
        Camera {
            transform: std::array::from_fn(|i| rows[i % 4][i / 4]),
            rotation: std::array::from_fn(|i| rotation[i % 3][i / 3]),
        }
    }
}

#[cfg(test)]
mod tests {
    use gridfinity::{
        BaseplateOptions, BaseplateUnits, BinOptions, BinUnits, Edging, Magnet, Screw, Split,
    };

    use super::*;

    fn bin([length, width, height]: [u32; 3]) -> Part {
        Part::Bin(
            BinOptions {
                units: BinUnits {
                    length,
                    width,
                    height,
                },
                stacking_lip: true,
                label_tab: None,
                scoop: None,
                magnet: None,
            },
            None,
        )
    }

    fn baseplate(length: u32, width: u32, magnet: Option<Magnet>, screw: Option<Screw>) -> Part {
        let options = BaseplateOptions {
            units: BaseplateUnits { length, width },
            edging: Edging::NONE,
            magnet,
            screw,
        };
        Part::Baseplate(options, None)
    }

    /// With the most pieces, so that the gaps between them add a lot.
    fn split_baseplate() -> Part {
        let Part::Baseplate(options, _) = baseplate(23, 23, None, None) else {
            unreachable!()
        };
        let split = Split {
            columns: vec![1; 23],
            rows: vec![1; 23],
            turned: false,
        };
        Part::Baseplate(options, Some(split))
    }

    /// Where a point lands in the picture: right, up and depth, from -1 to 1.
    fn project(camera: &Camera, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let clip: [f32; 4] = std::array::from_fn(|row| {
            let m = |column: usize| camera.transform[column * 4 + row];
            m(0) * x + m(1) * y + m(2) * z + m(3)
        });
        [clip[0], clip[1], clip[2]].map(|v| v / clip[3])
    }

    #[test]
    fn the_whole_part_fits_at_any_angle() {
        for part in [
            bin([1, 1, 3]),
            bin([23, 1, 2]),
            bin([1, 1, 142]),
            bin([23, 23, 142]),
            baseplate(23, 23, None, None),
            baseplate(23, 23, Some(Magnet::STANDARD), Some(Screw::STANDARD)),
            split_baseplate(),
        ] {
            let [x, y, z] = part.preview_size().map(|v| v as f32);
            for (yaw, pitch) in [(0.6, 0.75), (0.0, 0.0), (0.8, 1.57), (2.5, -0.6)] {
                let view = View {
                    yaw,
                    pitch,
                    zoom: 1.0,
                };
                for aspect in [0.3, 1.0, 4.0] {
                    let camera = view.camera(&part, aspect);
                    for corner in 0..8 {
                        let side = |bit: u32| if corner & bit == 0 { -0.5 } else { 0.5 };
                        let point = [x * side(1), y * side(2), z * (side(4) + 0.5)];
                        let projected = project(&camera, point);
                        assert!(
                            projected.iter().all(|v| v.abs() <= 1.001),
                            "{part:?} {view:?} {aspect}: {projected:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn zooming_in_does_not_cut_the_bin_open() {
        for zoom in [0.5, 1.0, 8.0] {
            let view = View {
                yaw: 0.0,
                pitch: 0.0,
                zoom,
            };
            let camera = view.camera(&bin([1, 1, 3]), 1.0);
            // The nearest and furthest walls, seen straight on.
            for y in [-20.75, 20.75] {
                let [_, _, depth] = project(&camera, [0.0, y, 10.5]);
                assert!(depth.abs() <= 1.0, "{zoom}: {depth}");
            }
        }
    }

    #[test]
    fn starts_above_the_bin_with_the_right_way_up() {
        let camera = View::default().camera(&bin([1, 1, 3]), 1.0);
        let [_, base, base_depth] = project(&camera, [0.0, 0.0, 0.0]);
        let [_, top, top_depth] = project(&camera, [0.0, 0.0, 21.0]);
        assert!(top > base);
        // Smaller depths are nearer, so the top is nearer than the base.
        assert!(top_depth < base_depth);
    }

    #[test]
    fn the_nearest_side_follows_the_pointer() {
        let level = View {
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
        };
        let front = |view: View| project(&view.camera(&bin([1, 1, 3]), 1.0), [0.0, -20.75, 10.5]);

        let mut view = level;
        view.rotate(egui::vec2(20.0, 0.0));
        assert!(front(view)[0] > front(level)[0] + 0.01);

        let mut view = level;
        view.rotate(egui::vec2(0.0, 20.0));
        assert!(front(view)[1] < front(level)[1] - 0.01);
    }

    #[test]
    fn tilt_and_zoom_stay_within_limits() {
        let mut view = View::default();
        view.rotate(egui::vec2(0.0, 10_000.0));
        assert_eq!(view.pitch, FRAC_PI_2);
        view.zoom_by(1000.0);
        assert_eq!(view.zoom, 8.0);
        view.zoom_by(0.0);
        assert_eq!(view.zoom, 0.5);
        view.zoom_by(f32::NAN);
        assert_eq!(view.zoom, 0.5);
    }

    #[test]
    fn a_new_size_is_built_and_fitted_at_the_same_angle() {
        let ctx = egui::Context::default();
        let mut preview = Preview::default();
        let build = |preview: &mut Preview, wanted: Part| {
            for _ in 0..1000 {
                preview.update_model(&ctx, &wanted);
                if preview.shown.as_ref().is_some_and(|m| m.part == wanted) {
                    return;
                }
                thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("the preview was not built");
        };

        build(&mut preview, bin([1, 1, 3]));
        preview.view.rotate(egui::vec2(30.0, 10.0));
        preview.view.zoom_by(2.0);
        let before = preview.view;

        build(&mut preview, bin([2, 1, 3]));
        assert_eq!(
            preview.view,
            View {
                zoom: 1.0,
                ..before
            }
        );

        preview.reset_view();
        assert_eq!(preview.view, View::default());
    }

    #[test]
    fn a_bin_that_is_no_longer_wanted_does_not_replace_the_right_one() {
        let ctx = egui::Context::default();
        let model = |part: Part| Model {
            triangles: Arc::new(Triangles::new(&part.pieces())),
            part,
            filling: Arc::default(),
        };
        let (sender, receiver) = channel();
        let mut preview = Preview {
            wanted: Some(bin([1, 1, 3])),
            shown: Some(model(bin([1, 1, 3]))),
            building: Some((bin([2, 1, 3]), receiver)),
            ..Preview::default()
        };
        preview.view.zoom_by(2.0);
        sender.send(model(bin([2, 1, 3]))).unwrap();

        preview.update_model(&ctx, &bin([1, 1, 3]));
        assert_eq!(preview.shown.unwrap().part, bin([1, 1, 3]));
        assert!(preview.building.is_none());
        assert_eq!(preview.view.zoom, 2.0);
    }
}
