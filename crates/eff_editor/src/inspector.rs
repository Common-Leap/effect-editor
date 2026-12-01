//! The inspector: what is selected, every setting of it, and the actions on it.

use eff_attrs::{Attr, AttrKind, AttrValue, Unit};
use eff_edit::create::PRESETS;
use eff_ui::icons;

use crate::app::{EditorApp, Selection};
use crate::document::{Document, Key, KeyTable, PartRef};
use crate::outline::{effect_label, Action};

pub(crate) fn panel(app: &mut EditorApp, root: &mut egui::Ui) {
    egui::Panel::right("inspector")
        .default_size(400.0)
        .size_range(320.0..=640.0)
        .show(root, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(8.0);
                    match app.selection.clone() {
                        Selection::None => {
                            ui.add_space(40.0);
                            eff_ui::empty_state(ui, icons::SLIDERS, "Nothing selected");
                        }
                        Selection::Effect(set) => effect(app, ui, set),
                        Selection::Part(at) => part(app, ui, at),
                        Selection::Texture(name) => crate::textures::inspector(app, ui, &name),
                        Selection::Shader(index) => crate::shaders::inspector(app, ui, index),
                    }
                    ui.add_space(24.0);
                });
        });
}

fn heading(ui: &mut egui::Ui, icon: &str, title: &str) {
    ui.horizontal(|ui| {
        ui.label(eff_ui::icons::rich(icon, 18.0));
        ui.label(egui::RichText::new(title).size(17.0).strong());
    });
}

fn effect(app: &mut EditorApp, ui: &mut egui::Ui, set_idx: usize) {
    let Some(doc) = &app.doc else { return };
    let view = doc.view();
    let Some(set) = view.ptcl.emitter_sets.get(set_idx) else {
        app.selection = Selection::None;
        return;
    };
    heading(ui, icons::SPARKLE, &effect_label(view, set_idx));
    ui.add_space(8.0);
    let mut action = None;
    let mut variant_edit: Option<(String, usize, u16, String)> = None;
    eff_ui::PropertyGrid::new(("effect", set_idx)).show(ui, |grid| {
        grid.row("Set")
            .hover("The emitter set: the file's own name for this effect's parts")
            .show(|ui| ui.label(&set.name));
        grid.row("Parts")
            .show(|ui| ui.label(set.emitters.len().to_string()));
        for entry in view.entries.iter().filter(|e| {
            e.set_idx == Some(set_idx) || e.variants.iter().any(|v| v.set_idx == Some(set_idx))
        }) {
            if entry.name != effect_label(view, set_idx) {
                grid.row("Also played as")
                    .hover("Another name the game spawns it by")
                    .show(|ui| ui.label(&entry.name));
            }
            for (n, variant) in entry
                .variants
                .iter()
                .enumerate()
                .filter(|(_, v)| v.set_idx == Some(set_idx))
            {
                let mut frame = variant.start_frame as i64;
                let r = grid
                    .row("Starts at")
                    .hover("Frames after the effect is spawned")
                    .show(|ui| {
                        eff_ui::drag_i64(ui, &mut frame)
                            .range(0..=65535)
                            .suffix(" frames")
                            .name("Starts at")
                            .show()
                    });
                if r.inner.changed() {
                    variant_edit =
                        Some((entry.name.clone(), n, frame as u16, variant.bone.clone()));
                }
                let mut bone = variant.bone.clone();
                let r = grid
                    .row("Bone")
                    .hover("The bone this part hangs off; empty for the effect's own")
                    .show(|ui| eff_ui::text_field(ui, &mut bone));
                if r.inner.lost_focus() && bone != variant.bone {
                    variant_edit = Some((entry.name.clone(), n, variant.start_frame, bone));
                }
            }
            if let Some(model) = &entry.model {
                grid.row("Model").show(|ui| ui.label(&model.name));
            }
        }
    });
    ui.add_space(12.0);
    ui.menu_button(eff_ui::icons::text(icons::PLUS, "Add part"), |ui| {
        for (preset, name) in PRESETS {
            if ui.button(*name).clicked() {
                action = Some(Action::AddPart(set_idx, *preset, None));
                ui.close();
            }
        }
    });
    if let Some((entry, n, frame, bone)) = variant_edit {
        if let Err(e) = app
            .doc
            .as_mut()
            .expect("open")
            .set_variant(&entry, n, frame, &bone)
        {
            app.toasts.error(format!("{e:#}"));
        }
    }
    if let Some(action) = action {
        crate::outline::run(app, action);
    }
}

