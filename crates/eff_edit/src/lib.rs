//! Effect files as an editor sees them, and edits written back into them.
//!
//! - [`model`]: a lean view of a `.eff`/`.ptcl` for listing and showing: entries, emitter sets,
//!   parts, their settings ([`eff_attrs`]), textures and models.
//! - [`edits`]: what a user changed, recorded declaratively against the source file.
//! - [`export`]: the source file with those edits applied, keeping every byte the edits do not
//!   touch, rebuilding shaders whose compiled settings changed and validating the result.
//! - [`validate`]: the structural checks the game's loader relies on.
//! - [`keys`] and [`rebuild`]: shaders extended or regenerated for edited parts.
//! - [`model_import`]: models from `.glb`/`.obj` put in place of a file's own.
//! - [`create`] and [`container`]: new parts, effects and files, and bare `.ptcl` files.

pub mod container;
pub mod create;
pub mod edits;
pub mod export;
pub mod keys;
pub mod model;
pub mod model_import;
pub mod rebuild;
pub mod scratch;
pub mod test_support;
pub mod validate;

pub use edits::*;
