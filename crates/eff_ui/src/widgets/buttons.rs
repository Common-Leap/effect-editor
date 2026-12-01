//! Buttons: icon-only, plain, primary and toggles.

use egui::{
    Align2, Button, Color32, CornerRadius, Rect, Response, RichText, Role, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo,
};

use crate::icons;
use crate::theme::{self, ICON_SIZE, RADIUS, ROW_HEIGHT};

/// A square, frameless icon button. The frame appears on hover. `hover` is its tooltip and its
/// accessible name.
#[must_use = "call `.show(ui)`"]
pub struct IconButton<'a> {
    icon: &'a str,
    hover: &'a str,
    selected: bool,
    size: f32,
    colour: Option<Color32>,
    enabled: bool,
}

impl<'a> IconButton<'a> {
    /// An icon button showing `icon`, explained by `hover`.
    pub fn new(icon: &'a str, hover: &'a str) -> Self {
        Self {
            icon,
            hover,
            selected: false,
            size: ROW_HEIGHT,
            colour: None,
            enabled: true,
        }
    }

    /// Draws the button as toggled on: accent icon on a tinted fill.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Side length of the square (default [`ROW_HEIGHT`]).
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Icon colour when not selected (default: body text).
    pub fn colour(mut self, colour: Color32) -> Self {
        self.colour = Some(colour);
        self
    }

    /// Greys the button out instead of hiding it. Prefer not adding the button at all; use this
    /// only where its position matters for muscle memory.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Adds the button.
    pub fn show(self, ui: &mut Ui) -> Response {
        let theme = theme::current(ui);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(self.size), sense);
        let (enabled, selected, hover) = (self.enabled, self.selected, self.hover.to_owned());
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Button, enabled, &hover);
            if selected {
                info.selected = Some(true);
            }
            info
        });
        if ui.is_rect_visible(rect) {
            let fill = if !self.enabled {
                Color32::TRANSPARENT
            } else if response.is_pointer_button_down_on() {
                theme.pressed()
            } else if response.hovered() {
                theme.hover()
            } else if self.selected {
                theme.selected()
            } else {
                Color32::TRANSPARENT
            };
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(RADIUS), fill);
            if self.selected {
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(RADIUS),
                    Stroke::new(1.0, theme::mix(theme.selected(), theme.accent, 0.5)),
                    StrokeKind::Inside,
                );
            }
            let colour = if !self.enabled {
                theme::mix(theme.dim, theme.card, 0.5)
            } else if self.selected {
                theme.accent
            } else {
                self.colour.unwrap_or(theme.text)
            };
            paint_icon(ui, rect, self.icon, icon_size(self.size), colour);
        }
        if self.hover.is_empty() {
            response
        } else {
            response.on_hover_text(self.hover)
        }
    }
}

fn icon_size(button: f32) -> f32 {
    (button * 0.67).round().min(ICON_SIZE.max(button - 8.0))
}

/// Paints `icon` centred in `rect`.
pub(crate) fn paint_icon(ui: &Ui, rect: Rect, icon: &str, size: f32, colour: Color32) {
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        icons::font_id(size),
        colour,
    );
}

/// A square, frameless icon button; see [`IconButton`] for options.
pub fn icon_button(ui: &mut Ui, icon: &str, hover: &str) -> Response {
    IconButton::new(icon, hover).show(ui)
}

/// A plain button: sunk fill, outlined, accent outline on hover.
pub fn button(ui: &mut Ui, label: impl Into<String>) -> Response {
    ui.add(Button::new(label.into()))
}

/// The main action of a view: solid accent fill.
pub fn primary_button(ui: &mut Ui, label: impl Into<String>) -> Response {
    let theme = theme::current(ui);
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        let lighter = theme::mix(theme.accent, theme.text, 0.15);
        let darker = theme::mix(theme.accent, theme.page, 0.15);
        for (state, fill) in [
            (&mut widgets.inactive, theme.accent),
            (
                &mut widgets.hovered,
                if theme.dark { lighter } else { darker },
            ),
            (
                &mut widgets.active,
                if theme.dark { darker } else { lighter },
            ),
        ] {
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, fill);
            state.fg_stroke = Stroke::new(1.0, theme.on_accent());
        }
        ui.add(Button::new(
            RichText::new(label.into())
                .color(theme.on_accent())
                .strong(),
        ))
    })
    .inner
}

/// An icon button that flips `on` when clicked and shows its state with an accent fill.
pub fn toggle_button(ui: &mut Ui, on: &mut bool, icon: &str, hover: &str) -> Response {
    let mut response = IconButton::new(icon, hover).selected(*on).show(ui);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
}
