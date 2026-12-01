//! Numeric, vector, switch, choice and text fields.

use std::ops::RangeInclusive;

use egui::{
    emath::Numeric, pos2, vec2, Color32, ComboBox, CornerRadius, DragValue, Key, Margin, Rect,
    Response, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo,
};

use super::buttons::paint_icon;
use crate::icons;
use crate::theme::{self, ROW_HEIGHT};

/// Widest a field grows on its own when no width is given.
pub const MAX_FIELD_WIDTH: f32 = 240.0;
/// Narrowest a numeric field gets.
pub const MIN_FIELD_WIDTH: f32 = 48.0;

/// The width a field takes when the caller gives none: the available width, kept between
/// [`MIN_FIELD_WIDTH`] and [`MAX_FIELD_WIDTH`].
pub fn default_field_width(ui: &Ui) -> f32 {
    ui.available_width().clamp(MIN_FIELD_WIDTH, MAX_FIELD_WIDTH)
}

/// A draggable number. Drag to change, click to type; typed values are clamped to the range.
#[must_use = "call `.show()`"]
pub struct DragNumber<'a, T: Numeric> {
    ui: &'a mut Ui,
    value: &'a mut T,
    range: Option<RangeInclusive<f64>>,
    speed: Option<f64>,
    suffix: Option<String>,
    prefix: Option<(String, Color32)>,
    decimals: Option<usize>,
    width: Option<f32>,
    name: Option<String>,
}

/// A float field. Defaults: one to three decimals, a speed of 1/300 of a finite range (else 0.01).
pub fn drag_f32<'a>(ui: &'a mut Ui, value: &'a mut f32) -> DragNumber<'a, f32> {
    DragNumber::new(ui, value)
}

/// A signed integer field.
pub fn drag_i64<'a>(ui: &'a mut Ui, value: &'a mut i64) -> DragNumber<'a, i64> {
    DragNumber::new(ui, value)
}

/// An unsigned integer field.
pub fn drag_u64<'a>(ui: &'a mut Ui, value: &'a mut u64) -> DragNumber<'a, u64> {
    DragNumber::new(ui, value)
}

/// A field for any numeric type.
pub fn drag<'a, T: Numeric>(ui: &'a mut Ui, value: &'a mut T) -> DragNumber<'a, T> {
    DragNumber::new(ui, value)
}

impl<'a, T: Numeric> DragNumber<'a, T> {
    fn new(ui: &'a mut Ui, value: &'a mut T) -> Self {
        Self {
            ui,
            value,
            range: None,
            speed: None,
            suffix: None,
            prefix: None,
            decimals: None,
            width: None,
            name: None,
        }
    }

    /// Limits the value, for dragging and typing alike.
    pub fn range(mut self, range: RangeInclusive<T>) -> Self {
        self.range = Some(range.start().to_f64()..=range.end().to_f64());
        self
    }

    /// Change per point dragged.
    pub fn speed(mut self, speed: impl Into<f64>) -> Self {
        self.speed = Some(speed.into());
        self
    }

    /// A unit after the number, drawn dim (`"px"`, `"°"`, `"frames"`).
    pub fn suffix(mut self, unit: impl Into<String>) -> Self {
        self.suffix = Some(unit.into());
        self
    }

    /// A short tag before the number in `colour` (the X/Y/Z of a vector).
    pub fn tag(mut self, tag: impl Into<String>, colour: Color32) -> Self {
        self.prefix = Some((tag.into(), colour));
        self
    }

    /// Shows exactly `n` decimals.
    pub fn decimals(mut self, n: usize) -> Self {
        self.decimals = Some(n);
        self
    }

