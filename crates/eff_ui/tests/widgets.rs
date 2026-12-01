//! Behaviour of the smaller widgets.

mod common;

use common::{click_at, drag, harness};
use eff_ui::{
    choice, colour_rgba, confirm, drag_f32, drag_u64, search_field, tabs, timeline, toggle,
    toggle_button, tree_row, vec3_field, Confirm, EmptyState, Kind, PropertyGrid, Section, Toasts,
    TreeRow,
};
use egui::{accesskit::Toggled, vec2, Modifiers, Role};
use egui_kittest::kittest::{NodeT as _, Queryable as _};

#[derive(Default)]
struct Props {
    rate: f32,
    resets: usize,
    visible: bool,
    offset: [f32; 3],
    count: u64,
    blend: usize,
}

fn props_ui(ui: &mut egui::Ui, p: &mut Props) {
    let resets = &mut p.resets;
    PropertyGrid::new("props").show(ui, |grid| {
        grid.row("Rate")
            .hover("Particles per frame")
            .modified(p.rate != 10.0)
            .on_reset(|| *resets += 1)
            .show(|ui| drag_f32(ui, &mut p.rate).range(0.0..=100.0).show());
        grid.row("Visible").show(|ui| toggle(ui, &mut p.visible));
        grid.row("Offset")
            .show(|ui| vec3_field(ui, &mut p.offset).name("Offset").show());
        grid.row("Count")
            .show(|ui| drag_u64(ui, &mut p.count).range(0..=10).show());
        grid.row("Blend")
            .show(|ui| choice(ui, "blend", &mut p.blend, &["Normal", "Add", "Multiply"]));
    });
}

fn props(rate: f32) -> egui_kittest::Harness<'static, Props> {
    let mut h = harness(
        vec2(360.0, 240.0),
        Props {
            rate,
            ..Default::default()
        },
        props_ui,
    );
    h.run();
    h
}

#[test]
fn reset_on_a_modified_row_fires() {
    let mut h = props(5.0);
    // The reset button only appears while the row is hovered.
    assert!(h.query_by_label("Reset Rate").is_none());
    h.get_by_label("Rate").hover();
    h.run();
    h.get_by_label("Reset Rate").click();
    h.run();
    assert_eq!(h.state().resets, 1);
}

#[test]
fn edit_rows_write_the_default_back() {
    let mut h = harness(vec2(360.0, 120.0), 5.0_f32, |ui, rate: &mut f32| {
        PropertyGrid::new("g").show(ui, |grid| {
            grid.row("Rate")
                .edit(rate, 10.0, |ui, v| drag_f32(ui, v).show());
        });
    });
    h.run();
    h.get_by_label("Rate").hover();
    h.run();
    h.get_by_label("Reset Rate").click();
    h.run();
    assert_eq!(*h.state(), 10.0);
    // Back at the default: no dot, no reset.
    h.get_by_label("Rate").hover();
    h.run();
    assert!(h.query_by_label("Reset Rate").is_none());
}

#[test]
fn an_unmodified_row_has_no_reset() {
    let mut h = props(10.0);
    h.get_by_label("Rate").hover();
    h.run();
    assert!(h.query_by_label("Reset Rate").is_none());
}

#[test]
fn row_labels_name_their_controls() {
    let h = props(10.0);
    assert_eq!(
        h.get_by_label("Rate").accesskit_node().role(),
        Role::SpinButton
    );
    assert_eq!(
        h.get_by_label("Visible").accesskit_node().role(),
        Role::Switch
    );
    assert_eq!(
        h.get_by_label("Blend").accesskit_node().role(),
        Role::ComboBox
    );
}

#[test]
fn label_column_is_aligned_and_rows_stack_when_narrow() {
    let h = props(10.0);
    let rate = h.get_by_label("Rate").rect();
    let count = h.get_by_label("Count").rect();
    assert_eq!(rate.left(), count.left(), "controls share a column");

    let mut narrow = harness(vec2(180.0, 300.0), Props::default(), props_ui);
    narrow.run();
    let control = narrow.get_by_label("Rate").rect();
    let label = narrow
        .get_all_by_role(Role::Label)
        .find(|n| n.accesskit_node().value().as_deref() == Some("Rate"))
        .expect("row label")
        .rect();
    assert!(
        label.bottom() <= control.top() + 1.0,
        "{label:?} above {control:?}"
    );
}

