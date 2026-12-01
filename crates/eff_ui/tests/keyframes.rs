//! Behaviour of the keyframe curve editor.

mod common;

use common::{click_at, drag, harness};
use eff_ui::{plot_rect, Key, KeyframeEditor};
use egui::{vec2, Modifiers, Pos2, Rect, Role};
use egui_kittest::{kittest::Queryable as _, Harness};

#[derive(Default)]
struct Curve<const N: usize> {
    keys: Vec<Key<N>>,
    max: usize,
    min: usize,
    table: bool,
    changed: usize,
    selected: Option<usize>,
    value_snap: Option<f32>,
}

fn editor<const N: usize>(keys: Vec<Key<N>>) -> Curve<N> {
    Curve {
        keys,
        max: 8,
        min: 1,
        ..Default::default()
    }
}

fn run<const N: usize>(curve: Curve<N>) -> Harness<'static, Curve<N>> {
    let height = if curve.table { 520.0 } else { 280.0 };
    let mut h = harness(vec2(440.0, height), curve, |ui, c: &mut Curve<N>| {
        let mut editor = KeyframeEditor::new("curve", &mut c.keys)
            .max_keys(c.max)
            .min_keys(c.min)
            .table(c.table);
        if let Some(step) = c.value_snap {
            editor = editor.value_snap(step);
        }
        let response = editor.show(ui);
        if response.changed() {
            c.changed += 1;
        }
        c.selected = response.selected;
    });
    h.run();
    h
}

fn scalar(points: &[(f32, f32)]) -> Vec<Key<1>> {
    points.iter().map(|(t, v)| Key::new(*t, [*v])).collect()
}

fn centre<S>(h: &Harness<'_, S>, label: &str) -> Pos2 {
    h.get_by_label(label).rect().center()
}

fn plot<S>(h: &Harness<'_, S>) -> Rect {
    plot_rect(h.get_by_role(Role::Canvas).rect())
}

fn times<const N: usize>(h: &Harness<'_, Curve<N>>) -> Vec<f32> {
    h.state().keys.iter().map(|k| k.time).collect()
}

#[test]
fn dragging_a_point_moves_its_key_in_time_and_value() {
    let mut h = run(editor(scalar(&[(0.0, 0.0), (0.5, 0.5), (1.0, 1.0)])));
    let from = centre(&h, "Key 2");
    drag(&mut h, from, from + vec2(30.0, -20.0), Modifiers::NONE);
    let key = h.state().keys[1];
    assert!(key.time > 0.55 && key.time < 0.7, "{key:?}");
    assert!(key.value[0] > 0.55, "{key:?}");
    assert_eq!(h.state().keys.len(), 3);
    assert!(h.state().changed > 0);
    assert_eq!(h.state().selected, Some(1));
}

#[test]
fn a_dragged_key_stops_at_its_neighbours() {
    let mut h = run(editor(scalar(&[(0.0, 0.0), (0.5, 0.5), (0.8, 1.0)])));
    let from = centre(&h, "Key 2");
    drag(&mut h, from, from + vec2(400.0, 0.0), Modifiers::NONE);
    let t = times(&h);
    assert!(t[1] < t[2] && t[1] > 0.79, "{t:?}");
    let from = centre(&h, "Key 2");
    drag(&mut h, from, from - vec2(600.0, 0.0), Modifiers::NONE);
    let t = times(&h);
    assert!(t[1] > t[0] && t[1] < 0.01, "{t:?}");
}

#[test]
fn clicking_empty_space_adds_a_key_there() {
    let mut h = run(editor(scalar(&[(0.0, 0.0), (1.0, 0.0)])));
    let plot = plot(&h);
    // The view spans -0.08..=1.08 (0..=1 plus 8% each side).
    let target = egui::pos2(
        plot.center().x,
        plot.bottom() - (0.5 + 0.08) / 1.16 * plot.height(),
    );
    click_at(&mut h, target, Modifiers::NONE);
    let keys = &h.state().keys;
    assert_eq!(keys.len(), 3);
    assert!((keys[1].time - 0.5).abs() < 0.01, "{keys:?}");
    assert!((keys[1].value[0] - 0.5).abs() < 0.02, "{keys:?}");
    assert_eq!(h.state().selected, Some(1));
}