    /// Field width (default: [`default_field_width`]).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Accessible name, for a field outside a [`crate::PropertyGrid`] row.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Adds the field.
    pub fn show(self) -> Response {
        let theme = theme::current(self.ui);
        let width = self.width.unwrap_or_else(|| default_field_width(self.ui));
        let mut drag = DragValue::new(self.value).min_size(vec2(width, ROW_HEIGHT));
        let speed = self.speed.unwrap_or_else(|| {
            if T::INTEGRAL {
                0.25
            } else {
                match &self.range {
                    Some(r) if r.start().is_finite() && r.end().is_finite() => {
                        ((r.end() - r.start()) / 300.0).max(1e-4)
                    }
                    _ => 0.01,
                }
            }
        });
        drag = drag.speed(speed);
        if let Some(range) = self.range {
            drag = drag.range(range);
        }
        if !T::INTEGRAL {
            drag = match self.decimals {
                Some(n) => drag.fixed_decimals(n),
                None => drag.min_decimals(1).max_decimals(3),
            };
        }
        if let Some((tag, colour)) = self.prefix {
            drag = drag.prefix(RichText::new(format!("{tag} ")).color(colour).strong());
        }
        if let Some(unit) = self.suffix {
            drag = drag.suffix(RichText::new(format!(" {unit}")).color(theme.dim));
        }
        let response = self.ui.add(drag);
        match self.name {
            Some(name) => response.accessible_name(name),
            None => response,
        }
    }
}

/// Two or three float fields side by side with coloured X/Y/Z tags.
#[must_use = "call `.show()`"]
pub struct VecField<'a, const N: usize> {
    ui: &'a mut Ui,
    values: &'a mut [f32; N],
    tags: [&'a str; N],
    range: Option<RangeInclusive<f32>>,
    speed: Option<f64>,
    decimals: Option<usize>,
    name: Option<&'a str>,
}

/// An X/Y field pair.
pub fn vec2_field<'a>(ui: &'a mut Ui, values: &'a mut [f32; 2]) -> VecField<'a, 2> {
    VecField::new(ui, values, ["X", "Y"])
}

/// An X/Y/Z field triple.
pub fn vec3_field<'a>(ui: &'a mut Ui, values: &'a mut [f32; 3]) -> VecField<'a, 3> {
    VecField::new(ui, values, ["X", "Y", "Z"])
}

impl<'a, const N: usize> VecField<'a, N> {
    fn new(ui: &'a mut Ui, values: &'a mut [f32; N], tags: [&'a str; N]) -> Self {
        Self {
            ui,
            values,
            tags,
            range: None,
            speed: None,
            decimals: None,
            name: None,
        }
    }

    /// Other tags than X/Y/Z, such as `["U", "V"]`.
    pub fn tags(mut self, tags: [&'a str; N]) -> Self {
        self.tags = tags;
        self
    }

    /// Limits every component.
    pub fn range(mut self, range: RangeInclusive<f32>) -> Self {
        self.range = Some(range);
        self
    }

    /// Change per point dragged.
    pub fn speed(mut self, speed: impl Into<f64>) -> Self {
        self.speed = Some(speed.into());
        self
    }

    /// Shows exactly `n` decimals.
    pub fn decimals(mut self, n: usize) -> Self {
        self.decimals = Some(n);
        self
    }

    /// Prefix of each component's accessible name (`"Position"` names them "Position X", ...).
    pub fn name(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }

    /// Adds the fields; the response is `changed()` when any component changed.
    pub fn show(self) -> Response {
        let theme = theme::current(self.ui);
        let gap = 4.0;
        let total = self.ui.available_width().min(MAX_FIELD_WIDTH * 1.5);
        let each = ((total - gap * (N as f32 - 1.0)) / N as f32).max(MIN_FIELD_WIDTH);
        let ui = self.ui;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let mut union: Option<Response> = None;
            for (index, value) in self.values.iter_mut().enumerate() {
                let tag = self.tags[index];
                let mut field = drag_f32(ui, value)
                    .width(each)
                    .tag(tag, theme.axis(index))
                    .name(match self.name {
                        Some(name) => format!("{name} {tag}"),
                        None => tag.to_owned(),
                    });
                if let Some(range) = &self.range {
                    field = field.range(range.clone());
                }
                if let Some(speed) = self.speed {
                    field = field.speed(speed);
                }
                if let Some(n) = self.decimals {
                    field = field.decimals(n);
                }
                let response = field.show();
                union = Some(match union {
                    Some(u) => u.union(response),
                    None => response,
                });
            }
            union.expect("at least one component")
        })
        .inner
    }
}

