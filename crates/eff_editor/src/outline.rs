//! The outline: the file's effects with their parts, its textures and its shaders.

use eff_edit::create::PRESETS;
use eff_edit::model::LoadedEffect;
use eff_ui::icons;

use crate::app::{Dialog, EditorApp, OutlineTab, Selection};
use crate::document::PartRef;

/// The name an effect plays under in the preview: the entry that plays its set, or the set's
/// own name in a file without entries. `None` for a set nothing can play.
pub fn play_name(view: &LoadedEffect, set: usize) -> Option<String> {
    let entry = view
        .entries
        .iter()
        .find(|e| e.set_idx == Some(set))
        .map(|e| e.name.clone());
    // A set no entry plays as its own (a part of a multi-part effect) plays under its own name,
    // so the view shows that part and not the whole effect.
    entry.or_else(|| view.ptcl.emitter_sets.get(set).map(|s| s.name.clone()))
}

/// What the outline calls an effect: its entry's name where it has one, else its set's.
pub fn effect_label(view: &LoadedEffect, set: usize) -> String {
    let own = view.entries.iter().find(|e| e.set_idx == Some(set));
    let part_of = view
        .entries
        .iter()
        .find(|e| e.variants.iter().any(|v| v.set_idx == Some(set)));
    match (own, part_of) {
        (Some(entry), _) => entry.name.clone(),
        (None, Some(entry)) => {
            let n = entry
                .variants
                .iter()
                .position(|v| v.set_idx == Some(set))
                .unwrap_or(0);
            format!("{} part {}", entry.name, n + 1)
        }
        (None, None) => view
            .ptcl
            .emitter_sets
            .get(set)
            .map(|s| s.name.clone())
            .unwrap_or_default(),
    }
}

fn matches(query: &str, text: &str) -> bool {
    query.is_empty() || text.to_lowercase().contains(&query.to_lowercase())
}

pub(crate) fn panel(app: &mut EditorApp, root: &mut egui::Ui) {
    egui::Panel::left("outline")
        .default_size(280.0)
        .size_range(220.0..=460.0)
        .show(root, |ui| {
            ui.add_space(6.0);
            let mut tab = match app.outline_tab {
                OutlineTab::Effects => 0,
                OutlineTab::Textures => 1,
                OutlineTab::Shaders => 2,
            };
            if eff_ui::tabs(ui, &mut tab, &["Effects", "Textures", "Shaders"]).changed() {
                app.outline_query.clear();
            }
            app.outline_tab = [
                OutlineTab::Effects,
                OutlineTab::Textures,
                OutlineTab::Shaders,
            ][tab];
            ui.add_space(6.0);
            // Right to left: the add button first, then the search field fills exactly what is
            // left. Sizing the field by hand overflowed the panel and grew it every frame.
            let row = egui::vec2(ui.available_width(), 26.0);
            ui.allocate_ui_with_layout(
                row,
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if app.outline_tab == OutlineTab::Textures
                        && app.doc.is_some()
                        && eff_ui::icon_button(ui, icons::PLUS, "Add a picture as a texture")
                            .clicked()
                    {
                        crate::textures::new_from_picture(app);
                    }
                    if app.outline_tab == OutlineTab::Effects
                        && eff_ui::icon_button(ui, icons::PLUS, "New effect").clicked()
                    {
                        let name = app
                            .doc
                            .as_ref()
                            .map(|d| d.unique_effect_name("new_effect"))
                            .unwrap_or_default();
                        app.dialog = Some(Dialog::NewEffect {
                            name,
                            preset: eff_edit::edits::NewPart::Glow,
                            error: None,
                        });
                    }
                    eff_ui::search_field(ui, &mut app.outline_query, "Search");
                },
            );
            ui.add_space(4.0);
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match app.outline_tab {
                    OutlineTab::Effects => effects(app, ui),
                    OutlineTab::Textures => crate::textures::list(app, ui),
                    OutlineTab::Shaders => crate::shaders::list(app, ui),
                });
        });
}