#[test]
fn adding_respects_the_key_limit() {
    let mut curve = editor(scalar(&[(0.0, 0.0), (1.0, 1.0)]));
    curve.max = 2;
    let mut h = run(curve);
    assert!(h.query_by_label("2/2").is_some());
    let plot = plot(&h);
    click_at(&mut h, plot.center() + vec2(0.0, 30.0), Modifiers::NONE);
    assert_eq!(h.state().keys.len(), 2);
    assert_eq!(h.state().changed, 0);
}

#[test]
fn the_table_hides_add_at_the_limit_and_delete_at_the_minimum() {
    let mut curve = editor(scalar(&[(0.0, 0.0), (1.0, 1.0)]));
    curve.table = true;
    curve.max = 2;
    curve.min = 2;
    let h = run(curve);
    assert!(h.query_by_label_contains("Add key").is_none());
    assert!(h.query_by_label("Delete key").is_none());
}

#[test]
fn right_clicking_a_point_removes_its_key() {
    let mut h = run(editor(scalar(&[(0.0, 0.0), (0.5, 0.7), (1.0, 1.0)])));
    h.get_by_label("Key 2").click_secondary();
    h.run();
    assert_eq!(times(&h), [0.0, 1.0]);
}

#[test]
fn delete_removes_the_selected_key() {
    let mut h = run(editor(scalar(&[(0.0, 0.0), (0.5, 0.7), (1.0, 1.0)])));
    h.get_by_label("Key 3").click();
    h.run();
    assert_eq!(h.state().selected, Some(2));
    h.key_press(egui::Key::Delete);
    h.run();
    assert_eq!(times(&h), [0.0, 0.5]);
    assert_eq!(h.state().selected, None);
}

#[test]
fn the_last_keys_cannot_be_removed() {
    let mut curve = editor(scalar(&[(0.3, 0.5)]));
    curve.min = 1;
    let mut h = run(curve);
    h.get_by_label("Key 1").click_secondary();
    h.run();
    assert_eq!(h.state().keys.len(), 1);
}

#[test]
fn shift_snaps_time_and_value() {
    let mut curve = editor(scalar(&[(0.0, 0.0), (0.5, 0.5), (1.0, 1.0)]));
    curve.value_snap = Some(0.1);
    let mut h = run(curve);
    let from = centre(&h, "Key 2");
    drag(&mut h, from, from + vec2(23.0, -17.0), Modifiers::SHIFT);
    let key = h.state().keys[1];
    let on_grid = |v: f32, step: f32| ((v / step).round() * step - v).abs() < 1e-4;
    assert!(on_grid(key.time, 0.05), "{key:?}");
    assert!(on_grid(key.value[0], 0.1), "{key:?}");
    assert!(key.time > 0.5 && key.value[0] > 0.5, "{key:?}");

    // Without shift the same drag lands off the grid.
    let mut h = run(editor(scalar(&[(0.0, 0.0), (0.5, 0.5), (1.0, 1.0)])));
    let from = centre(&h, "Key 2");
    drag(&mut h, from, from + vec2(23.0, -17.0), Modifiers::NONE);
    let key = h.state().keys[1];
    assert!(!on_grid(key.time, 0.05), "{key:?}");
}

#[test]
fn shift_click_adds_a_snapped_key() {
    let mut curve = editor(scalar(&[(0.0, 0.0), (1.0, 0.0)]));
    curve.value_snap = Some(0.25);
    let mut h = run(curve);
    let plot = plot(&h);
    let target = egui::pos2(
        plot.left() + 0.33 * plot.width(),
        plot.bottom() - (0.47 + 0.08) / 1.16 * plot.height(),
    );
    click_at(&mut h, target, Modifiers::SHIFT);
    let key = h.state().keys[1];
    assert!((key.time - 0.35).abs() < 1e-4, "{key:?}");
    assert!((key.value[0] - 0.5).abs() < 1e-4, "{key:?}");
}