/// A switch. Flips `on` when clicked; `changed()` then.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let theme = theme::current(ui);
    let (rect, mut response) = ui.allocate_exact_size(vec2(32.0, ROW_HEIGHT), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let value = *on;
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, value, ""));
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(response.id, *on);
        let track = Rect::from_center_size(rect.center(), vec2(32.0, 18.0));
        let fill = theme::mix(theme.sunk, theme.accent, t);
        let stroke = if response.hovered() {
            theme.accent
        } else {
            theme::mix(theme.edge, theme.accent, t)
        };
        ui.painter().rect(
            track,
            CornerRadius::same(9),
            fill,
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
        let x = egui::lerp((track.left() + 9.0)..=(track.right() - 9.0), t);
        let knob = theme::mix(theme.dim, theme.on_accent(), t);
        ui.painter()
            .circle_filled(pos2(x, track.center().y), 6.0, knob);
    }
    response
}

/// A dropdown choosing one of `options` by index. An index past the options is kept and shown
/// as its number (it is never snapped to the first option); `changed()` when the user picks.
pub fn choice(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    selected: &mut usize,
    options: &[&str],
) -> Response {
    let width = default_field_width(ui);
    let current = options
        .get(*selected)
        .map_or_else(|| selected.to_string(), |s| (*s).to_owned());
    let mut changed = false;
    let mut response = ComboBox::from_id_salt(id_salt)
        .width(width)
        .selected_text(current)
        .icon(|ui, rect, visuals, _open| {
            paint_icon(
                ui,
                rect.expand(3.0),
                icons::CARET_DOWN,
                12.0,
                visuals.text_color(),
            );
        })
        .show_ui(ui, |ui| {
            for (index, option) in options.iter().enumerate() {
                if ui.selectable_label(*selected == index, *option).clicked() && *selected != index
                {
                    *selected = index;
                    changed = true;
                }
            }
        })
        .response;
    if changed {
        response.mark_changed();
    }
    response
}

/// A single-line text field filling [`default_field_width`].
pub fn text_field(ui: &mut Ui, text: &mut String) -> Response {
    let width = default_field_width(ui);
    ui.add(TextEdit::singleline(text).desired_width(width))
}

/// A search field: magnifying glass, hint, and a clear button while it has text. Escape clears
/// it too. Fills the available width.
pub fn search_field(ui: &mut Ui, query: &mut String, hint: &str) -> Response {
    let theme = theme::current(ui);
    let width = ui.available_width().max(80.0);
    let mut response = ui.add(
        TextEdit::singleline(query)
            .hint_text(hint)
            .prefix(icons::rich(icons::MAGNIFYING_GLASS, 14.0).color(theme.dim))
            .margin(Margin {
                left: 8,
                right: 26,
                top: 3,
                bottom: 3,
            })
            .desired_width(width),
    );
    let escape =
        (response.has_focus() || response.lost_focus()) && ui.input(|i| i.key_pressed(Key::Escape));
    let mut clear = escape && !query.is_empty();
    if !query.is_empty() {
        let rect = Rect::from_center_size(
            pos2(response.rect.right() - 13.0, response.rect.center().y),
            Vec2::splat(20.0),
        );
        let button = ui.interact(rect, response.id.with("clear"), Sense::click());
        button.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Clear search"));
        let hovered = button.hovered();
        if hovered {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(4), theme.hover());
        }
        paint_icon(
            ui,
            rect,
            icons::X,
            13.0,
            if hovered { theme.text } else { theme.dim },
        );
        clear |= button.on_hover_text("Clear (Esc)").clicked();
    }
    if clear {
        query.clear();
        response.mark_changed();
        response.request_focus();
    }
    response
}
