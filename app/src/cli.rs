//! What the program does without a window: check a file, or draw one frame of an effect.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};
use eff_editor::document::{BuildState, Document};

/// `--check FILE`: open, build and validate. Prints the file's effects, parts, textures, notes
/// and problems; fails when there are problems.
pub fn check(path: &Path) -> Result<()> {
    let mut doc = Document::open(path)?;
    if let BuildState::Failed(why) = doc.finish_build().clone() {
        bail!("{why}");
    }
    let view = doc.view();
    let parts: usize = view
        .ptcl
        .emitter_sets
        .iter()
        .map(|s| s.emitters.len())
        .sum();
    println!(
        "{}: vfx {}, {} effects, {parts} parts, {} textures",
        path.display(),
        doc.vfx_version(),
        view.ptcl.emitter_sets.len(),
        view.ptcl.bntx_textures.len()
    );
    let built = doc.built();
    for note in &built.warnings {
        println!("note: {note}");
    }
    for problem in &built.problems {
        println!("problem: {problem}");
    }
    if !built.problems.is_empty() {
        bail!("{} problems", built.problems.len());
    }
    Ok(())
}

/// `--render FILE EFFECT FRAME OUT.png [WIDTH HEIGHT]`: frame FRAME of EFFECT (an entry or set
/// name) drawn by the same scene the editor's view uses, written as a PNG.
pub fn render(args: &[String]) -> Result<()> {
    let [file, effect, frame, out, rest @ ..] = args else {
        bail!("usage: --render FILE EFFECT FRAME OUT.png [WIDTH HEIGHT]");
    };
    let frame: usize = frame.parse().context("FRAME is a whole number")?;
    let (width, height) = match rest {
        [w, h, ..] => (w.parse()?, h.parse()?),
        _ => (768u32, 768u32),
    };
    let width = width.div_ceil(64) * 64;
    let bytes = std::fs::read(file).with_context(|| format!("reading {file}"))?;
    let bytes = match eff_edit::container::detect(&bytes) {
        Some(eff_edit::container::Container::Ptcl) => eff_edit::container::wrap_ptcl(&bytes),
        Some(_) => bytes,
        None => bail!("{file} is not an effect file"),
    };
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .map_err(|e| anyhow!("no GPU: {e}"))?;
    let (device, queue) = pollster::block_on(
        adapter.request_device(&eff_preview::scene::device_descriptor(&adapter)),
    )?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut scene = eff_preview::scene::EffectScene::new(&device, &queue, format);
    scene.set_look(
        &queue,
        &eff_preview::scene::Look {
            floor: false,
            ..Default::default()
        },
    );
    scene.camera.frame(glam::Vec3::new(0.0, 8.0, 0.0), 14.0);
    let key = PathBuf::from("render.eff");
    let shot = eff_editor::viewport::Shot {
        file: key.clone(),
        bytes: Arc::new(bytes),
        name: effect.clone(),
        frame,
        looping: false,
        solo: None,
        spawn: 0,
        colour: [1.0; 4],
    };
    let draws = [eff_editor::viewport::draw_of(&shot)];
    let overrides = [(key, Some(shot.bytes.clone()))];
    for _ in 0..1000 {
        let mut encoder = device.create_command_encoder(&Default::default());
        let drawn = scene.render(
            &device,
            &queue,
            &mut encoder,
            &eff_preview::scene::Frame {
                width,
                height,
                draws: &draws,
                overrides: &overrides,
            },
        );
        queue.submit([encoder.finish()]);
        for failure in &drawn.failures {
            eprintln!("skipped a shader: {failure}");
        }
        if !drawn.waiting {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let texture = scene.picture().context("nothing was drawn")?;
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
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let pixels = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|e| anyhow!("{e:?}"))?
        .to_vec();
    let image = image::RgbaImage::from_raw(width, height, pixels).context("picture size")?;
    image.save(out).with_context(|| format!("writing {out}"))?;
    println!("{out}: {effect} at frame {frame}, {width}x{height}");
    Ok(())
}
