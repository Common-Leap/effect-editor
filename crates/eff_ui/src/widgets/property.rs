//! Two-column property rows: a label on the left, a control on the right.

use egui::{
    pos2, vec2, Align, Id, Label, Layout, Rect, Response, RichText, Role, Sense, TextStyle,
    TextWrapMode, Ui, UiBuilder, Vec2, WidgetInfo, WidgetText,
};

use super::buttons::paint_icon;
use crate::icons;
use crate::theme::{self, ROW_HEIGHT};

/// Below this width a row stacks its label above its control.
pub const STACK_BELOW: f32 = 220.0;
/// Room left of each label for the modified dot.
const GUTTER: f32 = 12.0;
/// Room right of each label for the reset button.
const RESET: f32 = 20.0;

/// Aligned label/control rows.
///
/// ```no_run
/// # fn f(ui: &mut egui::Ui, rate: &mut f32) {
/// eff_ui::PropertyGrid::new("emitter").show(ui, |grid| {
///     grid.row("Rate")
///         .hover("Particles emitted per frame")
///         .edit(rate, 1.0, |ui, rate| eff_ui::drag_f32(ui, rate).range(0.0..=100.0).show());
/// });
/// # }
/// ```
///
/// The label column is the same width for every grid in a panel of the same width, so grids in
/// consecutive sections line up. Set it explicitly with [`Self::label_width`].
#[must_use = "call `.show(ui, ..)`"]
pub struct PropertyGrid {
    id_salt: Id,
    label_width: Option<f32>,
}

impl PropertyGrid {
    /// A grid identified by `id_salt` within its parent.
    pub fn new(id_salt: impl egui::AsIdSalt) -> Self {
        Self {
            id_salt: Id::unique(id_salt),
            label_width: None,
        }
    }

    /// Fixes the label column width (default: 40% of the width, 88 to 168).
    pub fn label_width(mut self, width: f32) -> Self {
        self.label_width = Some(width);
        self
    }

    /// Adds the rows.
    pub fn show<R>(self, ui: &mut Ui, add_rows: impl FnOnce(&mut Grid<'_>) -> R) -> R {
        ui.push_id(self.id_salt, |ui| {
            let width = ui.available_width();
            let label_width = self
                .label_width
                .unwrap_or_else(|| default_label_width(width));
            let mut grid = Grid {
                ui,
                label_width,
                stacked: width < STACK_BELOW,
                rows: 0,
            };
            add_rows(&mut grid)
        })
        .inner
    }
}

/// The label column width for a grid `width` wide.
pub fn default_label_width(width: f32) -> f32 {
    (width * 0.46).clamp(88.0, 200.0).round()
}

/// The rows of a [`PropertyGrid`].
pub struct Grid<'u> {
    ui: &'u mut Ui,
    label_width: f32,
    stacked: bool,
    rows: usize,
}

impl<'u> Grid<'u> {
    /// Starts a row labelled `label`.
    pub fn row<'g>(&'g mut self, label: &'g str) -> Row<'g, 'u> {
        Row {
            grid: self,
            label,
            hover: None,
            modified: false,
            on_reset: None,
        }
    }

    /// The grid's `Ui`, for content between rows (a sub-heading, a full-width button).
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }

    /// Whether rows stack their label above the control (the grid is narrower than
    /// [`STACK_BELOW`]).
    pub fn is_stacked(&self) -> bool {
        self.stacked
    }
}

/// One row of a [`PropertyGrid`].
#[must_use = "call `.show(..)` or `.edit(..)`"]
pub struct Row<'g, 'u> {
    grid: &'g mut Grid<'u>,
    label: &'g str,
    hover: Option<&'g str>,
    modified: bool,
    on_reset: Option<Box<dyn FnOnce() + 'g>>,
}

/// What a [`Row`] reports back.
pub struct RowResponse<R> {
    /// The control's return value.
    pub inner: R,
    /// The reset button was clicked this frame.
    pub reset: bool,
    /// The label.
    pub label: Response,
}

