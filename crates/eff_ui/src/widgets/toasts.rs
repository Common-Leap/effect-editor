//! Non-blocking notifications in the bottom-right corner.

use egui::{
    vec2, Align, Align2, Area, Context, CornerRadius, Frame, Id, Layout, Margin, Order, Rect,
    RichText, Stroke, Ui, Vec2,
};

use super::buttons::{paint_icon, IconButton};
use crate::icons;
use crate::theme::{self, Kind, RADIUS};

/// How long a toast of `kind` stays, in seconds.
pub fn default_duration(kind: Kind) -> f32 {
    match kind {
        Kind::Error => 10.0,
        Kind::Warn => 6.0,
        Kind::Neutral | Kind::Accent | Kind::Ok => 4.0,
    }
}

#[derive(Clone, Debug)]
struct Toast {
    id: u64,
    kind: Kind,
    text: String,
    duration: f32,
    /// When the toast was first shown, or last hovered.
    since: Option<f64>,
}

/// A queue of toasts. Add with [`Self::info`] and friends; draw every frame with [`Self::show`].
/// Toasts expire on their own (hovering one holds it) and can be dismissed.
#[derive(Clone, Debug)]
pub struct Toasts {
    items: Vec<Toast>,
    next_id: u64,
    offset: Vec2,
}

impl Default for Toasts {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            next_id: 0,
            offset: vec2(-16.0, -40.0),
        }
    }
}

impl Toasts {
    /// No toasts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Where the stack sits relative to the bottom-right corner of the window (default
    /// `(-16, -40)`, clear of a status bar).
    pub fn offset(mut self, offset: Vec2) -> Self {
        self.offset = offset;
        self
    }

    /// Plain information.
    pub fn info(&mut self, text: impl Into<String>) {
        self.add(Kind::Neutral, text);
    }

    /// Something succeeded.
    pub fn ok(&mut self, text: impl Into<String>) {
        self.add(Kind::Ok, text);
    }

    /// Something needs attention.
    pub fn warn(&mut self, text: impl Into<String>) {
        self.add(Kind::Warn, text);
    }

    /// Something failed.
    pub fn error(&mut self, text: impl Into<String>) {
        self.add(Kind::Error, text);
    }

    /// A toast of `kind` for its [`default_duration`].
    pub fn add(&mut self, kind: Kind, text: impl Into<String>) {
        self.add_for(kind, text, default_duration(kind));
    }

    /// A toast of `kind` for `seconds`. Repeating the newest toast restarts its timer instead of
    /// stacking a copy.
    pub fn add_for(&mut self, kind: Kind, text: impl Into<String>, seconds: f32) {
        let text = text.into();
        if let Some(last) = self
            .items
            .last_mut()
            .filter(|last| last.kind == kind && last.text == text)
        {
            last.since = None;
            last.duration = seconds;
            return;
        }
        self.next_id += 1;
        self.items.push(Toast {
            id: self.next_id,
            kind,
            text,
            duration: seconds,
            since: None,
        });
    }

    /// Number of toasts waiting or shown.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// No toasts.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Removes every toast.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Draws the toasts and drops expired or dismissed ones.
    pub fn show(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        for toast in &mut self.items {
            toast.since.get_or_insert(now);
        }
        self.items
            .retain(|t| now - t.since.unwrap_or(now) < f64::from(t.duration));
        if self.items.is_empty() {
            return;
        }
        let theme = theme::current(ctx);
        let mut dismissed = Vec::new();
        let mut hovered = Vec::new();
        Area::new(Id::unique("eff_ui::toasts"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, self.offset)
            .interactable(true)
            .show(ctx, |ui| {
                ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    for toast in self.items.iter().rev() {
                        let response = toast_ui(ui, &theme, toast, &mut dismissed);
                        if response.contains_pointer() {
                            hovered.push(toast.id);
                        }
                    }
                });
            });
        self.items.retain(|t| !dismissed.contains(&t.id));
        let mut next = f64::INFINITY;
        for toast in &mut self.items {
            if hovered.contains(&toast.id) {
                toast.since = Some(now);
            }
            let left = f64::from(toast.duration) - (now - toast.since.unwrap_or(now));
            next = next.min(left);
        }
        if next.is_finite() {
            ctx.request_repaint_after_secs(next.max(0.0) as f32 + 0.01);
        }
    }
}

fn toast_ui(
    ui: &mut Ui,
    theme: &theme::Theme,
    toast: &Toast,
    dismissed: &mut Vec<u64>,
) -> egui::Response {
    let colour = theme.kind(toast.kind);
    let icon = match toast.kind {
        Kind::Neutral | Kind::Accent => icons::INFO,
        Kind::Warn => icons::WARNING,
        Kind::Error => icons::WARNING_CIRCLE,
        Kind::Ok => icons::CHECK,
    };
    Frame::new()
        .fill(theme.card)
        .stroke(Stroke::new(1.0, theme::mix(theme.edge, colour, 0.4)))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin {
            left: 10,
            right: 4,
            top: 4,
            bottom: 4,
        })
        .shadow(ui.visuals().popup_shadow)
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                vec2(360.0, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                    paint_icon(
                        ui,
                        Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
                        icon,
                        16.0,
                        colour,
                    );
                    ui.scope(|ui| {
                        // Leave room for the dismiss button when the text wraps.
                        ui.set_max_width(360.0 - 16.0 - 24.0 - 16.0);
                        ui.add(
                            egui::Label::new(RichText::new(&toast.text).color(theme.text)).wrap(),
                        );
                    });
                    if IconButton::new(icons::X, "Dismiss")
                        .colour(theme.dim)
                        .show(ui)
                        .clicked()
                    {
                        dismissed.push(toast.id);
                    }
                },
            );
        })
        .response
}
