//! Bars, sections, tabs, badges and empty states.

use egui::{
    vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Id, InnerResponse, Layout, Margin,
    Rect, Response, Role, Sense, Stroke, StrokeKind, TextStyle, Ui, UiBuilder, Vec2, WidgetInfo,
};

use super::buttons::{paint_icon, primary_button};
use crate::icons;
use crate::theme::{self, Kind, RADIUS, ROW_HEIGHT};

/// Height of a [`toolbar`].
pub const TOOLBAR_HEIGHT: f32 = 32.0;
/// Height of a [`status_bar`].
pub const STATUS_BAR_HEIGHT: f32 = 24.0;

/// A horizontal bar of controls, [`TOOLBAR_HEIGHT`] tall, items centred vertically and 4 apart.
/// Separate groups with [`toolbar_separator`].
pub fn toolbar<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    bar(ui, TOOLBAR_HEIGHT, 4.0, add_contents)
}

/// A thin vertical rule between toolbar groups.
pub fn toolbar_separator(ui: &mut Ui) -> Response {
    let theme = theme::current(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(9.0, 16.0), Sense::hover());
    let x = ui.painter().round_to_pixel_center(rect.center().x);
    ui.painter()
        .vline(x, rect.y_range(), Stroke::new(1.0, theme.edge));
    response
}

/// A bottom bar for state: counts, paths, the current frame. Small dim text, items 12 apart.
pub fn status_bar<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let theme = theme::current(ui);
    bar(ui, STATUS_BAR_HEIGHT, 12.0, |ui| {
        ui.style_mut().override_text_style = Some(TextStyle::Small);
        ui.visuals_mut().override_text_color = Some(theme.dim);
        add_contents(ui)
    })
}

fn bar<R>(
    ui: &mut Ui,
    height: f32,
    gap: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, height),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_size(vec2(width, height));
            ui.spacing_mut().item_spacing.x = gap;
            add_contents(ui)
        },
    )
}

/// A collapsible group with a caret, a title and an optional badge on the right. The open state
/// is remembered per id.
#[must_use = "call `.show(ui, ..)`"]
pub struct Section<'a> {
    title: &'a str,
    id_salt: Option<Id>,
    badge: Option<(String, Kind)>,
    default_open: bool,
    open: Option<bool>,
}

/// What a [`Section`] reports back.
pub struct SectionResponse<R> {
    /// The header row.
    pub header: Response,
    /// The contents' return value, when open.
    pub body: Option<R>,
    /// Whether the section is open after this frame.
    pub open: bool,
}

impl<'a> Section<'a> {
    /// A section titled `title`, open by default. The title is also its id unless [`Self::id`]
    /// is set.
    pub fn new(title: &'a str) -> Self {
        Self {
            title,
            id_salt: None,
            badge: None,
            default_open: true,
            open: None,
        }
    }

    /// Identifies the section's remembered state by `salt` rather than by its title.
    pub fn id(mut self, salt: impl egui::AsIdSalt) -> Self {
        self.id_salt = Some(Id::unique(salt));
        self
    }

    /// A neutral badge on the right of the header, such as a count.
    pub fn badge(self, text: impl Into<String>) -> Self {
        self.badge_kind(text, Kind::Neutral)
    }

    /// A badge of `kind` on the right of the header.
    pub fn badge_kind(mut self, text: impl Into<String>, kind: Kind) -> Self {
        self.badge = Some((text.into(), kind));
        self
    }

    /// Whether the section starts open (default `true`).
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    /// Forces the section open or closed this frame (for "expand all").
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    /// Adds the header, and the contents when open.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> SectionResponse<R> {
        let theme = theme::current(ui);
        let id = match self.id_salt {
            Some(salt) => ui.make_persistent_id(salt),
            None => ui.make_persistent_id(("eff_ui::section", self.title)),
        };
        let mut open = ui.data_mut(|d| *d.get_persisted_mut_or(id, self.default_open));
        if let Some(forced) = self.open {
            open = forced;
        }

