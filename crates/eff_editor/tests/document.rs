//! The document: edits, undo and redo, parts, effects, textures, saving, on new files and on the
//! game's.

use eff_attrs::AttrValue;
use eff_edit::container::Container;
use eff_edit::edits::NewPart;
use eff_editor::document::{BuildState, Document, Key, KeyTable, PartRef};

fn built(doc: &mut Document) -> &mut Document {
    assert_eq!(doc.finish_build(), &BuildState::Ready);
    doc
}

fn part_names(doc: &Document, set: usize) -> Vec<String> {
    doc.view().ptcl.emitter_sets[set]
        .emitters
        .iter()
        .map(|p| format!("{}{}", "-".repeat(p.depth as usize), p.name))
        .collect()
}

#[test]
fn a_new_file_gets_an_effect_with_a_part_that_has_a_shader() {
    let mut doc = Document::new_file(Container::Eff);
    assert!(doc.is_dirty());
    assert_eq!(doc.title(), "Untitled.eff");
    let set = doc.add_effect("my_glow", NewPart::Glow).unwrap();
    built(&mut doc);
    assert_eq!(doc.view().entries[0].name, "my_glow");
    assert_eq!(doc.view().ptcl.emitter_sets[set].name, "P_my_glow");
    let at = PartRef { set, part: 0 };
    let index = doc
        .attr(at, "shader_references.shader_index")
        .unwrap()
        .as_i64();
    assert_eq!(index, 0);
    assert!(doc.built().problems.is_empty());
    assert!(
        doc.add_effect("MY_GLOW", NewPart::Basic).is_err(),
        "names are case-blind"
    );
    assert!(doc.add_effect("  ", NewPart::Basic).is_err());
}

#[test]
fn a_bare_ptcl_names_its_effects_by_set() {
    let mut doc = Document::new_file(Container::Ptcl);
    let set = doc.add_effect("Puff", NewPart::Smoke).unwrap();
    built(&mut doc);
    assert_eq!(doc.view().ptcl.emitter_sets[set].name, "Puff");
    assert!(doc.view().entries.is_empty());
    let bytes = doc.file_bytes().unwrap();
    assert_eq!(&bytes[..4], b"VFXB");
}

#[test]
fn settings_edit_reset_undo_and_redo() {
    let mut doc = Document::new_file(Container::Eff);
    let set = doc.add_effect("e", NewPart::Basic).unwrap();
    let at = PartRef { set, part: 0 };
    let rate = doc.attr(at, "emission.rate").unwrap().as_f32();
    let dressed = doc.edited_count(at);
    assert_eq!(dressed, 0, "a new part starts with nothing edited");
    doc.set_attr(at, "emission.rate", AttrValue::Float(rate + 4.0))
        .unwrap();
    built(&mut doc);
    assert_eq!(doc.attr(at, "emission.rate").unwrap().as_f32(), rate + 4.0);
    assert!(doc.is_edited(at, "emission.rate"));
    assert_eq!(doc.edited_count(at), dressed + 1);
    doc.undo();
    built(&mut doc);
    assert_eq!(doc.attr(at, "emission.rate").unwrap().as_f32(), rate);
    doc.redo();
    built(&mut doc);
    assert_eq!(doc.attr(at, "emission.rate").unwrap().as_f32(), rate + 4.0);
    doc.reset_attr(at, "emission.rate").unwrap();
    built(&mut doc);
    assert_eq!(doc.attr(at, "emission.rate").unwrap().as_f32(), rate);
    assert!(!doc.is_edited(at, "emission.rate"));
    assert_eq!(doc.edited_count(at), dressed);
    // Undo after reset brings the edit back; a new edit drops the redo.
    doc.undo();
    assert!(doc.can_redo());
    doc.set_attr(at, "particle_data.life", AttrValue::Int(99))
        .unwrap();
    assert!(!doc.can_redo());
    assert!(doc
        .set_attr(at, "no.such.setting", AttrValue::Int(1))
        .is_err());
    assert!(doc
        .set_attr(at, "emission.rate", AttrValue::Float(f32::NAN))
        .is_err());
}

