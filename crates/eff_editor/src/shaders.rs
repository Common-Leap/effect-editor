//! The file's shaders: each program with the parts drawn by it, what it reads, its Maxwell code
//! and the WGSL the preview runs for it, and the compiled settings a part's program is built for.

use std::collections::HashMap;
use std::sync::Arc;

use eff_ui::icons;
use eff_wgpu::bnsh::{self, ShaderFile};
use eff_wgpu::maxwell::{decode::decode_program, wgsl};

use crate::app::{EditorApp, Selection};
use crate::document::{Document, PartRef};

/// What the shader panels show, worked out once per built file.
#[derive(Default)]
pub(crate) struct ShaderText {
    /// The built file the rest is for (its address and length).
    file: Option<(usize, usize)>,
    shaders: Option<Arc<ShaderFile>>,
    /// Disassembly and WGSL by program and stage.
    text: HashMap<(usize, usize), Arc<(String, String)>>,
    /// The parsed file, for the parts' raw settings.
    parsed: Option<Arc<effect_library::NamcoEffectFile>>,
    /// Which stage the inspector shows.
    pub(crate) stage: usize,
}

impl ShaderText {
    pub(crate) fn clear(&mut self) {
        let stage = self.stage;
        *self = Self {
            stage,
            ..Self::default()
        };
    }

    fn sync(&mut self, doc: &Document) {
        let bytes = &doc.built().bytes;
        let key = (bytes.as_ptr() as usize, bytes.len());
        if self.file != Some(key) {
            self.clear();
            self.file = Some(key);
        }
    }

    fn shaders(&mut self, doc: &Document) -> Option<Arc<ShaderFile>> {
        self.sync(doc);
        if self.shaders.is_none() {
            let parsed = self.parsed(doc)?;
            let binary = parsed
                .ptcl_file
                .as_ref()?
                .shader_info
                .as_ref()?
                .binary_data
                .as_ref()?;
            self.shaders = ShaderFile::read(binary).ok().map(Arc::new);
        }
        self.shaders.clone()
    }

    fn parsed(&mut self, doc: &Document) -> Option<Arc<effect_library::NamcoEffectFile>> {
        self.sync(doc);
        if self.parsed.is_none() {
            self.parsed = effect_library::NamcoEffectFile::load(&doc.built().bytes)
                .ok()
                .map(Arc::new);
        }
        self.parsed.clone()
    }

    /// The Maxwell disassembly and the WGSL translation of one stage of a program.
    fn text(
        &mut self,
        doc: &Document,
        program: usize,
        stage: usize,
    ) -> Option<Arc<(String, String)>> {
        let shaders = self.shaders(doc)?;
        if let Some(text) = self.text.get(&(program, stage)) {
            return Some(text.clone());
        }
        let made = (|| {
            let stage_data = shaders.programs.get(program)?.stages[stage].as_ref()?;
            let code = stage_data.code.get(0x50..).unwrap_or_default();
            let insts = decode_program(code);
            let mut disassembly = String::new();
            for (n, inst) in insts.iter().enumerate() {
                disassembly.push_str(&format!("{:04x}  {inst}\n", n * 8));
            }
            let kind = if stage == bnsh::STAGE_VERTEX {
                wgsl::StageKind::Vertex
            } else {
                wgsl::StageKind::Fragment
            };
            let translated = match wgsl::translate(kind, &insts) {
                Ok(t) => t.source,
                Err(e) => format!("// The preview cannot translate this stage: {e}"),
            };
            Some(Arc::new((disassembly, translated)))
        })()?;
        self.text.insert((program, stage), made.clone());
        Some(made)
    }
}

