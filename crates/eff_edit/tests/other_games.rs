//! Other games' particle files: Breath of the Wild (vfx 20), Odyssey, 3D World + Bowser's Fury and
//! Link's Awakening (22), Tears of the Kingdom (51) and Wonder (52), pulled from the user's own
//! backups into `EFF_SWITCH_EFFECTS` (one folder per game, `.ptcl` files in it).
//!
//! For every file: it passes the checks written files must pass, and every part's settings write
//! back to the bytes the game shipped. For a spread of files: every setting of a part (named or
//! raw) can be changed on its own and reads back, leaving the rest alone; an edit through the
//! export keeps every other part and every texture, model and shader byte; and new effects and
//! parts go in beside the file's own.

use std::collections::BTreeMap;
use std::path::PathBuf;

use eff_attrs::AttrValue;
use eff_edit::container;
use eff_edit::edits::{AuthoredEdit, EffMod, EmitterFieldEdits};
use effect_library::EmitterData;

fn games() -> Option<Vec<(String, Vec<PathBuf>)>> {
    let root = PathBuf::from(std::env::var_os("EFF_SWITCH_EFFECTS")?);
    let mut out = Vec::new();
    for game in std::fs::read_dir(&root).ok()?.flatten() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(game.path())
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "ptcl"))
            .collect();
        files.sort();
        out.push((game.file_name().to_string_lossy().into_owned(), files));
    }
    out.sort();
    Some(out)
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// The data block of every part (EMTR) in file order, parents first, as the file holds it.
fn part_blocks(ptcl: &[u8]) -> Vec<Vec<u8>> {
    const NONE: u32 = u32::MAX;
    let mut out = Vec::new();
    let mut at = u16::from_le_bytes([ptcl[0x16], ptcl[0x17]]) as usize;
    while &ptcl[at..at + 4] != b"ESTA" {
        at += u32_at(ptcl, at + 12) as usize;
    }
    fn emitters(ptcl: &[u8], mut at: usize, count: usize, out: &mut Vec<Vec<u8>>) {
        for n in 0..count {
            let size = u32_at(ptcl, at + 4) as usize;
            let child = u32_at(ptcl, at + 8);
            let next = u32_at(ptcl, at + 12);
            let attr = u32_at(ptcl, at + 16);
            let binary = u32_at(ptcl, at + 20);
            let children = u16::from_le_bytes([ptcl[at + 28], ptcl[at + 29]]) as usize;
            let end = if attr != NONE { attr } else { size as u32 } as usize;
            out.push(ptcl[at + binary as usize..at + end].to_vec());
            if child != NONE && children > 0 {
                emitters(ptcl, at + child as usize, children, out);
            }
            if next == NONE || n + 1 == count {
                break;
            }
            at += next as usize;
        }
    }
    let child = u32_at(ptcl, at + 8);
    let sets = u16::from_le_bytes([ptcl[at + 28], ptcl[at + 29]]) as usize;
    let mut set = at + child as usize;
    for n in 0..sets {
        let child = u32_at(ptcl, set + 8);
        let next = u32_at(ptcl, set + 12);
        let count = u16::from_le_bytes([ptcl[set + 28], ptcl[set + 29]]) as usize;
        if child != NONE && count > 0 {
            emitters(ptcl, set + child as usize, count, &mut out);
        }
        if next == NONE || n + 1 == sets {
            break;
        }
        set += next as usize;
    }
    out
}

fn parts(ptcl: &effect_library::PtclFile) -> Vec<&EmitterData> {
    fn walk<'a>(e: &'a [effect_library::structs::Emitter], out: &mut Vec<&'a EmitterData>) {
        for x in e {
            out.push(&x.data);
            walk(&x.children, out);
        }
    }
    let mut out = Vec::new();
    for set in &ptcl.emitter_list.emitter_sets {
        walk(&set.emitters, &mut out);
    }
    out
}

/// A value unlike `v` of the same kind.
fn changed(v: AttrValue) -> AttrValue {
    match v {
        AttrValue::Float(x) => AttrValue::Float(if x == 0.25 { 0.5 } else { 0.25 }),
        AttrValue::Int(x) => AttrValue::Int(if x == 1 { 0 } else { 1 }),
        AttrValue::UInt(x) => AttrValue::UInt(if x == 1 { 0 } else { 1 }),
    }
}

/// Every setting a part has, named and raw, with its value.
fn settings(data: &EmitterData, version: u16) -> BTreeMap<String, AttrValue> {
    let mut out: BTreeMap<String, AttrValue> = eff_attrs::table()
        .iter()
        .zip(eff_attrs::read_all(data))
        .filter_map(|(a, v)| Some((a.id.to_string(), v?)))
        .collect();
    out.extend(eff_attrs::raw::read(data, version));
    out
}

