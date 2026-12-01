//! Rows of an outline or tree panel.

use egui::{
    pos2,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2, Color32, CornerRadius, Rect, Response, Role, Sense, Stroke, TextStyle, Ui, Vec2,
    WidgetInfo,
};

use super::buttons::paint_icon;
use super::layout::{badge_size, paint_badge};
use crate::icons;
use crate::theme::{self, Kind, RADIUS, ROW_HEIGHT};

/// Indent per tree level.
pub const TREE_INDENT: f32 = 16.0;

/// One row of a tree.
#[derive(Clone, Debug, Default)]
pub struct TreeRow<'a> {
    /// Nesting level, 0 at the root.
    pub depth: usize,
    /// Icon before the label.
    pub icon: Option<&'a str>,
    /// The row's text.
    pub label: &'a str,
    /// Drawn highlighted.
    pub selected: bool,
    /// `Some` for a row with children: whether they are shown. Draws a caret.
    pub expanded: Option<bool>,
    /// A badge on the right, such as a count.
    pub badge: Option<String>,
    /// Drawn in the dim colour (a hidden or disabled item).
    pub dim: bool,
}

impl<'a> TreeRow<'a> {
    /// A leaf row labelled `label` at the root.
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            ..Default::default()
        }
    }

    /// Sets the nesting level.
    pub fn depth(mut self, depth: usize) -> Self {
        self.depth = depth;
        self
    }

    /// Sets the icon.
    pub fn icon(mut self, icon: &'a str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Highlights the row.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Gives the row a caret, open or closed.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// Adds a badge.
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    /// Dims the row.
    pub fn dim(mut self, dim: bool) -> Self {
        self.dim = dim;
        self
    }
}

/// What a tree row reports back. Open a context menu with `response.context_menu(..)`.
pub struct TreeResponse {
    /// The whole row.
    pub response: Response,
    /// The row (not its caret) was clicked.
    pub clicked: bool,
    /// The caret was clicked: flip the row's expanded state.
    pub toggled: bool,
    /// The row was double-clicked.
    pub double_clicked: bool,
}

/// Adds a full-width tree row with indent guides, caret, icon, label and badge.
pub fn tree_row(ui: &mut Ui, row: TreeRow<'_>) -> TreeResponse {
    let theme = theme::current(ui);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
    let indent_left = rect.left() + 4.0 + row.depth as f32 * TREE_INDENT;
    let caret_rect = Rect::from_min_size(
        pos2(indent_left, rect.top() + (ROW_HEIGHT - TREE_INDENT) / 2.0),
        Vec2::splat(TREE_INDENT),
    );

    let mut toggled = false;
    let caret = row.expanded.map(|expanded| {
        let caret = ui.interact(caret_rect, response.id.with("caret"), Sense::click());
        let name = format!(
            "{} {}",
            if expanded { "Collapse" } else { "Expand" },
            row.label
        );
        caret.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::DisclosureTriangle, true, &name);
            info.selected = Some(expanded);
            info
        });
        toggled = caret.clicked();
        caret
    });

    let (label, selected) = (row.label.to_owned(), row.selected);
    response.widget_info(|| WidgetInfo::selected(Role::TreeItem, true, selected, &label));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if row.selected {
            theme.selected()
        } else if response.hovered() || caret.as_ref().is_some_and(Response::hovered) {
            theme.hover()
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, CornerRadius::same(RADIUS - 2), fill);

        // Indent guides: one line per ancestor level, through the middle of its caret column.
        let guide = Stroke::new(1.0, theme.faint());
        for level in 0..row.depth {
            let x = painter.round_to_pixel_center(
                rect.left() + 4.0 + level as f32 * TREE_INDENT + TREE_INDENT / 2.0,
            );
            painter.vline(x, rect.y_range(), guide);
        }

        let text_colour = if row.dim { theme.dim } else { theme.text };
        if let (Some(expanded), Some(caret)) = (row.expanded, &caret) {
            paint_icon(
                ui,
                caret_rect,
                if expanded {
                    icons::CARET_DOWN
                } else {
                    icons::CARET_RIGHT
                },
                12.0,
                if caret.hovered() {
                    theme.text
                } else {
                    theme.dim
                },
            );
        }
        let mut x = caret_rect.right() + 2.0;
        if let Some(icon) = row.icon {
            let icon_rect = Rect::from_min_size(pos2(x, rect.center().y - 8.0), Vec2::splat(16.0));
            let colour = if row.selected && !row.dim {
                theme.accent
            } else {
                theme.dim
            };
            paint_icon(ui, icon_rect, icon, 15.0, colour);
            x = icon_rect.right() + 6.0;
        }

        let mut right = rect.right() - 6.0;
        if let Some(text) = &row.badge {
            let size = badge_size(ui, text);
            let badge =
                Rect::from_min_size(pos2(right - size.x, rect.center().y - size.y / 2.0), size);
            paint_badge(ui, badge, text, Kind::Neutral);
            right = badge.left() - 6.0;
        }

        let font = TextStyle::Body.resolve(ui.style());
        let mut job =
            LayoutJob::single_section(row.label.to_owned(), TextFormat::simple(font, text_colour));
        job.wrap = TextWrapping::truncate_at_width((right - x).max(0.0));
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(
            pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            text_colour,
        );
    }

    TreeResponse {
        clicked: response.clicked(),
        double_clicked: response.double_clicked(),
        toggled,
        response,
    }
}
