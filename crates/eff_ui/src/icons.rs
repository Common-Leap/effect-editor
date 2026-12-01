//! Phosphor icons (regular weight), drawn from the font vendored in `assets/Phosphor.ttf`
//! (MIT, see `assets/Phosphor-LICENSE.txt`).
//!
//! [`crate::theme::install`] registers the font as a fallback of the proportional and monospace
//! families, so an icon constant can be mixed into any label: `format!("{} Save", icons::FLOPPY_DISK)`
//! or [`text`]. The font is also registered as its own family, [`family`], for icon-only text.
//!
//! In monospace text, [`ARROWS_OUT`] (U+E0A2) is shadowed by a powerline glyph of the bundled
//! monospace font; draw it in a proportional or [`family`] font.

use egui::{FontFamily, FontId, RichText};

/// Name under which the icon font is registered in [`egui::FontDefinitions`].
pub const FONT_NAME: &str = "phosphor";

/// The font file.
pub const FONT_BYTES: &[u8] = include_bytes!("../assets/Phosphor.ttf");

/// The font family that resolves icons first (after the text font, which has none of them).
pub fn family() -> FontFamily {
    FontFamily::Name(FONT_NAME.into())
}

/// An icon font of `size` points.
pub fn font_id(size: f32) -> FontId {
    FontId::new(size, family())
}

/// `icon` followed by `label`, separated by a space.
pub fn text(icon: &str, label: &str) -> String {
    if label.is_empty() {
        icon.to_owned()
    } else {
        format!("{icon} {label}")
    }
}

/// `icon` as rich text of `size` points in the icon family.
pub fn rich(icon: &str, size: f32) -> RichText {
    RichText::new(icon).font(font_id(size))
}

