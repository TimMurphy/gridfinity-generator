//! Draws the preview mesh on the graphics card.

use std::sync::Arc;

use eframe::egui_wgpu::wgpu;

use crate::part::{Colours, Pieces};
use crate::theme::BACKGROUND;

/// Brightness of white faces turned furthest from the light and straight at it.
pub const DARKEST: f32 = 0.42;
pub const BRIGHTEST: f32 = 1.0;
/// Brightness of black faces turned straight at the light, so that their shape
/// can be seen.
pub const SHINE: f32 = 0.25;

/// Triangle corners ready for the graphics card: position, unit normal,
/// then 1 for text or 0 for the rest.
pub struct Triangles {
    bytes: Vec<u8>,
    corners: u32,
}

const CORNER_BYTES: usize = 7 * size_of::<f32>();

impl Triangles {
    pub fn new(pieces: &Pieces) -> Self {
        let meshes = [(Some(&pieces.body), 0.0), (pieces.text.as_ref(), 1.0)];
        let meshes = meshes.map(|(mesh, is_text)| (mesh.into_iter(), is_text));
        let mut bytes = Vec::with_capacity(pieces.body.triangles.len() * 3 * CORNER_BYTES);
        let mut corners = 0;
        for (mesh, is_text) in meshes.into_iter().flat_map(|(m, t)| m.map(move |m| (m, t))) {
            corners += mesh.triangles.len() * 3;
            for triangle in &mesh.triangles {
                let positions = triangle.map(|i| mesh.vertices[i as usize]);
                let normal = normal(positions);
                for position in positions {
                    for value in position.into_iter().chain(normal).chain([is_text]) {
                        bytes.extend((value as f32).to_ne_bytes());
                    }
                }
            }
        }
        Self {
            bytes,
            corners: corners as u32,
        }
    }
}

fn normal([a, b, c]: [[f64; 3]; 3]) -> [f64; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = cross.iter().map(|x| x * x).sum::<f64>().sqrt();
    cross.map(|x| x / length)
}

/// Where the camera is, as column-major matrices.
#[derive(Clone, Copy, PartialEq)]
pub struct Camera {
    /// From millimetres to a cube from -1 to 1, with the nearest at -1.
    pub transform: [f32; 16],
    /// From the part's directions to the viewer's.
    pub rotation: [f32; 9],
}

/// What to draw.
#[derive(Clone)]
pub struct Scene {
    pub triangles: Arc<Triangles>,
    pub camera: Camera,
    pub colours: Colours,
}

/// Graphics objects, created when first needed.
#[derive(Default)]
pub struct Renderer {
    objects: Option<Objects>,
    /// Set if the preview could not be drawn. Clear it to try again.
    pub error: Option<String>,
}

struct Objects {
    part: wgpu::RenderPipeline,
    /// Copies the finished picture to the window.
    copy: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    uniforms_group: wgpu::BindGroup,
    uploaded: Option<(Arc<Triangles>, wgpu::Buffer)>,
    canvas: Option<Canvas>,
    /// What the canvas shows.
    drawn: Option<Scene>,
}

/// An off-screen picture with a depth buffer, which hides what is behind other
/// faces. The window has neither that nor smooth edges.
struct Canvas {
    size: [u32; 2],
    /// Several samples for each pixel, for smooth edges.
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
    picture: wgpu::TextureView,
    picture_group: wgpu::BindGroup,
}

const PICTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Every graphics driver supports this number.
const SAMPLES: u32 = 4;

