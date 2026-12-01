//! The editor window: menus and toolbar, the outline on the left, the 3D view in the middle, the
//! inspector on the right and the status bar.
//!
//! Everything that touches the outside world (file pickers) goes through [`Host`], so the whole
//! window runs under a test harness with scripted answers.

use std::path::{Path, PathBuf};
use std::time::Instant;

use eff_edit::container::Container;
use eff_edit::edits::NewPart;
use eff_ui::icons;

use crate::document::{BuildState, Document, PartRef};
use crate::viewport::{Shot, Viewport};

/// What the editor asks of the program it runs in.
pub trait Host {
    /// A file to open.
    fn pick_open(&mut self) -> Option<PathBuf>;
    /// Where to save a file named `suggested` of `container`.
    fn pick_save(&mut self, suggested: &str, container: Container) -> Option<PathBuf>;
    /// A PNG to read.
    fn pick_image(&mut self) -> Option<PathBuf>;
    /// Where to write a PNG named `suggested`.
    fn pick_save_image(&mut self, suggested: &str) -> Option<PathBuf>;
}

/// What is selected.
#[derive(Debug, Clone, PartialEq)]
pub enum Selection {
    None,
    /// An effect: its emitter set, by place in the built file.
    Effect(usize),
    Part(PartRef),
    Texture(String),
    /// A shader program, by its index.
    Shader(usize),
}

/// The outline's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutlineTab {
    Effects,
    Textures,
    Shaders,
}

/// A window over the editor waiting for an answer.
pub(crate) enum Dialog {
    NewEffect {
        name: String,
        preset: NewPart,
        error: Option<String>,
    },
    Rename {
        at: PartRef,
        name: String,
        error: Option<String>,
    },
    /// A new texture: shaped like `template`, or (with none) made from `png` in `format`.
    NewTexture {
        template: Option<String>,
        name: String,
        png: Option<PathBuf>,
        format: eff_textures::NewFormat,
        error: Option<String>,
    },
    /// The open file has unsaved edits; `then` runs if they are saved or dropped.
    Unsaved { then: AfterUnsaved },
}

#[derive(Debug, Clone)]
pub(crate) enum AfterUnsaved {
    New(Container),
    Open(Option<PathBuf>),
    Close,
    Quit,
}

pub struct EditorApp {
    pub doc: Option<Document>,
    pub selection: Selection,
    pub viewport: Viewport,
    pub toasts: eff_ui::Toasts,
    pub outline_tab: OutlineTab,
    pub outline_query: String,
    pub settings_query: String,
    pub(crate) dialog: Option<Dialog>,
    pub recent: Vec<PathBuf>,
    /// Show only the selected part in the view.
    pub solo: bool,
    /// The effect last shown, kept on show while a texture or a shader is selected.
    shown: Option<usize>,
    pub(crate) thumbs: crate::textures::Thumbnails,
    pub(crate) shader_text: crate::shaders::ShaderText,
    /// Which effects of the outline are folded.
    pub(crate) folded: std::collections::HashSet<String>,
    host: Box<dyn Host>,
    /// Numbers documents, so each draws as a file of its own in the preview.
    opened: u64,
    /// Set when the window should close (after Quit with nothing unsaved).
    pub quit: bool,
    pub dark: bool,
    /// Show how long the last build took in the status bar (tests turn it off: it changes from
    /// run to run).
    pub show_build_time: bool,
}

/// Most recent files remembered.
const RECENT: usize = 10;

impl EditorApp {
    pub fn new(host: Box<dyn Host>) -> Self {
        Self {
            doc: None,
            selection: Selection::None,
            viewport: Viewport::default(),
            toasts: eff_ui::Toasts::new(),
            outline_tab: OutlineTab::Effects,
            outline_query: String::new(),
            settings_query: String::new(),
            dialog: None,
            recent: Vec::new(),
            solo: false,
            shown: None,
            thumbs: Default::default(),
            shader_text: Default::default(),
            folded: Default::default(),
            host,
            opened: 0,
            quit: false,
            dark: true,
            show_build_time: true,
        }
    }

    // ---- Files ----

