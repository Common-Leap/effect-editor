//! The widgets. Everything here is re-exported at the crate root.

mod buttons;
mod colour;
mod fields;
mod keyframes;
mod layout;
mod modal;
mod property;
mod timeline;
mod toasts;
mod tree;

pub use buttons::{button, icon_button, primary_button, toggle_button, IconButton};
pub use colour::{
    colour_rgb, colour_rgba, hex_from_rgb, hex_from_rgba, parse_hex, split_intensity, swatch_colour,
};
pub use fields::{
    choice, default_field_width, drag, drag_f32, drag_i64, drag_u64, search_field, text_field,
    toggle, vec2_field, vec3_field, DragNumber, VecField, MAX_FIELD_WIDTH, MIN_FIELD_WIDTH,
};
pub use keyframes::{
    fit_range, insert_key, largest_gap, nice_step, plot_rect, sample, snap, sort_keys, Key,
    KeyframeEditor, KeyframeResponse,
};
pub use layout::{
    badge, card_frame, empty_state, section, status_bar, tabs, toolbar, toolbar_separator,
    EmptyState, Section, SectionResponse, STATUS_BAR_HEIGHT, TOOLBAR_HEIGHT,
};
pub use modal::{confirm, modal, Confirm};
pub use property::{default_label_width, Grid, PropertyGrid, Row, RowResponse, STACK_BELOW};
pub use timeline::{advance_frame, tick_steps, timeline};
pub use toasts::{default_duration, Toasts};
pub use tree::{tree_row, TreeResponse, TreeRow, TREE_INDENT};
