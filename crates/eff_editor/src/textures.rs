//! The file's textures: a list with thumbnails, and a texture's picture, format and users.

use std::collections::HashMap;

use eff_ui::icons;

use crate::app::{Dialog, EditorApp, Selection};
use crate::document::{Document, PartRef};

/// Decoded pictures of the shown file's textures, by name and size, for the file they were
/// decoded from.
#[derive(Default)]
pub(crate) struct Thumbnails {
    /// The pool the pictures were decoded from (its address and length): a new build with other
    /// texture bytes starts over.
    pool: Option<(usize, usize)>,
    cache: HashMap<(String, u32), Option<egui::TextureHandle>>,
}

impl Thumbnails {
    pub(crate) fn clear(&mut self) {
        self.cache.clear();
        self.pool = None;
    }

    /// Drop the pictures if the built file's textures changed.
    pub(crate) fn retire_unused(&mut self, doc: &Document) {
        let pool = doc
            .view()
            .texture_pool
            .as_ref()
            .map(|p| (p.as_ptr() as usize, p.len()));
        if pool != self.pool {
            self.clear();
        }
    }

    /// The picture of texture `index` named `name`, at most `edge` pixels on a side.
    pub(crate) fn get(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        index: usize,
        name: &str,
        edge: u32,
    ) -> Option<egui::TextureHandle> {
        let view = doc.view();
        let pool = view.texture_pool.as_ref()?;
        self.pool = Some((pool.as_ptr() as usize, pool.len()));
        self.cache
            .entry((name.to_string(), edge))
            .or_insert_with(|| {
                let image = eff_textures::decode_preview(
                    pool,
                    index,
                    name,
                    eff_textures::Form::Editable,
                    Some(edge),
                )
                .ok()?;
                let size = [image.width() as usize, image.height() as usize];
                let colour = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                Some(ctx.load_texture(
                    format!("texture {name} {edge}"),
                    colour,
                    egui::TextureOptions::LINEAR,
                ))
            })
            .clone()
    }
}

/// The parts that sample texture `id`, with the slot each samples it in.
pub(crate) fn users(doc: &Document, id: u64) -> Vec<(PartRef, usize)> {
    let mut out = Vec::new();
    let slots: Vec<Option<usize>> = (0..3)
        .map(|s| eff_attrs::index_of(&format!("sampler{s}.texture_id")))
        .collect();
    for (set_idx, set) in doc.view().ptcl.emitter_sets.iter().enumerate() {
        for (part_idx, part) in set.emitters.iter().enumerate() {
            for (slot, at) in slots.iter().enumerate() {
                let samples = at
                    .and_then(|i| part.attrs.get(i).copied().flatten())
                    .is_some_and(|v| v.as_u64() == id);
                if samples {
                    out.push((
                        PartRef {
                            set: set_idx,
                            part: part_idx,
                        },
                        slot,
                    ));
                }
            }
        }
    }
    out
}

/// Start a texture made from a picture.
pub(crate) fn new_from_picture(app: &mut EditorApp) {
    let Some(png) = app.host().pick_image() else {
        return;
    };
    let Some(doc) = &app.doc else { return };
    let taken: Vec<String> = doc
        .view()
        .ptcl
        .bntx_textures
        .iter()
        .map(|t| t.tex_name.clone())
        .collect();
    let stem = png
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "texture".into());
    let name = if taken.contains(&stem) {
        eff_textures::unique_texture_name(&taken, &stem)
    } else {
        stem
    };
    app.dialog = Some(Dialog::NewTexture {
        template: None,
        name,
        png: Some(png),
        format: Default::default(),
        error: None,
    });
}

pub(crate) fn list(app: &mut EditorApp, ui: &mut egui::Ui) {
    let Some(doc) = &app.doc else { return };
    let query = app.outline_query.to_lowercase();
    let textures = doc.view().ptcl.bntx_textures.clone();
    if textures.is_empty() {
        ui.add_space(24.0);
        if eff_ui::EmptyState::new(icons::IMAGE, "No textures")
            .action("Add a picture")
            .show(ui)
        {
            new_from_picture(app);
        }
        return;
    }
    let mut select = None;
    let mut shown = 0;
    for (index, texture) in textures.iter().enumerate() {
        if !query.is_empty() && !texture.tex_name.to_lowercase().contains(&query) {
            continue;
        }
        shown += 1;
        let selected = app.selection == Selection::Texture(texture.tex_name.clone());
        let thumb = app.thumbs.get(ui.ctx(), doc, index, &texture.tex_name, 48);
        let row = ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
            let theme = eff_ui::theme::current(ui.ctx());
            ui.painter().rect_filled(rect, 4.0, theme.sunk);
            if let Some(thumb) = &thumb {
                let size = thumb.size_vec2();
                let scale = (rect.width() / size.x).min(rect.height() / size.y);
                let fit = egui::Rect::from_center_size(rect.center(), size * scale);
                ui.painter().image(
                    thumb.id(),
                    fit,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            ui.vertical(|ui| {
                ui.add_space(3.0);
                let name = egui::RichText::new(&texture.tex_name);
                ui.label(if selected { name.strong() } else { name });
                ui.label(
                    egui::RichText::new(format!(
                        "{}×{}  {}",
                        texture.width, texture.height, texture.format
                    ))
                    .small()
                    .color(theme.dim),
                );
            });
        });
        let response = ui.interact(
            row.response.rect,
            ui.scope_id().with(("texture row", index)),
            egui::Sense::click(),
        );
        if selected {
            ui.painter().rect_stroke(
                row.response.rect.expand(2.0),
                4.0,
                egui::Stroke::new(1.0, eff_ui::theme::current(ui.ctx()).accent),
                egui::StrokeKind::Outside,
            );
        }
        if response.clicked() {
            select = Some(Selection::Texture(texture.tex_name.clone()));
        }
        ui.add_space(4.0);
    }
    if shown == 0 {
        ui.add_space(24.0);
        eff_ui::empty_state(ui, icons::MAGNIFYING_GLASS, "Nothing matches");
    }
    if let Some(select) = select {
        app.selection = select;
    }
}