        let width = ui.available_width();
        let (rect, mut header) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
        if header.clicked() {
            open = !open;
            header.mark_changed();
        }
        ui.data_mut(|d| d.insert_persisted(id, open));
        let title = self.title.to_owned();
        header.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::DisclosureTriangle, true, &title);
            info.selected = Some(open);
            info
        });

        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            if header.hovered() {
                painter.rect_filled(rect, CornerRadius::same(RADIUS), theme.hover());
            }
            let caret =
                Rect::from_center_size(rect.left_center() + vec2(10.0, 0.0), Vec2::splat(16.0));
            paint_icon(
                ui,
                caret,
                if open {
                    icons::CARET_DOWN
                } else {
                    icons::CARET_RIGHT
                },
                12.0,
                theme.dim,
            );
            let mut right = rect.right() - 6.0;
            if let Some((text, kind)) = &self.badge {
                let size = badge_size(ui, text);
                let badge_rect = Rect::from_min_size(
                    egui::pos2(right - size.x, rect.center().y - size.y / 2.0),
                    size,
                );
                paint_badge(ui, badge_rect, text, *kind);
                right = badge_rect.left() - 8.0;
            }
            let font = TextStyle::Body.resolve(ui.style());
            let galley = painter.layout(
                self.title.to_owned(),
                FontId::new(font.size, font.family.clone()),
                theme.text,
                f32::INFINITY,
            );
            let text_rect = Rect::from_min_max(
                egui::pos2(rect.left() + 22.0, rect.top()),
                egui::pos2(right, rect.bottom()),
            );
            let pos = egui::pos2(text_rect.left(), rect.center().y - galley.size().y / 2.0);
            painter
                .with_clip_rect(text_rect.intersect(ui.clip_rect()))
                .galley(pos, galley.clone(), theme.text);
            // Faux bold: a second pass a third of a point to the right.
            painter
                .with_clip_rect(text_rect.intersect(ui.clip_rect()))
                .galley(pos + vec2(0.35, 0.0), galley, theme.text);
        }

        let body = open.then(|| {
            ui.add_space(2.0);
            let inner = ui.push_id(id, add_contents).inner;
            ui.add_space(8.0);
            inner
        });
        SectionResponse { header, body, open }
    }
}

/// A collapsible group; see [`Section`] for the badge and forced-open options.
pub fn section<R>(
    ui: &mut Ui,
    id: impl egui::AsIdSalt,
    title: &str,
    default_open: bool,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> SectionResponse<R> {
    Section::new(title)
        .id(id)
        .default_open(default_open)
        .show(ui, add_contents)
}

pub(crate) fn badge_size(ui: &Ui, text: &str) -> Vec2 {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        TextStyle::Small.resolve(ui.style()),
        Color32::WHITE,
    );
    vec2((galley.size().x + 12.0).max(18.0), 18.0)
}

pub(crate) fn paint_badge(ui: &Ui, rect: Rect, text: &str, kind: Kind) {
    let theme = theme::current(ui);
    let colour = theme.kind(kind);
    let (fill, text_colour, stroke) = match kind {
        Kind::Neutral => (theme.sunk, theme.dim, theme.edge),
        _ => (
            theme.tint(colour),
            colour,
            theme::mix(theme.tint(colour), colour, 0.35),
        ),
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(9),
        fill,
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        TextStyle::Small.resolve(ui.style()),
        text_colour,
    );
}

/// A small pill: a count, a state, a tag.
pub fn badge(ui: &mut Ui, text: &str, kind: Kind) -> Response {
    let size = badge_size(ui, text);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_badge(ui, rect, text, kind);
    }
    let text = text.to_owned();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    response
}

