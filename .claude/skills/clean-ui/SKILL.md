---
name: clean-ui
description: "Build or change editor UI (egui) so it stays clean: the house rules for text, controls and layout, the eff_ui kit to build with, and the screenshot loop that proves the result. Use for any change to a panel, dialog, inspector row, toolbar or widget in the Effect Editor or in Visionary, and when asked to declutter, polish or review a screen."
---

# Clean UI

The Effect Editor and Visionary share one look and one set of widgets: the `eff_ui` crate. A
screen is done when it follows the rules below and a snapshot of it has been looked at.

## Rules for text

- A title stands alone. No subtitle, tagline or helper sentence under a title, header, card,
  button, section or empty state. Text on screen is data the user needs now: a name, a count, a
  path, a state, an error.
- Explanations go in hover text (`on_hover_text`, `Row::hover`), never on the page.
- Buttons are plain imperatives in sentence case with no ellipsis: "Export PNG", "Add a copy",
  "Build from settings".
- Plain words, no engine or file-format names in labels: "Particles per frame", not
  `emission.rate`. The raw id belongs in the hover text.
- Numbers carry their unit as a suffix (`%`, `°`, ` frames`), not in the label.

## Rules for controls

- A control that cannot act right now is hidden, not greyed out (Undo with nothing to undo,
  Remove on a texture something still draws, Reset on an unedited row).
- An edited value shows it: `Row::modified(true)` puts the accent dot on the label and a reset
  button on hover. Never invent another marker.
- One undo step per gesture. Pass a gesture key while dragging
  (`Document::set_attrs_in(Some(key), ..)`) and end it on `drag_stopped()` / `lost_focus()`.
- A value the named choices do not cover stays editable as a number (see `inspector::attr_row`);
  `eff_ui::choice` must never silently snap an unknown value to the first option.
- Destructive actions that cannot be undone ask first (`eff_ui::modal`), with the confirm
  button named for what it does ("Don't save", not "OK").

## Layout

- Window: menu and toolbar on top, outline left (`Panel::left`, 220-460 wide), 3D view in the
  middle with the timeline under it, inspector right (320-640), status bar at the bottom.
- Group settings into `eff_ui::Section`s, rows into one `eff_ui::PropertyGrid` per group so the
  label column lines up. Group labels are small and dim; they are names, not sentences.
- Spacing comes from the theme (4/8 grid). Do not add ad hoc `add_space` larger than 12 except
  to separate blocks of a dialog or a page.
- Empty states: `eff_ui::EmptyState::new(icon, title)` with at most one action. It fills the
  space it is given, so nothing else goes below it in the same column.

## The kit (`crates/eff_ui`)

- `theme::install(ctx, &Theme::dark())` once; widgets read colours from `theme::current`.
- Buttons: `button`, `primary_button`, `icon_button(ui, icons::X, hover)`, `toggle_button`.
- Fields: `drag_f32/drag_i64/drag_u64(..).speed().range().suffix().name().show()`, `toggle`,
  `choice`, `text_field`, `search_field`, `vec2_field/vec3_field`, `colour_rgb/colour_rgba`.
- Structure: `PropertyGrid` + `Row` (`hover`, `modified`, `on_reset`), `Section`, `tabs`,
  `tree_row`, `toolbar`, `status_bar`, `badge`, `card_frame`, `EmptyState`, `modal`, `Toasts`.
- Curves: `KeyframeEditor::<N>::new(id, &mut keys).max_keys(8).colour().show(ui)`; it reports
  `changed` and `dragging` for the undo gesture.
- Icons: `icons::*` (Phosphor), `icons::text(icon, label)` for an icon before a label.

Add a widget to `eff_ui` (with a behaviour test and a gallery entry) rather than styling one
inline; if Visionary and the editor both need it, it lives there.

## Prove it: the screenshot loop

1. Write or extend a whole-window test in `crates/eff_editor/tests/ui.rs` that reaches the
   screen (scripted `Host` for file pickers, `settle()` so the 3D view has drawn).
2. Run it with `UPDATE_SNAPSHOTS=1 cargo test -p eff_editor --test ui` and open the PNG under
   `crates/eff_editor/tests/snapshots/` with the Read tool. For widgets, the same with
   `crates/eff_ui/tests/snapshots.rs`.
3. Check: no text under titles; labels aligned; nothing clipped or overlapping; no control that
   does nothing; both themes readable (run the light theme too); the 3D view shows the effect.
4. Fix what you see, run again, look again. Commit the reference PNGs with the change; without
   `UPDATE_SNAPSHOTS` the tests then fail on any unintended pixel change.

Never open the app on the user's desktop to check a screen; the harness renders it headless on
the GPU.