    fn set_document(&mut self, doc: Document) {
        self.opened += 1;
        self.doc = Some(doc);
        self.selection = Selection::None;
        self.shown = None;
        self.thumbs.clear();
        self.shader_text.clear();
        self.folded.clear();
        self.viewport.restart();
        self.select_first_effect();
    }

    /// Select the first effect, so a file opens showing something.
    fn select_first_effect(&mut self) {
        let Some(doc) = &self.doc else { return };
        if let Some(set) = doc
            .view()
            .ptcl
            .emitter_sets
            .iter()
            .position(|s| !s.emitters.is_empty())
        {
            self.selection = Selection::Effect(set);
        }
    }

    pub fn new_file(&mut self, container: Container) {
        if self.guard_unsaved(AfterUnsaved::New(container)) {
            return;
        }
        self.set_document(Document::new_file(container));
        self.dialog = Some(Dialog::NewEffect {
            name: "new_effect".into(),
            preset: NewPart::Glow,
            error: None,
        });
    }

    /// Open `path`, or ask for a file.
    pub fn open(&mut self, path: Option<PathBuf>) {
        if self.guard_unsaved(AfterUnsaved::Open(path.clone())) {
            return;
        }
        let Some(path) = path.or_else(|| self.host.pick_open()) else {
            return;
        };
        match Document::open(&path) {
            Ok(doc) => {
                self.remember(&path);
                self.set_document(doc);
            }
            Err(e) => self.toasts.error(format!("{e:#}")),
        }
    }