fn part(app: &mut EditorApp, ui: &mut egui::Ui, at: PartRef) {
    let Some(doc) = &app.doc else { return };
    let Some(def) = doc.part(at) else {
        app.selection = Selection::Effect(at.set);
        return;
    };
    let name = def.name.clone();
    let edited = doc.edited_count(at);
    let mut action = None;
    let mut reset = false;
    ui.horizontal(|ui| {
        ui.label(eff_ui::icons::rich(
            if def.depth > 0 {
                icons::FLOW_ARROW
            } else {
                icons::CIRCLE
            },
            18.0,
        ));
        ui.label(egui::RichText::new(&name).size(17.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if eff_ui::icon_button(ui, icons::TRASH, "Remove part (Delete)").clicked() {
                action = Some(Action::Remove(at));
            }
            if eff_ui::icon_button(ui, icons::COPY, "Duplicate part (Ctrl+D)").clicked() {
                action = Some(Action::Duplicate(at));
            }
            if eff_ui::icon_button(ui, icons::PENCIL, "Rename part").clicked() {
                action = Some(Action::Rename(at));
            }
            if edited > 0
                && eff_ui::icon_button(ui, icons::ARROW_COUNTER_CLOCKWISE, "Put every setting back")
                    .clicked()
            {
                reset = true;
            }
            if edited > 0 {
                eff_ui::badge(ui, &format!("{edited} edited"), eff_ui::Kind::Accent);
            }
        });
    });
    ui.add_space(6.0);
    eff_ui::search_field(ui, &mut app.settings_query, "Search settings");
    ui.add_space(6.0);
    let query = app.settings_query.to_lowercase();
    let doc = app.doc.as_mut().expect("checked above");
    shader_row(doc, ui, at, &mut app.selection, &mut app.outline_tab);
    let mut errors = Vec::new();
    for (section, groups) in eff_attrs::SECTIONS {
        let rows: Vec<(&str, Vec<&'static Attr>)> = groups
            .iter()
            .map(|group| {
                let attrs = eff_attrs::table()
                    .iter()
                    .filter(|a| a.group == *group)
                    .filter(|a| shown_as_row(a))
                    .filter(|a| doc.attr(at, a.id).is_some())
                    .filter(|a| {
                        query.is_empty()
                            || a.label.to_lowercase().contains(&query)
                            || a.id.contains(&query)
                            || a.doc.to_lowercase().contains(&query)
                            || group.to_lowercase().contains(&query)
                    })
                    .collect();
                (*group, attrs)
            })
            .collect();
        let tables: Vec<KeyTable> = groups
            .iter()
            .flat_map(|g| tables_of(g))
            .filter(|t| query.is_empty() || t.label().to_lowercase().contains(&query))
            .collect();
        let count: usize = rows.iter().map(|(_, a)| a.len()).sum::<usize>() + tables.len();
        if count == 0 {
            continue;
        }
        let edited_here = rows
            .iter()
            .flat_map(|(_, a)| a.iter())
            .filter(|a| doc.is_edited(at, a.id))
            .count();
        let mut header = eff_ui::Section::new(section)
            .id(("section", *section))
            .default_open(true);
        if edited_here > 0 {
            header = header.badge_kind(edited_here.to_string(), eff_ui::Kind::Accent);
        }
        if !query.is_empty() {
            header = header.open(true);
        }
        header.show(ui, |ui| {
            for (group, attrs) in &rows {
                let slot = eff_attrs::texture_slot_of(group);
                let group_tables = tables_of(group);
                if attrs.is_empty() && group_tables.iter().all(|t| !tables.contains(t)) {
                    continue;
                }
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(*group)
                        .small()
                        .color(eff_ui::theme::current(ui.ctx()).dim),
                );
                for table in group_tables.iter().filter(|t| tables.contains(t)) {
                    if let Err(e) = key_table(doc, ui, at, *table) {
                        errors.push(e);
                    }
                }
                eff_ui::PropertyGrid::new(("attrs", *group)).show(ui, |grid| {
                    if let (Some(slot), true) = (slot, group.contains("sampling")) {
                        if let Err(e) = texture_row(doc, grid, at, slot) {
                            errors.push(e);
                        }
                    }
                    for attr in attrs {
                        if let Err(e) = attr_row(doc, grid, at, attr) {
                            errors.push(e);
                        }
                    }
                });
            }
        });
    }
    other_values(doc, ui, at, &query, &mut errors);
    sections(doc, ui, at, &mut errors);
    for e in errors {
        app.toasts.error(format!("{e:#}"));
    }
    if reset {
        if let Err(e) = app.doc.as_mut().expect("open").reset_part(at) {
            app.toasts.error(format!("{e:#}"));
        }
    }
    if let Some(action) = action {
        crate::outline::run(app, action);
    }
}

