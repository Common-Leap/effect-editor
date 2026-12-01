//! Shaders rebuilt for edited parts as an effect file is written.
//!
//! Some of a part's settings are compiled into its shader: the billboard type, stretching with
//! speed, how many keys a colour, opacity or size has, the offset and follow types, and more
//! (`eff_shadergen::vertex::Config`). Editing one in the file alone changes nothing in game.
//! The same goes for the pixel settings (colour and alpha combiners, texture inputs, soft
//! particle, ...). Here each part whose compiled settings changed gets a program built for its
//! new settings, keeping whichever half still fits, and the part is pointed at it.

use std::collections::HashMap;

use anyhow::{anyhow, Context, Result};
use eff_shadergen::{archive, rebuild};

/// Every part's emitter data before the edits, by set and pre-order position.
pub struct Before(Vec<Vec<Option<Vec<u8>>>>);

fn preorder<'a>(
    emitters: &'a [effect_library::structs::Emitter],
    out: &mut Vec<&'a effect_library::structs::Emitter>,
) {
    for emitter in emitters {
        out.push(emitter);
        preorder(&emitter.children, out);
    }
}

fn each_mut(
    emitters: &mut [effect_library::structs::Emitter],
    f: &mut impl FnMut(&mut effect_library::structs::Emitter),
) {
    for emitter in emitters {
        f(emitter);
        each_mut(&mut emitter.children, f);
    }
}

/// The emitter data of every part of `ptcl`, before the edits are applied.
pub fn before(ptcl: &effect_library::PtclFile) -> Before {
    let version = ptcl.vfx_version;
    Before(
        ptcl.emitter_list
            .emitter_sets
            .iter()
            .map(|set| {
                let mut parts = Vec::new();
                preorder(&set.emitters, &mut parts);
                parts.iter().map(|e| e.data.write(version).ok()).collect()
            })
            .collect(),
    )
}

/// Point every part whose compiled settings changed since `before` at a program built for them,
/// and say whether any was. A part the generator cannot rebuild keeps its own shader and is named
/// in `warnings`.
pub fn rebuild(
    ptcl: &mut effect_library::PtclFile,
    before: &Before,
    warnings: &mut Vec<String>,
) -> Result<bool> {
    let version = ptcl.vfx_version;
    let Some(binary) = ptcl
        .shader_info
        .as_ref()
        .and_then(|info| info.binary_data.clone())
        .filter(|b| !b.is_empty())
    else {
        return Ok(false);
    };
    let mut shaders: Shaders = None;
    let mut built = Built::new();
    let mut changed = false;
    let mut failed: Option<anyhow::Error> = None;
    for (set, was) in ptcl.emitter_list.emitter_sets.iter_mut().zip(&before.0) {
        let mut at = 0;
        each_mut(&mut set.emitters, &mut |emitter| {
            let original = was.get(at).cloned().flatten();
            at += 1;
            if failed.is_some() {
                return;
            }
            let Some(original) = original else { return };
            match rebuild_part(
                emitter,
                &original,
                version,
                &binary,
                &mut shaders,
                &mut built,
                warnings,
            ) {
                Ok(true) => changed = true,
                Ok(false) => {}
                Err(e) => failed = Some(e),
            }
        });
    }
    if let Some(failed) = failed {
        return Err(failed);
    }
    if changed {
        let (_, container) = shaders.context("shaders read")?;
        let info = ptcl.shader_info.as_mut().context("the file has shaders")?;
        info.binary_data = Some(container.write());
    }
    Ok(changed)
}

type Shaders = Option<(eff_wgpu::bnsh::ShaderFile, archive::Archive)>;

/// Programs added so far, by the part's own program and the code of each new half: parts with
/// the same edit share one.
type Built = HashMap<(i32, Vec<u8>, Vec<u8>), i32>;

