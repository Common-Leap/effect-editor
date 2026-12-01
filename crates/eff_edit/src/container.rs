//! The two ways an effect file is stored, and new empty ones.
//!
//! Smash wraps its particle data (a `VFXB` PTCL) in an `EFFN` file whose tables name the effects
//! the game spawns. Other games built on the same `nn::vfx` runtime ship the PTCL on its own
//! (`.ptcl`). Everything in this crate works on the wrapped form; a bare PTCL is wrapped in an
//! entry-less `EFFN` for the trip ([`wrap_ptcl`]) and unwrapped again on the way out
//! ([`unwrap_ptcl`]), with its own bytes carried through verbatim so an unedited file comes back
//! byte for byte.

use anyhow::{anyhow, bail, Result};

/// How a file stores its particle data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    /// Smash's `.eff`: an `EFFN` header with entry tables, then the PTCL.
    Eff,
    /// A bare `VFXB` PTCL.
    Ptcl,
}

impl Container {
    /// The file's own extension.
    pub fn extension(self) -> &'static str {
        match self {
            Container::Eff => "eff",
            Container::Ptcl => "ptcl",
        }
    }
}

/// What `bytes` are, by their magic.
pub fn detect(bytes: &[u8]) -> Option<Container> {
    match bytes.get(..4)? {
        b"EFFN" => Some(Container::Eff),
        b"VFXB" => Some(Container::Ptcl),
        _ => None,
    }
}

const PAGE: usize = 0x1000;

/// `ptcl` inside an `EFFN` with no entries, the PTCL bytes untouched on the first page.
pub fn wrap_ptcl(ptcl: &[u8]) -> Vec<u8> {
    let mut eff = Vec::with_capacity(PAGE + ptcl.len());
    eff.extend_from_slice(b"EFFN");
    eff.extend_from_slice(&0x0002_0000u32.to_le_bytes());
    eff.extend_from_slice(&0u16.to_le_bytes()); // entries
    eff.extend_from_slice(&0u16.to_le_bytes()); // external models
    eff.extend_from_slice(&0u16.to_le_bytes()); // parts of multi-part effects
    eff.extend_from_slice(&1u16.to_le_bytes()); // the PTCL's page
    eff.resize(PAGE, 0);
    eff.extend_from_slice(ptcl);
    eff
}

/// The PTCL an `.eff` carries, as long as its own header says it is.
pub fn unwrap_ptcl(eff: &[u8]) -> Result<Vec<u8>> {
    let pages = eff
        .get(14..16)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| anyhow!("the file is too short to be an effect file"))?;
    if pages == 0xFFFF {
        bail!("the file has no particle data");
    }
    let at = pages as usize * PAGE;
    if eff.get(at..at + 8) != Some(b"VFXB    ") {
        bail!("the particle data is not where the header says");
    }
    let size = eff
        .get(at + 0x1c..at + 0x20)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize)
        .ok_or_else(|| anyhow!("the particle data is cut short"))?;
    eff.get(at..at + size)
        .map(<[u8]>::to_vec)
        .ok_or_else(|| anyhow!("the particle data is cut short"))
}

/// The vfx version Smash Ultimate's files are, and the graphics API version they carry.
pub const SMASH_VFX_VERSION: u16 = 0x16;
pub const SMASH_GRAPHICS_API_VERSION: u16 = 0x0400;

/// An empty PTCL: the header alone, no effects, textures, models or shaders. Sections are added
/// as the file gains something to put in them.
pub fn blank_ptcl(vfx_version: u16, graphics_api_version: u16) -> Vec<u8> {
    let mut ptcl = Vec::with_capacity(0x40);
    ptcl.extend_from_slice(b"VFXB    ");
    ptcl.extend_from_slice(&graphics_api_version.to_le_bytes());
    ptcl.extend_from_slice(&vfx_version.to_le_bytes());
    ptcl.extend_from_slice(&0xFEFFu16.to_le_bytes()); // little endian
    ptcl.push(0x0c); // 4096-byte alignment
    ptcl.push(64); // 64-bit addresses
    ptcl.extend_from_slice(&0x20u32.to_le_bytes()); // the name, right after the header
    ptcl.extend_from_slice(&0u16.to_le_bytes()); // flag
    ptcl.extend_from_slice(&0x40u16.to_le_bytes()); // first section
    ptcl.extend_from_slice(&0u32.to_le_bytes()); // relocation table
    ptcl.extend_from_slice(&0x40u32.to_le_bytes()); // file size
    ptcl.resize(0x40, 0);
    ptcl
}

/// An empty file of `container` at Smash's version.
pub fn blank(container: Container) -> Vec<u8> {
    let ptcl = blank_ptcl(SMASH_VFX_VERSION, SMASH_GRAPHICS_API_VERSION);
    match container {
        Container::Eff => wrap_ptcl(&ptcl),
        Container::Ptcl => ptcl,
    }
}

/// The vfx version of a file of either kind.
pub fn vfx_version(bytes: &[u8]) -> Option<u16> {
    let at = match detect(bytes)? {
        Container::Ptcl => 0,
        Container::Eff => {
            let pages = u16::from_le_bytes(bytes.get(14..16)?.try_into().ok()?);
            pages as usize * PAGE
        }
    };
    Some(u16::from_le_bytes(
        bytes.get(at + 10..at + 12)?.try_into().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_file_of_either_kind_loads_empty() {
        for container in [Container::Eff, Container::Ptcl] {
            let bytes = blank(container);
            assert_eq!(detect(&bytes), Some(container));
            assert_eq!(vfx_version(&bytes), Some(SMASH_VFX_VERSION));
            let eff = match container {
                Container::Eff => bytes.clone(),
                Container::Ptcl => wrap_ptcl(&bytes),
            };
            let file = effect_library::NamcoEffectFile::load(&eff).unwrap();
            assert!(file.entries.is_empty());
            let ptcl = file.ptcl_file.unwrap();
            assert_eq!(ptcl.vfx_version, SMASH_VFX_VERSION);
            assert!(ptcl.emitter_list.emitter_sets.is_empty());
            assert!(ptcl.texture_info.is_none() && ptcl.shader_info.is_none());
        }
    }

    #[test]
    fn wrapping_carries_the_ptcl_through_byte_for_byte() {
        let ptcl = blank_ptcl(0x28, 0x0400);
        let eff = wrap_ptcl(&ptcl);
        assert_eq!(unwrap_ptcl(&eff).unwrap(), ptcl);
        assert_eq!(vfx_version(&eff), Some(0x28));
        assert!(unwrap_ptcl(b"EFFN\0\0\0\0\0\0\0\0\0\0\xff\xff").is_err());
        assert!(unwrap_ptcl(&eff[..0x1010]).is_err());
        assert_eq!(detect(b"nope"), None);
    }
}