/// The parts drawn by program `index`.
pub(crate) fn users(doc: &Document, index: usize) -> Vec<PartRef> {
    let Some(at) = eff_attrs::index_of("shader_references.shader_index") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (set_idx, set) in doc.view().ptcl.emitter_sets.iter().enumerate() {
        for (part_idx, part) in set.emitters.iter().enumerate() {
            if part.attrs.get(at).copied().flatten().map(|v| v.as_i64()) == Some(index as i64) {
                out.push(PartRef {
                    set: set_idx,
                    part: part_idx,
                });
            }
        }
    }
    out
}

pub(crate) fn list(app: &mut EditorApp, ui: &mut egui::Ui) {
    let Some(doc) = &app.doc else { return };
    let Some(shaders) = app.shader_text.shaders(doc) else {
        ui.add_space(24.0);
        eff_ui::empty_state(ui, icons::CODE, "No shaders");
        return;
    };
    let query = app.outline_query.to_lowercase();
    let view = doc.view();
    let mut select = None;
    for index in 0..shaders.programs.len() {
        let users = users(doc, index);
        let names: Vec<String> = users
            .iter()
            .map(|at| {
                view.ptcl.emitter_sets[at.set].emitters[at.part]
                    .name
                    .clone()
            })
            .collect();
        let label = format!("Shader {index}");
        if !query.is_empty()
            && !label.to_lowercase().contains(&query)
            && !names.iter().any(|n| n.to_lowercase().contains(&query))
        {
            continue;
        }
        let mut row = eff_ui::TreeRow::new(&label)
            .icon(icons::CODE)
            .selected(app.selection == Selection::Shader(index))
            .dim(users.is_empty());
        if !users.is_empty() {
            row = row.badge(users.len().to_string());
        }
        let r = eff_ui::tree_row(ui, row);
        let hover = if names.is_empty() {
            "No part draws with it".to_string()
        } else {
            let mut list: Vec<&str> = names.iter().map(String::as_str).take(12).collect();
            if names.len() > 12 {
                list.push("…");
            }
            list.join("\n")
        };
        r.response.on_hover_text(hover);
        if r.clicked {
            select = Some(Selection::Shader(index));
        }
    }
    if let Some(select) = select {
        app.selection = select;
    }
}