/// Rebuild one part's vertex half if its compiled settings changed; whether it was repointed.
fn rebuild_part(
    emitter: &mut effect_library::structs::Emitter,
    original: &[u8],
    version: u16,
    binary: &[u8],
    shaders: &mut Shaders,
    built: &mut Built,
    warnings: &mut Vec<String>,
) -> Result<bool> {
    let Ok(edited) = emitter.data.write(version) else {
        return Ok(false);
    };
    if edited == original {
        return Ok(false);
    }
    if shaders.is_none() {
        let file = eff_wgpu::bnsh::ShaderFile::read(binary)
            .map_err(|e| anyhow!("reading the shaders: {e}"))?;
        let container =
            archive::Archive::read(binary).map_err(|e| anyhow!("reading the shaders: {e}"))?;
        *shaders = Some((file, container));
    }
    let (file, container) = shaders.as_mut().context("shaders read")?;
    let index = emitter.data.shader_references.shader_index;
    let name = emitter.data.display_name();
    let Some(program) = usize::try_from(index)
        .ok()
        .and_then(|i| file.programs.get(i))
    else {
        warnings.push(format!("shader:{name}: its own shader is missing"));
        return Ok(false);
    };
    let subsections: Vec<([u8; 4], Vec<u8>)> = emitter
        .subsections
        .iter()
        .filter_map(|s| Some((s.magic.as_bytes().try_into().ok()?, s.data.clone())))
        .collect();
    let part = rebuild::Part {
        original,
        edited: &edited,
        subsections: &subsections,
    };
    let (vertex, pixel) = match rebuild::program(&part, program) {
        Ok(rebuild::Whole::Same) => return Ok(false),
        Ok(rebuild::Whole::Vertex(stage)) => (Some(stage), None),
        Ok(rebuild::Whole::Pixel(stage)) => (None, Some(stage)),
        Ok(rebuild::Whole::Both { vertex, pixel }) => (Some(vertex), Some(pixel)),
        Err(why) => {
            warnings.push(format!("shader:{name}: {why}"));
            return Ok(false);
        }
    };
    let code = |stage: &Option<archive::Stage>| {
        stage
            .as_ref()
            .map(|s| [s.code.as_slice(), &s.control].concat())
            .unwrap_or_default()
    };
    let key = (index, code(&vertex), code(&pixel));
    let copy = match built.get(&key) {
        Some(&copy) => copy,
        None => {
            let mut data = container
                .program_data(index as usize)
                .context("the part's program")?;
            if let Some(stage) = vertex {
                data.stages[eff_wgpu::bnsh::STAGE_VERTEX] = Some(stage);
            }
            if let Some(stage) = pixel {
                data.stages[eff_wgpu::bnsh::STAGE_FRAGMENT] = Some(stage);
            }
            let copy = container
                .add_program(&data)
                .map_err(|e| anyhow!("adding a shader: {e}"))?;
            let copy = i32::try_from(copy).context("shader count")?;
            built.insert(key, copy);
            copy
        }
    };
    emitter.data.shader_references.shader_index = copy;
    // The serializer prefers the cached EMTR blob; clearing it re-encodes `data`.
    emitter.cached_binary = None;
    Ok(true)
}

