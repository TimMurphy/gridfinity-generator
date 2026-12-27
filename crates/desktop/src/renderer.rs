//! Draws the preview mesh with OpenGL.

use std::sync::Arc;

use eframe::egui::epaint::ViewportInPixels;
use eframe::egui_glow::ShaderVersion;
use eframe::glow::{self, HasContext as _};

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
    corners: i32,
}

const CORNER_BYTES: i32 = 7 * size_of::<f32>() as i32;

impl Triangles {
    pub fn new(pieces: &Pieces) -> Self {
        let meshes = [(Some(&pieces.body), 0.0), (pieces.text.as_ref(), 1.0)];
        let meshes = meshes.map(|(mesh, is_text)| (mesh.into_iter(), is_text));
        let mut bytes = Vec::with_capacity(pieces.body.triangles.len() * 3 * CORNER_BYTES as usize);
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
            corners: corners as i32,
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
#[derive(Clone, Copy)]
pub struct Camera {
    /// From millimetres to OpenGL clip space.
    pub transform: [f32; 16],
    /// From the part's directions to the viewer's.
    pub rotation: [f32; 9],
}

/// Where to put the finished picture.
pub struct Target {
    pub framebuffer: Option<glow::Framebuffer>,
    pub area: ViewportInPixels,
}

/// OpenGL objects, created when first needed.
#[derive(Default)]
pub struct Renderer {
    objects: Option<Objects>,
    uploaded: Option<Arc<Triangles>>,
    /// Set if the preview could not be drawn. Clear it to try again.
    pub error: Option<String>,
}

struct Objects {
    program: glow::Program,
    vertex_array: glow::VertexArray,
    buffer: glow::Buffer,
    canvas: Canvas,
}

/// An off-screen picture with a depth buffer, which hides what is behind other
/// faces. Asking for one on the window could stop the app from starting.
struct Canvas {
    framebuffer: glow::Framebuffer,
    colour: glow::Renderbuffer,
    depth: glow::Renderbuffer,
    /// Samples per pixel, for smooth edges. 0 turns that off.
    samples: i32,
    size: [i32; 2],
}

impl Renderer {
    /// Draws the part over `target`, within the current scissor rectangle.
    pub fn paint(
        &mut self,
        gl: &glow::Context,
        target: &Target,
        triangles: &Arc<Triangles>,
        camera: &Camera,
        colours: Colours,
    ) {
        let area = &target.area;
        if self.error.is_some() || area.width_px <= 0 || area.height_px <= 0 {
            return;
        }
        if self.objects.is_none() {
            match Objects::new(gl) {
                Ok(objects) => self.objects = Some(objects),
                Err(error) => return self.fail(error),
            }
        }
        let Some(objects) = &mut self.objects else {
            return;
        };

        // SAFETY: egui calls this with its OpenGL context current, and the
        // buffer belongs to that context.
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(objects.buffer));
            let is_uploaded = |uploaded| Arc::ptr_eq(uploaded, triangles);
            if !self.uploaded.as_ref().is_some_and(is_uploaded) {
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &triangles.bytes, glow::STATIC_DRAW);
                self.uploaded = Some(Arc::clone(triangles));
            }
        }

        let mut result = objects.draw(gl, target, triangles.corners, camera, colours);
        if let Err(error) = &result
            && objects.canvas.samples > 0
        {
            log::warn!("Drawing the 3D preview without smooth edges: {error}");
            objects.canvas.samples = 0;
            objects.canvas.size = [0, 0];
            result = objects.draw(gl, target, triangles.corners, camera, colours);
        }

        // egui resets everything else it uses, but not these.
        // SAFETY: as above.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, target.framebuffer);
            gl.bind_vertex_array(None);
            gl.disable(glow::DEPTH_TEST);
            gl.enable(glow::SCISSOR_TEST);
        }
        if let Err(error) = result {
            self.fail(error);
        }
    }

    fn fail(&mut self, error: String) {
        log::error!("Could not show the 3D preview: {error}");
        self.error = Some(error);
    }

    pub fn destroy(&mut self, gl: &glow::Context) {
        self.uploaded = None;
        if let Some(objects) = self.objects.take() {
            // SAFETY: the objects came from this context and are not used again.
            unsafe {
                gl.delete_program(objects.program);
                gl.delete_vertex_array(objects.vertex_array);
                gl.delete_buffer(objects.buffer);
                gl.delete_framebuffer(objects.canvas.framebuffer);
                gl.delete_renderbuffer(objects.canvas.colour);
                gl.delete_renderbuffer(objects.canvas.depth);
            }
        }
    }
}

