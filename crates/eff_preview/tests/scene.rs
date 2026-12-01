//! The effect scene draws off screen: a part made from nothing shows, the same frame is the
//! same picture every time, and the set colour tints it.

use std::path::PathBuf;
use std::sync::Arc;

use eff_edit::container::{self, Container};
use eff_edit::edits::{EffMod, EmitterRoster, EmitterSlot, NewEffect, NewPart};
use eff_preview::scene::{EffectScene, Frame, Look};
use eff_preview::EffectDraw;
use glam::{Mat4, Vec3};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SIZE: u32 = 128;
/// The square test also runs on a wide target: a non-square frame must not stretch.
const WIDE: (u32, u32) = (256, 128);

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::default();
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .ok()?;
    pollster::block_on(adapter.request_device(&eff_preview::scene::device_descriptor(&adapter)))
        .ok()
}

fn made(preset: NewPart) -> Vec<u8> {
    let eff = EffMod {
        created: vec![NewEffect {
            entry_name: "made".into(),
            set_name: "P_made".into(),
        }],
        rosters: vec![EmitterRoster {
            set_name: "P_made".into(),
            entry_name: "made".into(),
            set_idx: usize::MAX,
            slots: vec![EmitterSlot {
                name: "part".into(),
                new_part: Some(preset),
                ..Default::default()
            }],
        }],
        ..Default::default()
    };
    eff_edit::export::rebuild_eff_bytes(&container::blank(Container::Eff), &eff, None).unwrap()
}

fn draw(frame: usize, colour: [f32; 4]) -> EffectDraw {
    EffectDraw {
        file: PathBuf::from("made.eff"),
        name: "made".into(),
        placements: vec![Mat4::IDENTITY; frame + 1],
        kill_at: None,
        colour,
        particle_colour: [1.0; 4],
        ink: None,
        solo: None,
        looping: None,
        rate: 1.0,
        spawn: 7,
    }
}

/// The picture of `draws` (after waiting for the file to load), as RGBA bytes.
fn picture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &mut EffectScene,
    draws: &[EffectDraw],
    bytes: &Arc<Vec<u8>>,
) -> Vec<u8> {
    picture_sized(device, queue, scene, draws, bytes, (SIZE, SIZE))
}