#[test]
fn an_edit_that_changes_nothing_is_not_an_undo_step() {
    let mut doc = Document::new_file(Container::Eff);
    let set = doc.add_effect("e", NewPart::Basic).unwrap();
    let at = PartRef { set, part: 0 };
    doc.set_attr(at, "particle_data.life", AttrValue::Int(5))
        .unwrap();
    let steps = |d: &Document| d.can_undo();
    assert!(steps(&doc));
    doc.undo();
    doc.undo();
    assert!(!doc.can_undo());
    doc.redo();
    doc.redo();
    doc.set_attr(at, "particle_data.life", AttrValue::Int(5))
        .unwrap();
    assert!(
        !doc.can_redo(),
        "the same value is no new step, and redo is spent"
    );
}

#[test]
fn key_tables_write_their_keys_and_count() {
    let mut doc = Document::new_file(Container::Eff);
    let set = doc.add_effect("e", NewPart::Basic).unwrap();
    let at = PartRef { set, part: 0 };
    let keys = vec![
        Key {
            time: 0.0,
            value: [0.0; 3],
        },
        Key {
            time: 0.25,
            value: [1.0; 3],
        },
        Key {
            time: 0.8,
            value: [0.5; 3],
        },
        Key {
            time: 1.0,
            value: [0.0; 3],
        },
    ];
    doc.set_keys(at, KeyTable::Alpha0, &keys).unwrap();
    built(&mut doc);
    assert_eq!(doc.keys(at, KeyTable::Alpha0), keys);
    assert!(doc.set_keys(at, KeyTable::Alpha0, &[]).is_err());
    assert!(doc.set_keys(at, KeyTable::Alpha0, &[keys[0]; 9]).is_err());
}

#[test]
fn parts_are_added_nested_duplicated_moved_renamed_and_removed() {
    let mut doc = Document::new_file(Container::Eff);
    let set = doc.add_effect("e", NewPart::Basic).unwrap();
    doc.add_part(set, NewPart::Glow, None).unwrap();
    built(&mut doc);
    assert_eq!(part_names(&doc, set), ["basic", "glow"]);
    let child = doc.add_part(set, NewPart::Sparks, Some(0)).unwrap();
    built(&mut doc);
    assert_eq!(child.part, 1);
    assert_eq!(part_names(&doc, set), ["basic", "-sparks", "glow"]);
    assert!(
        doc.add_part(set, NewPart::Basic, Some(1)).is_err(),
        "no grandchildren"
    );
    // Edits follow a part through a copy and a rename.
    doc.set_attr(
        PartRef { set, part: 0 },
        "particle_data.life",
        AttrValue::Int(77),
    )
    .unwrap();
    let copy = doc.duplicate_part(PartRef { set, part: 0 }).unwrap();
    built(&mut doc);
    assert_eq!(
        part_names(&doc, set),
        ["basic", "-sparks", "basic_copy", "-sparks_copy", "glow"]
    );
    assert_eq!(copy.part, 2);
    assert_eq!(doc.attr(copy, "particle_data.life").unwrap().as_i64(), 77);
    doc.rename_part(copy, "core").unwrap();
    built(&mut doc);
    assert_eq!(doc.attr(copy, "particle_data.life").unwrap().as_i64(), 77);
    assert!(
        doc.rename_part(copy, "glow").is_err(),
        "names are unique in an effect"
    );
    // Moving takes children along and stays among siblings.
    let moved = doc.move_part(PartRef { set, part: 0 }, false).unwrap();
    built(&mut doc);
    assert_eq!(
        part_names(&doc, set),
        ["core", "-sparks_copy", "basic", "-sparks", "glow"]
    );
    assert_eq!(moved.part, 2);
    let moved = doc.move_part(PartRef { set, part: 4 }, true).unwrap();
    built(&mut doc);
    assert_eq!(
        part_names(&doc, set),
        ["core", "-sparks_copy", "glow", "basic", "-sparks"]
    );
    assert_eq!(moved.part, 2);
    // A child does not move out of its parent.
    doc.move_part(PartRef { set, part: 1 }, true).unwrap();
    built(&mut doc);
    assert_eq!(part_names(&doc, set)[1], "-sparks_copy");
    doc.remove_part(PartRef { set, part: 3 }).unwrap();
    built(&mut doc);
    assert_eq!(part_names(&doc, set), ["core", "-sparks_copy", "glow"]);
    doc.remove_part(PartRef { set, part: 0 }).unwrap();
    doc.remove_part(PartRef { set, part: 0 }).unwrap_err();
    built(&mut doc);
    assert_eq!(part_names(&doc, set), ["glow"]);
    assert!(doc.built().problems.is_empty());
    assert!(
        doc.built().warnings.is_empty(),
        "{:?}",
        doc.built().warnings
    );
}