/// Open a file or folder.
pub const FOLDER_OPEN: &str = "\u{E256}";
/// A folder.
pub const FOLDER: &str = "\u{E24A}";
/// A file.
pub const FILE: &str = "\u{E230}";
/// New file.
pub const FILE_PLUS: &str = "\u{E236}";
/// Save.
pub const FLOPPY_DISK: &str = "\u{E248}";
/// Export.
pub const EXPORT: &str = "\u{EAF0}";
/// Download or import.
pub const DOWNLOAD: &str = "\u{E20A}";
/// Upload.
pub const UPLOAD: &str = "\u{E4BE}";
/// Play.
pub const PLAY: &str = "\u{E3D0}";
/// Pause.
pub const PAUSE: &str = "\u{E39E}";
/// Stop.
pub const STOP: &str = "\u{E46C}";
/// Step or skip back.
pub const SKIP_BACK: &str = "\u{E5A4}";
/// Step or skip forward.
pub const SKIP_FORWARD: &str = "\u{E5A6}";
/// Loop.
pub const REPEAT: &str = "\u{E3F6}";
/// Add.
pub const PLUS: &str = "\u{E3D4}";
/// Remove one.
pub const MINUS: &str = "\u{E32A}";
/// Delete.
pub const TRASH: &str = "\u{E4A6}";
/// Copy.
pub const COPY: &str = "\u{E1CA}";
/// Paste.
pub const CLIPBOARD: &str = "\u{E196}";
/// Undo, or reset to default.
pub const ARROW_COUNTER_CLOCKWISE: &str = "\u{E038}";
/// Redo.
pub const ARROW_CLOCKWISE: &str = "\u{E036}";
/// Search.
pub const MAGNIFYING_GLASS: &str = "\u{E30C}";
/// Close or clear.
pub const X: &str = "\u{E4F6}";
/// Done or confirmed.
pub const CHECK: &str = "\u{E182}";
/// Warning (triangle).
pub const WARNING: &str = "\u{E4E0}";
/// Error (circle).
pub const WARNING_CIRCLE: &str = "\u{E4E2}";
/// Information.
pub const INFO: &str = "\u{E2CE}";
/// Collapsed.
pub const CARET_RIGHT: &str = "\u{E13A}";
/// Expanded.
pub const CARET_DOWN: &str = "\u{E136}";
/// Up.
pub const CARET_UP: &str = "\u{E13C}";
/// Left.
pub const CARET_LEFT: &str = "\u{E138}";
/// More actions.
pub const DOTS_THREE: &str = "\u{E1FE}";
/// Visible.
pub const EYE: &str = "\u{E220}";
/// Hidden.
pub const EYE_SLASH: &str = "\u{E224}";
/// Locked.
pub const LOCK: &str = "\u{E2FA}";
/// Unlocked.
pub const LOCK_OPEN: &str = "\u{E306}";
/// Image or texture.
pub const IMAGE: &str = "\u{E2CA}";
/// Model or mesh.
pub const CUBE: &str = "\u{E1DA}";
/// Effect or particles.
pub const SPARKLE: &str = "\u{E6A2}";
/// Event or trigger.
pub const LIGHTNING: &str = "\u{E2DE}";
/// Code or shader.
pub const CODE: &str = "\u{E1BC}";
/// Curve (Phosphor `chart-line`; Phosphor's own `graph` glyph is a node graph).
pub const GRAPH: &str = "\u{E154}";
/// Line chart (same glyph as [`GRAPH`]).
pub const CHART_LINE: &str = "\u{E154}";
/// Colour.
pub const PALETTE: &str = "\u{E6C8}";
/// Settings.
pub const GEAR: &str = "\u{E270}";
/// Properties.
pub const SLIDERS: &str = "\u{E432}";
/// Layers.
pub const STACK: &str = "\u{E466}";
/// Hierarchy.
pub const TREE_STRUCTURE: &str = "\u{E67C}";
/// Camera.
pub const CAMERA: &str = "\u{E10E}";
/// Grid.
pub const GRID_FOUR: &str = "\u{E296}";
/// Centre or target.
pub const CROSSHAIR: &str = "\u{E1D6}";
/// Frame the view.
pub const ARROWS_OUT: &str = "\u{E0A2}";
/// Drag handle.
pub const DOTS_SIX_VERTICAL: &str = "\u{EAE2}";
/// Edit or rename.
pub const PENCIL: &str = "\u{E3AE}";
/// Move up.
pub const ARROW_UP: &str = "\u{E08E}";
/// Move down.
pub const ARROW_DOWN: &str = "\u{E03E}";
/// Linked.
pub const LINK: &str = "\u{E2E2}";
/// Swap.
pub const SWAP: &str = "\u{E83C}";
/// Flow or emitter path.
pub const FLOW_ARROW: &str = "\u{E6EC}";
/// Dot.
pub const CIRCLE: &str = "\u{E18A}";
/// Square.
pub const SQUARE: &str = "\u{E45E}";
/// Animation.
pub const FILM_STRIP: &str = "\u{E792}";
/// Light theme.
pub const SUN: &str = "\u{E472}";
/// Dark theme.
pub const MOON: &str = "\u{E330}";