impl Renderer {
    /// Draws a picture of this many pixels, for [`Self::paint`] to copy to a window
    /// with the given format.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        window: wgpu::TextureFormat,
        size: [u32; 2],
        scene: &Scene,
    ) {
        if self.error.is_some() || size.contains(&0) {
            return;
        }
        // Errors that nothing catches would close the app.
        let filters = [
            wgpu::ErrorFilter::Validation,
            wgpu::ErrorFilter::Internal,
            wgpu::ErrorFilter::OutOfMemory,
        ];
        let scopes = filters.map(|filter| device.push_error_scope(filter));
        let objects = self
            .objects
            .get_or_insert_with(|| Objects::new(device, window));
        objects.draw(device, queue, size, scene);
        // The last scope must end first.
        for scope in scopes.into_iter().rev() {
            if let Some(error) = pollster::block_on(scope.pop()) {
                log::error!("Could not show the 3D preview: {error}");
                self.error = Some(error.to_string());
                self.objects = None;
            }
        }
    }

    /// Copies the picture to the current viewport.
    pub fn paint(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(objects) = &self.objects
            && let Some(canvas) = &objects.canvas
        {
            pass.set_pipeline(&objects.copy);
            pass.set_bind_group(0, &canvas.picture_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

const PART_SHADER: &str = "
struct Uniforms {
    transform: mat4x4f,
    rotation: mat4x4f,
    brightness: vec4f,
    body: vec4f,
    text: vec4f,
}
@group(0) @binding(0) var<uniform> uniforms: Uniforms;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) normal: vec3f,
    @location(1) is_text: f32,
}

@vertex
fn corner(
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) is_text: f32,
) -> Corner {
    var out: Corner;
    out.position = uniforms.transform * vec4f(position, 1.0);
    // Depths go from 0 here, not from -1.
    out.position.z = 0.5 * (out.position.z + out.position.w);
    out.normal = (uniforms.rotation * vec4f(normal, 0.0)).xyz;
    out.is_text = is_text;
    return out;
}

@fragment
fn colour(in: Corner) -> @location(0) vec4f {
    // The light stays above the viewer's left shoulder.
    let light = normalize(vec3f(-0.45, 0.7, 0.55));
    let facing = 0.5 + 0.5 * dot(normalize(in.normal), light);
    let own = select(uniforms.body.rgb, uniforms.text.rgb, in.is_text > 0.5);
    let lit = own * mix(uniforms.brightness.x, uniforms.brightness.y, facing);
    let shine = (1.0 - own) * uniforms.brightness.z * max(2.0 * facing - 1.0, 0.0);
    return vec4f(lit + shine, 1.0);
}
";

const COPY_SHADER: &str = "
@group(0) @binding(0) var picture: texture_2d<f32>;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) place: vec2f,
}

// One triangle that is large enough to cover the viewport.
@vertex
fn corner(@builtin(vertex_index) index: u32) -> Corner {
    let place = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Corner;
    out.position = vec4f(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0);
    out.place = place;
    return out;
}

fn pixel(place: vec2f) -> vec4f {
    let size = vec2f(textureDimensions(picture));
    return textureLoad(picture, vec2i(place * size), 0);
}

@fragment
fn copy(in: Corner) -> @location(0) vec4f {
    return pixel(in.place);
}

// For windows that turn linear colours into sRGB themselves.
@fragment
fn copy_linear(in: Corner) -> @location(0) vec4f {
    let c = pixel(in.place);
    let high = pow((c.rgb + 0.055) / 1.055, vec3f(2.4));
    return vec4f(select(high, c.rgb / 12.92, c.rgb <= vec3f(0.04045)), 1.0);
}
";

/// The number of values in the shader's `Uniforms`.
const UNIFORMS: usize = 16 + 16 + 3 * 4;

fn uniforms(scene: &Scene) -> Vec<u8> {
    let Scene {
        camera, colours, ..
    } = scene;
    let mut values = Vec::with_capacity(UNIFORMS);
    values.extend(camera.transform);
    // Columns are four values long, and the last one is not used.
    for column in camera.rotation.chunks(3) {
        values.extend(column);
        values.push(0.0);
    }
    values.extend([0.0; 4]);
    values.extend([DARKEST, BRIGHTEST, SHINE, 0.0]);
    for colour in [colours.body, colours.text] {
        values.extend(colour.map(|c| f32::from(c) / 255.0));
        values.push(1.0);
    }
    values.into_iter().flat_map(f32::to_ne_bytes).collect()
}