#[test]
fn multi_channel_drag_moves_only_that_channel() {
    let keys = vec![
        Key::new(0.0, [0.0, 0.0, 0.0]),
        Key::new(0.5, [0.2, 0.5, 0.8]),
        Key::new(1.0, [1.0, 1.0, 1.0]),
    ];
    let mut h = run(editor(keys));
    let from = centre(&h, "Key 2 Y");
    drag(&mut h, from, from + vec2(0.0, 30.0), Modifiers::NONE);
    let key = h.state().keys[1];
    assert_eq!(key.value[0], 0.2);
    assert_eq!(key.value[2], 0.8);
    assert!(key.value[1] < 0.4, "{key:?}");
    assert!((key.time - 0.5).abs() < 1e-6);
}

#[test]
fn hiding_a_channel_removes_its_points() {
    let keys = vec![Key::new(0.0, [0.0, 0.5]), Key::new(1.0, [1.0, 0.5])];
    let mut h = run(editor(keys));
    assert!(h.query_by_label("Key 1 X").is_some());
    h.get_by_label("Show X").click();
    h.run();
    assert!(h.query_by_label("Key 1 X").is_none());
    assert!(h.query_by_label("Key 1 Y").is_some());
}

#[test]
fn the_vertical_range_follows_the_keys_until_locked() {
    let mut h = run(editor(scalar(&[(0.0, 0.0), (0.5, 0.5), (1.0, 1.0)])));
    let before = centre(&h, "Key 2");
    h.state_mut().keys[2].value[0] = 4.0;
    h.run();
    let refit = centre(&h, "Key 2");
    assert!((refit.y - before.y).abs() > 10.0, "auto fit moves the view");

    h.get_by_label("Lock the vertical range").click();
    h.run();
    let locked = centre(&h, "Key 2");
    h.state_mut().keys[2].value[0] = 9.0;
    h.run();
    assert_eq!(centre(&h, "Key 2"), locked, "a locked view stays put");
    assert!(h.query_by_label("Unlock the vertical range").is_some());
}

#[test]
fn hovering_a_point_shows_its_exact_values() {
    let mut h = run(editor(scalar(&[(0.0, 0.0), (0.25, 0.75), (1.0, 1.0)])));
    h.get_by_label("Key 2").hover();
    h.run_steps(6);
    assert!(
        h.query_by_label_contains("Time 0.250").is_some(),
        "tooltip with the key's time"
    );
    assert!(h.query_by_label_contains("Value 0.750").is_some());
}

#[test]
fn the_table_edits_exact_values_and_keeps_order() {
    let mut curve = editor(scalar(&[(0.0, 0.0), (0.5, 0.5), (1.0, 1.0)]));
    curve.table = true;
    let mut h = run(curve);
    h.get_by_label("Key 2 Value").set_value_accesskit(0.25);
    h.run();
    assert_eq!(h.state().keys[1].value[0], 0.25);
    h.get_by_label("Key 2 time").set_value_accesskit(0.3);
    h.run();
    assert!((h.state().keys[1].time - 0.3).abs() < 1e-6);
    // A time past the next key is held before it.
    h.get_by_label("Key 2 time").set_value_accesskit(5.0);
    h.run();
    let t = times(&h);
    assert!(t[1] < t[2], "{t:?}");
}

#[test]
fn the_table_adds_and_deletes_keys() {
    let mut curve = editor(scalar(&[(0.0, 0.0), (0.2, 1.0), (1.0, 0.0)]));
    curve.table = true;
    let mut h = run(curve);
    h.get_by_label_contains("Add key").click();
    h.run();
    let keys = h.state().keys.clone();
    assert_eq!(keys.len(), 4);
    assert!((keys[2].time - 0.6).abs() < 1e-6, "{keys:?}");
    assert!(
        (keys[2].value[0] - 0.5).abs() < 1e-6,
        "keeps the curve's shape"
    );
    h.get_all_by_label("Delete key").nth(1).unwrap().click();
    h.run();
    assert_eq!(times(&h), [0.0, 0.6, 1.0]);
}