#[test]
fn saving_writes_the_file_and_it_reopens_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("made.eff");
    let mut doc = Document::new_file(Container::Eff);
    assert!(doc.save(None).is_err(), "a new file needs a place");
    let set = doc.add_effect("made", NewPart::Ring).unwrap();
    doc.set_attr(
        PartRef { set, part: 0 },
        "particle_data.life",
        AttrValue::Int(42),
    )
    .unwrap();
    doc.save(Some(&path)).unwrap();
    assert!(!doc.is_dirty());
    assert_eq!(doc.title(), "made.eff");
    let mut again = Document::open(&path).unwrap();
    built(&mut again);
    assert_eq!(
        again
            .attr(PartRef { set: 0, part: 0 }, "particle_data.life")
            .unwrap()
            .as_i64(),
        42
    );
    assert!(!again.is_dirty());
    // An unedited file saves byte for byte.
    let before = std::fs::read(&path).unwrap();
    again.save(None).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(Document::from_bytes(b"not an effect".to_vec(), None).is_err());
}

fn corpus_file(rel: &str) -> Option<std::path::PathBuf> {
    let root =
        std::env::var_os("EFF_CORPUS_ROOT").or_else(|| std::env::var_os("VISIONARY_EFF_ROOT"))?;
    let path = std::path::PathBuf::from(root).join(rel);
    path.is_file().then_some(path)
}

/// On a game file: an unedited save is the file byte for byte, a part's setting and its parts
/// change, a texture cannot be removed while drawn, and everything else is kept.
#[test]
fn a_game_file_edits_and_saves() {
    let Some(path) = corpus_file("effect/fighter/mario/ef_mario.eff") else {
        eprintln!("skipped: set EFF_CORPUS_ROOT to the folder holding effect/");
        return;
    };
    let original = std::fs::read(&path).unwrap();
    let mut doc = Document::from_bytes(original.clone(), None).unwrap();
    assert_eq!(doc.file_bytes().unwrap(), original);
    let sets = doc.view().ptcl.emitter_sets.len();
    let set = (0..sets)
        .find(|&s| doc.view().ptcl.emitter_sets[s].emitters.len() >= 2)
        .unwrap();
    let at = PartRef { set, part: 0 };
    doc.set_attr(at, "particle_data.life", AttrValue::Int(123))
        .unwrap();
    doc.add_part(set, NewPart::Sparks, None).unwrap();
    built(&mut doc);
    assert_eq!(doc.attr(at, "particle_data.life").unwrap().as_i64(), 123);
    assert!(doc.built().problems.is_empty());
    assert_eq!(doc.view().ptcl.emitter_sets.len(), sets);
    let texture = doc.view().ptcl.bntx_textures.iter().find(|t| {
        let id = t.id;
        doc.view()
            .ptcl
            .emitter_sets
            .iter()
            .flat_map(|s| &s.emitters)
            .any(|p| {
                p.attrs[eff_attrs::index_of("sampler0.texture_id").unwrap()].map(|v| v.as_u64())
                    == id
            })
    });
    let name = texture.unwrap().tex_name.clone();
    let err = doc.remove_texture(&name).unwrap_err().to_string();
    assert!(err.contains("is drawn by"), "{err}");
    let bytes = doc.file_bytes().unwrap();
    assert!(eff_edit::validate::problems(&bytes).is_empty());
}