fn effects(app: &mut EditorApp, ui: &mut egui::Ui) {
    let Some(doc) = &app.doc else { return };
    let view = doc.view();
    let query = app.outline_query.clone();
    let mut select = None;
    let mut toggle = None;
    let mut action: Option<Action> = None;
    let mut shown = 0;
    for (set_idx, set) in view.ptcl.emitter_sets.iter().enumerate() {
        let label = effect_label(view, set_idx);
        let part_hit = set.emitters.iter().any(|p| matches(&query, &p.name));
        if !(matches(&query, &label) || matches(&query, &set.name) || part_hit) {
            continue;
        }
        shown += 1;
        let folded = app.folded.contains(&set.name) && query.is_empty();
        let edited = doc
            .edits()
            .authored
            .iter()
            .filter(|e| e.set_name == set.name)
            .count();
        let mut row = eff_ui::TreeRow::new(&label)
            .icon(icons::SPARKLE)
            .selected(app.selection == Selection::Effect(set_idx))
            .dim(set.emitters.is_empty());
        if !set.emitters.is_empty() {
            row = row.expanded(!folded);
        }
        if edited > 0 {
            row = row.badge(edited.to_string());
        }
        let r = eff_ui::tree_row(ui, row);
        let r_hover = if label != set.name {
            format!("Set {}", set.name)
        } else {
            String::new()
        };
        let response = if r_hover.is_empty() {
            r.response.clone()
        } else {
            r.response.clone().on_hover_text(r_hover)
        };
        if r.clicked {
            select = Some(Selection::Effect(set_idx));
        }
        if r.toggled {
            toggle = Some(set.name.clone());
        }
        response.context_menu(|ui| {
            ui.menu_button("Add part", |ui| {
                for (preset, name) in PRESETS {
                    if ui.button(*name).clicked() {
                        action = Some(Action::AddPart(set_idx, *preset, None));
                        ui.close();
                    }
                }
            });
        });
        if folded {
            continue;
        }
        for (part_idx, part) in set.emitters.iter().enumerate() {
            if !query.is_empty() && !part_hit && !matches(&query, &label) {
                continue;
            }
            let at = PartRef {
                set: set_idx,
                part: part_idx,
            };
            let count = doc.edited_count(at);
            let mut row = eff_ui::TreeRow::new(&part.name)
                .depth(1 + part.depth as usize)
                .icon(if part.depth > 0 {
                    icons::FLOW_ARROW
                } else {
                    icons::CIRCLE
                })
                .selected(app.selection == Selection::Part(at));
            if count > 0 {
                row = row.badge(count.to_string());
            }
            let r = eff_ui::tree_row(ui, row);
            if r.clicked {
                select = Some(Selection::Part(at));
            }
            if r.double_clicked {
                action = Some(Action::Rename(at));
            }
            r.response.context_menu(|ui| {
                ui.menu_button("Add part", |ui| {
                    for (preset, name) in PRESETS {
                        if ui.button(*name).clicked() {
                            action = Some(Action::AddPart(set_idx, *preset, None));
                            ui.close();
                        }
                    }
                });
                if part.depth == 0 {
                    ui.menu_button("Add child part", |ui| {
                        for (preset, name) in PRESETS {
                            if ui.button(*name).clicked() {
                                action = Some(Action::AddPart(set_idx, *preset, Some(part_idx)));
                                ui.close();
                            }
                        }
                    });
                }
                ui.separator();
                if ui.button("Rename").clicked() {
                    action = Some(Action::Rename(at));
                    ui.close();
                }
                if ui.button("Duplicate").clicked() {
                    action = Some(Action::Duplicate(at));
                    ui.close();
                }
                if ui.button("Move up").clicked() {
                    action = Some(Action::Move(at, true));
                    ui.close();
                }
                if ui.button("Move down").clicked() {
                    action = Some(Action::Move(at, false));
                    ui.close();
                }
                ui.separator();
                if ui.button("Remove").clicked() {
                    action = Some(Action::Remove(at));
                    ui.close();
                }
            });
        }
    }
    if shown == 0 {
        ui.add_space(24.0);
        if query.is_empty() {
            if eff_ui::EmptyState::new(icons::SPARKLE, "No effects")
                .action("New effect")
                .show(ui)
            {
                action = Some(Action::NewEffect);
            }
        } else {
            eff_ui::empty_state(ui, icons::MAGNIFYING_GLASS, "Nothing matches");
        }
    }
    if let Some(name) = toggle {
        if !app.folded.remove(&name) {
            app.folded.insert(name);
        }
    }
    if let Some(selection) = select {
        if app.selection != selection {
            app.viewport.restart();
        }
        app.selection = selection;
    }
    if let Some(action) = action {
        run(app, action);
    }
}

/// An outline action, run once the outline is drawn.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Action {
    NewEffect,
    AddPart(usize, eff_edit::edits::NewPart, Option<usize>),
    Rename(PartRef),
    Duplicate(PartRef),
    Move(PartRef, bool),
    Remove(PartRef),
}

pub(crate) fn run(app: &mut EditorApp, action: Action) {
    let Some(doc) = &mut app.doc else { return };
    let result = match action {
        Action::NewEffect => {
            app.dialog = Some(Dialog::NewEffect {
                name: doc.unique_effect_name("new_effect"),
                preset: eff_edit::edits::NewPart::Glow,
                error: None,
            });
            Ok(())
        }
        Action::AddPart(set, preset, parent) => doc.add_part(set, preset, parent).map(|at| {
            app.selection = Selection::Part(at);
        }),
        Action::Rename(at) => {
            let name = doc.part(at).map(|p| p.name.clone()).unwrap_or_default();
            app.dialog = Some(Dialog::Rename {
                at,
                name,
                error: None,
            });
            Ok(())
        }
        Action::Duplicate(at) => doc.duplicate_part(at).map(|copy| {
            app.selection = Selection::Part(copy);
        }),
        Action::Move(at, up) => doc.move_part(at, up).map(|moved| {
            app.selection = Selection::Part(moved);
        }),
        Action::Remove(at) => doc.remove_part(at).map(|()| {
            app.selection = Selection::Effect(at.set);
        }),
    };
    if let Err(e) = result {
        app.toasts.error(format!("{e:#}"));
    }
}
