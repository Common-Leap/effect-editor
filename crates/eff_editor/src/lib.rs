//! An effect file editor: the open file and its edits ([`document`]), the 3D view
//! ([`viewport`]) and the window around them ([`app`]).
//!
//! The panels: [`outline`] (effects, textures, shaders), [`inspector`] (every setting of what is
//! selected), [`textures`], [`shaders`] and [`sections`] (a part's own sections).

pub mod app;
pub mod document;
mod inspector;
mod outline;
pub mod sections;
mod shaders;
mod textures;
pub mod viewport;

pub use app::{EditorApp, Host, Selection};
pub use document::{Document, Key, KeyTable, PartRef};
