//! The whole editor window under a test harness: real panels, the real 3D view on the GPU, and
//! scripted answers for the file pickers.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eff_edit::container::Container;
use eff_editor::{EditorApp, Host, Selection};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

/// File pickers that answer from a queue; an empty queue is a cancelled picker.
#[derive(Clone, Default)]
struct Scripted(Arc<Mutex<VecDeque<PathBuf>>>);

impl Scripted {
    fn answer(&self, path: PathBuf) {
        self.0.lock().unwrap().push_back(path);
    }
    fn next(&self) -> Option<PathBuf> {
        self.0.lock().unwrap().pop_front()
    }
}

impl Host for Scripted {
    fn pick_open(&mut self) -> Option<PathBuf> {
        self.next()
    }
    fn pick_save(&mut self, _: &str, _: Container) -> Option<PathBuf> {
        self.next()
    }
    fn pick_image(&mut self) -> Option<PathBuf> {
        self.next()
    }
    fn pick_save_image(&mut self, _: &str) -> Option<PathBuf> {
        self.next()
    }
}

fn render_state() -> egui_wgpu::RenderState {
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.device_descriptor = Arc::new(eff_preview::scene::device_descriptor);
    egui_kittest::wgpu::create_render_state(
        egui_wgpu::WgpuSetup::CreateNew(setup),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

fn editor(dark: bool) -> (Harness<'static, EditorApp>, Scripted) {
    let host = Scripted::default();
    let state = render_state();
    eff_editor::viewport::install(&state);
    let mut app = EditorApp::new(Box::new(host.clone()));
    app.dark = dark;
    app.viewport.playing = false;
    app.show_build_time = false;
    let harness = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .with_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        })
        .with_context_setup(move |ctx| {
            let theme = if dark {
                eff_ui::Theme::dark()
            } else {
                eff_ui::Theme::light()
            };
            eff_ui::theme::install(ctx, &theme);
        })
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state,
        ))
        .build_ui_state(|ui, app: &mut EditorApp| app.ui(ui), app);
    (harness, host)
}

/// Run frames until the document's build settles and the view has loaded. Frames are drawn on
/// the GPU, which is what loads the effect into the view.
fn settle(h: &mut Harness<'_, EditorApp>) {
    for _ in 0..200 {
        h.step();
        h.render().expect("the frame renders");
        let building = h
            .state()
            .doc
            .as_ref()
            .is_some_and(|d| matches!(d.state(), eff_editor::document::BuildState::Building));
        if !building && !h.state().viewport.report().waiting {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.run_steps(4);
}

fn corpus_file(rel: &str) -> Option<PathBuf> {
    let root =
        std::env::var_os("EFF_CORPUS_ROOT").or_else(|| std::env::var_os("VISIONARY_EFF_ROOT"))?;
    let path = PathBuf::from(root).join(rel);
    path.is_file().then_some(path)
}

#[test]
fn the_start_page_offers_a_new_file_and_opening_one() {
    let (mut h, _) = editor(true);
    h.run();
    h.get_by_label("No file open");
    h.get_by_label_contains("New effect file");
    h.get_by_label_contains("New particle file");
    h.get_by_label_contains("Open");
    h.snapshot("start_page");
}

#[test]
fn an_effect_is_made_from_nothing_and_shows_in_the_view() {
    let (mut h, _) = editor(true);
    h.run();
    h.get_by_label_contains("New effect file").click();
    h.run();
    // The new effect dialog asks for a name and a preset.
    h.get_by_label("Create");
    h.get_by_label("Create").click();
    settle(&mut h);
    let app = h.state();
    let doc = app.doc.as_ref().unwrap();
    assert_eq!(doc.view().entries[0].name, "new_effect");
    assert!(matches!(app.selection, Selection::Part(_)));
    assert!(doc.built().problems.is_empty());
    // The part's settings are in the inspector, its shader is the one built for it.
    h.get_by_label("Shader 0");
    h.get_by_label("Where and when");
    h.state_mut().viewport.frame = 14.0;
    settle(&mut h);
    h.snapshot("new_effect");
}

#[test]
fn settings_change_undo_and_redo_from_the_keyboard() {
    let (mut h, _) = editor(true);
    h.run();
    h.get_by_label_contains("New effect file").click();
    h.run();
    h.get_by_label("Create").click();
    settle(&mut h);
    let Selection::Part(at) = h.state().selection.clone() else {
        panic!()
    };
    let life = |h: &Harness<'_, EditorApp>| {
        h.state()
            .doc
            .as_ref()
            .unwrap()
            .attr(at, "particle_data.life")
            .unwrap()
            .as_i64()
    };
    let before = life(&h);
    // Narrow the settings, then type a new life into its field.
    h.state_mut().settings_query = "life".into();
    h.run();
    let field = || "Particle life";
    h.get_all_by_label(field()).last().unwrap().click();
    h.run();
    h.get_all_by_label(field()).last().unwrap().type_text("5");
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    let after = life(&h);
    assert_ne!(after, before, "typing changed the life");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    settle(&mut h);
    assert_eq!(life(&h), before);
    h.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::Z,
    );
    settle(&mut h);
    assert_eq!(life(&h), after);
}

