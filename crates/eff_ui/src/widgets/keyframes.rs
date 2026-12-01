//! An editable curve for keyframe tables: a time in 0..=1 and one to four values per key.
//!
//! Drag a point to move its key in time and value; click empty space to add a key (up to the
//! table's limit); right-click a point, or press Delete with a key selected, to remove it. Hold
//! Shift to snap. The vertical range fits the keys unless locked. A table under the curve takes
//! exact numbers.

use std::ops::RangeInclusive;

use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, Event, Id, Key as KeyCode, Layout, Mesh,
    Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, Vec2, WidgetInfo,
};

use super::buttons::{button, IconButton};
use super::colour::swatch_colour;
use super::fields::drag_f32;
use crate::icons;
use crate::theme::{self, Kind, Theme, RADIUS, ROW_HEIGHT};

/// One key: a time in 0..=1 and `N` values (one per channel).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key<const N: usize> {
    /// Position along the curve, 0 to 1.
    pub time: f32,
    /// One value per channel.
    pub value: [f32; N],
}

impl<const N: usize> Key<N> {
    /// A key at `time` holding `value`.
    pub const fn new(time: f32, value: [f32; N]) -> Self {
        Self { time, value }
    }
}

/// The values of `keys` at `time`: linear between keys, flat before the first and after the last.
/// `keys` must be sorted by time; an empty table gives zeros.
pub fn sample<const N: usize>(keys: &[Key<N>], time: f32) -> [f32; N] {
    let Some(first) = keys.first() else {
        return [0.0; N];
    };
    if time <= first.time {
        return first.value;
    }
    for pair in keys.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if time <= b.time {
            let span = b.time - a.time;
            let t = if span > 0.0 {
                (time - a.time) / span
            } else {
                1.0
            };
            return std::array::from_fn(|c| a.value[c] + (b.value[c] - a.value[c]) * t);
        }
    }
    keys[keys.len() - 1].value
}

/// Inserts `key` keeping `keys` sorted by time (after any key at the same time); returns its index.
pub fn insert_key<const N: usize>(keys: &mut Vec<Key<N>>, key: Key<N>) -> usize {
    let index = keys.partition_point(|k| k.time <= key.time);
    keys.insert(index, key);
    index
}

/// Sorts `keys` by time, keeping keys at equal times in their order.
pub fn sort_keys<const N: usize>(keys: &mut [Key<N>]) {
    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
}

/// The vertical range showing every value of the `channels` of `keys` and all of `include`, with
/// a margin of 8% of the span on each side. A flat range is widened to a span of 1.
pub fn fit_range<const N: usize>(
    keys: &[Key<N>],
    channels: impl Fn(usize) -> bool,
    include: RangeInclusive<f32>,
) -> (f32, f32) {
    let mut lo = *include.start();
    let mut hi = *include.end();
    for key in keys {
        for (c, value) in key.value.iter().enumerate() {
            if channels(c) && value.is_finite() {
                lo = lo.min(*value);
                hi = hi.max(*value);
            }
        }
    }
    if hi - lo < 1e-4 {
        lo -= 0.5;
        hi += 0.5;
    }
    let pad = (hi - lo) * 0.08;
    (lo - pad, hi + pad)
}

/// A "nice" step (1, 2 or 5 times a power of ten) dividing `span` into about `count` parts.
pub fn nice_step(span: f32, count: f32) -> f32 {
    let raw = (span / count.max(1.0)).abs().max(1e-6);
    let magnitude = 10f32.powf(raw.log10().floor());
    let normalized = raw / magnitude;
    let nice = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * magnitude
}

/// `value` rounded to the nearest multiple of `step`.
pub fn snap(value: f32, step: f32) -> f32 {
    if step > 0.0 {
        (value / step).round() * step
    } else {
        value
    }
}

/// Left of the plot: room for value labels.
const GUTTER_LEFT: f32 = 44.0;
/// Under the plot: room for time labels.
const GUTTER_BOTTOM: f32 = 18.0;
const POINT_RADIUS: f32 = 4.0;
const HIT_SIZE: f32 = 14.0;
/// The smallest time gap kept between neighbouring keys.
const MIN_GAP: f32 = 0.001;

/// Where the curve is drawn inside the canvas rect (the canvas also holds the axis labels).
pub fn plot_rect(canvas: Rect) -> Rect {
    Rect::from_min_max(
        pos2(canvas.left() + GUTTER_LEFT, canvas.top() + 6.0),
        pos2(canvas.right() - 8.0, canvas.bottom() - GUTTER_BOTTOM),
    )
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    key: usize,
    channel: usize,
    grab: Vec2,
    view: (f32, f32),
}

