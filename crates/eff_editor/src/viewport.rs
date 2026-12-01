//! The 3D view of the effect being edited, drawn by `eff_preview`'s [`EffectScene`] inside an
//! egui panel, and its clock.
//!
//! The scene lives in egui-wgpu's callback resources ([`install`]); each frame the panel hands
//! it what to draw ([`Shot`]) and the camera, and it draws in the game's order with the game's
//! shaders. Nothing here decides how an effect looks.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eff_preview::camera::Camera;
use eff_preview::scene::{EffectScene, Frame, Look};
use eff_preview::EffectDraw;
use glam::{Mat4, Vec3};

/// Put the scene where the viewport's paint callbacks find it. Call once, with the app's wgpu
/// state, before the first frame.
pub fn install(render_state: &egui_wgpu::RenderState) {
    let scene = EffectScene::new(
        &render_state.device,
        &render_state.queue,
        render_state.target_format,
    );
    render_state
        .renderer
        .write()
        .callback_resources
        .insert(scene);
}

/// What one paint of the viewport draws.
#[derive(Clone)]
pub struct Shot {
    /// The file key the bytes stand in for.
    pub file: PathBuf,
    /// The built file, `.eff` form.
    pub bytes: Arc<Vec<u8>>,
    /// The effect to draw: its entry name, or its set name in a file without entries.
    pub name: String,
    /// Frames since the effect started.
    pub frame: usize,
    /// Play the effect over and over: `frame` counts from the start of the loop.
    pub looping: bool,
    /// Draw this part alone (and what is made from it), by its place in the set.
    pub solo: Option<usize>,
    /// Which spawn this is; a new number plays new random particles.
    pub spawn: u32,
    /// The set colour multiplying the effect's own, red, green, blue, opacity.
    pub colour: [f32; 4],
}

/// What the last paint found, for the panel to show.
#[derive(Debug, Default, Clone)]
pub struct Report {
    pub waiting: bool,
    pub failures: Vec<String>,
    /// The looped effect's length and period, in frames.
    pub looped: Option<(usize, usize)>,
}

struct Callback {
    size: [u32; 2],
    shot: Option<Shot>,
    camera: Camera,
    look: Look,
    report: Arc<Mutex<Report>>,
    repaint: egui::Context,
}

impl egui_wgpu::CallbackTrait for Callback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(scene) = resources.get_mut::<EffectScene>() else {
            return Vec::new();
        };
        scene.camera = self.camera;
        scene.set_look(queue, &self.look);
        let (draws, overrides) = match &self.shot {
            Some(shot) => (
                vec![draw_of(shot)],
                vec![(shot.file.clone(), Some(shot.bytes.clone()))],
            ),
            None => (Vec::new(), Vec::new()),
        };
        let drawn = scene.render(
            device,
            queue,
            encoder,
            &Frame {
                width: self.size[0],
                height: self.size[1],
                draws: &draws,
                overrides: &overrides,
            },
        );
        if drawn.waiting {
            self.repaint
                .request_repaint_after(std::time::Duration::from_millis(8));
        }
        if let Ok(mut report) = self.report.lock() {
            report.waiting = drawn.waiting;
            report.failures.extend(drawn.failures);
            report.looped = scene.vfx.looped();
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(scene) = resources.get::<EffectScene>() {
            scene.paint(pass);
        }
    }
}

/// The effect draw for a shot: placed at the origin on every frame since it started.
pub fn draw_of(shot: &Shot) -> EffectDraw {
    let place = eff_preview::alone_placement(&[]);
    EffectDraw {
        file: shot.file.clone(),
        name: shot.name.clone(),
        placements: if shot.looping {
            vec![place]
        } else {
            vec![place; shot.frame + 1]
        },
        kill_at: None,
        colour: shot.colour,
        particle_colour: [1.0; 4],
        ink: None,
        solo: shot.solo,
        looping: shot.looping.then_some(shot.frame),
        rate: 1.0,
        spawn: shot.spawn,
    }
}

/// The viewport's state between frames: camera, clock and look.
pub struct Viewport {
    pub camera: Camera,
    pub look: Look,
    /// The playhead, in frames since the effect started (or since the loop started).
    pub frame: f32,
    pub playing: bool,
    pub looping: bool,
    /// Game frames per second of real time over 60.
    pub speed: f32,
    pub spawn: u32,
    /// The length of a non-looping timeline, in frames.
    pub length: usize,
    last_tick: Option<Instant>,
    report: Arc<Mutex<Report>>,
}

impl Default for Viewport {
    fn default() -> Self {
        let mut camera = Camera::default();
        camera.frame(Vec3::new(0.0, 8.0, 0.0), 14.0);
        Self {
            camera,
            // An effect alone has no floor, as in Visionary; one with floor decals brings it.
            look: Look {
                floor: false,
                ..Look::default()
            },
            frame: 0.0,
            playing: true,
            looping: true,
            speed: 1.0,
            spawn: 0,
            length: 120,
            last_tick: None,
            report: Arc::default(),
        }
    }
}

