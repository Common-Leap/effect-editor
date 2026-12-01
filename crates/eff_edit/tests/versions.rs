//! Every vfx version the format reader knows: a file made at that version takes new effects and
//! parts, writes them, and reads every setting back as written.
//!
//! The reader changes layout at versions 22, 36, 37, 41, 50 and 52 (see `effect_library`'s
//! `version_check` gates); these cover each side of every change. Smash Ultimate ships 22. Shaders
//! are built for Smash's layout only, so new parts at other versions are written without one and
//! the build says so.

use eff_attrs::AttrValue;
use eff_edit::container::{self, Container};
use eff_edit::edits::{
    AuthoredEdit, EffMod, EmitterFieldEdits, EmitterRoster, EmitterSlot, NewEffect, NewPart,
};

const VERSIONS: &[u16] = &[20, 21, 22, 23, 35, 36, 37, 40, 41, 49, 50, 51, 52, 53];

fn made(version: u16, container: Container) -> (Vec<u8>, EffMod) {
    let ptcl = container::blank_ptcl(version, container::SMASH_GRAPHICS_API_VERSION);
    let source = container::wrap_ptcl(&ptcl);
    let entry = if container == Container::Eff {
        "made"
    } else {
        ""
    };
    let eff = EffMod {
        created: vec![NewEffect {
            entry_name: entry.into(),
            set_name: "P_made".into(),
        }],
        rosters: vec![EmitterRoster {
            set_name: "P_made".into(),
            entry_name: entry.into(),
            set_idx: usize::MAX,
            slots: vec![
                EmitterSlot {
                    name: "glow".into(),
                    new_part: Some(NewPart::Glow),
                    ..Default::default()
                },
                EmitterSlot {
                    name: "sparks".into(),
                    depth: 1,
                    new_part: Some(NewPart::Sparks),
                    ..Default::default()
                },
            ],
        }],
        authored: vec![AuthoredEdit {
            set_name: "P_made".into(),
            entry_name: entry.into(),
            set_idx: 0,
            emitter_name: "sparks".into(),
            emitter_idx: 1,
            fields: EmitterFieldEdits {
                attrs: [
                    ("particle_data.life".to_string(), AttrValue::Int(77)),
                    ("emission.rate".to_string(), AttrValue::Float(2.5)),
                ]
                .into(),
                ..Default::default()
            },
        }],
        ..Default::default()
    };
    (source, eff)
}

#[test]
fn every_version_takes_new_effects_and_reads_them_back() {
    for &version in VERSIONS {
        for container in [Container::Eff, Container::Ptcl] {
            let (source, eff) = made(version, container);
            let (bytes, warnings) =
                eff_edit::export::rebuild_eff_bytes_reporting(&source, &eff, &|_| None)
                    .unwrap_or_else(|e| panic!("version {version}: {e:#}"));
            if version == eff_attrs::SSBU_VFX_VERSION {
                assert!(warnings.is_empty(), "{warnings:?}");
            } else {
                assert!(
                    warnings
                        .iter()
                        .any(|w| w.contains("shaders are built for Smash")),
                    "version {version}: {warnings:?}"
                );
            }
            assert_eq!(container::vfx_version(&bytes), Some(version));
            let file = effect_library::NamcoEffectFile::load(&bytes)
                .unwrap_or_else(|e| panic!("version {version}: {e}"));
            let ptcl = file.ptcl_file.as_ref().unwrap();
            assert_eq!(ptcl.vfx_version, version);
            let set = &ptcl.emitter_list.emitter_sets[0];
            assert_eq!(set.name, "P_made");
            assert_eq!(
                set.emitters[0].data.display_name(),
                "glow",
                "version {version}"
            );
            let sparks = &set.emitters[0].children[0];
            assert_eq!(sparks.data.display_name(), "sparks");
            let read = eff_attrs::read_all(&sparks.data);
            let get = |id: &str| read[eff_attrs::index_of(id).unwrap()];
            assert_eq!(get("particle_data.life").map(|v| v.as_i64()), Some(77));
            assert_eq!(get("emission.rate").map(|v| v.as_f32()), Some(2.5));
            // What the preset set comes back too, for every setting this version has.
            let expected = eff_edit::create::part_data(version, NewPart::Glow);
            let glow = eff_attrs::read_all(&set.emitters[0].data);
            let want = eff_attrs::read_all(&expected);
            for (n, attr) in eff_attrs::table().iter().enumerate() {
                // The shader and the picture are given as the file is written.
                if attr.id == "shader_references.shader_index" || attr.id == "sampler0.texture_id" {
                    continue;
                }
                match (glow[n], want[n]) {
                    (Some(a), Some(b)) => {
                        assert!(a.same(b), "version {version} {}: {a:?} {b:?}", attr.id)
                    }
                    (None, None) => {}
                    (a, b) => panic!("version {version} {}: {a:?} vs {b:?}", attr.id),
                }
            }
            if container == Container::Ptcl {
                let bare = container::unwrap_ptcl(&bytes).unwrap();
                let back = effect_library::PtclFile::load(&bare).unwrap();
                assert_eq!(back.vfx_version, version);
                assert_eq!(back.emitter_list.emitter_sets.len(), 1);
            }
        }
    }
}

/// The setting table answers per version: a setting a version does not have reads as absent,
/// and writing it does nothing, rather than writing a field into the wrong place.
#[test]
fn settings_a_version_lacks_are_absent() {
    let present: Vec<usize> = VERSIONS
        .iter()
        .map(|&v| {
            eff_attrs::read_all(&eff_attrs::blank_emitter_data(v))
                .iter()
                .filter(|a| a.is_some())
                .count()
        })
        .collect();
    // Every version has the bulk of the settings; they are not all alike.
    assert!(present.iter().all(|&n| n > 500), "{present:?}");
    let distinct: std::collections::BTreeSet<usize> = present.iter().copied().collect();
    assert!(distinct.len() > 1, "{present:?}");
    for &version in VERSIONS {
        let mut data = eff_attrs::blank_emitter_data(version);
        let read = eff_attrs::read_all(&data);
        for (n, attr) in eff_attrs::table().iter().enumerate() {
            if read[n].is_none() {
                assert!(
                    !eff_attrs::write(&mut data, attr.id, AttrValue::Int(1)),
                    "version {version} wrote {} it does not have",
                    attr.id
                );
            }
        }
    }
}

/// A version 22 file made here and edited on round trips byte for byte when nothing changes.
#[test]
fn an_unedited_rebuild_of_a_made_file_is_the_same_file() {
    for &version in VERSIONS {
        let (source, eff) = made(version, Container::Eff);
        let (bytes, _) =
            eff_edit::export::rebuild_eff_bytes_reporting(&source, &eff, &|_| None).unwrap();
        let (again, _) =
            eff_edit::export::rebuild_eff_bytes_reporting(&bytes, &EffMod::default(), &|_| None)
                .unwrap();
        assert_eq!(again, bytes, "version {version}");
    }
}