pub(crate) fn inspector(app: &mut EditorApp, ui: &mut egui::Ui, index: usize) {
    let Some(doc) = &app.doc else { return };
    let Some(shaders) = app.shader_text.shaders(doc) else {
        app.selection = Selection::None;
        return;
    };
    let Some(program) = shaders.programs.get(index) else {
        app.selection = Selection::None;
        return;
    };
    ui.horizontal(|ui| {
        ui.label(eff_ui::icons::rich(icons::CODE, 18.0));
        ui.label(
            egui::RichText::new(format!("Shader {index}"))
                .size(17.0)
                .strong(),
        );
    });
    ui.add_space(8.0);
    let view = doc.view();
    let users = users(doc, index);
    let mut select = None;
    eff_ui::Section::new("Drawn by")
        .id("shader users")
        .badge(users.len().to_string())
        .show(ui, |ui| {
            if users.is_empty() {
                ui.label("No part");
            }
            for at in users.iter().take(40) {
                let label = format!(
                    "{} / {}",
                    crate::outline::effect_label(view, at.set),
                    view.ptcl.emitter_sets[at.set].emitters[at.part].name
                );
                if ui.link(label).clicked() {
                    select = Some(*at);
                }
            }
            if users.len() > 40 {
                ui.label(format!("and {} more", users.len() - 40));
            }
        });
    let mut stage_tab = usize::from(app.shader_text.stage == bnsh::STAGE_FRAGMENT);
    ui.add_space(6.0);
    eff_ui::tabs(ui, &mut stage_tab, &["Vertex", "Pixel"]);
    let stage = if stage_tab == 0 {
        bnsh::STAGE_VERTEX
    } else {
        bnsh::STAGE_FRAGMENT
    };
    app.shader_text.stage = stage;
    let Some(stage_data) = program.stages[stage].as_ref() else {
        ui.label("This program has no such stage");
        return;
    };
    ui.add_space(6.0);
    eff_ui::PropertyGrid::new(("shader", index, stage)).show(ui, |grid| {
        grid.row("Code")
            .show(|ui| ui.label(format!("{} bytes", stage_data.code.len())));
        let names = |list: &[bnsh::Binding]| {
            if list.is_empty() {
                "None".to_string()
            } else {
                list.iter()
                    .map(|b| format!("{} @{}", b.name, b.slot))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        };
        grid.row("Reads")
            .hover("Inputs the stage reads")
            .show(|ui| ui.add(egui::Label::new(names(&stage_data.reflection.inputs)).wrap()));
        if stage == bnsh::STAGE_VERTEX {
            grid.row("Passes on")
                .show(|ui| ui.add(egui::Label::new(names(&stage_data.reflection.outputs)).wrap()));
        }
        grid.row("Textures")
            .show(|ui| ui.add(egui::Label::new(names(&stage_data.reflection.samplers)).wrap()));
        grid.row("Constants")
            .hover("The constant banks the stage reads")
            .show(|ui| {
                ui.add(egui::Label::new(names(&stage_data.reflection.constant_buffers)).wrap())
            });
    });
    let text = app.shader_text.text(doc, index, stage);
    if let Some(text) = text {
        code_block(ui, "Maxwell code", ("disassembly", index, stage), &text.0);
        code_block(
            ui,
            "As the preview runs it",
            ("wgsl", index, stage),
            &text.1,
        );
    }
    // The settings compiled into the program, for its first part.
    if let Some(at) = users.first() {
        if let Some(config) = compiled_settings(app, *at, index) {
            code_block(ui, "Compiled settings", ("config", index), &config);
        }
    }
    if let Some(at) = select {
        app.selection = Selection::Part(at);
        app.outline_tab = crate::app::OutlineTab::Effects;
    }
}

/// The settings a part's program is built for, as the shader generator reads them.
fn compiled_settings(app: &mut EditorApp, at: PartRef, program: usize) -> Option<String> {
    let doc = app.doc.as_ref()?;
    let parsed = app.shader_text.parsed(doc)?;
    let shaders = app.shader_text.shaders(doc)?;
    let ptcl = parsed.ptcl_file.as_ref()?;
    let set = ptcl.emitter_list.emitter_sets.get(at.set)?;
    fn nth(
        e: &[effect_library::structs::Emitter],
        n: &mut usize,
    ) -> Option<effect_library::structs::Emitter> {
        for x in e {
            if *n == 0 {
                return Some(x.clone());
            }
            *n -= 1;
            if let Some(found) = nth(&x.children, n) {
                return Some(found);
            }
        }
        None
    }
    let emitter = nth(&set.emitters, &mut at.part.clone())?;
    let data = emitter.data.write(ptcl.vfx_version).ok()?;
    let subsections: Vec<([u8; 4], Vec<u8>)> = emitter
        .subsections
        .iter()
        .filter_map(|s| Some((s.magic.as_bytes().try_into().ok()?, s.data.clone())))
        .collect();
    let config =
        eff_shadergen::rebuild::compiled(&data, &subsections, shaders.programs.get(program)?)?;
    Some(format!("{config:#?}"))
}

fn code_block(
    ui: &mut egui::Ui,
    title: &str,
    salt: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
) {
    let id = egui::Id::unique(&salt);
    eff_ui::Section::new(title)
        .id(id)
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("{} lines", text.lines().count()))
                        .small()
                        .color(eff_ui::theme::current(ui.ctx()).dim),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if eff_ui::icon_button(ui, icons::COPY, "Copy").clicked() {
                        ui.ctx().copy_text(text.to_string());
                    }
                });
            });
            egui::ScrollArea::both()
                .id_salt(id.with("scroll"))
                .max_height(320.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).monospace().size(11.5)).extend(),
                    );
                });
        });
}