/// Give every drawn part that has no shader of its own (a shader index below zero) one built
/// from its settings, and say whether any was. A new part starts so (`crate::create`), and an
/// editor asks for a part's shader to be built anew by setting its index to -1.
///
/// The program comes from `eff_shadergen::rebuild::fresh`. A part it cannot build for is named in
/// `warnings` and keeps no shader. Programs are shared between parts whose settings agree, as
/// the game's own files share them.
pub fn fresh_parts(
    ptcl: &mut effect_library::PtclFile,
    warnings: &mut Vec<String>,
) -> Result<bool> {
    let version = ptcl.vfx_version;
    let mut wanted = false;
    for set in &ptcl.emitter_list.emitter_sets {
        let mut parts = Vec::new();
        preorder(&set.emitters, &mut parts);
        wanted |= parts.iter().any(|e| needs_shader(&e.data));
    }
    if !wanted {
        return Ok(false);
    }
    if version != eff_attrs::SSBU_VFX_VERSION {
        warnings.push(format!(
            "shader: shaders are built for Smash Ultimate's files (vfx version {}); this file is \
             version {version}, so its new parts have none",
            eff_attrs::SSBU_VFX_VERSION
        ));
        return Ok(false);
    }
    let binary = ptcl
        .shader_info
        .as_ref()
        .and_then(|info| info.binary_data.clone())
        .filter(|b| !b.is_empty());
    let (file, mut container) = match &binary {
        Some(binary) => (
            Some(
                eff_wgpu::bnsh::ShaderFile::read(binary)
                    .map_err(|e| anyhow!("reading the shaders: {e}"))?,
            ),
            archive::Archive::read(binary).map_err(|e| anyhow!("reading the shaders: {e}"))?,
        ),
        None => (None, archive::Archive::new("effect_shaders")),
    };
    let template = file.as_ref().and_then(|f| f.programs.first());
    let mut built: HashMap<Vec<u8>, i32> = HashMap::new();
    let mut added = false;
    let mut failed: Option<anyhow::Error> = None;
    for set in &mut ptcl.emitter_list.emitter_sets {
        each_mut(&mut set.emitters, &mut |emitter| {
            if failed.is_some() || !needs_shader(&emitter.data) {
                return;
            }
            let name = emitter.data.display_name();
            let Ok(data) = emitter.data.write(version) else {
                warnings.push(format!("shader:{name}: its settings could not be written"));
                return;
            };
            let subsections: Vec<([u8; 4], Vec<u8>)> = emitter
                .subsections
                .iter()
                .filter_map(|s| Some((s.magic.as_bytes().try_into().ok()?, s.data.clone())))
                .collect();
            // Two parts whose settings agree get one program. The name is part of the data, so
            // leave it out of the key.
            let mut key = data.clone();
            let mut unnamed = emitter.data.clone();
            crate::export::set_emitter_name(&mut unnamed, "");
            if let Ok(bytes) = unnamed.write(version) {
                key = bytes;
            }
            for (magic, bytes) in &subsections {
                key.extend_from_slice(magic);
                key.extend_from_slice(bytes);
            }
            let index = match built.get(&key) {
                Some(&index) => index,
                None => match eff_shadergen::rebuild::fresh(&data, &subsections, template) {
                    Ok(program) => match container.add_program(&program) {
                        Ok(index) => {
                            let index = i32::try_from(index).unwrap_or(i32::MAX);
                            built.insert(key, index);
                            index
                        }
                        Err(e) => {
                            failed = Some(anyhow!("adding a shader: {e}"));
                            return;
                        }
                    },
                    Err(why) => {
                        warnings.push(format!("shader:{name}: {why}"));
                        return;
                    }
                },
            };
            emitter.data.shader_references.shader_index = index;
            // The serializer prefers the cached EMTR blob; clearing it re-encodes `data`.
            emitter.cached_binary = None;
            added = true;
        });
    }
    if let Some(failed) = failed {
        return Err(failed);
    }
    if added {
        let info = ptcl
            .shader_info
            .get_or_insert_with(|| effect_library::ptcl_file::ShaderInfo {
                binary_data: None,
                compute_binary: None,
                section_offset: 0,
                compute_section_offset: None,
                variations: Vec::new(),
                nested: None,
            });
        info.binary_data = Some(container.write());
    }
    Ok(added)
}

/// Whether a part draws and has no shader to draw with.
fn needs_shader(data: &effect_library::EmitterData) -> bool {
    data.shader_references.shader_index < 0 && data.emitter_info.is_particle_draw != 0
}

/// A written `.eff` with its shader archives laid out again when one leaves too little room
/// after its code: the game always keeps more than 0x400 bytes there, and effect_library's
/// writer does not. A file that cannot be read this way is returned as it is.
pub fn keep_pool_slack(eff: Vec<u8>) -> Vec<u8> {
    let tight = archive::eff_ptcl_range(&eff)
        .and_then(|range| archive::ptcl_archives(&eff[range.clone()]).map(|at| (range, at)))
        .map(|(range, at)| {
            let ptcl = &eff[range];
            std::iter::once(at.graphics)
                .chain(at.compute)
                .any(|archive| !archive::pool_slack_ok(&ptcl[archive]))
        });
    match tight {
        Ok(true) => archive::rewrite_eff(&eff).unwrap_or(eff),
        _ => eff,
    }
}

#[cfg(test)]
mod tests;
