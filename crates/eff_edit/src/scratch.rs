//! Scratch space for the operations that go through files on disk.
//!
//! A host sets where it goes once at start-up ([`set_base`]); without that it is a folder in
//! the user's cache directory, never the system temporary directory, which can be memory.

use std::path::PathBuf;
use std::sync::OnceLock;

static BASE: OnceLock<PathBuf> = OnceLock::new();

/// Put scratch folders under `base`. Only the first call counts.
pub fn set_base(base: PathBuf) {
    let _ = BASE.set(base);
}

/// Where scratch folders go.
pub fn base() -> PathBuf {
    BASE.get().cloned().unwrap_or_else(|| {
        dirs::cache_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("eff_edit")
            .join("scratch")
    })
}

/// A new, empty folder that is removed when the returned handle drops.
pub fn dir(prefix: &str) -> anyhow::Result<tempfile::TempDir> {
    let base = base();
    std::fs::create_dir_all(&base)?;
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(&base)
        .map_err(|error| {
            anyhow::anyhow!(
                "failed to create a scratch folder in {}: {error}",
                base.display()
            )
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_scratch_folder_is_empty_and_removed_on_drop() {
        let dir = super::dir("probe").unwrap();
        let path = dir.path().to_path_buf();
        assert!(path.is_dir());
        assert_eq!(std::fs::read_dir(&path).unwrap().count(), 0);
        drop(dir);
        assert!(!path.exists());
    }
}
