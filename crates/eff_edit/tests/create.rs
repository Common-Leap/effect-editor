//! Effects made from nothing: in an empty `.eff`, an empty `.ptcl` and a game file. Each comes
//! out loadable, valid, with its parts drawn by a shader built from their settings that the
//! preview's translator accepts.

use eff_edit::container::{self, Container};
use eff_edit::edits::{
    AuthoredEdit, EffMod, EmitterFieldEdits, EmitterRoster, EmitterSlot, NewEffect, NewPart,
};
use eff_wgpu::maxwell::{decode::decode_program, wgsl};

fn new_effect(entry: &str, set: &str, parts: &[(&str, NewPart, u8)]) -> EffMod {
    EffMod {
        source_rel: "effect/fighter/mario/ef_mario.eff".into(),
        created: vec![NewEffect {
            entry_name: entry.into(),
            set_name: set.into(),
        }],
        rosters: vec![EmitterRoster {
            set_name: set.into(),
            entry_name: entry.into(),
            set_idx: usize::MAX,
            slots: parts
                .iter()
                .map(|(name, preset, depth)| EmitterSlot {
                    name: (*name).into(),
                    depth: *depth,
                    new_part: Some(*preset),
                    ..Default::default()
                })
                .collect(),
        }],
        ..Default::default()
    }
}

fn parts_of(set: &effect_library::structs::EmitterSet) -> Vec<&effect_library::structs::Emitter> {
    fn walk<'a>(
        emitters: &'a [effect_library::structs::Emitter],
        out: &mut Vec<&'a effect_library::structs::Emitter>,
    ) {
        for e in emitters {
            out.push(e);
            walk(&e.children, out);
        }
    }
    let mut out = Vec::new();
    walk(&set.emitters, &mut out);
    out
}