#[derive(Clone, Debug, Default)]
struct State {
    selected: Option<usize>,
    drag: Option<Drag>,
    locked: Option<(f32, f32)>,
    hidden: [bool; 4],
}

/// What a [`KeyframeEditor`] reports back.
pub struct KeyframeResponse {
    /// The curve canvas.
    pub response: Response,
    /// Keys were added, removed or moved this frame.
    pub changed: bool,
    /// A point is being dragged; group the edits of one drag into one undo step.
    pub dragging: bool,
    /// The selected key.
    pub selected: Option<usize>,
}

impl KeyframeResponse {
    /// Keys were added, removed or moved this frame.
    pub fn changed(&self) -> bool {
        self.changed
    }
}

/// An editable curve over a keyframe table; see the module docs for the gestures.
///
/// `N` is the number of channels: 1 draws a single curve, 2 to 4 draw one line per channel
/// (X/Y/Z/W, or R/G/B/A with [`Self::colour`], which also adds a gradient strip).
#[must_use = "call `.show(ui)`"]
pub struct KeyframeEditor<'a, const N: usize> {
    id_salt: Id,
    keys: &'a mut Vec<Key<N>>,
    max_keys: usize,
    min_keys: usize,
    names: [&'a str; N],
    colour: bool,
    value_range: Option<RangeInclusive<f32>>,
    include: RangeInclusive<f32>,
    time_snap: f32,
    value_snap: Option<f32>,
    height: f32,
    table: bool,
}

impl<'a, const N: usize> KeyframeEditor<'a, N> {
    /// An editor for `keys` (kept sorted by time), identified by `id_salt`. Up to 8 keys, at
    /// least 1.
    pub fn new(id_salt: impl egui::AsIdSalt, keys: &'a mut Vec<Key<N>>) -> Self {
        let names = std::array::from_fn(|c| match (N, c) {
            (1, _) => "Value",
            (_, 0) => "X",
            (_, 1) => "Y",
            (_, 2) => "Z",
            _ => "W",
        });
        Self {
            id_salt: Id::unique(id_salt),
            keys,
            max_keys: 8,
            min_keys: 1,
            names,
            colour: false,
            value_range: None,
            include: 0.0..=1.0,
            time_snap: 0.05,
            value_snap: None,
            height: 160.0,
            table: true,
        }
    }

    /// The most keys the table can hold (default 8).
    pub fn max_keys(mut self, max: usize) -> Self {
        self.max_keys = max.max(1);
        self
    }

    /// The fewest keys the table can hold (default 1).
    pub fn min_keys(mut self, min: usize) -> Self {
        self.min_keys = min;
        self
    }