/// A bare `.ptcl` opens, saves unedited byte for byte, and saves edited as a `.ptcl`.
#[test]
fn a_bare_ptcl_round_trips() {
    let Some(path) = corpus_file("effect/fighter/mario/ef_mario.eff") else {
        eprintln!("skipped: set EFF_CORPUS_ROOT to the folder holding effect/");
        return;
    };
    let eff = std::fs::read(&path).unwrap();
    let ptcl = eff_edit::container::unwrap_ptcl(&eff).unwrap();
    let mut doc = Document::from_bytes(ptcl.clone(), None).unwrap();
    assert_eq!(doc.container, Container::Ptcl);
    assert_eq!(doc.file_bytes().unwrap(), ptcl);
    let sets = doc.view().ptcl.emitter_sets.len();
    assert!(sets > 10);
    doc.set_attr(
        PartRef { set: 3, part: 0 },
        "particle_data.life",
        AttrValue::Int(9),
    )
    .unwrap();
    let edited = doc.file_bytes().unwrap();
    assert_eq!(&edited[..4], b"VFXB");
    let back = effect_library::PtclFile::load(&edited).unwrap();
    assert_eq!(back.emitter_list.emitter_sets.len(), sets);
    assert_eq!(
        back.emitter_list.emitter_sets[3].emitters[0]
            .data
            .particle_data
            .life,
        9
    );
}

#[test]
fn a_drag_is_one_undo_step() {
    let mut doc = Document::new_file(Container::Eff);
    let set = doc.add_effect("e", NewPart::Basic).unwrap();
    let at = PartRef { set, part: 0 };
    let start = doc.attr(at, "emission.rate").unwrap().as_f32();
    for step in 1..=20 {
        doc.set_attrs_in(
            Some("rate"),
            at,
            &[(
                "emission.rate".into(),
                AttrValue::Float(start + step as f32),
            )],
        )
        .unwrap();
    }
    doc.end_gesture();
    built(&mut doc);
    assert_eq!(
        doc.attr(at, "emission.rate").unwrap().as_f32(),
        start + 20.0
    );
    doc.undo();
    built(&mut doc);
    assert_eq!(
        doc.attr(at, "emission.rate").unwrap().as_f32(),
        start,
        "one step undoes the drag"
    );
    // The shown file is always the newest edits' once building settles, however fast they come.
    for step in 0..30 {
        doc.set_attr(at, "particle_data.life", AttrValue::Int(10 + step))
            .unwrap();
        doc.poll();
    }
    built(&mut doc);
    assert_eq!(doc.attr(at, "particle_data.life").unwrap().as_i64(), 39);
}