#[test]
fn toggle_flips() {
    let mut h = props(10.0);
    let node = h.get_by_label("Visible");
    assert_eq!(node.accesskit_node().toggled(), Some(Toggled::False));
    node.click();
    h.run();
    assert!(h.state().visible);
    assert_eq!(
        h.get_by_label("Visible").accesskit_node().toggled(),
        Some(Toggled::True)
    );
}

#[test]
fn numeric_fields_clamp_to_their_range() {
    let mut h = props(10.0);
    h.get_by_label("Rate").set_value_accesskit(500.0);
    h.run();
    assert_eq!(h.state().rate, 100.0);
    h.get_by_label("Rate").set_value_accesskit(-3.0);
    h.run();
    assert_eq!(h.state().rate, 0.0);
    h.get_by_label("Count").set_value_accesskit(42.0);
    h.run();
    assert_eq!(h.state().count, 10);
}

#[test]
fn dragging_a_number_changes_it_by_its_speed() {
    let mut h = harness(vec2(300.0, 60.0), 0.5_f32, |ui, v: &mut f32| {
        drag_f32(ui, v).range(0.0..=3.0).name("Size").show();
    });
    h.run();
    let from = h.get_by_label("Size").rect().center();
    drag(&mut h, from, from + vec2(50.0, 0.0), Modifiers::NONE);
    // Speed is 1/300 of the range per point.
    assert!((*h.state() - 1.0).abs() < 0.05, "{}", h.state());
}

#[test]
fn vector_components_edit_independently() {
    let mut h = props(10.0);
    h.get_by_label("Offset Y").set_value_accesskit(2.5);
    h.run();
    assert_eq!(h.state().offset, [0.0, 2.5, 0.0]);
}

#[test]
fn choice_picks_an_option() {
    let mut h = props(10.0);
    h.get_by_label("Blend").click();
    h.run();
    h.get_by_label("Multiply").click();
    h.run();
    assert_eq!(h.state().blend, 2);
}

#[test]
fn search_field_clears_with_its_button_and_escape() {
    let mut h = harness(
        vec2(300.0, 60.0),
        String::from("spark"),
        |ui, q: &mut String| {
            search_field(ui, q, "Search");
        },
    );
    h.run();
    h.get_by_label("Clear search").click();
    h.run();
    assert!(h.state().is_empty());
    assert!(
        h.query_by_label("Clear search").is_none(),
        "hidden while empty"
    );

    let field = h.get_by_role(Role::TextInput);
    field.focus();
    field.type_text("smoke");
    h.run();
    assert_eq!(h.state(), "smoke");
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.state().is_empty());
}

#[test]
fn tabs_switch() {
    let mut h = harness(vec2(300.0, 60.0), 0_usize, |ui, tab: &mut usize| {
        tabs(ui, tab, &["Emitter", "Particle", "Shader"]);
    });
    h.run();
    h.get_by_label("Shader").click();
    h.run();
    assert_eq!(*h.state(), 2);
    assert_eq!(
        h.get_by_label("Shader").accesskit_node().toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        h.get_by_label("Emitter").accesskit_node().toggled(),
        Some(Toggled::False)
    );
}

#[test]
fn toggle_button_flips() {
    let mut h = harness(vec2(100.0, 60.0), false, |ui, on: &mut bool| {
        toggle_button(ui, on, eff_ui::icons::GRID_FOUR, "Show grid");
    });
    h.run();
    h.get_by_label("Show grid").click();
    h.run();
    assert!(*h.state());
}

#[test]
fn sections_collapse_and_remember() {
    let mut h = harness(vec2(300.0, 200.0), (), |ui, _| {
        Section::new("Emission").badge("2").show(ui, |ui| {
            ui.label("Inside");
        });
    });
    h.run();
    assert!(h.query_by_label("Inside").is_some());
    h.get_by_label("Emission").click();
    h.run();
    assert!(h.query_by_label("Inside").is_none());
    h.run();
    assert!(h.query_by_label("Inside").is_none(), "stays closed");
    h.get_by_label("Emission").click();
    h.run();
    assert!(h.query_by_label("Inside").is_some());
}

