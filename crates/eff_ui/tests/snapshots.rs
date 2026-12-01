//! Image snapshots of the gallery and of the key widgets, in both themes.
//! Update with `UPDATE_SNAPSHOTS=1 cargo test -p eff_ui --test snapshots`.

#[path = "../examples/gallery.rs"]
mod gallery;

use eff_ui::{
    colour_rgba, drag_f32, theme, toggle, vec3_field, Key, KeyframeEditor, PropertyGrid, Theme,
};
use egui::{vec2, Vec2};
use egui_kittest::{kittest::Queryable as _, Harness, SnapshotResults};
use gallery::Gallery;

fn gallery(dark: bool) -> Harness<'static, Gallery> {
    Harness::builder()
        .with_size(vec2(1180.0, 860.0))
        .with_render_cursor(false)
        .build_ui_state(|ui, g: &mut Gallery| g.ui(ui), Gallery::new(dark))
}

#[test]
fn gallery_dark() {
    let mut harness = gallery(true);
    harness.run();
    harness.snapshot("gallery_dark");
}

#[test]
fn gallery_light() {
    let mut harness = gallery(false);
    harness.run();
    harness.snapshot("gallery_light");
}

/// A harness for `app` in the given theme, on a page-coloured background with a 12 margin.
fn widget<S: 'static>(
    dark: bool,
    size: Vec2,
    state: S,
    mut app: impl FnMut(&mut egui::Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let theme = if dark { Theme::dark() } else { Theme::light() };
    Harness::builder()
        .with_size(size)
        .with_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        })
        .with_render_cursor(false)
        .with_context_setup(move |ctx| theme::install(ctx, &theme))
        .build_ui_state(
            move |ui, state: &mut S| {
                let t = theme::current(ui);
                egui::Frame::new()
                    .fill(t.panel)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        app(ui, state);
                    });
            },
            state,
        )
}

fn both_themes(name: &str, mut run: impl FnMut(bool) -> Harness<'static, ()>) {
    let mut results = SnapshotResults::new();
    for (dark, suffix) in [(true, "dark"), (false, "light")] {
        let mut harness = run(dark);
        results.add(harness.try_snapshot(format!("{name}_{suffix}")));
    }
    results.unwrap();
}

#[test]
fn keyframes_scalar() {
    both_themes("keyframes_scalar", |dark| {
        let mut keys = vec![
            Key::new(0.0, [0.0]),
            Key::new(0.12, [1.0]),
            Key::new(0.65, [0.85]),
            Key::new(1.0, [0.0]),
        ];
        let mut h = widget(dark, vec2(420.0, 380.0), (), move |ui, _| {
            KeyframeEditor::new("opacity", &mut keys)
                .value_range(0.0..=1.0)
                .show(ui);
        });
        h.run();
        h.get_by_label("Key 2").hover();
        h.run_steps(4);
        h
    });
}

#[test]
fn keyframes_channels() {
    both_themes("keyframes_channels", |dark| {
        let mut keys = vec![
            Key::new(0.0, [0.0, 2.0, 0.5]),
            Key::new(0.3, [0.6, 1.0, -0.4]),
            Key::new(1.0, [1.0, -0.5, 0.0]),
        ];
        let mut h = widget(dark, vec2(420.0, 360.0), (), move |ui, _| {
            KeyframeEditor::new("velocity", &mut keys).show(ui);
        });
        h.run();
        h
    });
}

#[test]
fn keyframes_colour() {
    both_themes("keyframes_colour", |dark| {
        let mut keys = vec![
            Key::new(0.0, [1.0, 0.9, 0.4, 1.0]),
            Key::new(0.4, [1.0, 0.35, 0.05, 1.0]),
            Key::new(1.0, [0.25, 0.05, 0.6, 0.0]),
        ];
        let mut h = widget(dark, vec2(420.0, 400.0), (), move |ui, _| {
            KeyframeEditor::new("colour", &mut keys)
                .colour()
                .max_keys(3)
                .show(ui);
        });
        h.run();
        h
    });
}

#[derive(Clone)]
struct Props {
    rate: f32,
    life: f32,
    offset: [f32; 3],
    visible: bool,
    tint: [f32; 4],
}

impl Default for Props {
    fn default() -> Self {
        Self {
            rate: 12.5,
            life: 40.0,
            offset: [0.0, 2.5, -1.0],
            visible: false,
            tint: [1.0, 0.55, 0.12, 1.0],
        }
    }
}

fn props_ui(ui: &mut egui::Ui, p: &mut Props) {
    PropertyGrid::new("props").show(ui, |grid| {
        grid.row("Rate")
            .hover("Particles per frame")
            .edit(&mut p.rate, 10.0, |ui, v| {
                drag_f32(ui, v).suffix("/ frame").show()
            });
        grid.row("Life")
            .edit(&mut p.life, 40.0, |ui, v| drag_f32(ui, v).show());
        grid.row("Offset from the emitter origin")
            .edit(&mut p.offset, [0.0; 3], |ui, v| vec3_field(ui, v).show());
        grid.row("Visible").edit(&mut p.visible, true, toggle);
        grid.row("Tint").edit(&mut p.tint, [1.0; 4], colour_rgba);
    });
}

#[test]
fn property_grid() {
    let mut results = SnapshotResults::new();
    for (dark, suffix) in [(true, "dark"), (false, "light")] {
        let mut h = widget(dark, vec2(400.0, 210.0), Props::default(), props_ui);
        h.run();
        h.get_by_label("Rate").hover();
        h.run();
        results.add(h.try_snapshot(format!("property_grid_{suffix}")));

        let mut narrow = widget(dark, vec2(200.0, 330.0), Props::default(), props_ui);
        narrow.run();
        results.add(narrow.try_snapshot(format!("property_grid_narrow_{suffix}")));
    }
    results.unwrap();
}

#[test]
fn colour_popup() {
    let mut results = SnapshotResults::new();
    for (dark, suffix) in [(true, "dark"), (false, "light")] {
        let mut h = widget(
            dark,
            vec2(400.0, 420.0),
            [2.4_f32, 1.2, 0.3, 0.8],
            |ui, c| {
                PropertyGrid::new("c").show(ui, |grid| {
                    grid.row("Glow").show(|ui| colour_rgba(ui, c));
                });
            },
        );
        h.run();
        h.get_by_label("Glow").click();
        h.run();
        results.add(h.try_snapshot(format!("colour_popup_{suffix}")));
    }
    results.unwrap();
}

#[test]
fn confirm_dialog() {
    both_themes("confirm_dialog", |dark| {
        let mut h = widget(dark, vec2(520.0, 240.0), (), |ui, _| {
            eff_ui::confirm(
                ui.ctx(),
                "delete",
                "Delete Spark trail?",
                "Delete emitter",
                |ui| {
                    ui.label("2 children");
                },
            );
        });
        h.run();
        h
    });
}