/// Every icon constant with its name, for icon pickers and tests.
pub const ALL: &[(&str, &str)] = &[
    ("FOLDER_OPEN", FOLDER_OPEN),
    ("FOLDER", FOLDER),
    ("FILE", FILE),
    ("FILE_PLUS", FILE_PLUS),
    ("FLOPPY_DISK", FLOPPY_DISK),
    ("EXPORT", EXPORT),
    ("DOWNLOAD", DOWNLOAD),
    ("UPLOAD", UPLOAD),
    ("PLAY", PLAY),
    ("PAUSE", PAUSE),
    ("STOP", STOP),
    ("SKIP_BACK", SKIP_BACK),
    ("SKIP_FORWARD", SKIP_FORWARD),
    ("REPEAT", REPEAT),
    ("PLUS", PLUS),
    ("MINUS", MINUS),
    ("TRASH", TRASH),
    ("COPY", COPY),
    ("CLIPBOARD", CLIPBOARD),
    ("ARROW_COUNTER_CLOCKWISE", ARROW_COUNTER_CLOCKWISE),
    ("ARROW_CLOCKWISE", ARROW_CLOCKWISE),
    ("MAGNIFYING_GLASS", MAGNIFYING_GLASS),
    ("X", X),
    ("CHECK", CHECK),
    ("WARNING", WARNING),
    ("WARNING_CIRCLE", WARNING_CIRCLE),
    ("INFO", INFO),
    ("CARET_RIGHT", CARET_RIGHT),
    ("CARET_DOWN", CARET_DOWN),
    ("CARET_UP", CARET_UP),
    ("CARET_LEFT", CARET_LEFT),
    ("DOTS_THREE", DOTS_THREE),
    ("EYE", EYE),
    ("EYE_SLASH", EYE_SLASH),
    ("LOCK", LOCK),
    ("LOCK_OPEN", LOCK_OPEN),
    ("IMAGE", IMAGE),
    ("CUBE", CUBE),
    ("SPARKLE", SPARKLE),
    ("LIGHTNING", LIGHTNING),
    ("CODE", CODE),
    ("GRAPH", GRAPH),
    ("CHART_LINE", CHART_LINE),
    ("PALETTE", PALETTE),
    ("GEAR", GEAR),
    ("SLIDERS", SLIDERS),
    ("STACK", STACK),
    ("TREE_STRUCTURE", TREE_STRUCTURE),
    ("CAMERA", CAMERA),
    ("GRID_FOUR", GRID_FOUR),
    ("CROSSHAIR", CROSSHAIR),
    ("ARROWS_OUT", ARROWS_OUT),
    ("DOTS_SIX_VERTICAL", DOTS_SIX_VERTICAL),
    ("PENCIL", PENCIL),
    ("ARROW_UP", ARROW_UP),
    ("ARROW_DOWN", ARROW_DOWN),
    ("LINK", LINK),
    ("SWAP", SWAP),
    ("FLOW_ARROW", FLOW_ARROW),
    ("CIRCLE", CIRCLE),
    ("SQUARE", SQUARE),
    ("FILM_STRIP", FILM_STRIP),
    ("SUN", SUN),
    ("MOON", MOON),
];

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui::epaint::text::{FontData, FontDefinitions, Fonts, TextOptions};

    use super::*;

    fn glyph(icon: &str) -> char {
        let mut chars = icon.chars();
        let c = chars.next().expect("one char");
        assert!(chars.next().is_none(), "{icon:?} is one char");
        c
    }

    #[test]
    fn every_icon_is_in_the_font() {
        let mut defs = FontDefinitions::empty();
        defs.font_data.insert(
            FONT_NAME.to_owned(),
            Arc::new(FontData::from_static(FONT_BYTES)),
        );
        defs.families
            .insert(FontFamily::Proportional, vec![FONT_NAME.to_owned()]);
        let mut fonts = Fonts::new(TextOptions::default(), defs);
        let font = FontId::proportional(16.0);
        for (name, icon) in ALL {
            assert!(
                fonts.has_glyph(&font, glyph(icon)),
                "{name} missing from the font"
            );
        }
        // Sanity: a private-use codepoint the font lacks is reported missing.
        assert!(!fonts.has_glyph(&font, '\u{E001}'));
    }

    #[test]
    fn icons_are_private_use_and_distinct() {
        let mut seen = std::collections::HashMap::new();
        for (name, icon) in ALL {
            let c = glyph(icon);
            assert!(('\u{E000}'..='\u{F8FF}').contains(&c), "{name}");
            if let Some(other) = seen.insert(c, *name) {
                assert!(
                    matches!(
                        (other, *name),
                        ("GRAPH", "CHART_LINE") | ("CHART_LINE", "GRAPH")
                    ),
                    "{other} and {name} share {c:?}"
                );
            }
        }
        assert_eq!(GRAPH, CHART_LINE);
    }

    #[test]
    fn text_joins_icon_and_label() {
        assert_eq!(text(PLUS, "Add key"), format!("{PLUS} Add key"));
        assert_eq!(text(PLUS, ""), PLUS);
    }
}