    /// Channel names (default Value, or X Y Z W).
    pub fn names(mut self, names: [&'a str; N]) -> Self {
        self.names = names;
        self
    }

    /// Treats the channels as R G B (A): names them so and draws a gradient strip of the colour.
    pub fn colour(mut self) -> Self {
        self.colour = true;
        self.names = std::array::from_fn(|c| ["R", "G", "B", "A"][c.min(3)]);
        self
    }

    /// Hard limits for values (e.g. `0.0..=1.0` for opacity). Default: none.
    pub fn value_range(mut self, range: RangeInclusive<f32>) -> Self {
        self.value_range = Some(range);
        self
    }

    /// A range the automatic vertical fit always shows (default `0.0..=1.0`).
    pub fn fit_include(mut self, range: RangeInclusive<f32>) -> Self {
        self.include = range;
        self
    }

    /// Time step when snapping (default 0.05).
    pub fn time_snap(mut self, step: f32) -> Self {
        self.time_snap = step;
        self
    }

    /// Value step when snapping (default: a round step about 1/20 of the visible range).
    pub fn value_snap(mut self, step: f32) -> Self {
        self.value_snap = Some(step);
        self
    }

    /// Height of the curve canvas (default 160).
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Shows the table of exact values under the curve (default `true`).
    pub fn table(mut self, table: bool) -> Self {
        self.table = table;
        self
    }

    fn channel_colour(&self, theme: &Theme, c: usize) -> Color32 {
        if N == 1 {
            theme.accent
        } else {
            theme.axis(c)
        }
    }

    fn clamp_value(&self, v: f32) -> f32 {
        match &self.value_range {
            Some(r) => v.clamp(*r.start(), *r.end()),
            None => v,
        }
    }

    /// The time range key `index` may move in without passing a neighbour.
    fn time_bounds(&self, index: usize) -> (f32, f32) {
        let lo = if index > 0 {
            self.keys[index - 1].time + MIN_GAP
        } else {
            0.0
        };
        let hi = self.keys.get(index + 1).map_or(1.0, |k| k.time - MIN_GAP);
        (lo.min(1.0), hi.max(0.0))
    }

    fn remove(&mut self, index: usize, state: &mut State) -> bool {
        if self.keys.len() <= self.min_keys || index >= self.keys.len() {
            return false;
        }
        self.keys.remove(index);
        state.selected = match state.selected {
            Some(s) if s == index => None,
            Some(s) if s > index => Some(s - 1),
            other => other,
        };
        true
    }

    /// Adds the editor.
    pub fn show(mut self, ui: &mut Ui) -> KeyframeResponse {
        let theme = theme::current(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let mut state = ui.data(|d| d.get_temp::<State>(id)).unwrap_or_default();
        if state.selected.is_some_and(|s| s >= self.keys.len()) {
            state.selected = None;
        }
        if state.drag.is_some_and(|d| d.key >= self.keys.len()) {
            state.drag = None;
        }
        let mut changed = false;
        let visible = |state: &State, c: usize| !state.hidden[c.min(3)];

        // Header: channel legend, key count, range lock.
        let width = ui.available_width();
        ui.allocate_ui_with_layout(
            vec2(width, ROW_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(width);
                ui.spacing_mut().item_spacing.x = 4.0;
                if N > 1 {
                    for c in 0..N {
                        let shown = !state.hidden[c.min(3)];
                        if legend_item(
                            ui,
                            &theme,
                            self.names[c],
                            self.channel_colour(&theme, c),
                            shown,
                        )
                        .clicked()
                        {
                            state.hidden[c.min(3)] = shown;
                            // Never hide every channel.
                            if (0..N).all(|c| state.hidden[c.min(3)]) {
                                state.hidden = [false; 4];
                            }
                        }
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let locked = state.locked.is_some();
                    let (icon, hover) = if locked {
                        (icons::LOCK, "Unlock the vertical range")
                    } else {
                        (icons::LOCK_OPEN, "Lock the vertical range")
                    };
                    if IconButton::new(icon, hover)
                        .selected(locked)
                        .show(ui)
                        .clicked()
                    {
                        state.locked = if locked {
                            None
                        } else {
                            Some(fit_range(
                                self.keys,
                                |c| visible(&state, c),
                                self.include.clone(),
                            ))
                        };
                    }
                    let full = self.keys.len() >= self.max_keys;
                    let count = super::layout::badge(
                        ui,
                        &format!("{}/{}", self.keys.len(), self.max_keys),
                        if full { Kind::Warn } else { Kind::Neutral },
                    );
                    if full {
                        count.on_hover_text("This table holds no more keys");
                    } else {
                        count.on_hover_text("Keys used of the table's limit");
                    }
                });
            },
        );

        // Gradient strip for colour keys.
        if self.colour && N >= 3 {
            ui.add_space(2.0);
            let (strip_row, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
            let strip = Rect::from_min_max(
                pos2(strip_row.left() + GUTTER_LEFT, strip_row.top()),
                pos2(strip_row.right() - 8.0, strip_row.bottom()),
            );
            paint_gradient(ui, &theme, strip, self.keys, state.selected);
        }
        ui.add_space(4.0);

        // The canvas.
        let (canvas, response) = ui.allocate_exact_size(vec2(width, self.height), Sense::click());
        let plot = plot_rect(canvas);
        let view = match (state.locked, state.drag) {
            (Some(locked), _) => locked,
            (None, Some(drag)) => drag.view,
            (None, None) => fit_range(self.keys, |c| visible(&state, c), self.include.clone()),
        };
        let to_screen = |time: f32, value: f32| -> Pos2 {
            pos2(
                plot.left() + time * plot.width(),
                plot.bottom() - (value - view.0) / (view.1 - view.0) * plot.height(),
            )
        };
        let from_screen = |p: Pos2| -> (f32, f32) {
            (
                (p.x - plot.left()) / plot.width(),
                view.0 + (plot.bottom() - p.y) / plot.height() * (view.1 - view.0),
            )
        };
        let shift = ui.input(|i| i.modifiers.shift);
        let value_step = self
            .value_snap
            .unwrap_or_else(|| nice_step(view.1 - view.0, 20.0));
        let count = self.keys.len();
        response.widget_info(|| {
            WidgetInfo::labeled(Role::Canvas, true, format!("Curve, {count} keys"))
        });

        paint_canvas(ui, &theme, plot, view);

        // Points: registered after the canvas so they win the hit test.
        let mut hovered_point = false;
        let mut remove: Option<usize> = None;
        let mut dragging = false;
        for k in 0..self.keys.len() {
            for c in 0..N {
                if !visible(&state, c) {
                    continue;
                }
                let key = self.keys[k];
                let centre = to_screen(key.time, key.value[c]);
                let hit = Rect::from_center_size(centre, Vec2::splat(HIT_SIZE));
                let point_id = id.with(("point", k, c));
                let point = ui.interact(hit.intersect(canvas), point_id, Sense::click_and_drag());
                let name = if N == 1 {
                    format!("Key {}", k + 1)
                } else {
                    format!("Key {} {}", k + 1, self.names[c])
                };
                let value = key.value[c];
                point.widget_info(|| WidgetInfo::slider(true, f64::from(value), &name));
                hovered_point |= point.hovered();
                if point.clicked() || point.drag_started() {
                    state.selected = Some(k);
                }
                if point.secondary_clicked() {
                    remove = Some(k);
                }
                let origin = ui
                    .input(|i| i.pointer.press_origin())
                    .or_else(|| point.interact_pointer_pos());
                if let (true, Some(pos)) = (point.drag_started(), origin) {
                    state.drag = Some(Drag {
                        key: k,
                        channel: c,
                        grab: pos - centre,
                        view,
                    });
                }
                let active = state
                    .drag
                    .filter(|d| point.dragged() && d.key == k && d.channel == c)
                    .zip(point.interact_pointer_pos());
                if let Some((drag, pos)) = active {
                    dragging = true;
                    let (mut time, mut value) = from_screen(pos - drag.grab);
                    if shift {
                        time = snap(time, self.time_snap);
                        value = snap(value, value_step);
                    }
                    let (lo, hi) = self.time_bounds(k);
                    let time = if lo <= hi {
                        time.clamp(lo, hi)
                    } else {
                        key.time
                    };
                    let value = self.clamp_value(value);
                    if time != key.time || value != key.value[c] {
                        self.keys[k].time = time;
                        self.keys[k].value[c] = value;
                        changed = true;
                    }
                }
                if point.drag_stopped() {
                    state.drag = None;
                }
                let tip = point_tooltip(
                    &self.keys[k],
                    &self.names,
                    if N == 1 { None } else { Some(c) },
                );
                if point.dragged() {
                    point.show_tooltip_text(tip);
                } else {
                    point.on_hover_text(tip);
                }
            }
        }
        if let Some(k) = remove {
            changed |= self.remove(k, &mut state);
        }

        // Delete the selected key from the keyboard while the pointer is over the curve.
        let delete = ui.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    Event::Key {
                        key: KeyCode::Delete | KeyCode::Backspace,
                        pressed: true,
                        ..
                    }
                )
            })
        });
        if let (true, Some(k)) = (
            delete && !ui.ctx().egui_wants_keyboard_input() && ui.rect_contains_pointer(canvas),
            state.selected,
        ) {
            changed |= self.remove(k, &mut state);
        }

        // Click empty space to add a key.
        let can_add = self.keys.len() < self.max_keys;
        let add_at = response.interact_pointer_pos().filter(|pos| {
            response.clicked() && !hovered_point && can_add && plot.expand(4.0).contains(*pos)
        });
        if let Some(pos) = add_at {
            let (mut time, mut value) = from_screen(pos);
            if shift {
                time = snap(time, self.time_snap);
                value = snap(value, value_step);
            }
            let time = time.clamp(0.0, 1.0);
            let mut values = sample(self.keys, time);
            if N == 1 {
                values[0] = value;
            } else if let Some(c) = (0..N)
                .filter(|c| visible(&state, *c))
                .map(|c| (c, (to_screen(time, values[c]).y - pos.y).abs()))
                .filter(|(_, d)| *d < 12.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(c, _)| c)
            {
                values[c] = value;
            }
            let values = values.map(|v| self.clamp_value(v));
            let index = insert_key(self.keys, Key::new(time, values));
            state.selected = Some(index);
            changed = true;
        }
        let response = if response.hovered() && !hovered_point && !can_add {
            response.on_hover_cursor(egui::CursorIcon::NotAllowed)
        } else {
            response
        };

        // Curves and points.
        let painter = ui
            .painter()
            .with_clip_rect(canvas.intersect(ui.clip_rect()));
        let drawn: Vec<usize> = (0..N).filter(|c| visible(&state, *c)).collect();
        for &c in &drawn {
            let colour = self.channel_colour(&theme, c);
            let points: Vec<Pos2> = self
                .keys
                .iter()
                .map(|k| to_screen(k.time, k.value[c]))
                .collect();
            if let (Some(first), Some(last)) = (points.first(), points.last()) {
                let faded = colour.gamma_multiply(0.5);
                if first.x > plot.left() {
                    painter.extend(Shape::dashed_line(
                        &[pos2(plot.left(), first.y), *first],
                        Stroke::new(1.5, faded),
                        4.0,
                        3.0,
                    ));
                }
                if last.x < plot.right() {
                    painter.extend(Shape::dashed_line(
                        &[*last, pos2(plot.right(), last.y)],
                        Stroke::new(1.5, faded),
                        4.0,
                        3.0,
                    ));
                }
            }
            if points.len() > 1 {
                painter.add(Shape::line(points, Stroke::new(2.0, colour)));
            }
        }
        // Hover preview of where a click would add a key.
        let preview = response
            .hover_pos()
            .filter(|pos| can_add && !hovered_point && state.drag.is_none() && plot.contains(*pos));
        if let Some(pos) = preview {
            painter.vline(pos.x, plot.y_range(), Stroke::new(1.0, theme.faint()));
            painter.circle_stroke(pos, POINT_RADIUS, Stroke::new(1.0, theme.dim));
        }
        for (k, key) in self.keys.iter().enumerate() {
            let selected = state.selected == Some(k);
            for &c in &drawn {
                let centre = to_screen(key.time, key.value[c]);
                let point_id = id.with(("point", k, c));
                let hot = ui
                    .ctx()
                    .read_response(point_id)
                    .is_some_and(|r| r.hovered())
                    || state.drag.is_some_and(|d| d.key == k && d.channel == c);
                let radius = if hot || selected {
                    POINT_RADIUS + 1.0
                } else {
                    POINT_RADIUS
                };
                let ring = if selected { theme.text } else { theme.sunk };
                painter.circle(
                    centre,
                    radius,
                    self.channel_colour(&theme, c),
                    Stroke::new(1.5, ring),
                );
            }
        }

        // The table.
        if self.table {
            ui.add_space(6.0);
            changed |= self.table_ui(ui, &theme, &mut state);
        }

        let selected = state.selected;
        ui.data_mut(|d| d.insert_temp(id, state));
        let mut response = response;
        if changed {
            response.mark_changed();
            ui.request_repaint();
        }
        KeyframeResponse {
            response,
            changed,
            dragging,
            selected,
        }
    }

    fn table_ui(&mut self, ui: &mut Ui, theme: &Theme, state: &mut State) -> bool {
        let mut changed = false;
        let width = ui.available_width();
        let delete_width = ROW_HEIGHT;
        let chip = if self.colour { 16.0 } else { 0.0 };
        let gap = 4.0;
        let columns = N + 1;
        let field =
            ((width - delete_width - chip - gap * columns as f32) / columns as f32).max(40.0);

        // Column titles.
        let (titles, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
        let font = TextStyle::Small.resolve(ui.style());
        let mut x = titles.left() + chip;
        for (index, title) in std::iter::once("Time")
            .chain(self.names.iter().copied())
            .enumerate()
        {
            let colour = if index == 0 || N == 1 {
                theme.dim
            } else {
                self.channel_colour(theme, index - 1)
            };
            ui.painter().text(
                pos2(x + 2.0, titles.center().y),
                Align2::LEFT_CENTER,
                title,
                font.clone(),
                colour,
            );
            x += field + gap;
        }

        let can_remove = self.keys.len() > self.min_keys;
        let mut remove = None;
        for k in 0..self.keys.len() {
            let (lo, hi) = self.time_bounds(k);
            let row_rect = Rect::from_min_size(ui.cursor().min, vec2(width, ROW_HEIGHT));
            if state.selected == Some(k) {
                ui.painter().rect_filled(
                    row_rect.expand2(vec2(0.0, 1.0)),
                    CornerRadius::same(RADIUS),
                    theme.selected(),
                );
            }
            ui.push_id(("key", k), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    if self.colour {
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(chip - gap, ROW_HEIGHT), Sense::hover());
                        let v = self.keys[k].value;
                        let rgba = [
                            v[0],
                            v.get(1).copied().unwrap_or(0.0),
                            v.get(2).copied().unwrap_or(0.0),
                            v.get(3).copied().unwrap_or(1.0),
                        ];
                        ui.painter().circle(
                            rect.center(),
                            5.0,
                            swatch_colour(rgba),
                            Stroke::new(1.0, theme.edge),
                        );
                    }
                    let mut time = self.keys[k].time;
                    let response = drag_f32(ui, &mut time)
                        .range(lo.min(hi)..=hi.max(lo))
                        .speed(0.002)
                        .decimals(3)
                        .width(field)
                        .name(format!("Key {} time", k + 1))
                        .show();
                    if response.changed() {
                        self.keys[k].time = time;
                        changed = true;
                    }
                    let mut touched = response.gained_focus() || response.drag_started();
                    for c in 0..N {
                        let mut value = self.keys[k].value[c];
                        let mut drag = drag_f32(ui, &mut value)
                            .decimals(3)
                            .width(field)
                            .name(format!("Key {} {}", k + 1, self.names[c]));
                        if let Some(r) = &self.value_range {
                            drag = drag.range(r.clone());
                        }
                        let response = drag.show();
                        if response.changed() {
                            self.keys[k].value[c] = value;
                            changed = true;
                        }
                        touched |= response.gained_focus() || response.drag_started();
                    }
                    if touched {
                        state.selected = Some(k);
                    }
                    if can_remove
                        && IconButton::new(icons::TRASH, "Delete key")
                            .colour(theme.dim)
                            .show(ui)
                            .clicked()
                    {
                        remove = Some(k);
                    }
                });
            });
        }
        if let Some(k) = remove {
            changed |= self.remove(k, state);
        }
        if self.keys.len() < self.max_keys {
            ui.add_space(4.0);
            if button(ui, icons::text(icons::PLUS, "Add key")).clicked() {
                let (time, _) = largest_gap(self.keys);
                let index = insert_key(self.keys, Key::new(time, sample(self.keys, time)));
                state.selected = Some(index);
                changed = true;
            }
        }
        changed
    }
}