/// Settings a key table editor shows instead of a row of their own.
fn shown_as_row(attr: &Attr) -> bool {
    !(attr.id.contains(".keys[")
        || eff_attrs::is_key_count(attr.id)
        || attr.id.ends_with(".texture_id"))
}

fn tables_of(group: &str) -> Vec<KeyTable> {
    match group {
        g if g == eff_attrs::G_COLOR_KEYS => vec![KeyTable::Color0, KeyTable::Color1],
        g if g == eff_attrs::G_ALPHA_KEYS => vec![KeyTable::Alpha0, KeyTable::Alpha1],
        g if g == eff_attrs::G_SCALE_KEYS => vec![KeyTable::Scale],
        g if g == eff_attrs::G_PARAM_KEYS => vec![KeyTable::Param],
        _ => Vec::new(),
    }
}

/// The gesture a control's edits belong to: one undo step per drag of one setting of one part.
fn gesture(at: PartRef, id: &str) -> String {
    format!("{}:{}:{id}", at.set, at.part)
}

fn attr_row(
    doc: &mut Document,
    grid: &mut eff_ui::Grid<'_>,
    at: PartRef,
    attr: &Attr,
) -> anyhow::Result<()> {
    let Some(value) = doc.attr(at, attr.id) else {
        return Ok(());
    };
    let modified = doc.is_edited(at, attr.id);
    let hover = format!("{}\n{}", attr.doc, attr.id);
    let mut next: Option<AttrValue> = None;
    let mut done = false;
    let row = grid
        .row(attr.label)
        .hover(&hover)
        .modified(modified)
        .show(|ui| {
            let response = match attr.kind {
                AttrKind::Float { speed } => {
                    let mut v = value.as_f32();
                    let field = eff_ui::drag_f32(ui, &mut v).speed(speed).name(attr.label);
                    let field = match eff_attrs::unit_of(attr.id) {
                        Unit::Percent => field.suffix("%"),
                        Unit::Degrees => field.suffix("°"),
                        Unit::None => field,
                    };
                    let r = field.show();
                    if r.changed() && v.is_finite() {
                        next = Some(AttrValue::Float(v));
                    }
                    r
                }
                AttrKind::Int => {
                    let mut v = value.as_i64();
                    let r = eff_ui::drag_i64(ui, &mut v).name(attr.label).show();
                    if r.changed() {
                        next = Some(AttrValue::Int(v));
                    }
                    r
                }
                AttrKind::UInt => {
                    let mut v = value.as_u64();
                    let r = eff_ui::drag_u64(ui, &mut v).name(attr.label).show();
                    if r.changed() {
                        next = Some(AttrValue::UInt(v));
                    }
                    r
                }
                AttrKind::Flag => {
                    let mut on = value.as_bool();
                    let r = eff_ui::toggle(ui, &mut on);
                    if r.changed() {
                        next = Some(AttrValue::Int(on as i64));
                    }
                    r
                }
                AttrKind::Enum(names) => {
                    let stored = value.as_i64();
                    match usize::try_from(stored).ok().filter(|i| *i < names.len()) {
                        Some(mut at_) => {
                            let r = eff_ui::choice(ui, attr.id, &mut at_, names);
                            if r.changed() {
                                next = Some(AttrValue::Int(at_ as i64));
                            }
                            r
                        }
                        // A value the names do not cover stays editable as a number.
                        None => {
                            let mut v = stored;
                            let r = eff_ui::drag_i64(ui, &mut v).name(attr.label).show();
                            if r.changed() {
                                next = Some(AttrValue::Int(v));
                            }
                            r
                        }
                    }
                }
            };
            done = response.drag_stopped() || response.lost_focus();
        });
    if row.reset {
        doc.reset_attr(at, attr.id)?;
        return Ok(());
    }
    if let Some(next) = next {
        if !next.same(value) {
            doc.set_attrs_in(
                Some(&gesture(at, attr.id)),
                at,
                &[(attr.id.to_string(), next)],
            )?;
        }
    }
    if done {
        doc.end_gesture();
    }
    Ok(())
}