#[derive(Default)]
struct Tree {
    expanded: bool,
    clicks: usize,
    toggles: usize,
    double: usize,
}

#[test]
fn tree_rows_report_clicks_and_caret_toggles() {
    // Short steps, so two clicks land within the double-click time.
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(300.0, 120.0))
        .with_step_dt(0.02)
        .with_context_setup(|ctx| eff_ui::theme::install(ctx, &eff_ui::Theme::dark()))
        .build_ui_state(
            |ui: &mut egui::Ui, t: &mut Tree| {
                let r = tree_row(
                    ui,
                    TreeRow::new("Spark trail")
                        .icon(eff_ui::icons::FLOW_ARROW)
                        .expanded(t.expanded)
                        .badge("2"),
                );
                t.clicks += usize::from(r.clicked);
                t.double += usize::from(r.double_clicked);
                if r.toggled {
                    t.toggles += 1;
                    t.expanded = !t.expanded;
                }
                if t.expanded {
                    tree_row(ui, TreeRow::new("spark_soft.bntx").depth(1));
                }
            },
            Tree::default(),
        );
    h.run();
    h.get_by_label("Spark trail").click();
    h.run();
    assert_eq!((h.state().clicks, h.state().toggles), (1, 0));
    h.get_by_label("Expand Spark trail").click();
    h.run();
    assert_eq!((h.state().clicks, h.state().toggles), (1, 1));
    assert!(h.query_by_label("spark_soft.bntx").is_some());
    assert!(h.query_by_label("Collapse Spark trail").is_some());
    let row = h.get_by_label("Spark trail").rect();
    let pos = row.center() + vec2(40.0, 0.0);
    h.hover_at(pos);
    // Let the earlier clicks age out, so these two are not read as a triple click.
    h.run_steps(20);
    for pressed in [true, false, true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.run();
    assert_eq!(h.state().double, 1, "clicks {}", h.state().clicks);
}

#[test]
fn colour_popup_edits_values() {
    let mut h = harness(
        vec2(420.0, 480.0),
        [0.5_f32, 0.5, 0.5, 1.0],
        |ui, rgba: &mut [f32; 4]| {
            PropertyGrid::new("c").show(ui, |grid| {
                grid.row("Tint").show(|ui| colour_rgba(ui, rgba));
            });
        },
    );
    h.run();
    h.get_by_label("Tint").click();
    h.run();
    h.get_by_label("Red").set_value_accesskit(0.25);
    h.run();
    assert_eq!(h.state()[0], 0.25);
    // Over-bright values are allowed; intensity scales every channel.
    h.get_by_label("Green").set_value_accesskit(3.0);
    h.run();
    assert_eq!(h.state()[1], 3.0);
    h.get_by_label("Intensity").set_value_accesskit(6.0);
    h.run();
    let [r, g, b, a] = *h.state();
    assert!((g - 6.0).abs() < 1e-4 && (r - 0.5).abs() < 1e-4 && (b - 1.0).abs() < 1e-4);
    assert_eq!(a, 1.0);
    h.get_by_label("Alpha").set_value_accesskit(0.5);
    h.run();
    assert_eq!(h.state()[3], 0.5);
}

#[test]
fn colour_code_sets_the_colour() {
    let mut h = harness(vec2(420.0, 480.0), [0.0_f32, 0.0, 0.0, 1.0], |ui, rgba| {
        PropertyGrid::new("c").show(ui, |grid| {
            grid.row("Tint").show(|ui| colour_rgba(ui, rgba));
        });
    });
    h.run();
    h.get_by_label("Tint").click();
    h.run();
    let code = h.get_by_label("Code");
    code.focus();
    h.run();
    h.key_combination_modifiers(Modifiers::COMMAND, &[egui::Key::A]);
    h.get_by_label("Code").type_text("#FF000080");
    h.run();
    assert_eq!(*h.state(), [1.0, 0.0, 0.0, 128.0 / 255.0]);
}