/// The middle of the widest stretch of 0..=1 without keys (including before the first and after
/// the last key), and its width.
pub fn largest_gap<const N: usize>(keys: &[Key<N>]) -> (f32, f32) {
    let mut edges: Vec<f32> = Vec::with_capacity(keys.len() + 2);
    edges.push(0.0);
    edges.extend(keys.iter().map(|k| k.time.clamp(0.0, 1.0)));
    edges.push(1.0);
    let mut best = (0.5, 0.0);
    for pair in edges.windows(2) {
        let width = pair[1] - pair[0];
        if width > best.1 + 1e-6 {
            best = ((pair[0] + pair[1]) / 2.0, width);
        }
    }
    // A table starting at 0 and ending at 1 extends best inside; an empty one gets 0.5.
    if keys.is_empty() {
        return (0.5, 1.0);
    }
    best
}

fn point_tooltip<const N: usize>(
    key: &Key<N>,
    names: &[&str; N],
    channel: Option<usize>,
) -> String {
    let mut text = format!("Time {:.3}", key.time);
    match channel {
        None => text.push_str(&format!("\n{} {:.3}", names[0], key.value[0])),
        Some(_) => {
            for (name, value) in names.iter().zip(key.value) {
                text.push_str(&format!("\n{name} {value:.3}"));
            }
        }
    }
    text
}