/// A segmented control. Sets `selected` to the clicked segment; the response is `changed()` then.
pub fn tabs(ui: &mut Ui, selected: &mut usize, labels: &[&str]) -> Response {
    let theme = theme::current(ui);
    let font = TextStyle::Button.resolve(ui.style());
    let widths: Vec<f32> = labels
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x
                + 24.0
        })
        .collect();
    let inset = 2.0;
    let total = widths.iter().sum::<f32>() + inset * 2.0;
    let (rect, mut response) = ui.allocate_exact_size(vec2(total, ROW_HEIGHT), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(RADIUS),
        theme.sunk,
        Stroke::new(1.0, theme.edge),
        StrokeKind::Inside,
    );
    let mut x = rect.left() + inset;
    let mut changed = false;
    for (index, (label, width)) in labels.iter().zip(&widths).enumerate() {
        let segment = Rect::from_min_size(
            egui::pos2(x, rect.top() + inset),
            vec2(*width, rect.height() - inset * 2.0),
        );
        x += width;
        let id = response.id.with(index);
        let segment_response = ui.interact(segment, id, Sense::click());
        if segment_response.clicked() && *selected != index {
            *selected = index;
            changed = true;
        }
        let is_selected = *selected == index;
        let label_owned = (*label).to_owned();
        segment_response
            .widget_info(|| WidgetInfo::selected(Role::Tab, true, is_selected, &label_owned));
        let painter = ui.painter();
        if is_selected {
            painter.rect(
                segment,
                CornerRadius::same(RADIUS - 2),
                theme.card,
                Stroke::new(1.0, theme::mix(theme.edge, theme.card, 0.3)),
                StrokeKind::Inside,
            );
        } else if segment_response.hovered() {
            painter.rect_filled(segment, CornerRadius::same(RADIUS - 2), theme.hover());
        }
        painter.text(
            segment.center(),
            Align2::CENTER_CENTER,
            *label,
            font.clone(),
            if is_selected { theme.text } else { theme.dim },
        );
    }
    response.widget_info(|| WidgetInfo::new(Role::TabList));
    if changed {
        response.mark_changed();
    }
    response
}

/// A centred icon and title for a view with nothing in it, with at most one primary action.
#[must_use = "call `.show(ui)`"]
pub struct EmptyState<'a> {
    icon: &'a str,
    title: &'a str,
    action: Option<&'a str>,
}

impl<'a> EmptyState<'a> {
    /// An empty state showing `icon` above `title`.
    pub fn new(icon: &'a str, title: &'a str) -> Self {
        Self {
            icon,
            title,
            action: None,
        }
    }

    /// Adds a primary button labelled `label` under the title.
    pub fn action(mut self, label: &'a str) -> Self {
        self.action = Some(label);
        self
    }

    /// Fills the available space; returns `true` when the action was clicked.
    pub fn show(self, ui: &mut Ui) -> bool {
        let theme = theme::current(ui);
        let rect = ui.available_rect_before_wrap();
        let content_height = 40.0 + 12.0 + 20.0 + if self.action.is_some() { 40.0 } else { 0.0 };
        let top = rect.center().y - content_height / 2.0;
        let inner = Rect::from_min_max(egui::pos2(rect.left(), top.max(rect.top())), rect.max);
        let mut clicked = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Center)),
            |ui| {
                ui.label(icons::rich(self.icon, 40.0).color(theme.dim));
                ui.add_space(8.0);
                ui.label(egui::RichText::new(self.title).size(15.0).color(theme.text));
                if let Some(action) = self.action {
                    ui.add_space(12.0);
                    clicked = primary_button(ui, action).clicked();
                }
            },
        );
        ui.allocate_rect(rect, Sense::hover());
        clicked
    }
}

/// A centred icon and title for a view with nothing in it.
pub fn empty_state(ui: &mut Ui, icon: &str, title: &str) {
    EmptyState::new(icon, title).show(ui);
}

/// A card: raised fill, outline, 12 margin.
pub fn card_frame(ui: &Ui) -> Frame {
    let theme = theme::current(ui);
    Frame::new()
        .fill(theme.card)
        .stroke(Stroke::new(1.0, theme.edge))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::same(12))
}