const VERTEX_SHADER: &str = "
uniform mat4 u_transform;
uniform mat3 u_rotation;
IN vec3 a_position;
IN vec3 a_normal;
IN float a_text;
OUT vec3 v_normal;
OUT float v_text;
void main() {
    gl_Position = u_transform * vec4(a_position, 1.0);
    v_normal = u_rotation * a_normal;
    v_text = a_text;
}
";

const FRAGMENT_SHADER: &str = "
uniform vec3 u_brightness;
uniform vec3 u_body;
uniform vec3 u_text;
IN vec3 v_normal;
IN float v_text;
void main() {
    // The light stays above the viewer's left shoulder.
    vec3 light = normalize(vec3(-0.45, 0.7, 0.55));
    float facing = 0.5 + 0.5 * dot(normalize(v_normal), light);
    // COLOUR may stand for `colour`, so that name is taken.
    vec3 own = v_text > 0.5 ? u_text : u_body;
    vec3 lit = own * mix(u_brightness.x, u_brightness.y, facing);
    vec3 shine = (1.0 - own) * u_brightness.z * max(2.0 * facing - 1.0, 0.0);
    COLOUR = vec4(lit + shine, 1.0);
}
";

impl Objects {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        // Older versions lack some of the functions used here, and glow panics
        // if a missing function is called.
        if gl.version().major < 3 {
            return Err("OpenGL 3.0 or later is needed.".to_owned());
        }

        let version = ShaderVersion::get(gl);
        let modern = version.is_new_shader_interface();
        let source = |kind, body: &str| {
            let precision = if version.is_embedded() {
                "precision highp float;"
            } else {
                ""
            };
            let names = match (modern, kind) {
                (true, glow::VERTEX_SHADER) => "#define IN in\n#define OUT out",
                (true, _) => "#define IN in\n#define COLOUR colour\nout vec4 colour;",
                (false, glow::VERTEX_SHADER) => "#define IN attribute\n#define OUT varying",
                (false, _) => "#define IN varying\n#define COLOUR gl_FragColor",
            };
            let declaration = version.version_declaration();
            format!("{declaration}\n{precision}\n{names}\n{body}")
        };

        // SAFETY: called with the context current. Attributes match the layout
        // written by `Triangles::new`.
        unsafe {
            let program = gl.create_program()?;
            let mut shaders = Vec::new();
            for (kind, body) in [
                (glow::VERTEX_SHADER, VERTEX_SHADER),
                (glow::FRAGMENT_SHADER, FRAGMENT_SHADER),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, &source(kind, body));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
                shaders.push(shader);
            }
            gl.bind_attrib_location(program, 0, "a_position");
            gl.bind_attrib_location(program, 1, "a_normal");
            gl.bind_attrib_location(program, 2, "a_text");
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            for shader in shaders {
                gl.detach_shader(program, shader);
                gl.delete_shader(shader);
            }

            let vertex_array = gl.create_vertex_array()?;
            let buffer = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vertex_array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
            for (index, values, before) in [(0, 3, 0), (1, 3, 3), (2, 1, 6)] {
                let offset = before * size_of::<f32>() as i32;
                gl.enable_vertex_attrib_array(index);
                gl.vertex_attrib_pointer_f32(
                    index,
                    values,
                    glow::FLOAT,
                    false,
                    CORNER_BYTES,
                    offset,
                );
            }
            gl.bind_vertex_array(None);
            Ok(Self {
                program,
                vertex_array,
                buffer,
                canvas: Canvas::new(gl)?,
            })
        }
    }
}