#[test]
fn every_part_of_every_game_writes_back_byte_for_byte() {
    let Some(games) = games() else {
        eprintln!("skipped: set EFF_SWITCH_EFFECTS to the folder of extracted games' .ptcl files");
        return;
    };
    let mut report = Vec::new();
    for (game, files) in &games {
        let (mut parts_seen, mut versions) = (0, std::collections::BTreeSet::new());
        for path in files {
            let bytes = std::fs::read(path).unwrap();
            let ptcl = effect_library::PtclFile::load(&bytes)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            versions.insert(ptcl.vfx_version);
            // The checks every written file must pass hold for the game's own files.
            let problems = eff_edit::validate::problems(&container::wrap_ptcl(&bytes));
            assert!(problems.is_empty(), "{}: {problems:?}", path.display());
            let blocks = part_blocks(&bytes);
            let read = parts(&ptcl);
            assert_eq!(blocks.len(), read.len(), "{}", path.display());
            for (n, (block, data)) in blocks.iter().zip(read).enumerate() {
                let written = data.write(ptcl.vfx_version).unwrap();
                // The block may carry alignment after the data; the data itself must match.
                assert!(
                    block.starts_with(&written) && block[written.len()..].iter().all(|b| *b == 0),
                    "{} part {n} ({}): {} bytes written, {} in the file, first difference at {:?}",
                    path.display(),
                    data.display_name(),
                    written.len(),
                    block.len(),
                    written.iter().zip(block).position(|(a, b)| a != b)
                );
                parts_seen += 1;
            }
        }
        report.push(format!(
            "{game}: {} files, {parts_seen} parts, vfx {versions:?}",
            files.len()
        ));
    }
    eprintln!("{}", report.join("\n"));
    assert!(games.iter().map(|(_, f)| f.len()).sum::<usize>() > 2000);
}

#[test]
fn every_setting_of_every_game_changes_on_its_own() {
    let Some(games) = games() else {
        eprintln!("skipped: set EFF_SWITCH_EFFECTS to the folder of extracted games' .ptcl files");
        return;
    };
    for (game, files) in &games {
        // The first part of each of a spread of files: every block layout the game uses.
        let step = (files.len() / 40).max(1);
        let mut checked = 0usize;
        for path in files.iter().step_by(step) {
            let bytes = std::fs::read(path).unwrap();
            let ptcl = effect_library::PtclFile::load(&bytes).unwrap();
            let version = ptcl.vfx_version;
            let Some(data) = parts(&ptcl).into_iter().next() else {
                continue;
            };
            let before = settings(data, version);
            assert!(before.len() > 600, "{game}: only {} settings", before.len());
            for (id, value) in &before {
                let mut edited = data.clone();
                let new = changed(*value);
                assert!(eff_attrs::write(&mut edited, id, new), "{game} {id}");
                // Through the bytes the file would hold.
                let bytes = edited.write(version).unwrap();
                let back = EmitterData::read(&mut std::io::Cursor::new(&bytes), version).unwrap();
                let after = settings(&back, version);
                let moved: Vec<&String> = after
                    .iter()
                    .filter(|(k, v)| before.get(*k).is_some_and(|b| !b.same(**v)))
                    .map(|(k, _)| k)
                    .collect();
                assert!(
                    after.get(id).is_some_and(|v| v.same(new)),
                    "{game} {}: {id} did not keep {new:?}",
                    path.display()
                );
                // One setting can be another's view (the 41+ combiner mirrors, a key table's
                // count); nothing unrelated may move.
                assert!(
                    moved.len() <= 3,
                    "{game} {}: changing {id} moved {moved:?}",
                    path.display()
                );
                checked += 1;
            }
        }
        eprintln!("{game}: {checked} setting changes checked");
    }
}

