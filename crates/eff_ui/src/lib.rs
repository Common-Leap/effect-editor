//! A small egui kit for the effect editor: one theme, Phosphor icons, and the widgets an editor
//! of keyframed effect data needs (property grids, keyframe curves, trees, a timeline, toasts).
//!
//! Start with [`theme::install`]; every widget reads its colours from the installed [`Theme`].

pub mod icons;
pub mod theme;
pub mod widgets;

pub use theme::{Kind, Theme};
pub use widgets::*;