fn picture_sized(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &mut EffectScene,
    draws: &[EffectDraw],
    bytes: &Arc<Vec<u8>>,
    (width, height): (u32, u32),
) -> Vec<u8> {
    let overrides = [(PathBuf::from("made.eff"), Some(bytes.clone()))];
    for _ in 0..400 {
        let mut encoder = device.create_command_encoder(&Default::default());
        let drawn = scene.render(
            device,
            queue,
            &mut encoder,
            &Frame {
                width,
                height,
                draws,
                overrides: &overrides,
            },
        );
        queue.submit([encoder.finish()]);
        assert!(drawn.failures.is_empty(), "{:?}", drawn.failures);
        if !drawn.waiting {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let texture = scene.picture().expect("a picture was drawn");
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (width * height * 4) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let out = buffer.slice(..).get_mapped_range().unwrap().to_vec();
    out
}

fn scene(device: &wgpu::Device, queue: &wgpu::Queue) -> EffectScene {
    let mut scene = EffectScene::new(device, queue, FORMAT);
    scene.set_look(
        queue,
        &Look {
            floor: false,
            ..Look::default()
        },
    );
    scene.camera.frame(Vec3::new(0.0, 8.0, 0.0), 14.0);
    scene
}

/// Pixels brighter than the backdrop, and the red, green and blue they add to it.
fn lit(pixels: &[u8], backdrop: &[u8]) -> (usize, [u64; 3]) {
    let mut count = 0;
    let mut sum = [0u64; 3];
    for (p, b) in pixels.chunks_exact(4).zip(backdrop.chunks_exact(4)) {
        if (0..3).any(|c| p[c] > b[c].saturating_add(8)) {
            count += 1;
            for c in 0..3 {
                sum[c] += p[c].saturating_sub(b[c]) as u64;
            }
        }
    }
    (count, sum)
}

#[test]
fn a_part_made_from_nothing_draws_the_same_every_time_in_its_colour() {
    let Some((device, queue)) = device() else {
        eprintln!("skipped: no GPU adapter");
        return;
    };
    let bytes = Arc::new(made(NewPart::Glow));
    let mut scene = scene(&device, &queue);
    let empty = picture(&device, &queue, &mut scene, &[], &bytes);
    let white = picture(&device, &queue, &mut scene, &[draw(12, [1.0; 4])], &bytes);
    let (count, _) = lit(&white, &empty);
    assert!(count > 200, "the glow covers only {count} pixels");
    // The same frame of the same spawn is the same picture, from a fresh scene too.
    let again = picture(&device, &queue, &mut scene, &[draw(12, [1.0; 4])], &bytes);
    assert_eq!(white, again);
    let mut fresh = self::scene(&device, &queue);
    let fresh = picture(&device, &queue, &mut fresh, &[draw(12, [1.0; 4])], &bytes);
    assert_eq!(white, fresh);
    // A red set colour leaves red and takes green and blue away.
    let red = picture(
        &device,
        &queue,
        &mut scene,
        &[draw(12, [1.0, 0.0, 0.0, 1.0])],
        &bytes,
    );
    let (_, white_sum) = lit(&white, &empty);
    let (red_count, red_sum) = lit(&red, &empty);
    assert!(red_count > 100);
    assert!(
        red_sum[0] > red_sum[1] * 2 && red_sum[0] > red_sum[2] * 2,
        "{red_sum:?}"
    );
    assert!(red_sum[1] < white_sum[1], "{red_sum:?} vs {white_sum:?}");
    // Before it starts there is nothing; it changes as it plays.
    let later = picture(&device, &queue, &mut scene, &[draw(30, [1.0; 4])], &bytes);
    assert_ne!(white, later);
}

/// Every preset draws.
#[test]
fn every_preset_draws() {
    let Some((device, queue)) = device() else {
        eprintln!("skipped: no GPU adapter");
        return;
    };
    let mut scene = scene(&device, &queue);
    let empty = picture(
        &device,
        &queue,
        &mut scene,
        &[],
        &Arc::new(made(NewPart::Basic)),
    );
    for (preset, name) in eff_edit::create::PRESETS {
        let bytes = Arc::new(made(*preset));
        // A new file each time: the scene caches by file key and these are different files.
        scene.vfx.set_override(
            &device,
            &queue,
            std::path::Path::new("made.eff"),
            Some(bytes.clone()),
        );
        let pixels = picture(&device, &queue, &mut scene, &[draw(20, [1.0; 4])], &bytes);
        let (count, _) = lit(&pixels, &empty);
        assert!(count > 20, "{name} covers only {count} pixels");
    }
}

/// A particle made square (equal width and height, facing the camera) draws square, in a square
/// frame and in a wide one.
#[test]
fn a_square_particle_draws_square() {
    let Some((device, queue)) = device() else {
        eprintln!("skipped: no GPU adapter");
        return;
    };
    let bytes = Arc::new(made(NewPart::Glow));
    let looped = EffectDraw {
        placements: vec![Mat4::IDENTITY],
        looping: Some(12),
        ..draw(12, [1.0; 4])
    };
    for ((width, height), shot) in [
        ((SIZE, SIZE), draw(12, [1.0; 4])),
        (WIDE, draw(12, [1.0; 4])),
        ((SIZE, SIZE), looped.clone()),
        (WIDE, looped.clone()),
        ((704, 784), looped.clone()),
    ] {
        let mut scene = scene(&device, &queue);
        let size = (width, height);
        let empty = picture_sized(&device, &queue, &mut scene, &[], &bytes, size);
        let pixels = picture_sized(&device, &queue, &mut scene, &[shot], &bytes, size);
        let (mut x0, mut y0, mut x1, mut y1) = (width, height, 0, 0);
        for (i, (p, b)) in pixels
            .chunks_exact(4)
            .zip(empty.chunks_exact(4))
            .enumerate()
        {
            // The core, not the bloom around it: near white.
            if p[0] > 200 && p[1] > 200 && p[0] > b[0] + 100 {
                let (x, y) = (i as u32 % width, i as u32 / width);
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
        if let Some(dir) = std::env::var_os("EFF_PREVIEW_DUMP") {
            let img = image::RgbaImage::from_raw(width, height, pixels.clone()).unwrap();
            img.save(std::path::Path::new(&dir).join(format!("square_{width}x{height}.png")))
                .unwrap();
        }
        assert!(x1 > x0 && y1 > y0, "nothing drawn in {width}x{height}");
        let (w, h) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
        assert!(
            (w / h - 1.0).abs() < 0.15,
            "{w} x {h} in a {width}x{height} frame"
        );
    }
}