fn bind_group(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    resource: wgpu::BindingResource<'_>,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("preview"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource,
        }],
    })
}

impl Objects {
    fn new(device: &wgpu::Device, window: wgpu::TextureFormat) -> Self {
        let pipeline = |source: &str, fragment, format, buffers: &[_], depth_stencil, count| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("preview"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("preview"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("corner"),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: Default::default(),
                depth_stencil,
                multisample: wgpu::MultisampleState {
                    count,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState::from(format))],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        // The layout written by `Triangles::new`.
        let corner = wgpu::VertexBufferLayout {
            array_stride: CORNER_BYTES as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32],
        };
        let depth = wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        };
        let part = pipeline(
            PART_SHADER,
            "colour",
            PICTURE,
            &[Some(corner)],
            Some(depth),
            SAMPLES,
        );
        let copy = if window.is_srgb() {
            "copy_linear"
        } else {
            "copy"
        };
        let copy = pipeline(COPY_SHADER, copy, window, &[], None, 1);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("preview"),
            size: (UNIFORMS * size_of::<f32>()) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            uniforms_group: bind_group(device, &part, uniforms.as_entire_binding()),
            part,
            copy,
            uniforms,
            uploaded: None,
            canvas: None,
            drawn: None,
        }
    }

    /// Draws the part off-screen, unless the picture would be the same.
    fn draw(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 2], scene: &Scene) {
        let is_same_part = |old: &Arc<Triangles>| Arc::ptr_eq(old, &scene.triangles);
        if self.canvas.as_ref().is_none_or(|c| c.size != size) {
            // The old one goes first, so that they do not both need memory.
            self.canvas = None;
            self.canvas = Some(Canvas::new(device, &self.copy, size));
            self.drawn = None;
        }
        if self.drawn.as_ref().is_some_and(|old| {
            is_same_part(&old.triangles)
                && old.camera == scene.camera
                && old.colours == scene.colours
        }) {
            return;
        }
        if !self.uploaded.as_ref().is_some_and(|(t, _)| is_same_part(t)) {
            self.uploaded = None;
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("preview"),
                size: scene.triangles.bytes.len() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, &scene.triangles.bytes);
            self.uploaded = Some((Arc::clone(&scene.triangles), buffer));
        }
        let (Some(canvas), Some((_, corners))) = (&self.canvas, &self.uploaded) else {
            return;
        };
        queue.write_buffer(&self.uniforms, 0, &uniforms(scene));

        let mut encoder = device.create_command_encoder(&Default::default());
        let [r, g, b, a] = BACKGROUND.to_normalized_gamma_f32().map(f64::from);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("preview"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &canvas.samples,
                depth_slice: None,
                resolve_target: Some(&canvas.picture),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &canvas.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.part);
        pass.set_bind_group(0, &self.uniforms_group, &[]);
        pass.set_vertex_buffer(0, corners.slice(..));
        pass.draw(0..scene.triangles.corners, 0..1);
        drop(pass);
        queue.submit([encoder.finish()]);
        self.drawn = Some(scene.clone());
    }
}

impl Canvas {
    fn new(device: &wgpu::Device, copy: &wgpu::RenderPipeline, size: [u32; 2]) -> Self {
        let texture = |format, sample_count, extra_usage| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("preview"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | extra_usage,
                view_formats: &[],
            });
            texture.create_view(&Default::default())
        };
        let none = wgpu::TextureUsages::empty();
        let picture = texture(PICTURE, 1, wgpu::TextureUsages::TEXTURE_BINDING);
        Self {
            size,
            samples: texture(PICTURE, SAMPLES, none),
            depth: texture(DEPTH, SAMPLES, none),
            picture_group: bind_group(device, copy, wgpu::BindingResource::TextureView(&picture)),
            picture,
        }
    }
}