    fn remember(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT);
    }

    /// Save to the file's own place, or ask for one.
    pub fn save(&mut self, ask: bool) -> bool {
        let Some(doc) = &mut self.doc else {
            return false;
        };
        let target = if ask || doc.path.is_none() {
            match self.host.pick_save(&doc.title(), doc.container) {
                Some(path) => Some(path),
                None => return false,
            }
        } else {
            None
        };
        match doc.save(target.as_deref()) {
            Ok(path) => {
                self.toasts.ok(format!("Saved {}", path.display()));
                self.remember(&path);
                true
            }
            Err(e) => {
                self.toasts.error(format!("{e:#}"));
                false
            }
        }
    }

    pub fn close(&mut self) {
        if self.guard_unsaved(AfterUnsaved::Close) {
            return;
        }
        self.doc = None;
        self.selection = Selection::None;
    }

    /// Ask to quit; the window closes once nothing unsaved stands in the way.
    pub fn request_quit(&mut self) {
        if self.guard_unsaved(AfterUnsaved::Quit) {
            return;
        }
        self.quit = true;
    }

    /// If the open file has unsaved edits, ask what to do with them and return true.
    fn guard_unsaved(&mut self, then: AfterUnsaved) -> bool {
        let dirty = self.doc.as_ref().is_some_and(Document::has_unsaved_edits);
        if dirty && !matches!(self.dialog, Some(Dialog::Unsaved { .. })) {
            self.dialog = Some(Dialog::Unsaved { then });
            return true;
        }
        false
    }

    fn after_unsaved(&mut self, then: AfterUnsaved) {
        // The question is answered: let the action through this time.
        if let Some(doc) = &mut self.doc {
            doc.forget_unsaved();
        }
        match then {
            AfterUnsaved::New(container) => self.new_file(container),
            AfterUnsaved::Open(path) => self.open(path),
            AfterUnsaved::Close => self.close(),
            AfterUnsaved::Quit => self.request_quit(),
        }
    }

    pub(crate) fn host(&mut self) -> &mut dyn Host {
        self.host.as_mut()
    }

    // ---- Each frame ----

    /// Draw the window and handle input. Call once per frame.
    pub fn ui(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        if let Some(doc) = &mut self.doc {
            if doc.poll() {
                self.thumbs.retire_unused(doc);
                self.shader_text.clear();
            }
            if matches!(doc.state(), BuildState::Building) {
                ctx.request_repaint();
            }
        }
        self.keyboard(ctx);
        self.viewport.tick(Instant::now());
        self.menu_bar(root);
        self.status_bar(root);
        if self.doc.is_none() {
            self.start_page(root);
        } else {
            crate::outline::panel(self, root);
            crate::inspector::panel(self, root);
            self.centre(root);
        }
        self.dialogs(ctx);
        for failure in self.viewport.take_failures() {
            self.toasts
                .warn(format!("The preview skipped a shader: {failure}"));
        }
        self.toasts.show(ctx);
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let command = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        let command_shift = |key| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, key);
        let typing = ctx.egui_wants_keyboard_input();
        let pressed = |s: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&s));
        if pressed(command_shift(Key::S)) {
            self.save(true);
        } else if pressed(command(Key::S)) {
            self.save(false);
        }
        if pressed(command(Key::O)) {
            self.open(None);
        }
        if pressed(command(Key::N)) {
            self.new_file(Container::Eff);
        }
        if typing || self.dialog.is_some() {
            return;
        }
        if pressed(command_shift(Key::Z)) || pressed(command(Key::Y)) {
            if let Some(doc) = &mut self.doc {
                doc.redo();
            }
        } else if pressed(command(Key::Z)) {
            if let Some(doc) = &mut self.doc {
                doc.undo();
            }
        }
        if pressed(command(Key::D)) {
            self.duplicate_selected();
        }
        let plain = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if plain(Key::Space) {
            self.viewport.playing = !self.viewport.playing;
        }
        if plain(Key::Delete) {
            self.remove_selected();
        }
        if plain(Key::F) {
            self.viewport.reset_camera();
        }
        if plain(Key::ArrowRight) {
            self.viewport.step(1);
        }
        if plain(Key::ArrowLeft) {
            self.viewport.step(-1);
        }
    }

    fn menu_bar(&mut self, root: &mut egui::Ui) {
        egui::Panel::top("menu").show(root, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New effect file").clicked() {
                        self.new_file(Container::Eff);
                    }
                    if ui
                        .button("New particle file")
                        .on_hover_text("A bare .ptcl, as games other than Smash ship them")
                        .clicked()
                    {
                        self.new_file(Container::Ptcl);
                    }
                    ui.separator();
                    if ui.button("Open").clicked() {
                        self.open(None);
                    }
                    let recent = self.recent.clone();
                    if !recent.is_empty() {
                        ui.menu_button("Open recent", |ui| {
                            for path in recent {
                                let label = path.display().to_string();
                                if ui.button(label).clicked() {
                                    self.open(Some(path));
                                }
                            }
                        });
                    }
                    if self.doc.is_some() {
                        ui.separator();
                        if ui.button("Save").clicked() {
                            self.save(false);
                        }
                        if ui.button("Save as").clicked() {
                            self.save(true);
                        }
                        ui.separator();
                        if ui.button("Close").clicked() {
                            self.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Quit").clicked() {
                        self.request_quit();
                    }
                });
                if let Some(doc) = &mut self.doc {
                    ui.menu_button("Edit", |ui| {
                        if doc.can_undo() && ui.button("Undo").clicked() {
                            doc.undo();
                        }
                        if doc.can_redo() && ui.button("Redo").clicked() {
                            doc.redo();
                        }
                    });
                }
                ui.menu_button("View", |ui| {
                    let look = &mut self.viewport.look;
                    ui.checkbox(&mut look.floor, "Floor");
                    ui.checkbox(&mut look.grid, "Grid");
                    ui.checkbox(&mut look.axes, "World axes");
                    ui.checkbox(&mut look.bloom, "Bloom")
                        .on_hover_text("The game's glow around bright colours");
                    ui.separator();
                    if ui.button("Look from the front").clicked() {
                        self.viewport.reset_camera();
                    }
                    ui.separator();
                    if ui.checkbox(&mut self.dark, "Dark theme").changed() {
                        let theme = if self.dark {
                            eff_ui::Theme::dark()
                        } else {
                            eff_ui::Theme::light()
                        };
                        eff_ui::theme::install(ui.ctx(), &theme);
                    }
                });
                self.toolbar(ui);
            });
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        if self.doc.is_none() {
            return;
        }
        eff_ui::toolbar_separator(ui);
        if eff_ui::icon_button(ui, icons::FLOPPY_DISK, "Save (Ctrl+S)").clicked() {
            self.save(false);
            return;
        }
        let doc = self.doc.as_mut().expect("checked above");
        if doc.can_undo()
            && eff_ui::icon_button(ui, icons::ARROW_COUNTER_CLOCKWISE, "Undo (Ctrl+Z)").clicked()
        {
            doc.undo();
        }
        if doc.can_redo()
            && eff_ui::icon_button(ui, icons::ARROW_CLOCKWISE, "Redo (Ctrl+Shift+Z)").clicked()
        {
            doc.redo();
        }
        eff_ui::toolbar_separator(ui);
        if eff_ui::icon_button(ui, icons::SPARKLE, "New effect").clicked() {
            self.dialog = Some(Dialog::NewEffect {
                name: doc.unique_effect_name("new_effect"),
                preset: NewPart::Glow,
                error: None,
            });
        }
    }

    fn status_bar(&mut self, root: &mut egui::Ui) {
        egui::Panel::bottom("status")
            .exact_size(eff_ui::STATUS_BAR_HEIGHT)
            .show(root, |ui| {
                eff_ui::status_bar(ui, |ui| {
                    let Some(doc) = &self.doc else {
                        return;
                    };
                    let view = doc.view();
                    let title = match &doc.path {
                        Some(path) => path.display().to_string(),
                        None => doc.title(),
                    };
                    let dirty = if doc.has_unsaved_edits() { " •" } else { "" };
                    ui.label(format!("{title}{dirty}"));
                    ui.separator();
                    ui.label(format!("VFX {}", doc.vfx_version()))
                        .on_hover_text("The file's format version");
                    ui.separator();
                    let parts: usize = view
                        .ptcl
                        .emitter_sets
                        .iter()
                        .map(|s| s.emitters.len())
                        .sum();
                    ui.label(format!(
                        "{} effects  {parts} parts  {} textures",
                        view.ptcl.emitter_sets.len(),
                        view.ptcl.bntx_textures.len()
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        match doc.state() {
                            BuildState::Ready if self.show_build_time => {
                                ui.label(format!("Built in {} ms", doc.built().took.as_millis()));
                            }
                            BuildState::Ready => {}
                            BuildState::Building => {
                                ui.spinner();
                            }
                            BuildState::Failed(why) => {
                                eff_ui::badge(ui, "Not built", eff_ui::Kind::Error)
                                    .on_hover_text(why);
                            }
                        }
                        let built = doc.built();
                        if !built.problems.is_empty() {
                            eff_ui::badge(
                                ui,
                                &format!("{} problems", built.problems.len()),
                                eff_ui::Kind::Error,
                            )
                            .on_hover_text(built.problems.join("\n"));
                        }
                        let notes: Vec<&String> = built.warnings.iter().collect();
                        if !notes.is_empty() {
                            eff_ui::badge(
                                ui,
                                &format!("{} notes", notes.len()),
                                eff_ui::Kind::Warn,
                            )
                            .on_hover_text(
                                notes
                                    .iter()
                                    .map(|s| s.as_str())
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            );
                        }
                    });
                });
            });
    }

    fn start_page(&mut self, root: &mut egui::Ui) {
        egui::CentralPanel::default().show(root, |ui| {
            let theme = eff_ui::theme::current(ui.ctx());
            let recent = self.recent.clone();
            let shown = recent.len().min(6);
            let height = 44.0
                + 12.0
                + 28.0
                + 24.0
                + 3.0 * 36.0
                + if shown > 0 {
                    28.0 + shown as f32 * 22.0
                } else {
                    0.0
                };
            let area = ui.available_rect_before_wrap();
            let block = egui::Rect::from_center_size(area.center(), egui::vec2(280.0, height));
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(block)
                    .layout(egui::Layout::top_down(egui::Align::Center)),
                |ui| {
                    ui.label(eff_ui::icons::rich(icons::SPARKLE, 44.0).color(theme.accent));
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new("No file open")
                            .size(18.0)
                            .color(theme.text),
                    );
                    ui.add_space(24.0);
                    let wide = egui::vec2(220.0, 30.0);
                    if ui
                        .add_sized(
                            wide,
                            egui::Button::new(eff_ui::icons::text(
                                icons::FILE_PLUS,
                                "New effect file",
                            ))
                            .fill(theme.accent),
                        )
                        .clicked()
                    {
                        self.new_file(Container::Eff);
                    }
                    ui.add_space(6.0);
                    if ui
                        .add_sized(
                            wide,
                            egui::Button::new(eff_ui::icons::text(
                                icons::FILE,
                                "New particle file",
                            )),
                        )
                        .on_hover_text("A bare .ptcl, as games other than Smash ship them")
                        .clicked()
                    {
                        self.new_file(Container::Ptcl);
                    }
                    ui.add_space(6.0);
                    if ui
                        .add_sized(
                            wide,
                            egui::Button::new(eff_ui::icons::text(icons::FOLDER_OPEN, "Open")),
                        )
                        .on_hover_text("Ctrl+O")
                        .clicked()
                    {
                        self.open(None);
                    }
                    if shown > 0 {
                        ui.add_space(20.0);
                        ui.label(egui::RichText::new("Recent").small().color(theme.dim));
                        ui.add_space(4.0);
                        for path in recent.iter().take(shown) {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            if ui
                                .link(name)
                                .on_hover_text(path.display().to_string())
                                .clicked()
                            {
                                self.open(Some(path.clone()));
                            }
                        }
                    }
                },
            );
        });
    }

    /// The effect the view shows: the selected one, or the one the selected part is in.
    pub fn shown_effect(&self) -> Option<usize> {
        match &self.selection {
            Selection::Effect(set) => Some(*set),
            Selection::Part(at) => Some(at.set),
            _ => self.shown,
        }
    }

    fn shot(&self) -> Option<Shot> {
        let doc = self.doc.as_ref()?;
        let set = self.shown_effect()?;
        let view = doc.view();
        let name = crate::outline::play_name(view, set)?;
        let solo = match (&self.selection, self.solo) {
            (Selection::Part(at), true) => Some(at.part),
            _ => None,
        };
        Some(Shot {
            file: PathBuf::from(format!("effect-editor-{}/{}", self.opened, doc.title())),
            bytes: doc.built().bytes.clone(),
            name,
            frame: self.viewport.frame as usize,
            looping: self.viewport.looping,
            solo,
            spawn: self.viewport.spawn,
            colour: [1.0; 4],
        })
    }

    fn centre(&mut self, root: &mut egui::Ui) {
        egui::Panel::bottom("timeline")
            .resizable(false)
            .show(root, |ui| {
                ui.add_space(4.0);
                let length = match self.viewport.report().looped {
                    Some((_, period)) if self.viewport.looping => period as f32,
                    _ => self.viewport.length as f32,
                };
                let mut frame = self.viewport.frame;
                if self.viewport.looping {
                    frame %= length.max(1.0);
                }
                let (mut playing, mut looping) = (self.viewport.playing, self.viewport.looping);
                let response = eff_ui::timeline(ui, &mut frame, length, &mut playing, &mut looping);
                if response.changed() {
                    self.viewport.frame = frame;
                }
                self.viewport.playing = playing;
                self.viewport.looping = looping;
                ui.add_space(2.0);
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root, |ui| {
                self.shown = self.shown_effect().filter(|set| {
                    self.doc
                        .as_ref()
                        .is_some_and(|d| *set < d.view().ptcl.emitter_sets.len())
                });
                let shot = self.shot();
                let empty = shot.is_none();
                let rect = ui.available_rect_before_wrap();
                self.viewport.show(ui, shot);
                // Overlay controls in the view's top right corner.
                let corner = egui::Rect::from_min_size(
                    egui::pos2(rect.right() - 120.0, rect.top() + 8.0),
                    egui::vec2(112.0, 28.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(corner), |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if eff_ui::IconButton::new(icons::ARROWS_OUT, "Look from the front (F)")
                            .colour(egui::Color32::from_gray(225))
                            .show(ui)
                            .clicked()
                        {
                            self.viewport.reset_camera();
                        }
                        if eff_ui::IconButton::new(
                            icons::ARROW_CLOCKWISE,
                            "Play from the start with new particles",
                        )
                        .colour(egui::Color32::from_gray(225))
                        .show(ui)
                        .clicked()
                        {
                            self.viewport.restart();
                        }
                        if matches!(self.selection, Selection::Part(_)) {
                            eff_ui::toggle_button(
                                ui,
                                &mut self.solo,
                                icons::EYE,
                                "Show only this part",
                            );
                        }
                    });
                });
                if empty {
                    let centre =
                        egui::Rect::from_center_size(rect.center(), egui::vec2(260.0, 80.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(centre), |ui| {
                        ui.vertical_centered(|ui| {
                            eff_ui::empty_state(ui, icons::SPARKLE, "Pick an effect");
                        });
                    });
                }
            });
    }

    // ---- Actions on the selection ----

    pub(crate) fn duplicate_selected(&mut self) {
        let (Some(doc), Selection::Part(at)) = (&mut self.doc, &self.selection) else {
            return;
        };
        match doc.duplicate_part(*at) {
            Ok(copy) => self.selection = Selection::Part(copy),
            Err(e) => self.toasts.error(format!("{e:#}")),
        }
    }

    pub(crate) fn remove_selected(&mut self) {
        let Some(doc) = &mut self.doc else { return };
        match self.selection.clone() {
            Selection::Part(at) => match doc.remove_part(at) {
                Ok(()) => self.selection = Selection::Effect(at.set),
                Err(e) => self.toasts.error(format!("{e:#}")),
            },
            Selection::Texture(name) => match doc.remove_texture(&name) {
                Ok(()) => self.selection = Selection::None,
                Err(e) => self.toasts.error(format!("{e:#}")),
            },
            _ => {}
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        self.dialog = match dialog {
            Dialog::NewEffect {
                mut name,
                mut preset,
                mut error,
            } => {
                let mut result = None;
                eff_ui::modal(ctx, "new effect", "New effect", |ui| {
                    eff_ui::PropertyGrid::new("new effect").show(ui, |grid| {
                        grid.row("Name")
                            .hover("What the game spawns it by")
                            .show(|ui| {
                                let r = eff_ui::text_field(ui, &mut name);
                                r.request_focus();
                                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    result = Some(true);
                                }
                            });
                        grid.row("Starts as").show(|ui| {
                            let mut at = eff_edit::create::PRESETS
                                .iter()
                                .position(|(p, _)| *p == preset)
                                .unwrap_or(0);
                            let names: Vec<&str> =
                                eff_edit::create::PRESETS.iter().map(|(_, n)| *n).collect();
                            if eff_ui::choice(ui, "preset", &mut at, &names).changed() {
                                preset = eff_edit::create::PRESETS[at].0;
                            }
                        });
                    });
                    if let Some(error) = &error {
                        ui.colored_label(eff_ui::theme::current(ui.ctx()).error, error);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if eff_ui::primary_button(ui, "Create").clicked() {
                            result = Some(true);
                        }
                        if eff_ui::button(ui, "Cancel").clicked() {
                            result = Some(false);
                        }
                    });
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(false);
                    }
                });
                match result {
                    Some(false) => None,
                    Some(true) => {
                        let doc = self.doc.as_mut().expect("a dialog over a document");
                        match doc.add_effect(&name, preset) {
                            Ok(set) => {
                                self.selection = Selection::Part(PartRef { set, part: 0 });
                                self.viewport.restart();
                                None
                            }
                            Err(e) => {
                                error = Some(format!("{e:#}"));
                                Some(Dialog::NewEffect {
                                    name,
                                    preset,
                                    error,
                                })
                            }
                        }
                    }
                    None => Some(Dialog::NewEffect {
                        name,
                        preset,
                        error,
                    }),
                }
            }
            Dialog::Rename {
                at,
                mut name,
                mut error,
            } => {
                let mut result = None;
                eff_ui::modal(ctx, "rename part", "Rename part", |ui| {
                    let r = eff_ui::text_field(ui, &mut name);
                    r.request_focus();
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        result = Some(true);
                    }
                    if let Some(error) = &error {
                        ui.colored_label(eff_ui::theme::current(ui.ctx()).error, error);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if eff_ui::primary_button(ui, "Rename").clicked() {
                            result = Some(true);
                        }
                        if eff_ui::button(ui, "Cancel").clicked() {
                            result = Some(false);
                        }
                    });
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(false);
                    }
                });
                match result {
                    Some(false) => None,
                    Some(true) => match self.doc.as_mut().map(|d| d.rename_part(at, &name)) {
                        Some(Err(e)) => {
                            error = Some(format!("{e:#}"));
                            Some(Dialog::Rename { at, name, error })
                        }
                        _ => None,
                    },
                    None => Some(Dialog::Rename { at, name, error }),
                }
            }
            Dialog::NewTexture {
                template,
                mut name,
                mut png,
                mut format,
                mut error,
            } => {
                let mut result = None;
                let mut pick = false;
                eff_ui::modal(ctx, "new texture", "New texture", |ui| {
                    eff_ui::PropertyGrid::new("new texture").show(ui, |grid| {
                        grid.row("Name")
                            .show(|ui| eff_ui::text_field(ui, &mut name));
                        if let Some(template) = &template {
                            grid.row("Shaped like")
                                .hover("The new texture takes this one's size and format")
                                .show(|ui| ui.label(template));
                        }
                        grid.row("Picture")
                            .hover(if template.is_some() {
                                "Without a picture the new texture is a copy"
                            } else {
                                "A PNG; the texture takes its size"
                            })
                            .show(|ui| {
                                let label = png
                                    .as_ref()
                                    .and_then(|p| p.file_name())
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| {
                                        if template.is_some() {
                                            "Copy"
                                        } else {
                                            "Pick a PNG"
                                        }
                                        .into()
                                    });
                                if ui.button(label).clicked() {
                                    pick = true;
                                }
                            });
                        if template.is_none() {
                            grid.row("Stored as").show(|ui| {
                                let mut at = eff_textures::NewFormat::ALL
                                    .iter()
                                    .position(|f| *f == format)
                                    .unwrap_or(0);
                                let names: Vec<&str> = eff_textures::NewFormat::ALL
                                    .iter()
                                    .map(|f| f.label())
                                    .collect();
                                if eff_ui::choice(ui, "texture format", &mut at, &names).changed() {
                                    format = eff_textures::NewFormat::ALL[at];
                                }
                            });
                        }
                    });
                    if let Some(error) = &error {
                        ui.colored_label(eff_ui::theme::current(ui.ctx()).error, error);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let ready = template.is_some() || png.is_some();
                        if ready && eff_ui::primary_button(ui, "Add").clicked() {
                            result = Some(true);
                        }
                        if eff_ui::button(ui, "Cancel").clicked() {
                            result = Some(false);
                        }
                    });
                });
                if pick {
                    if let Some(path) = self.host.pick_image() {
                        png = Some(path);
                    }
                }
                match result {
                    Some(false) => None,
                    Some(true) => {
                        let doc = self.doc.as_mut().expect("a dialog over a document");
                        let added = match (&template, &png) {
                            (Some(template), png) => {
                                doc.add_texture(&name, template, png.as_deref())
                            }
                            (None, Some(png)) => doc.add_new_texture(&name, png, format),
                            (None, None) => Err(anyhow::anyhow!("pick a picture first")),
                        };
                        match added {
                            Err(e) => {
                                error = Some(format!("{e:#}"));
                                Some(Dialog::NewTexture {
                                    template,
                                    name,
                                    png,
                                    format,
                                    error,
                                })
                            }
                            Ok(()) => {
                                self.selection = Selection::Texture(name.trim().to_string());
                                None
                            }
                        }
                    }
                    None => Some(Dialog::NewTexture {
                        template,
                        name,
                        png,
                        format,
                        error,
                    }),
                }
            }
            Dialog::Unsaved { then } => {
                let title = self.doc.as_ref().map(|d| d.title()).unwrap_or_default();
                let mut answer = None;
                let response = eff_ui::modal(
                    ctx,
                    "unsaved",
                    &format!("Save the changes to {title}?"),
                    |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if eff_ui::primary_button(ui, "Save").clicked() {
                                answer = Some(Some(true));
                            }
                            if eff_ui::button(ui, "Don't save").clicked() {
                                answer = Some(Some(false));
                            }
                            if eff_ui::button(ui, "Cancel").clicked() {
                                answer = Some(None);
                            }
                        });
                    },
                );
                if answer.is_none() && response.should_close() {
                    answer = Some(None);
                }
                match answer {
                    Some(Some(true)) => {
                        if self.save(false) {
                            self.after_unsaved(then);
                        }
                        None
                    }
                    Some(Some(false)) => {
                        self.after_unsaved(then);
                        None
                    }
                    Some(None) => None,
                    None => Some(Dialog::Unsaved { then }),
                }
            }
        };
    }
}