/// Every graphics program of `file` translates to WGSL that naga accepts: what the preview
/// draws a part with.
fn assert_programs_translate(file: &effect_library::NamcoEffectFile) -> usize {
    let ptcl = file.ptcl_file.as_ref().unwrap();
    let binary = ptcl
        .shader_info
        .as_ref()
        .and_then(|s| s.binary_data.as_ref())
        .expect("the file has shaders");
    let shaders = eff_wgpu::bnsh::ShaderFile::read(binary).expect("the shaders read");
    for (p, program) in shaders.programs.iter().enumerate() {
        for (stage, kind) in [
            (eff_wgpu::bnsh::STAGE_VERTEX, wgsl::StageKind::Vertex),
            (eff_wgpu::bnsh::STAGE_FRAGMENT, wgsl::StageKind::Fragment),
        ] {
            let code = &program.stages[stage].as_ref().expect("both halves").code;
            let insts = decode_program(&code[0x50..]);
            let t = wgsl::translate(kind, &insts)
                .unwrap_or_else(|e| panic!("program {p} {kind:?}: {e}"));
            let module = naga::front::wgsl::parse_str(&t.source)
                .unwrap_or_else(|e| panic!("program {p}: {}", e.emit_to_string(&t.source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("program {p}: {}", e.emit_to_string(&t.source)));
        }
    }
    shaders.programs.len()
}

#[test]
fn an_effect_made_in_an_empty_eff_loads_draws_and_validates() {
    let source = container::blank(Container::Eff);
    let eff = new_effect(
        "my_spark",
        "P_MySpark",
        &[
            ("core", NewPart::Glow, 0),
            ("sparks", NewPart::Sparks, 0),
            ("trail", NewPart::Basic, 1),
        ],
    );
    let (bytes, warnings) =
        eff_edit::export::rebuild_eff_bytes_reporting(&source, &eff, &|_| None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(
        eff_edit::validate::problems(&bytes).is_empty(),
        "{:?}",
        eff_edit::validate::problems(&bytes)
    );
    let file = effect_library::NamcoEffectFile::load(&bytes).unwrap();
    assert_eq!(file.entry_names, vec!["my_spark".to_string()]);
    assert_eq!(file.entries[0].emitter_set_id, 1);
    let ptcl = file.ptcl_file.as_ref().unwrap();
    let set = &ptcl.emitter_list.emitter_sets[0];
    assert_eq!(set.name, "P_MySpark");
    let parts = parts_of(set);
    let names: Vec<String> = parts.iter().map(|p| p.data.display_name()).collect();
    assert_eq!(names, ["core", "sparks", "trail"]);
    assert_eq!(
        set.emitters[1].children.len(),
        1,
        "trail is a child of sparks"
    );
    let programs = assert_programs_translate(&file);
    assert_eq!(programs, 3, "three different presets, three programs");
    for part in &parts {
        let index = part.data.shader_references.shader_index;
        assert!((0..programs as i32).contains(&index), "{index}");
    }
    // Written again unchanged, the file is the same: nothing in it depends on the order of a
    // HashMap or the time.
    let (again, _) =
        eff_edit::export::rebuild_eff_bytes_reporting(&source, &eff, &|_| None).unwrap();
    assert_eq!(again, bytes);
}

#[test]
fn an_effect_made_in_an_empty_ptcl_comes_back_a_ptcl() {
    let source = container::blank(Container::Ptcl);
    let mut eff = new_effect("", "P_Puff", &[("puff", NewPart::Smoke, 0)]);
    eff.source_rel = "Base.ptcl".into();
    let wrapped = container::wrap_ptcl(&source);
    let (bytes, warnings) =
        eff_edit::export::rebuild_eff_bytes_reporting(&wrapped, &eff, &|_| None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let ptcl = container::unwrap_ptcl(&bytes).unwrap();
    assert_eq!(container::detect(&ptcl), Some(Container::Ptcl));
    let loaded = effect_library::PtclFile::load(&ptcl).unwrap();
    assert_eq!(loaded.emitter_list.emitter_sets.len(), 1);
    assert_eq!(loaded.emitter_list.emitter_sets[0].name, "P_Puff");
    let file = effect_library::NamcoEffectFile::load(&bytes).unwrap();
    assert!(file.entries.is_empty());
    assert_eq!(assert_programs_translate(&file), 1);
}

/// An edit of a new part's compiled settings (its facing) is drawn by a program built for the
/// edited settings, not the preset's.
#[test]
fn editing_a_new_part_builds_its_shader_for_the_edit() {
    let source = container::blank(Container::Eff);
    let plain = new_effect("e", "P_E", &[("p", NewPart::Basic, 0)]);
    let mut turned = plain.clone();
    turned.authored.push(AuthoredEdit {
        set_name: "P_E".into(),
        entry_name: "e".into(),
        set_idx: 0,
        emitter_name: "p".into(),
        emitter_idx: 0,
        fields: EmitterFieldEdits {
            attrs: [(
                "particle_data.billboard_type".to_string(),
                eff_attrs::AttrValue::Int(5),
            )]
            .into(),
            ..Default::default()
        },
    });
    let build = |eff: &EffMod| {
        let (bytes, warnings) =
            eff_edit::export::rebuild_eff_bytes_reporting(&source, eff, &|_| None).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let file = effect_library::NamcoEffectFile::load(&bytes).unwrap();
        assert_programs_translate(&file);
        let binary = file
            .ptcl_file
            .unwrap()
            .shader_info
            .unwrap()
            .binary_data
            .unwrap();
        let shaders = eff_wgpu::bnsh::ShaderFile::read(&binary).unwrap();
        shaders.programs[0].stages[eff_wgpu::bnsh::STAGE_VERTEX]
            .as_ref()
            .unwrap()
            .code
            .clone()
    };
    assert_ne!(build(&plain), build(&turned));
}

#[test]
fn a_name_already_in_the_file_is_refused() {
    let source = container::blank(Container::Eff);
    let mut eff = new_effect("a", "P_A", &[("p", NewPart::Basic, 0)]);
    eff.created.push(NewEffect {
        entry_name: "A".into(),
        set_name: "P_B".into(),
    });
    let err = eff_edit::export::rebuild_eff_bytes_reporting(&source, &eff, &|_| None).unwrap_err();
    assert!(
        format!("{err:#}").contains("already has an effect called 'A'"),
        "{err:#}"
    );
    let mut eff = new_effect("a", "P_A", &[]);
    eff.created[0].set_name = " ".into();
    assert!(eff_edit::export::rebuild_eff_bytes_reporting(&source, &eff, &|_| None).is_err());
}

fn corpus() -> Option<std::path::PathBuf> {
    std::env::var_os("EFF_CORPUS_ROOT")
        .or_else(|| std::env::var_os("VISIONARY_EFF_ROOT"))
        .map(std::path::PathBuf::from)
        .filter(|root| root.join("effect").is_dir())
}

/// Added to Mario's own file, a new effect keeps every effect the file had, and a part of it
/// with a shader of its own still uses that shader.
#[test]
fn an_effect_made_in_a_game_file_keeps_the_rest_of_it() {
    let Some(root) = corpus() else {
        eprintln!("skipped: set EFF_CORPUS_ROOT to the folder holding effect/");
        return;
    };
    let source = std::fs::read(root.join("effect/fighter/mario/ef_mario.eff")).unwrap();
    let before = effect_library::NamcoEffectFile::load(&source).unwrap();
    let eff = new_effect("mario_my_glow", "P_MyGlow", &[("glow", NewPart::Glow, 0)]);
    let (bytes, warnings) =
        eff_edit::export::rebuild_eff_bytes_reporting(&source, &eff, &|_| None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(eff_edit::validate::problems(&bytes).is_empty());
    let after = effect_library::NamcoEffectFile::load(&bytes).unwrap();
    assert_eq!(after.entries.len(), before.entries.len() + 1);
    assert_eq!(
        after.entry_names[..before.entry_names.len()],
        before.entry_names[..]
    );
    let kinds = |f: &effect_library::NamcoEffectFile| f.entries[0].kind;
    assert_eq!(after.entries.last().unwrap().kind, kinds(&before));
    let sets = &after.ptcl_file.as_ref().unwrap().emitter_list.emitter_sets;
    let new = sets.iter().find(|s| s.name == "P_MyGlow").unwrap();
    assert!(new.emitters[0].data.shader_references.shader_index >= 0);
    assert_programs_translate(&after);
}

/// A soft white disc, the kind of picture a glow is drawn with.
fn disc_png(size: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(size, size, |x, y| {
        let c = (size as f32 - 1.0) / 2.0;
        let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt() / c;
        let a = ((1.0 - d).clamp(0.0, 1.0) * 255.0) as u8;
        image::Rgba([255, 255, 255, a])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A texture made from a picture in a file that had none, sampled by a new part: the file gets
/// a pool and a table, the part reads the texture by its id, and its shader is built to sample
/// it.
#[test]
fn a_texture_made_from_a_picture_is_sampled_by_a_new_part() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("disc.png");
    std::fs::write(&png, disc_png(64)).unwrap();
    let source = container::blank(Container::Eff);
    for format in eff_textures::NewFormat::ALL {
        let mut eff = new_effect("disc", "P_Disc", &[("glow", NewPart::Glow, 0)]);
        eff.textures_new.push(eff_edit::edits::NewTexture {
            texture_name: "my_disc".into(),
            png_path: png.to_string_lossy().into_owned(),
            format,
            pattern: None,
        });
        eff.authored.push(AuthoredEdit {
            set_name: "P_Disc".into(),
            entry_name: "disc".into(),
            set_idx: 0,
            emitter_name: "glow".into(),
            emitter_idx: 0,
            fields: EmitterFieldEdits {
                texture_name: Some("my_disc".into()),
                attrs: [
                    (
                        "combiner.color_combiner_process".to_string(),
                        eff_attrs::AttrValue::Int(1),
                    ),
                    (
                        "combiner.alpha_combiner_process".to_string(),
                        eff_attrs::AttrValue::Int(0),
                    ),
                ]
                .into(),
                ..Default::default()
            },
        });
        let (bytes, warnings) =
            eff_edit::export::rebuild_eff_bytes_reporting(&source, &eff, &|_| None).unwrap();
        assert!(warnings.is_empty(), "{format:?}: {warnings:?}");
        assert!(
            eff_edit::validate::problems(&bytes).is_empty(),
            "{:?}",
            eff_edit::validate::problems(&bytes)
        );
        let file = effect_library::NamcoEffectFile::load(&bytes).unwrap();
        let ptcl = file.ptcl_file.as_ref().unwrap();
        let info = ptcl
            .texture_info
            .as_ref()
            .expect("the file has textures now");
        // The picture, and the glow preset's own soft dot, which the picture replaces in the
        // part's slot.
        assert_eq!(info.descriptors.len(), 2);
        let disc = info
            .descriptors
            .iter()
            .find(|d| d.name == "my_disc")
            .unwrap();
        let part = &ptcl.emitter_list.emitter_sets[0].emitters[0].data;
        assert_eq!(part.sampler0.as_ref().unwrap().texture_id, disc.id);
        assert_programs_translate(&file);
        // The model reads the texture back at its size.
        let view = eff_edit::model::load_effect_bytes(&bytes).unwrap();
        let at = view
            .ptcl
            .bntx_textures
            .iter()
            .position(|t| t.tex_name == "my_disc")
            .unwrap();
        assert_eq!(view.ptcl.bntx_textures[at].width, 64);
        let picture = eff_textures::decode_preview(
            view.texture_pool.as_ref().unwrap(),
            at,
            "my_disc",
            eff_textures::Form::Raw,
            None,
        )
        .unwrap();
        let centre = picture.get_pixel(32, 32)[3];
        let corner = picture.get_pixel(0, 0)[3];
        assert!(centre > 200 && corner < 30, "{format:?}: {centre} {corner}");
    }
}
