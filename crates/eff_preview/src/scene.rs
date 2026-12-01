//! A viewport that shows effects alone, drawn the way the game's frame is.
//!
//! The order is the one Visionary's character viewport uses, with no models in it: the scene is
//! cleared to the backdrop, the floor goes in, the scene is copied for the shaders that read what
//! is behind them, the effects draw into it, the parts that bend the picture bend it, and
//! `ssbh_wgpu`'s post pass adds bloom and the training stage's colour grading. A picture made
//! here therefore matches the same effect in Visionary's viewport pixel for pixel.

use std::path::PathBuf;
use std::sync::Arc;

use ssbh_wgpu::{
    ModelRenderOptions, RenderSettings, SharedRenderData, SsbhRenderer, DEPTH_FORMAT,
    MSAA_SAMPLE_COUNT, RGBA_COLOR_FORMAT,
};

use crate::axes::{Lines, PreviewAxes};
use crate::camera::Camera;
use crate::floor::PreviewFloor;
use crate::target::ViewportTarget;
use crate::{grading, scene_pass, EffectDraw, VfxPreview};

/// The backdrop the game's training stage shows behind effects, as linear colour.
pub const BACKDROP_LINEAR: [f32; 3] = [0.05, 0.05, 0.1];
/// The floor under grounded effects, a shade darker than the backdrop.
pub const FLOOR_LINEAR: [f32; 3] = [0.028, 0.028, 0.055];

/// The device an [`EffectScene`] needs from `adapter`: the model renderer's texture formats where
/// the adapter has them, and the adapter's own limits (effects bind more textures per stage than
/// wgpu's defaults allow). The same request Visionary's window makes.
pub fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    let wanted = ssbh_wgpu::REQUIRED_FEATURES;
    let features = if adapter.features().contains(wanted) {
        wanted
    } else {
        wgpu::Features::empty()
    };
    wgpu::DeviceDescriptor {
        label: Some("effect scene"),
        required_features: features,
        required_limits: adapter.limits(),
        memory_hints: wgpu::MemoryHints::default(),
        ..Default::default()
    }
}

/// How the viewport looks around the effects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// The colour behind everything, linear. It goes through the post pass like the game's
    /// stage does, so it is stored as the scene value that comes out as this colour.
    pub backdrop: [f32; 3],
    /// The floor's colour, linear.
    pub floor_colour: [f32; 3],
    /// Draw the floor. Effects with floor decals need it to show them.
    pub floor: bool,
    pub grid: bool,
    pub axes: bool,
    pub bloom: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            backdrop: BACKDROP_LINEAR,
            floor_colour: FLOOR_LINEAR,
            floor: true,
            grid: false,
            axes: false,
            bloom: true,
        }
    }
}

/// Everything a viewport of effects needs on the GPU, and the camera it looks through.
pub struct EffectScene {
    renderer: SsbhRenderer,
    shared: SharedRenderData,
    settings: RenderSettings,
    pub camera: Camera,
    pub vfx: VfxPreview,
    scene_copy: eff_wgpu::scene::SceneCopy,
    distortion: eff_wgpu::scene::Distortion,
    floor: PreviewFloor,
    axes: PreviewAxes,
    lines: Lines,
    floor_colour: [f32; 4],
    look: Option<Look>,
    target: ViewportTarget,
    size: (u32, u32),
}

/// What one frame of the viewport shows.
#[derive(Default)]
pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    pub draws: &'a [EffectDraw],
    /// Effect files to draw from these bytes rather than from disk (`None` goes back to disk).
    pub overrides: &'a [(PathBuf, Option<Arc<Vec<u8>>>)],
}

/// What a frame left for the caller to act on.
#[derive(Debug, Default)]
pub struct Drawn {
    /// Something was still loading: paint again shortly.
    pub waiting: bool,
    /// Shaders wgpu refused, one line each. The part is left out of the picture.
    pub failures: Vec<String>,
}