impl Viewport {
    /// Move the clock on by the real time since the last call, at 60 game frames a second.
    pub fn tick(&mut self, now: Instant) {
        let last = self.last_tick.replace(now);
        if !self.playing {
            return;
        }
        let Some(last) = last else { return };
        let dt = now.saturating_duration_since(last).as_secs_f32().min(0.25);
        self.frame += dt * 60.0 * self.speed;
        if !self.looping && self.frame >= self.length as f32 {
            self.frame = 0.0;
            self.spawn = self.spawn.wrapping_add(1);
        }
    }

    /// Start the effect over with new random particles.
    pub fn restart(&mut self) {
        self.frame = 0.0;
        self.spawn = self.spawn.wrapping_add(1);
    }

    /// Step one frame and pause.
    pub fn step(&mut self, frames: i32) {
        self.playing = false;
        self.frame = (self.frame.floor() + frames as f32).max(0.0);
    }

    /// Look at the effect from the front again.
    pub fn reset_camera(&mut self) {
        *self = Self {
            look: self.look,
            frame: self.frame,
            playing: self.playing,
            looping: self.looping,
            speed: self.speed,
            spawn: self.spawn,
            length: self.length,
            report: self.report.clone(),
            ..Self::default()
        };
    }

    /// What the last paint found.
    pub fn report(&self) -> Report {
        self.report.lock().map(|r| r.clone()).unwrap_or_default()
    }

    /// Shaders the preview could not draw with since the last call, one line each.
    pub fn take_failures(&self) -> Vec<String> {
        self.report
            .lock()
            .map(|mut r| std::mem::take(&mut r.failures))
            .unwrap_or_default()
    }

    /// Draw the viewport filling `ui`, with `shot` in it, and take the mouse: drag to turn,
    /// right or middle drag to move, scroll to zoom, double-click to look from the front again.
    pub fn show(&mut self, ui: &mut egui::Ui, shot: Option<Shot>) -> egui::Response {
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        if response.dragged_by(egui::PointerButton::Primary) {
            let d = response.drag_delta();
            self.camera.orbit(d.x, d.y);
        }
        if response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
        {
            let d = response.drag_delta();
            self.camera.pan(d.x, d.y, rect.height());
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.camera.zoom(-scroll * 0.0015);
            }
        }
        if response.double_clicked() {
            self.reset_camera();
        }
        let pixels = ui.ctx().pixels_per_point();
        let size = [
            (rect.width() * pixels).round().max(1.0) as u32,
            (rect.height() * pixels).round().max(1.0) as u32,
        ];
        if self.playing && shot.is_some() {
            ui.ctx().request_repaint();
        }
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            Callback {
                size,
                shot,
                camera: self.camera,
                look: self.look,
                report: self.report.clone(),
                repaint: ui.ctx().clone(),
            },
        ));
        response
    }
}

/// The camera's model-view for a size, for tests and pictures made off screen.
pub fn view_of(camera: &Camera, width: f32, height: f32) -> Mat4 {
    camera.transforms(width, height).model_view_matrix
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_runs_at_sixty_frames_a_second_and_wraps_without_a_loop() {
        let mut v = Viewport::default();
        let t = Instant::now();
        v.tick(t);
        v.tick(t + std::time::Duration::from_millis(200));
        assert!((v.frame - 12.0).abs() < 0.01, "{}", v.frame);
        v.speed = 0.5;
        v.tick(t + std::time::Duration::from_millis(400));
        assert!((v.frame - 18.0).abs() < 0.01, "{}", v.frame);
        v.looping = false;
        v.length = 20;
        let spawn = v.spawn;
        v.tick(t + std::time::Duration::from_millis(600));
        assert_eq!(v.frame, 0.0);
        assert_ne!(v.spawn, spawn, "each time round is a new spawn");
        v.playing = false;
        v.tick(t + std::time::Duration::from_millis(2000));
        assert_eq!(v.frame, 0.0);
        v.step(3);
        assert_eq!(v.frame, 3.0);
        v.step(-5);
        assert_eq!(v.frame, 0.0);
    }

    #[test]
    fn a_long_pause_does_not_jump_the_clock() {
        let mut v = Viewport::default();
        let t = Instant::now();
        v.tick(t);
        v.tick(t + std::time::Duration::from_secs(10));
        assert!(v.frame <= 15.0 + 0.01);
    }

    #[test]
    fn a_shot_places_the_effect_on_every_frame_since_it_started() {
        let shot = Shot {
            file: "a.eff".into(),
            bytes: Arc::default(),
            name: "e".into(),
            frame: 9,
            looping: false,
            solo: Some(2),
            spawn: 4,
            colour: [1.0; 4],
        };
        let draw = draw_of(&shot);
        assert_eq!(draw.placements.len(), 10);
        assert_eq!(draw.looping, None);
        assert_eq!(draw.solo, Some(2));
        let looped = draw_of(&Shot {
            looping: true,
            ..shot
        });
        assert_eq!(looped.placements.len(), 1);
        assert_eq!(looped.looping, Some(9));
    }

    #[test]
    fn resetting_the_camera_keeps_the_clock() {
        let mut v = Viewport {
            frame: 12.0,
            playing: false,
            ..Default::default()
        };
        v.camera.orbit(100.0, 40.0);
        let moved = v.camera;
        v.reset_camera();
        assert_ne!(v.camera, moved);
        assert_eq!(v.frame, 12.0);
        assert!(!v.playing);
    }
}