pub(crate) fn inspector(app: &mut EditorApp, ui: &mut egui::Ui, name: &str) {
    let Some(doc) = &app.doc else { return };
    let view = doc.view();
    let Some((index, texture)) = view
        .ptcl
        .bntx_textures
        .iter()
        .enumerate()
        .find(|(_, t)| t.tex_name == name)
    else {
        app.selection = Selection::None;
        return;
    };
    let texture = texture.clone();
    ui.horizontal(|ui| {
        ui.label(eff_ui::icons::rich(icons::IMAGE, 18.0));
        ui.label(egui::RichText::new(name).size(17.0).strong());
    });
    ui.add_space(8.0);
    let picture = app.thumbs.get(ui.ctx(), doc, index, name, 512);
    let width = ui.available_width();
    let theme = eff_ui::theme::current(ui.ctx());
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(width, width.min(320.0)), egui::Sense::hover());
    // A checkerboard shows what is see-through.
    let cell = 12.0;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, theme.sunk);
    let (cols, rows) = (
        (rect.width() / cell) as i32 + 1,
        (rect.height() / cell) as i32 + 1,
    );
    for y in 0..rows {
        for x in 0..cols {
            if (x + y) % 2 == 0 {
                let min = rect.min + egui::vec2(x as f32 * cell, y as f32 * cell);
                painter.rect_filled(
                    egui::Rect::from_min_size(min, egui::vec2(cell, cell)).intersect(rect),
                    0.0,
                    theme.faint(),
                );
            }
        }
    }
    match &picture {
        Some(picture) => {
            let size = picture.size_vec2();
            let scale = (rect.width() / size.x).min(rect.height() / size.y);
            painter.image(
                picture.id(),
                egui::Rect::from_center_size(rect.center(), size * scale),
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        None => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "This format cannot be shown",
                egui::FontId::proportional(13.0),
                theme.dim,
            );
        }
    }
    ui.add_space(8.0);
    let users = texture.id.map(|id| users(doc, id)).unwrap_or_default();
    let mut select = None;
    eff_ui::PropertyGrid::new(("texture", name)).show(ui, |grid| {
        grid.row("Size")
            .show(|ui| ui.label(format!("{} × {}", texture.width, texture.height)));
        if texture.layers > 1 {
            grid.row("Layers")
                .show(|ui| ui.label(texture.layers.to_string()));
        }
        grid.row("Format").show(|ui| ui.label(&texture.format));
        grid.row("Used by").show(|ui| {
            ui.vertical(|ui| {
                if users.is_empty() {
                    ui.label("Nothing");
                }
                for (at, slot) in users.iter().take(24) {
                    let set = &view.ptcl.emitter_sets[at.set];
                    let label = format!(
                        "{} / {}  slot {}",
                        crate::outline::effect_label(view, at.set),
                        set.emitters[at.part].name,
                        slot + 1
                    );
                    if ui.link(label).clicked() {
                        select = Some(*at);
                    }
                }
                if users.len() > 24 {
                    ui.label(format!("and {} more", users.len() - 24));
                }
            });
        });
    });
    ui.add_space(12.0);
    let mut replace = false;
    let mut export = false;
    let mut copy = false;
    let mut remove = false;
    ui.horizontal_wrapped(|ui| {
        if texture.convertible {
            replace = eff_ui::button(ui, "Replace with PNG")
                .on_hover_text("Encoded in this texture's own format and size")
                .clicked();
            export = eff_ui::button(ui, "Export PNG").clicked();
        }
        copy = eff_ui::button(ui, "Add a copy")
            .on_hover_text(
                "A new texture shaped like this one, to give one part a picture of its own",
            )
            .clicked();
        if users.is_empty() {
            remove = eff_ui::button(ui, "Remove").clicked();
        }
    });
    if let Some(at) = select {
        app.selection = Selection::Part(at);
        app.outline_tab = crate::app::OutlineTab::Effects;
        return;
    }
    let name = name.to_string();
    let pool = view.texture_pool.clone();
    let taken: Vec<String> = view
        .ptcl
        .bntx_textures
        .iter()
        .map(|t| t.tex_name.clone())
        .collect();
    if export {
        let suggested = format!("{name}.png");
        if let (Some(pool), Some(path)) = (pool, app.host().pick_save_image(&suggested)) {
            match eff_textures::export_png(&pool, index, &name, eff_textures::Form::Editable)
                .and_then(|png| std::fs::write(&path, png).map_err(Into::into))
            {
                Ok(()) => app.toasts.ok(format!("Wrote {}", path.display())),
                Err(e) => app.toasts.error(format!("{e:#}")),
            }
        }
    }
    if replace {
        if let Some(path) = app.host().pick_image() {
            if let Err(e) = app
                .doc
                .as_mut()
                .map(|d| d.replace_texture(&name, &path))
                .transpose()
            {
                app.toasts.error(format!("{e:#}"));
            }
        }
    }
    if copy {
        let new_name = eff_textures::unique_texture_name(&taken, &name);
        app.dialog = Some(Dialog::NewTexture {
            template: Some(name.clone()),
            name: new_name,
            png: None,
            format: Default::default(),
            error: None,
        });
    }
    if remove {
        match app.doc.as_mut().map(|d| d.remove_texture(&name)) {
            Some(Err(e)) => app.toasts.error(format!("{e:#}")),
            _ => app.selection = Selection::None,
        }
    }
}