/// The texture a slot samples, picked from the file's textures.
fn texture_row(
    doc: &mut Document,
    grid: &mut eff_ui::Grid<'_>,
    at: PartRef,
    slot: usize,
) -> anyhow::Result<()> {
    let id_attr = format!("sampler{slot}.texture_id");
    let Some(id) = doc.attr(at, &id_attr).map(AttrValue::as_u64) else {
        return Ok(());
    };
    let textures: Vec<(String, Option<u64>)> = doc
        .view()
        .ptcl
        .bntx_textures
        .iter()
        .map(|t| (t.tex_name.clone(), t.id))
        .collect();
    let current = textures.iter().position(|(_, tid)| *tid == Some(id));
    let mut names: Vec<&str> = vec!["None"];
    names.extend(textures.iter().map(|(n, _)| n.as_str()));
    let mut picked = current.map_or(0, |i| i + 1);
    let modified = doc.is_edited(at, &id_attr);
    let row = grid
        .row("Texture")
        .hover("The picture this slot samples")
        .modified(modified)
        .show(|ui| eff_ui::choice(ui, (at.set, at.part, slot), &mut picked, &names));
    if row.reset {
        doc.reset_attr(at, &id_attr)?;
    } else if row.inner.changed() {
        let name = (picked > 0).then(|| textures[picked - 1].0.clone());
        doc.set_part_texture(at, slot, name.as_deref())?;
    }
    Ok(())
}

fn key_table(
    doc: &mut Document,
    ui: &mut egui::Ui,
    at: PartRef,
    table: KeyTable,
) -> anyhow::Result<()> {
    let keys = doc.keys(at, table);
    let max = eff_attrs::KEY_SLOTS as usize;
    let gesture_id = gesture(at, table.id());
    let salt = ("keys", at.set, at.part, table.id());
    let edited = doc.is_edited(at, table.count_id())
        || (0..max)
            .any(|n| doc.is_edited(at, &format!("emitter_static.{}.keys[{n}].x", table.id())));
    ui.horizontal(|ui| {
        ui.label(table.label());
        if edited {
            eff_ui::badge(ui, "edited", eff_ui::Kind::Accent);
        }
    });
    let (changed, dragging, keys): (bool, bool, Vec<Key>) = match table.channels() {
        1 => {
            let mut k: Vec<eff_ui::Key<1>> = keys
                .iter()
                .map(|k| eff_ui::Key::new(k.time, [k.value[0]]))
                .collect();
            let r = eff_ui::KeyframeEditor::new(salt, &mut k)
                .max_keys(max)
                .min_keys(1)
                .fit_include(0.0..=1.0)
                .show(ui);
            let out = k
                .iter()
                .map(|k| Key {
                    time: k.time,
                    value: [k.value[0]; 3],
                })
                .collect();
            (r.changed, r.dragging, out)
        }
        2 => {
            let mut k: Vec<eff_ui::Key<2>> = keys
                .iter()
                .map(|k| eff_ui::Key::new(k.time, [k.value[0], k.value[1]]))
                .collect();
            let r = eff_ui::KeyframeEditor::new(salt, &mut k)
                .max_keys(max)
                .min_keys(1)
                .names(["Width", "Height"])
                .fit_include(0.0..=1.0)
                .show(ui);
            let out = k
                .iter()
                .map(|k| Key {
                    time: k.time,
                    value: [k.value[0], k.value[1], k.value[1]],
                })
                .collect();
            (r.changed, r.dragging, out)
        }
        _ => {
            let mut k: Vec<eff_ui::Key<3>> = keys
                .iter()
                .map(|k| eff_ui::Key::new(k.time, k.value))
                .collect();
            let editor = eff_ui::KeyframeEditor::new(salt, &mut k)
                .max_keys(max)
                .min_keys(1);
            let editor = if matches!(table, KeyTable::Param) {
                editor.names(["X", "Y", "Z"])
            } else {
                editor.colour()
            };
            let r = editor.fit_include(0.0..=1.0).show(ui);
            let out = k
                .iter()
                .map(|k| Key {
                    time: k.time,
                    value: k.value,
                })
                .collect();
            (r.changed, r.dragging, out)
        }
    };
    if changed {
        doc.set_keys_in(Some(&gesture_id), at, table, &keys)?;
    }
    if !dragging {
        // A drag of a key is one undo step; the next edit starts another.
        if changed {
            doc.end_gesture();
        }
    }
    ui.add_space(6.0);
    Ok(())
}