#[test]
fn parts_are_added_from_the_effect_and_listed_in_the_outline() {
    let (mut h, _) = editor(false);
    h.run();
    h.get_by_label_contains("New effect file").click();
    h.run();
    h.get_by_label("Create").click();
    settle(&mut h);
    // Select the effect, add a part from the inspector.
    h.get_by_label("new_effect").click();
    h.run();
    h.get_by_label_contains("Add part").click();
    h.run();
    h.get_by_label("Sparks").click();
    settle(&mut h);
    assert_eq!(
        h.get_all_by_label("sparks").count(),
        2,
        "in the outline and the inspector"
    );
    let doc = h.state().doc.as_ref().unwrap();
    assert_eq!(doc.view().ptcl.emitter_sets[0].emitters.len(), 2);
    h.snapshot("two_parts_light");
}

#[test]
fn a_new_file_saves_where_the_picker_says_and_asks_before_it_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("made.eff");
    let (mut h, host) = editor(true);
    h.run();
    h.get_by_label_contains("New effect file").click();
    h.run();
    h.get_by_label("Create").click();
    settle(&mut h);
    // Opening another file first asks about the unsaved one.
    host.answer(path.clone());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
    h.run();
    h.get_by_label("Don't save");
    h.get_by_label("Cancel").click();
    h.run();
    assert!(h.query_by_label("Don't save").is_none());
    // Saving asks where (the queued answer), writes there, and the file reopens.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
    settle(&mut h);
    assert!(path.is_file());
    let doc = h.state().doc.as_ref().unwrap();
    assert!(!doc.has_unsaved_edits());
    assert_eq!(doc.path.as_deref(), Some(path.as_path()));
    let reopened = eff_editor::Document::open(&path).unwrap();
    assert_eq!(reopened.view().entries[0].name, "new_effect");
}

#[test]
fn a_game_file_opens_with_its_effects_textures_and_shaders() {
    let Some(path) = corpus_file("effect/fighter/mario/ef_mario.eff") else {
        eprintln!("skipped: set EFF_CORPUS_ROOT to the folder holding effect/");
        return;
    };
    let (mut h, host) = editor(true);
    host.answer(path);
    h.run();
    h.get_by_label_contains("Open").click();
    settle(&mut h);
    assert!(
        h.state().doc.is_some(),
        "{} messages",
        h.state().toasts.len()
    );
    let effects = h
        .state()
        .doc
        .as_ref()
        .unwrap()
        .view()
        .ptcl
        .emitter_sets
        .len();
    assert!(effects > 20, "{effects}");
    // The first effect is selected and drawn.
    assert!(matches!(h.state().selection, Selection::Effect(_)));
    h.state_mut().viewport.frame = 3.0;
    settle(&mut h);
    h.snapshot("mario_effect");
    // Textures: a picture and who draws it.
    h.get_all_by_label("Textures").next().unwrap().click();
    h.run();
    let first = h.state().doc.as_ref().unwrap().view().ptcl.bntx_textures[0]
        .tex_name
        .clone();
    h.state_mut().selection = Selection::Texture(first);
    settle(&mut h);
    h.get_by_label("Used by");
    h.snapshot("mario_texture");
    // Shaders: a program's code and what draws with it.
    h.get_by_label("Shaders").click();
    h.run();
    h.get_by_label("Shader 0").click();
    h.run();
    h.get_by_label("Drawn by");
    h.get_by_label("Maxwell code").click();
    h.run();
    h.snapshot("mario_shader");
}

#[test]
fn a_part_of_a_game_file_shows_every_setting_group() {
    let Some(path) = corpus_file("effect/fighter/mario/ef_mario.eff") else {
        eprintln!("skipped: set EFF_CORPUS_ROOT to the folder holding effect/");
        return;
    };
    let (mut h, host) = editor(true);
    host.answer(path);
    h.run();
    h.get_by_label_contains("Open").click();
    settle(&mut h);
    let set = h
        .state()
        .doc
        .as_ref()
        .unwrap()
        .view()
        .ptcl
        .emitter_sets
        .iter()
        .position(|s| !s.emitters.is_empty())
        .unwrap();
    h.state_mut().selection = Selection::Part(eff_editor::PartRef { set, part: 0 });
    settle(&mut h);
    for section in [
        "Where and when",
        "Movement",
        "Colour and size",
        "Drawing",
        "Textures",
    ] {
        assert!(h.query_all_by_label(section).count() >= 1, "{section}");
    }
    h.snapshot("mario_part");
}