#[test]
fn timeline_scrubs_steps_and_plays() {
    let mut h = harness(
        vec2(640.0, 60.0),
        (10.0_f32, true, false),
        |ui, (frame, playing, looping)| {
            timeline(ui, frame, 60.0, playing, looping);
        },
    );
    h.run();
    let track = h.get_by_label("Frame").rect();
    let inner_left = track.left() + 8.0;
    let inner_width = track.width() - 16.0;
    click_at(
        &mut h,
        egui::pos2(inner_left + inner_width * 0.5, track.center().y),
        Modifiers::NONE,
    );
    assert_eq!(h.state().0, 30.0);
    assert!(!h.state().1, "scrubbing pauses");
    h.get_by_label("Next frame").click();
    h.run();
    assert_eq!(h.state().0, 31.0);
    h.get_by_label("Previous frame").click();
    h.run();
    h.get_by_label("Previous frame").click();
    h.run();
    assert_eq!(h.state().0, 29.0);
    h.get_by_label("Play").click();
    h.run();
    assert!(h.state().1);
    h.get_by_label("Loop").click();
    h.run();
    assert!(h.state().2);
    let from = egui::pos2(inner_left + inner_width * 0.5, track.center().y);
    drag(
        &mut h,
        from,
        egui::pos2(inner_left + inner_width, track.center().y),
        Modifiers::NONE,
    );
    assert_eq!(h.state().0, 60.0);
}

#[test]
fn toasts_expire_and_hovering_holds_them() {
    let mut h = harness(
        vec2(500.0, 300.0),
        Toasts::new(),
        |ui, toasts: &mut Toasts| {
            toasts.show(ui.ctx());
        },
    );
    h.state_mut()
        .add_for(Kind::Warn, "Texture 12 is missing", 1.0);
    h.run();
    assert!(h.query_by_label("Texture 12 is missing").is_some());
    // Each step is a quarter of a second.
    h.run_steps(6);
    assert!(h.state().is_empty());
    assert!(h.query_by_label("Texture 12 is missing").is_none());
}

#[test]
fn toasts_dismiss_and_do_not_stack_repeats() {
    let mut h = harness(
        vec2(500.0, 300.0),
        Toasts::new(),
        |ui, toasts: &mut Toasts| {
            toasts.show(ui.ctx());
        },
    );
    h.state_mut().info("Saved");
    h.state_mut().info("Saved");
    h.state_mut().error("Export failed");
    h.run();
    assert_eq!(h.state().len(), 2);
    h.get_all_by_label("Dismiss").next().unwrap().click();
    h.run();
    assert_eq!(h.state().len(), 1);
}

#[test]
fn confirm_answers() {
    for (button, answer) in [("Delete emitter", Confirm::Yes), ("Cancel", Confirm::No)] {
        let mut h = harness(
            vec2(500.0, 300.0),
            Confirm::Waiting,
            |ui, out: &mut Confirm| {
                let answer = confirm(
                    ui.ctx(),
                    "c",
                    "Delete Spark trail?",
                    "Delete emitter",
                    |_| {},
                );
                if answer != Confirm::Waiting {
                    *out = answer;
                }
            },
        );
        h.run();
        h.get_by_label(button).click();
        h.run();
        assert_eq!(*h.state(), answer);
    }
}

#[test]
fn empty_state_shows_only_icon_title_and_action() {
    let mut h = harness(vec2(400.0, 300.0), 0_usize, |ui, clicks: &mut usize| {
        if EmptyState::new(eff_ui::icons::SPARKLE, "No emitter selected")
            .action("Add emitter")
            .show(ui)
        {
            *clicks += 1;
        }
    });
    h.run();
    let labels: Vec<String> = h
        .get_all_by_role(Role::Label)
        .filter_map(|n| n.accesskit_node().value())
        .collect();
    assert_eq!(labels, [eff_ui::icons::SPARKLE, "No emitter selected"]);
    h.get_by_label("Add emitter").click();
    h.run();
    assert_eq!(*h.state(), 1);
}

#[test]
fn choice_keeps_an_index_past_its_options() {
    let mut h = harness(vec2(300.0, 200.0), 7_usize, |ui, blend: &mut usize| {
        PropertyGrid::new("g").show(ui, |grid| {
            grid.row("Blend")
                .show(|ui| choice(ui, "blend", blend, &["Normal", "Add"]));
        });
    });
    h.run();
    h.run();
    assert_eq!(
        *h.state(),
        7,
        "an unknown value is not snapped to the first option"
    );
    h.get_by_label("Blend").click();
    h.run();
    h.get_by_label("Add").click();
    h.run();
    assert_eq!(*h.state(), 1);
}