/// The part's shader: which program draws it, and building one from its settings.
fn shader_row(
    doc: &mut Document,
    ui: &mut egui::Ui,
    at: PartRef,
    selection: &mut Selection,
    tab: &mut crate::app::OutlineTab,
) {
    let index = doc
        .attr(at, "shader_references.shader_index")
        .map(AttrValue::as_i64)
        .unwrap_or(-1);
    let pending = doc.is_edited(at, "shader_references.shader_index") && index < 0;
    let note = doc
        .built()
        .warnings
        .iter()
        .find(|w| {
            doc.part(at)
                .is_some_and(|p| w.starts_with(&format!("shader:{}:", p.name)))
        })
        .cloned();
    eff_ui::card_frame(ui).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(eff_ui::icons::rich(icons::CODE, 16.0));
            if index >= 0 {
                if ui
                    .link(format!("Shader {index}"))
                    .on_hover_text("Show this shader")
                    .clicked()
                {
                    *selection = Selection::Shader(index as usize);
                    *tab = crate::app::OutlineTab::Shaders;
                }
            } else if pending {
                ui.label("Building a shader");
            } else {
                ui.label("No shader");
            }
            if let Some(note) = &note {
                eff_ui::badge(ui, "Kept its own", eff_ui::Kind::Warn).on_hover_text(note);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button("Build from settings")
                    .on_hover_text(
                        "Build this part a new shader from its settings when the file is written, \
                         instead of keeping the one it has",
                    )
                    .clicked()
                {
                    let _ = doc.rebuild_shader(at);
                }
            });
        });
    });
    ui.add_space(6.0);
}

/// The part's own sections (custom shader data, stripes, magnets, ...), as the file has them.
fn sections(doc: &mut Document, ui: &mut egui::Ui, at: PartRef, errors: &mut Vec<anyhow::Error>) {
    let Some(def) = doc.part(at).cloned() else {
        return;
    };
    if def.subsections.is_empty() {
        return;
    }
    let pristine = doc.source_part(at).cloned().unwrap_or_else(|| def.clone());
    let mut working = def.clone();
    eff_ui::Section::new("Sections")
        .id("part sections")
        .badge(def.subsections.len().to_string())
        .default_open(false)
        .show(ui, |ui| {
            if crate::sections::draw(ui, &mut working, &pristine) {
                for (index, (now, was)) in
                    working.subsections.iter().zip(&def.subsections).enumerate()
                {
                    if now.data != was.data {
                        let gesture = format!("{}:{}:section{index}", at.set, at.part);
                        if let Err(e) = doc.set_section_data(Some(&gesture), at, index, &now.data) {
                            errors.push(e);
                        }
                    }
                }
            }
        });
}