/// From nothing to a textured effect: a new file, a new effect, a picture added as a texture
/// from the Textures tab, the part set to sample it, and the file saved and valid.
#[test]
fn a_new_effect_gets_a_texture_from_a_picture() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("spark.png");
    let picture = image::RgbaImage::from_fn(32, 32, |x, y| {
        let d = ((x as f32 - 15.5).powi(2) + (y as f32 - 15.5).powi(2)).sqrt() / 15.5;
        image::Rgba([255, 220, 120, ((1.0 - d).clamp(0.0, 1.0) * 255.0) as u8])
    });
    picture.save(&png).unwrap();
    let (mut h, host) = editor(true);
    h.run();
    h.get_by_label_contains("New effect file").click();
    h.run();
    h.get_by_label("Create").click();
    settle(&mut h);
    let Selection::Part(at) = h.state().selection.clone() else {
        panic!()
    };
    // A new effect's part is drawn with its preset's picture; another picture goes in from the
    // Textures tab.
    h.get_all_by_label("Textures").next().unwrap().click();
    h.run();
    h.get_by_label("eed_soft_dot");
    host.answer(png.clone());
    h.get_by_label("Add a picture as a texture").click();
    h.run();
    h.get_by_label("Stored as");
    h.get_by_label("Add").click();
    settle(&mut h);
    assert_eq!(h.state().selection, Selection::Texture("spark".into()));
    h.snapshot("new_texture");
    let doc = h.state_mut().doc.as_mut().unwrap();
    let spark = doc
        .view()
        .ptcl
        .bntx_textures
        .iter()
        .find(|t| t.tex_name == "spark")
        .unwrap();
    assert_eq!(spark.width, 32);
    doc.set_part_texture(at, 0, Some("spark")).unwrap();
    doc.set_attr(
        at,
        "combiner.color_combiner_process",
        eff_attrs::AttrValue::Int(1),
    )
    .unwrap();
    settle(&mut h);
    let doc = h.state_mut().doc.as_mut().unwrap();
    assert!(
        doc.built().problems.is_empty(),
        "{:?}",
        doc.built().problems
    );
    assert!(
        doc.built().warnings.is_empty(),
        "{:?}",
        doc.built().warnings
    );
    let bytes = doc.file_bytes().unwrap();
    assert!(eff_edit::validate::problems(&bytes).is_empty());
    h.state_mut().selection = Selection::Part(at);
    h.state_mut().viewport.frame = 12.0;
    settle(&mut h);
    h.snapshot("textured_effect");
}

#[test]
fn a_file_without_textures_offers_to_add_a_picture() {
    let (mut h, host) = editor(true);
    h.run();
    h.get_by_label_contains("New particle file").click();
    h.run();
    h.get_by_label("Cancel").click();
    h.run();
    h.get_all_by_label("Textures").next().unwrap().click();
    h.run();
    h.get_by_label("No textures");
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("flat.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]))
        .save(&png)
        .unwrap();
    host.answer(png);
    h.get_by_label("Add a picture").click();
    h.run();
    h.get_by_label("Add").click();
    settle(&mut h);
    assert_eq!(
        h.state()
            .doc
            .as_ref()
            .unwrap()
            .view()
            .ptcl
            .bntx_textures
            .len(),
        1
    );
    assert_eq!(h.state().selection, Selection::Texture("flat".into()));
}

/// The window's layout holds still: frames after frames, every panel keeps its width (a row
/// asking for a few pixels more than its panel grows the panel on every frame).
#[test]
fn the_layout_holds_still_frame_after_frame() {
    let (mut h, _) = editor(true);
    h.run();
    h.get_by_label_contains("New effect file").click();
    h.run();
    h.get_by_label("Create").click();
    settle(&mut h);
    // The effect's row spans the outline; the section header spans the inspector.
    let edges = |h: &Harness<'_, EditorApp>| {
        let row = h.get_by_label("new_effect").rect();
        let section = h.get_by_label("Where and when").rect();
        (row.right(), section.left(), section.right())
    };
    let before = edges(&h);
    h.run_steps(60);
    assert_eq!(edges(&h), before);
    for tab in ["Textures", "Shaders", "Effects"] {
        h.get_all_by_label(tab).next().unwrap().click();
        h.run_steps(20);
    }
    assert_eq!(edges(&h), before);
}