#[test]
fn a_game_parts_section_bytes_are_recorded_against_the_file() {
    let Some(path) = corpus_file("effect/fighter/mario/ef_mario.eff") else {
        eprintln!("skipped: set EFF_CORPUS_ROOT to the folder holding effect/");
        return;
    };
    let mut doc = Document::open(&path).unwrap();
    let (at, index, data) = doc
        .view()
        .ptcl
        .emitter_sets
        .iter()
        .enumerate()
        .flat_map(|(s, set)| {
            set.emitters
                .iter()
                .enumerate()
                .map(move |(p, part)| (s, p, part))
        })
        .find_map(|(set, part, def)| {
            let (index, section) = def
                .subsections
                .iter()
                .enumerate()
                .find(|(_, s)| s.data.len() >= 8)?;
            Some((PartRef { set, part }, index, section.data.clone()))
        })
        .expect("some Mario part has a section");
    let mut changed = data.clone();
    changed[4] ^= 0x01;
    doc.set_section_data(None, at, index, &changed).unwrap();
    built(&mut doc);
    assert_eq!(doc.part(at).unwrap().subsections[index].data, changed);
    assert_eq!(doc.edits().authored[0].fields.subsections[0].bytes.len(), 1);
    // Back to the file's own bytes, nothing is recorded.
    doc.set_section_data(None, at, index, &data).unwrap();
    assert!(doc.edits().authored.is_empty());
    assert!(doc.set_section_data(None, at, index, &data[1..]).is_err());
    // A part made here has no sections of the file's own.
    let made = doc.add_part(at.set, NewPart::Basic, None).unwrap();
    built(&mut doc);
    assert!(doc.set_section_data(None, made, 0, &[0; 4]).is_err());
}

#[test]
fn a_multi_part_effects_start_frames_and_bones_change() {
    let Some(path) = corpus_file("effect/fighter/mario/ef_mario.eff") else {
        eprintln!("skipped: set EFF_CORPUS_ROOT to the folder holding effect/");
        return;
    };
    let mut doc = Document::open(&path).unwrap();
    let Some(entry) = doc
        .view()
        .entries
        .iter()
        .find(|e| !e.variants.is_empty())
        .cloned()
    else {
        eprintln!("Mario has no multi-part effect");
        return;
    };
    let was = entry.variants[0].start_frame;
    doc.set_variant(&entry.name, 0, was + 7, "haver").unwrap();
    built(&mut doc);
    let now = doc
        .view()
        .entries
        .iter()
        .find(|e| e.name == entry.name)
        .unwrap()
        .clone();
    assert_eq!(now.variants[0].start_frame, was + 7);
    assert_eq!(now.variants[0].bone, "haver");
    assert_eq!(now.variants.len(), entry.variants.len());
    assert!(doc.built().problems.is_empty());
    assert!(doc.set_variant(&entry.name, 99, 0, "").is_err());
    assert!(doc.set_variant("no_such_effect", 0, 0, "").is_err());
    doc.undo();
    built(&mut doc);
    let back = doc
        .view()
        .entries
        .iter()
        .find(|e| e.name == entry.name)
        .unwrap()
        .clone();
    assert_eq!(back.variants[0].start_frame, was);
}

#[test]
fn a_new_part_is_drawn_with_its_presets_picture() {
    let mut doc = Document::new_file(Container::Eff);
    let set = doc.add_effect("e", NewPart::Glow).unwrap();
    let sparks = doc.add_part(set, NewPart::Sparks, None).unwrap();
    let more = doc.add_part(set, NewPart::Glow, None).unwrap();
    built(&mut doc);
    let names: Vec<&str> = doc
        .view()
        .ptcl
        .bntx_textures
        .iter()
        .map(|t| t.tex_name.as_str())
        .collect();
    assert_eq!(names.len(), 2, "one texture per pattern, shared: {names:?}");
    let id = |name: &str| {
        doc.view()
            .ptcl
            .bntx_textures
            .iter()
            .find(|t| t.tex_name == name)
            .unwrap()
            .id
            .unwrap()
    };
    let slot = |at: PartRef| doc.attr(at, "sampler0.texture_id").unwrap().as_u64();
    assert_eq!(slot(PartRef { set, part: 0 }), id("eed_soft_dot"));
    assert_eq!(slot(more), id("eed_soft_dot"));
    assert_eq!(slot(sparks), id("eed_streak"));
    assert!(doc.built().problems.is_empty() && doc.built().warnings.is_empty());
}