/// The fields no named setting covers: values the format's documentation does not name, and
/// blocks of other versions than Smash's. Grouped by the block they are in.
fn other_values(
    doc: &mut Document,
    ui: &mut egui::Ui,
    at: PartRef,
    query: &str,
    errors: &mut Vec<anyhow::Error>,
) {
    let version = doc.vfx_version();
    let fields: Vec<&eff_attrs::raw::RawField> = eff_attrs::raw::fields(version)
        .iter()
        .filter(|f| doc.attr(at, &f.id).is_some())
        .filter(|f| query.is_empty() || f.id.to_lowercase().contains(query))
        .collect();
    if fields.is_empty() {
        return;
    }
    let edited = fields.iter().filter(|f| doc.is_edited(at, &f.id)).count();
    let mut header = eff_ui::Section::new("Other values")
        .id("other values")
        .default_open(false);
    header = if edited > 0 {
        header.badge_kind(edited.to_string(), eff_ui::Kind::Accent)
    } else {
        header.badge(fields.len().to_string())
    };
    if !query.is_empty() {
        header = header.open(true);
    }
    header.show(ui, |ui| {
        let mut blocks: Vec<&str> = fields.iter().map(|f| f.block.as_str()).collect();
        blocks.dedup();
        for block in blocks {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(block)
                    .small()
                    .color(eff_ui::theme::current(ui.ctx()).dim),
            );
            eff_ui::PropertyGrid::new(("raw", block)).show(ui, |grid| {
                for field in fields.iter().filter(|f| f.block == block) {
                    if let Err(e) = raw_row(doc, grid, at, field) {
                        errors.push(e);
                    }
                }
            });
        }
    });
}

fn raw_row(
    doc: &mut Document,
    grid: &mut eff_ui::Grid<'_>,
    at: PartRef,
    field: &eff_attrs::raw::RawField,
) -> anyhow::Result<()> {
    let Some(value) = doc.attr(at, &field.id) else {
        return Ok(());
    };
    let hover = format!(
        "No name for this value is known; it is written where the format keeps it\n{}",
        &field.id[eff_attrs::raw::PREFIX.len()..]
    );
    let mut next = None;
    let mut done = false;
    let row = grid
        .row(&field.label)
        .hover(&hover)
        .modified(doc.is_edited(at, &field.id))
        .show(|ui| {
            let response = match field.kind {
                eff_attrs::raw::RawKind::Flag => {
                    let mut on = value.as_bool();
                    let r = eff_ui::toggle(ui, &mut on);
                    if r.changed() {
                        next = Some(AttrValue::Int(on as i64));
                    }
                    r
                }
                eff_attrs::raw::RawKind::Float => {
                    let mut v = value.as_f32();
                    let r = eff_ui::drag_f32(ui, &mut v)
                        .speed(0.01)
                        .name(&field.label)
                        .show();
                    if r.changed() && v.is_finite() {
                        next = Some(AttrValue::Float(v));
                    }
                    r
                }
                eff_attrs::raw::RawKind::Int => {
                    let mut v = value.as_i64();
                    let r = eff_ui::drag_i64(ui, &mut v).name(&field.label).show();
                    if r.changed() {
                        next = Some(AttrValue::Int(v));
                    }
                    r
                }
                eff_attrs::raw::RawKind::Choice(names) => {
                    let mut at_ = value.as_i64().clamp(0, names.len() as i64 - 1) as usize;
                    let r = eff_ui::choice(ui, field.id.as_str(), &mut at_, names);
                    if r.changed() {
                        next = Some(AttrValue::Int(at_ as i64));
                    }
                    r
                }
            };
            done = response.drag_stopped() || response.lost_focus();
        });
    if row.reset {
        doc.reset_attr(at, &field.id)?;
    } else if let Some(next) = next {
        doc.set_attrs_in(
            Some(&gesture(at, &field.id)),
            at,
            &[(field.id.clone(), next)],
        )?;
    }
    if done {
        doc.end_gesture();
    }
    Ok(())
}