#[test]
fn an_edit_of_every_game_keeps_everything_else() {
    let Some(games) = games() else {
        eprintln!("skipped: set EFF_SWITCH_EFFECTS to the folder of extracted games' .ptcl files");
        return;
    };
    for (game, files) in &games {
        let step = (files.len() / 25).max(1);
        for path in files.iter().step_by(step) {
            let original = std::fs::read(path).unwrap();
            let source = container::wrap_ptcl(&original);
            let file = effect_library::NamcoEffectFile::load(&source).unwrap();
            let ptcl = file.ptcl_file.as_ref().unwrap();
            let Some(set) = ptcl
                .emitter_list
                .emitter_sets
                .iter()
                .find(|s| !s.emitters.is_empty())
            else {
                continue;
            };
            let part = set.emitters[0].data.display_name();
            let set_idx = ptcl
                .emitter_list
                .emitter_sets
                .iter()
                .position(|s| s.name == set.name)
                .unwrap();
            let life = settings(&set.emitters[0].data, ptcl.vfx_version)["particle_data.life"];
            let eff = EffMod {
                source_rel: "Base.ptcl".into(),
                authored: vec![AuthoredEdit {
                    set_name: set.name.clone(),
                    entry_name: String::new(),
                    set_idx,
                    emitter_name: part.clone(),
                    emitter_idx: 0,
                    fields: EmitterFieldEdits {
                        attrs: [(
                            "particle_data.life".to_string(),
                            AttrValue::Int(life.as_i64() + 7),
                        )]
                        .into(),
                        ..Default::default()
                    },
                }],
                ..Default::default()
            };
            let (bytes, warnings) =
                eff_edit::export::rebuild_eff_bytes_reporting(&source, &eff, &|_| None)
                    .unwrap_or_else(|e| panic!("{game} {}: {e:#}", path.display()));
            assert!(warnings.is_empty(), "{game}: {warnings:?}");
            assert!(
                eff_edit::validate::problems(&bytes).is_empty(),
                "{game} {}",
                path.display()
            );
            let out = container::unwrap_ptcl(&bytes).unwrap();
            let back = effect_library::PtclFile::load(&out).unwrap();
            assert_eq!(back.vfx_version, ptcl.vfx_version);
            // The edited part has its new life; every other part is the file's own, byte for byte.
            let (was, now) = (part_blocks(&original), part_blocks(&out));
            assert_eq!(was.len(), now.len(), "{game} {}", path.display());
            let edited = parts(&back)
                .iter()
                .position(|d| d.display_name() == part)
                .unwrap();
            for (n, (a, b)) in was.iter().zip(&now).enumerate() {
                if n == edited {
                    assert_ne!(a, b, "{game}: the edit is in the file");
                } else {
                    assert_eq!(a, b, "{game} {} part {n} changed", path.display());
                }
            }
            assert_eq!(
                settings(parts(&back)[edited], back.vfx_version)["particle_data.life"].as_i64(),
                life.as_i64() + 7
            );
            // Textures, models and shaders are the file's own.
            let same = |a: &Option<Vec<u8>>, b: &Option<Vec<u8>>| a == b;
            if let (Some(a), Some(b)) = (&ptcl.texture_info, &back.texture_info) {
                assert!(
                    same(&a.binary_data, &b.binary_data),
                    "{game}: textures changed"
                );
            }
            if let (Some(a), Some(b)) = (&ptcl.shader_info, &back.shader_info) {
                assert!(
                    same(&a.binary_data, &b.binary_data),
                    "{game}: shaders changed"
                );
                assert!(
                    same(&a.compute_binary, &b.compute_binary),
                    "{game}: compute changed"
                );
                if let (Some(x), Some(y)) = (&a.nested, &b.nested) {
                    assert!(x.raw[0x20..] == y.raw[0x20..] || x.raw.len() == y.raw.len());
                }
            }
        }
        eprintln!("{game}: edits checked");
    }
}

#[test]
fn every_game_takes_new_effects_and_parts() {
    use eff_edit::edits::{EmitterRoster, EmitterSlot, NewEffect, NewPart};
    let Some(games) = games() else {
        eprintln!("skipped: set EFF_SWITCH_EFFECTS to the folder of extracted games' .ptcl files");
        return;
    };
    for (game, files) in &games {
        let step = (files.len() / 8).max(1);
        for path in files.iter().step_by(step) {
            let original = std::fs::read(path).unwrap();
            let source = container::wrap_ptcl(&original);
            let file = effect_library::NamcoEffectFile::load(&source).unwrap();
            let ptcl = file.ptcl_file.as_ref().unwrap();
            let sets = ptcl.emitter_list.emitter_sets.len();
            let eff = EffMod {
                created: vec![NewEffect {
                    entry_name: String::new(),
                    set_name: "P_made".into(),
                }],
                rosters: vec![EmitterRoster {
                    set_name: "P_made".into(),
                    entry_name: String::new(),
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
                ..Default::default()
            };
            let (bytes, _) =
                eff_edit::export::rebuild_eff_bytes_reporting(&source, &eff, &|_| None)
                    .unwrap_or_else(|e| panic!("{game} {}: {e:#}", path.display()));
            let problems = eff_edit::validate::problems(&bytes);
            assert!(
                problems.is_empty(),
                "{game} {}: {problems:?}",
                path.display()
            );
            let out = container::unwrap_ptcl(&bytes).unwrap();
            let back = effect_library::PtclFile::load(&out).unwrap();
            assert_eq!(back.vfx_version, ptcl.vfx_version);
            assert_eq!(back.emitter_list.emitter_sets.len(), sets + 1, "{game}");
            let made = back
                .emitter_list
                .emitter_sets
                .iter()
                .find(|s| s.name == "P_made")
                .unwrap_or_else(|| panic!("{game}: the new effect is in the file"));
            assert_eq!(made.emitters[0].data.display_name(), "glow");
            assert_eq!(made.emitters[0].children[0].data.display_name(), "sparks");
            // The file's own parts are untouched.
            let (was, now) = (part_blocks(&original), part_blocks(&out));
            assert_eq!(now.len(), was.len() + 2, "{game} {}", path.display());
            for block in &was {
                assert!(
                    now.contains(block),
                    "{game} {}: a part changed",
                    path.display()
                );
            }
        }
        eprintln!("{game}: new effects checked");
    }
}