impl<'g> Row<'g, '_> {
    /// Hover text on the label: what the property does.
    pub fn hover(mut self, text: &'g str) -> Self {
        self.hover = Some(text);
        self
    }

    /// Marks the value as changed from its default: an accent dot left of the label, and a reset
    /// button on hover.
    pub fn modified(mut self, modified: bool) -> Self {
        self.modified = modified;
        self
    }

    /// Called when the reset button is clicked (also reported in [`RowResponse::reset`]).
    pub fn on_reset(mut self, reset: impl FnOnce() + 'g) -> Self {
        self.on_reset = Some(Box::new(reset));
        self
    }

    /// Adds the row with `add_control` filling the right column.
    pub fn show<R>(self, add_control: impl FnOnce(&mut Ui) -> R) -> RowResponse<R> {
        let Row {
            grid,
            label,
            hover,
            modified,
            on_reset,
        } = self;
        grid.rows += 1;
        let ui = &mut *grid.ui;
        let theme = theme::current(ui);
        let width = ui.available_width();
        let label_width = if grid.stacked {
            width
        } else {
            grid.label_width.min(width * 0.6)
        };
        let row_id = ui.make_persistent_id(("eff_ui::row", label, grid.rows));

        let left = ui.cursor().min.x;
        let top = ui.cursor().min.y;
        let label_colour = if modified { theme.text } else { theme.dim };
        let text_width = (label_width - GUTTER - RESET).max(16.0);
        let galley = WidgetText::from(RichText::new(label).color(label_colour)).into_galley(
            ui,
            Some(TextWrapMode::Wrap),
            text_width,
            TextStyle::Body,
        );
        let label_height = galley
            .size()
            .y
            .max(if grid.stacked { 18.0 } else { ROW_HEIGHT });
        let label_rect =
            Rect::from_min_size(pos2(left + GUTTER, top), vec2(text_width, label_height));
        // The label: centred on a single-line row, top-aligned when it wraps.
        let mut label_ui = ui.new_child(
            UiBuilder::new()
                .id_salt(("label", grid.rows))
                .max_rect(label_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        label_ui.add_space(((label_height - galley.size().y) / 2.0).max(0.0));
        let label_response = label_ui.add(Label::new(galley).sense(Sense::hover()));

        let control_rect = if grid.stacked {
            Rect::from_min_size(
                pos2(left, top + label_height + 2.0),
                vec2(width, ROW_HEIGHT),
            )
        } else {
            Rect::from_min_size(
                pos2(left + label_width, top),
                vec2((width - label_width).max(0.0), ROW_HEIGHT),
            )
        };
        let mut control_ui = ui.new_child(
            UiBuilder::new()
                .id_salt(("control", grid.rows))
                .max_rect(control_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        control_ui.spacing_mut().item_spacing.x = 4.0;
        control_ui.set_min_height(ROW_HEIGHT);
        let inner = control_ui.label_inputs_by(label_response.id, add_control);

        let bottom = control_ui
            .min_rect()
            .bottom()
            .max(label_ui.min_rect().bottom())
            .max(top + ROW_HEIGHT);
        let row_rect = Rect::from_min_max(pos2(left, top), pos2(left + width, bottom));
        ui.allocate_rect(row_rect, Sense::hover());
        let label_cell = Rect::from_min_max(
            pos2(left, top),
            pos2(left + label_width, top + label_height),
        );

        let label_response = match hover {
            Some(text) => label_response.on_hover_text(text),
            None => label_response,
        };

        let mut reset = false;
        if modified {
            let dot = pos2(label_cell.left() + 5.0, label_response.rect.center().y);
            ui.painter().circle_filled(dot, 3.0, theme.accent);
            if ui.rect_contains_pointer(row_rect) {
                let reset_rect = Rect::from_center_size(
                    pos2(
                        label_cell.right() - RESET / 2.0,
                        label_response.rect.center().y,
                    ),
                    Vec2::splat(RESET),
                );
                let response = ui.interact(reset_rect, row_id.with("reset"), Sense::click());
                let name = format!("Reset {label}");
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
                let fill = if response.hovered() {
                    theme.hover()
                } else {
                    egui::Color32::TRANSPARENT
                };
                ui.painter()
                    .rect_filled(reset_rect, egui::CornerRadius::same(4), fill);
                paint_icon(
                    ui,
                    reset_rect,
                    icons::ARROW_COUNTER_CLOCKWISE,
                    13.0,
                    if response.hovered() {
                        theme.accent
                    } else {
                        theme.dim
                    },
                );
                if response.on_hover_text("Reset to default").clicked() {
                    reset = true;
                    if let Some(on_reset) = on_reset {
                        on_reset();
                    }
                    ui.request_repaint();
                }
            }
        }

        RowResponse {
            inner,
            reset,
            label: label_response,
        }
    }

    /// Adds the row for `value` with `default` as its reset value: marks it modified when
    /// `value != default`, and writes `default` back when reset is clicked.
    pub fn edit<T: PartialEq + Clone, R>(
        self,
        value: &mut T,
        default: T,
        add_control: impl FnOnce(&mut Ui, &mut T) -> R,
    ) -> RowResponse<R> {
        let modified = *value != default;
        let response = self.modified(modified).show(|ui| add_control(ui, value));
        if response.reset {
            *value = default;
        }
        response
    }
}