impl EffectScene {
    /// A viewport whose finished picture is copied into passes of `surface_format`.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface_format: wgpu::TextureFormat,
    ) -> Self {
        let mut renderer = SsbhRenderer::new(
            device,
            queue,
            1,
            1,
            1.0,
            [0.0, 0.0, 0.0, 1.0],
            surface_format,
        );
        // The game's post pass: bloom, then the training stage's colour grading. Effects draw
        // into the scene before it, so they glow as they do in game.
        renderer.update_color_lut_rgba(device, queue, &grading::training_lut());
        let settings = RenderSettings {
            render_bloom: true,
            render_shadows: false,
            ..RenderSettings::default()
        };
        renderer.update_render_settings(queue, &settings);
        let mut scene = Self {
            renderer,
            shared: SharedRenderData::new(device, queue),
            settings,
            camera: Camera::default(),
            vfx: VfxPreview::new(RGBA_COLOR_FORMAT, Some(DEPTH_FORMAT), MSAA_SAMPLE_COUNT),
            scene_copy: eff_wgpu::scene::SceneCopy::new(
                device,
                RGBA_COLOR_FORMAT,
                MSAA_SAMPLE_COUNT,
            ),
            distortion: eff_wgpu::scene::Distortion::new(
                device,
                RGBA_COLOR_FORMAT,
                MSAA_SAMPLE_COUNT,
            ),
            floor: PreviewFloor::new(device, RGBA_COLOR_FORMAT, DEPTH_FORMAT, MSAA_SAMPLE_COUNT),
            axes: PreviewAxes::new(device, RGBA_COLOR_FORMAT, DEPTH_FORMAT, MSAA_SAMPLE_COUNT),
            lines: Lines::default(),
            floor_colour: [0.0; 4],
            look: None,
            target: ViewportTarget::new(device, surface_format),
            size: (0, 0),
        };
        scene.set_look(queue, &Look::default());
        scene
    }

    /// The backdrop, floor, grid, axes and bloom. Only a change does anything.
    pub fn set_look(&mut self, queue: &wgpu::Queue, look: &Look) {
        if self.look.as_ref() == Some(look) {
            return;
        }
        self.look = Some(*look);
        let [r, g, b] = look.backdrop;
        self.renderer
            .set_clear_color([r as f64, g as f64, b as f64, 1.0]);
        let scene = grading::scene_value_for(look.backdrop);
        self.renderer.set_scene_clear_color(wgpu::Color {
            r: scene[0] as f64,
            g: scene[1] as f64,
            b: scene[2] as f64,
            a: 1.0,
        });
        let [r, g, b] = grading::scene_value_for(look.floor_colour);
        self.floor_colour = [r, g, b, 1.0];
        self.lines = Lines {
            grid: look.grid,
            axes: look.axes,
        };
        if self.settings.render_bloom != look.bloom {
            self.settings.render_bloom = look.bloom;
            self.renderer.update_render_settings(queue, &self.settings);
        }
    }

    fn resize(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32) {
        let size = (width.max(1), height.max(1));
        if self.size == size {
            return;
        }
        self.renderer.resize(device, queue, size.0, size.1, 1.0);
        self.target.resize(device, size.0, size.1);
        self.scene_copy.resize(device, size.0, size.1);
        self.size = size;
    }

    /// Draw one frame into the viewport's own picture. [`Self::paint`] then copies it into a
    /// pass, or [`Self::picture`] hands the texture over.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame<'_>,
    ) -> Drawn {
        self.resize(device, queue, frame.width, frame.height);
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        let t = self.camera.transforms(width, height);
        self.renderer.update_camera(queue, t);
        let eye = t.camera_pos;
        for (file, bytes) in frame.overrides {
            self.vfx.set_override(device, queue, file, bytes.clone());
        }
        self.vfx.set_scene(&self.scene_copy);
        self.vfx.prepare(
            device,
            queue,
            t.model_view_matrix,
            t.projection_matrix,
            [eye.x, eye.y, eye.z],
            self.camera.near,
            self.camera.far,
            frame.draws,
        );
        let drawn = Drawn {
            waiting: self.vfx.waiting(),
            failures: self.vfx.take_failures(),
        };
        let look = self.look.unwrap_or_default();
        let vfx = &self.vfx;
        if vfx.has_offsets() {
            self.distortion.fit(device, self.size.0, self.size.1);
        }
        let floor = (look.floor || vfx.looped_on_floor()).then_some(&self.floor);
        if let Some(floor) = floor {
            floor.update(queue, t.mvp_matrix, self.floor_colour);
        }
        let axes = self.lines.any().then_some(&self.axes);
        if let Some(axes) = axes {
            axes.update(queue, t.mvp_matrix, t.camera_pos, self.lines);
        }
        let (scene_copy, distortion) = (&self.scene_copy, &self.distortion);
        self.renderer.begin_render_models_with_scene(
            encoder,
            &[],
            self.shared.database(),
            &ModelRenderOptions::default(),
            &mut |encoder, scene| {
                if let Some(floor) = floor {
                    floor.draw(&mut scene_pass(encoder, &scene, "effect scene floor"));
                }
                scene_copy.copy(device, encoder, scene.resolve, scene.depth);
                let mut pass = scene_pass(encoder, &scene, "effect scene effects");
                if let Some(axes) = axes {
                    axes.draw(&mut pass);
                }
                vfx.paint(&mut pass);
                drop(pass);
                // What moves the picture moves all of it, so it comes last, as in the game's
                // final pass.
                if vfx.has_offsets() {
                    if let Some(mut pass) = distortion.begin(encoder, scene.depth) {
                        vfx.paint_offsets(&mut pass);
                    }
                    distortion.bend(device, encoder, scene.color, scene.resolve);
                }
            },
        );
        if let Some(plain) = &self.target.plain {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("effect scene post"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: plain,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer.end_render_models(&mut pass);
        }
        drawn
    }

    /// Copy the last frame into `pass`, filling its viewport.
    pub fn paint(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.target.paint(pass);
    }

    /// The texture the last frame was drawn into, in the surface format given to [`Self::new`].
    pub fn picture(&self) -> Option<&wgpu::Texture> {
        self.target.texture()
    }

    /// The size of the last frame.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }
}
