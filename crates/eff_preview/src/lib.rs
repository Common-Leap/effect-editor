//! Effects drawn the way the game draws them, for an editor's 3D preview.
//!
//! The pieces are the ones the game's frame is made of, in the game's order:
//!
//! 1. the scene (models, the [`floor`]) drawn by `ssbh_wgpu`'s renderer;
//! 2. a copy of it taken for the shaders that read what is behind them
//!    (`eff_wgpu::scene::SceneCopy`);
//! 3. the effects ([`effects::VfxPreview`]), into the same scene, so the post pass treats them
//!    as the game's does;
//! 4. the parts that bend the picture (`eff_wgpu::scene::Distortion`);
//! 5. bloom and the stage's colour grading ([`grading`]).
//!
//! [`scene::EffectScene`] puts them together for a viewport that shows effects alone.

pub mod axes;
pub mod camera;
pub mod effects;
pub mod floor;
pub mod grading;
pub mod scene;
pub mod target;

pub use effects::{alone_placement, EffectDraw, VfxPreview};

/// A pass that draws on into the scene the models left, colour and depth.
pub fn scene_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    scene: &ssbh_wgpu::SceneTarget<'_>,
    label: &'static str,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: scene.color,
            resolve_target: Some(scene.resolve),
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: scene.depth,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}