fn legend_item(ui: &mut Ui, theme: &Theme, name: &str, colour: Color32, shown: bool) -> Response {
    let font = TextStyle::Small.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font, theme.text);
    let size = vec2(galley.size().x + 22.0, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let label = format!("Show {name}");
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, shown, &label));
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), theme.hover());
    }
    let dot = pos2(rect.left() + 9.0, rect.center().y);
    if shown {
        ui.painter().circle_filled(dot, 4.0, colour);
    } else {
        ui.painter()
            .circle_stroke(dot, 3.5, Stroke::new(1.0, colour));
    }
    ui.painter().galley(
        pos2(rect.left() + 17.0, rect.center().y - galley.size().y / 2.0),
        galley,
        if shown { theme.text } else { theme.dim },
    );
    response.on_hover_text(if shown {
        "Hide this channel"
    } else {
        "Show this channel"
    })
}

fn paint_canvas(ui: &Ui, theme: &Theme, plot: Rect, view: (f32, f32)) {
    let painter = ui.painter();
    painter.rect(
        Rect::from_min_max(pos2(plot.left(), plot.top()), plot.max).expand(2.0),
        CornerRadius::same(4),
        theme.sunk,
        Stroke::new(1.0, theme.edge),
        StrokeKind::Outside,
    );
    let font = TextStyle::Small.resolve(ui.style());
    let grid = Stroke::new(1.0, theme.faint());

    // Time: lines every 0.1, labels every 0.2 (or 0.5 when narrow).
    let label_every = if plot.width() / 5.0 >= 40.0 { 2 } else { 5 };
    for i in 0..=10 {
        let x = painter.round_to_pixel_center(plot.left() + plot.width() * i as f32 / 10.0);
        painter.vline(x, plot.y_range(), grid);
        if i % label_every == 0 {
            let t = i as f32 / 10.0;
            let text = if i == 0 || i == 10 {
                format!("{t:.0}")
            } else {
                format!("{t:.1}")
            };
            painter.text(
                pos2(x, plot.bottom() + 4.0),
                Align2::CENTER_TOP,
                text,
                font.clone(),
                theme.dim,
            );
        }
    }

    // Values: round steps.
    let span = view.1 - view.0;
    let step = nice_step(span, (plot.height() / 32.0).max(2.0));
    let decimals = (-step.log10().floor()).max(0.0) as usize;
    let mut v = (view.0 / step).ceil() * step;
    while v <= view.1 + step * 1e-3 {
        let y = plot.bottom() - (v - view.0) / span * plot.height();
        let y = painter.round_to_pixel_center(y);
        let stroke = if v.abs() < step * 1e-3 {
            Stroke::new(1.0, theme::mix(theme.faint(), theme.dim, 0.5))
        } else {
            grid
        };
        painter.hline(plot.x_range(), y, stroke);
        let shown = if v.abs() < step * 1e-3 { 0.0 } else { v };
        painter.text(
            pos2(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{shown:.decimals$}"),
            font.clone(),
            theme.dim,
        );
        v += step;
    }
}

fn paint_gradient<const N: usize>(
    ui: &Ui,
    theme: &Theme,
    strip: Rect,
    keys: &[Key<N>],
    selected: Option<usize>,
) {
    let painter = ui.painter();
    // Checkerboard for alpha.
    if N >= 4 {
        let cell = 4.0;
        let clip = painter.with_clip_rect(strip.intersect(ui.clip_rect()));
        let mut x = strip.left();
        let mut col = 0;
        while x < strip.right() {
            for row in 0..((strip.height() / cell).ceil() as usize) {
                let c = Rect::from_min_size(
                    pos2(x, strip.top() + row as f32 * cell),
                    Vec2::splat(cell),
                );
                let dark = (col + row) % 2 == 0;
                clip.rect_filled(c, 0.0, Color32::from_gray(if dark { 110 } else { 190 }));
            }
            x += cell;
            col += 1;
        }
    }
    let colour_at = |t: f32| {
        let v = sample(keys, t);
        let rgba = [
            v[0],
            v.get(1).copied().unwrap_or(0.0),
            v.get(2).copied().unwrap_or(0.0),
            v.get(3).copied().unwrap_or(1.0),
        ];
        swatch_colour(rgba)
    };
    let steps = (strip.width() / 4.0).ceil().max(1.0) as usize;
    let mut mesh = Mesh::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = strip.left() + t * strip.width();
        let colour = colour_at(t);
        mesh.colored_vertex(pos2(x, strip.top()), colour);
        mesh.colored_vertex(pos2(x, strip.bottom()), colour);
        if i < steps {
            let k = (2 * i) as u32;
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 3, k + 2);
        }
    }
    painter.add(mesh);
    painter.rect_stroke(
        strip,
        CornerRadius::same(2),
        Stroke::new(1.0, theme.edge),
        StrokeKind::Outside,
    );
    for (k, key) in keys.iter().enumerate() {
        let x = strip.left() + key.time.clamp(0.0, 1.0) * strip.width();
        let selected = selected == Some(k);
        let colour = if selected { theme.accent } else { theme.text };
        let tip = strip.bottom() + 1.0;
        painter.add(Shape::convex_polygon(
            vec![
                pos2(x, tip),
                pos2(x + 4.0, tip + 5.0),
                pos2(x - 4.0, tip + 5.0),
            ],
            colour,
            Stroke::NONE,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(times: &[f32]) -> Vec<Key<1>> {
        times.iter().map(|t| Key::new(*t, [*t * 10.0])).collect()
    }

    #[test]
    fn insert_keeps_time_order() {
        let mut k = keys(&[0.0, 0.5, 1.0]);
        assert_eq!(insert_key(&mut k, Key::new(0.25, [9.0])), 1);
        assert_eq!(insert_key(&mut k, Key::new(2.0, [9.0])), 4);
        assert_eq!(insert_key(&mut k, Key::new(-1.0, [9.0])), 0);
        // Equal times go after the existing key.
        assert_eq!(insert_key(&mut k, Key::new(0.5, [7.0])), 4);
        let times: Vec<f32> = k.iter().map(|k| k.time).collect();
        assert_eq!(times, [-1.0, 0.0, 0.25, 0.5, 0.5, 1.0, 2.0]);
        assert_eq!(k[3].value, [5.0]);
        assert_eq!(k[4].value, [7.0]);
    }

    #[test]
    fn sort_is_stable() {
        let mut k = vec![
            Key::new(0.5, [1.0]),
            Key::new(0.0, [2.0]),
            Key::new(0.5, [3.0]),
        ];
        sort_keys(&mut k);
        assert_eq!(
            k.iter().map(|k| k.value[0]).collect::<Vec<_>>(),
            [2.0, 1.0, 3.0]
        );
    }

    #[test]
    fn sampling_is_linear_and_flat_outside() {
        let k = vec![Key::new(0.2, [0.0, 10.0]), Key::new(0.6, [4.0, 10.0])];
        assert_eq!(sample(&k, 0.0), [0.0, 10.0]);
        let mid = sample(&k, 0.4);
        assert!((mid[0] - 2.0).abs() < 1e-5 && mid[1] == 10.0, "{mid:?}");
        assert_eq!(sample(&k, 1.0), [4.0, 10.0]);
        assert_eq!(sample::<2>(&[], 0.5), [0.0, 0.0]);
        // Two keys at one time: a step.
        let step = vec![Key::new(0.5, [0.0]), Key::new(0.5, [1.0])];
        assert_eq!(sample(&step, 0.4999), [0.0]);
        assert_eq!(sample(&step, 0.5001), [1.0]);
    }

    #[test]
    fn fit_covers_values_and_include() {
        let k = vec![Key::new(0.0, [-2.0, 0.5]), Key::new(1.0, [3.0, 0.5])];
        let (lo, hi) = fit_range(&k, |_| true, 0.0..=1.0);
        assert!(lo < -2.0 && hi > 3.0);
        assert!((lo - (-2.4)).abs() < 1e-5 && (hi - 3.4).abs() < 1e-5);
        // Hidden channels do not count.
        let (lo, hi) = fit_range(&k, |c| c == 1, 0.0..=1.0);
        assert!((lo - (-0.08)).abs() < 1e-5 && (hi - 1.08).abs() < 1e-5);
        // A flat table with an empty include is widened.
        let flat = vec![Key::new(0.0, [5.0])];
        let (lo, hi) = fit_range(&flat, |_| true, 5.0..=5.0);
        assert!(lo < 4.6 && hi > 5.4);
        // Non-finite values are ignored.
        let nan = vec![Key::new(0.0, [f32::NAN])];
        assert!(fit_range(&nan, |_| true, 0.0..=1.0).1.is_finite());
    }

    #[test]
    fn nice_steps() {
        assert_eq!(nice_step(1.0, 10.0), 0.1);
        assert!((nice_step(1.0, 20.0) - 0.05).abs() < 1e-6);
        assert!((nice_step(1.16, 20.0) - 0.1).abs() < 1e-6);
        assert_eq!(nice_step(100.0, 4.0), 50.0);
        assert_eq!(nice_step(7.0, 2.0), 5.0);
        assert!((nice_step(0.03, 10.0) - 0.005).abs() < 1e-7);
    }

    #[test]
    fn snapping() {
        assert!((snap(0.26, 0.05) - 0.25).abs() < 1e-6);
        assert!((snap(0.28, 0.05) - 0.3).abs() < 1e-6);
        assert_eq!(snap(0.123, 0.0), 0.123);
    }

    #[test]
    fn largest_gap_picks_the_widest_stretch() {
        assert_eq!(largest_gap::<1>(&[]), (0.5, 1.0));
        assert_eq!(largest_gap(&keys(&[0.0, 1.0])), (0.5, 1.0));
        assert_eq!(largest_gap(&keys(&[0.0, 0.2, 1.0])), (0.6, 0.8));
        assert_eq!(largest_gap(&keys(&[0.6])), (0.3, 0.6));
    }

    #[test]
    fn plot_sits_inside_the_canvas() {
        let canvas = Rect::from_min_size(pos2(10.0, 20.0), vec2(300.0, 160.0));
        let plot = plot_rect(canvas);
        assert!(canvas.contains_rect(plot));
        assert!(plot.width() > 200.0 && plot.height() > 120.0);
    }
}