impl Objects {
    /// Draws the uploaded triangles off-screen, then copies them to `target`.
    fn draw(
        &mut self,
        gl: &glow::Context,
        target: &Target,
        corners: i32,
        camera: &Camera,
        colours: Colours,
    ) -> Result<(), String> {
        let area = &target.area;
        let [width, height] = [area.width_px, area.height_px];
        self.canvas.resize(gl, [width, height])?;

        // SAFETY: called with the context that the objects came from, and the
        // buffer holds this many corners.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.canvas.framebuffer));
            gl.viewport(0, 0, width, height);
            // The scissor rectangle is a place in the window, not the canvas.
            gl.disable(glow::SCISSOR_TEST);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.depth_mask(true);
            gl.clear_depth(1.0);
            let [r, g, b, a] = BACKGROUND.to_normalized_gamma_f32();
            gl.clear_color(r, g, b, a);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.disable(glow::BLEND);

            gl.use_program(Some(self.program));
            let uniform = |name| gl.get_uniform_location(self.program, name);
            let transform = uniform("u_transform");
            gl.uniform_matrix_4_f32_slice(transform.as_ref(), false, &camera.transform);
            let rotation = uniform("u_rotation");
            gl.uniform_matrix_3_f32_slice(rotation.as_ref(), false, &camera.rotation);
            let brightness = uniform("u_brightness");
            gl.uniform_3_f32(brightness.as_ref(), DARKEST, BRIGHTEST, SHINE);
            for (name, colour) in [("u_body", colours.body), ("u_text", colours.text)] {
                let [r, g, b] = colour.map(|c| f32::from(c) / 255.0);
                gl.uniform_3_f32(uniform(name).as_ref(), r, g, b);
            }
            gl.bind_vertex_array(Some(self.vertex_array));
            gl.draw_arrays(glow::TRIANGLES, 0, corners);

            // Forget earlier errors, to notice if the copy fails. The limit is
            // because a lost context reports errors for ever.
            for _ in 0..8 {
                if gl.get_error() == glow::NO_ERROR {
                    break;
                }
            }
            // Copy the canvas to the window, smoothing the edges.
            gl.enable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, target.framebuffer);
            let (left, bottom) = (area.left_px, area.from_bottom_px);
            let (right, top) = (left + width, bottom + height);
            gl.blit_framebuffer(
                0,
                0,
                width,
                height,
                left,
                bottom,
                right,
                top,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            match gl.get_error() {
                glow::NO_ERROR => Ok(()),
                error => Err(format!("OpenGL error {error:#x}")),
            }
        }
    }
}

impl Canvas {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        // SAFETY: called with the context current, which is at least version 3.
        unsafe {
            // OpenGL ES can only smooth edges if the window has the same format.
            let samples = if gl.version().is_embedded {
                0
            } else {
                gl.get_parameter_i32(glow::MAX_SAMPLES).min(4)
            };
            Ok(Self {
                framebuffer: gl.create_framebuffer()?,
                colour: gl.create_renderbuffer()?,
                depth: gl.create_renderbuffer()?,
                samples,
                size: [0, 0],
            })
        }
    }

    /// Makes the canvas this many pixels wide and high.
    fn resize(&mut self, gl: &glow::Context, size: [i32; 2]) -> Result<(), String> {
        if self.size == size {
            return Ok(());
        }
        // SAFETY: called with the context that the objects came from.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer));
            for (buffer, format, attachment) in [
                (self.colour, glow::RGBA8, glow::COLOR_ATTACHMENT0),
                (self.depth, glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT),
            ] {
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
                gl.renderbuffer_storage_multisample(
                    glow::RENDERBUFFER,
                    self.samples,
                    format,
                    size[0],
                    size[1],
                );
                gl.framebuffer_renderbuffer(
                    glow::FRAMEBUFFER,
                    attachment,
                    glow::RENDERBUFFER,
                    Some(buffer),
                );
            }
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            if status != glow::FRAMEBUFFER_COMPLETE {
                return Err(format!("the drawing area is not supported ({status:#x})"));
            }
        }
        self.size = size;
        Ok(())
    }
}