#[cfg(test)]
mod tests {
    use gridfinity::Mesh;

    use super::*;

    fn device() -> (wgpu::Device, wgpu::Queue) {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        println!("{:?}", adapter.get_info());
        pollster::block_on(adapter.request_device(&Default::default())).unwrap()
    }

    /// A part seen from straight ahead, with red and blue pieces.
    fn scene(body: Mesh, text: Option<Mesh>) -> Scene {
        let identity =
            |size: usize| move |i: usize| f32::from(u8::from(i.is_multiple_of(size + 1)));
        Scene {
            triangles: Arc::new(Triangles::new(&Pieces { body, text })),
            camera: Camera {
                transform: std::array::from_fn(identity(4)),
                rotation: std::array::from_fn(identity(3)),
            },
            colours: Colours {
                body: [255, 0, 0],
                text: [0, 0, 255],
            },
        }
    }

    /// Draws a scene into a window of this size, and returns its pixels.
    fn picture(renderer: &mut Renderer, format: wgpu::TextureFormat, scene: &Scene) -> Vec<u8> {
        const SIZE: u32 = 64;
        let (device, queue) = device();
        renderer.draw(&device, &queue, format, [SIZE; 2], scene);
        assert_eq!(renderer.error, None);

        let extent = wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        };
        let window = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let bytes = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(SIZE * SIZE * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let view = window.create_view(&Default::default());
        renderer.paint(&mut encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            ..Default::default()
        }));
        encoder.copy_texture_to_buffer(
            window.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &bytes,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIZE * 4),
                    rows_per_image: None,
                },
            },
            extent,
        );
        queue.submit([encoder.finish()]);
        bytes.map_async(wgpu::MapMode::Read, .., |result| result.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        bytes.get_mapped_range(..).unwrap().to_vec()
    }

    /// The release workflow runs this on Windows and macOS.
    #[test]
    #[ignore = "needs a graphics driver"]
    fn draws_the_nearest_faces_the_right_way_up() {
        let square = |[left, right]: [f64; 2], [bottom, top]: [f64; 2], z: f64| Mesh {
            vertices: vec![
                [left, bottom, z],
                [right, bottom, z],
                [right, top, z],
                [left, top, z],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        };
        // The far one is drawn last, so only its depth puts it behind.
        let near = square([-1.0, 0.0], [0.0, 1.0], -0.5);
        let far = square([-1.0, 1.0], [-1.0, 0.5], 0.5);
        let scene = scene(near, Some(far));
        for format in [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ] {
            let mut renderer = Renderer::default();
            let pixels = picture(&mut renderer, format, &scene);
            let at = |x: usize, y: usize| {
                let start = (y * 64 + x) * 4;
                [0, 1, 2].map(|i| pixels[start + i])
            };
            let is_mostly = |colour: [u8; 3], i: usize| {
                (0..3).all(|j| colour[j] < colour[i] || j == i) && colour[i] > 150
            };
            assert!(is_mostly(at(16, 24), 0), "near: {:?}", at(16, 24));
            assert!(is_mostly(at(48, 24), 2), "right: {:?}", at(48, 24));
            assert!(is_mostly(at(16, 48), 2), "below: {:?}", at(16, 48));
            let [r, g, b, _] = BACKGROUND.to_array();
            let background = at(48, 4);
            for (got, wanted) in background.into_iter().zip([r, g, b]) {
                assert!(got.abs_diff(wanted) <= 1, "above: {background:?}");
            }
        }
    }

    #[test]
    #[ignore = "needs a graphics driver"]
    fn an_impossible_size_gives_an_error() {
        let (device, queue) = device();
        let mut renderer = Renderer::default();
        let mesh = Mesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
        };
        let scene = scene(mesh, None);
        renderer.draw(&device, &queue, PICTURE, [1_000_000; 2], &scene);
        assert!(renderer.error.is_some());
    }
}
