//! Colours, spacing and fonts shared by every widget in the kit.
//!
//! Call [`install`] once at start-up (and again when the user switches theme). Widgets read the
//! installed palette back with [`current`].

use std::sync::Arc;

use egui::{
    style::{Selection, WidgetVisuals},
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Margin,
    Shadow, Stroke, Style, TextStyle, Vec2, Visuals,
};

use crate::icons;

/// Corner radius of frames, buttons and fields.
pub const RADIUS: u8 = 6;
/// The spacing grid: every gap is a multiple of this.
pub const GRID: f32 = 4.0;
/// Height of a control row (buttons, fields, tree rows).
pub const ROW_HEIGHT: f32 = 24.0;
/// Width of thin outlines.
pub const STROKE: f32 = 1.0;
/// Size of icons drawn alone (icon buttons, tree rows).
pub const ICON_SIZE: f32 = 16.0;

/// The palette. Every widget in the kit takes its colours from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    /// Dark or light: picks egui's base visuals and the contrast direction of derived colours.
    pub dark: bool,
    /// Window background, behind everything (viewport surround, central area).
    pub page: Color32,
    /// Side and top panels.
    pub panel: Color32,
    /// Raised surfaces: popups, dialogs, toasts, cards.
    pub card: Color32,
    /// Recessed surfaces: fields, tracks, the curve canvas.
    pub sunk: Color32,
    /// Outlines and separators.
    pub edge: Color32,
    /// Body text.
    pub text: Color32,
    /// Secondary text: labels, units, hints.
    pub dim: Color32,
    /// Selection, focus and the primary action.
    pub accent: Color32,
    /// Warnings.
    pub warn: Color32,
    /// Errors.
    pub error: Color32,
    /// Success.
    pub ok: Color32,
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

impl Theme {
    /// The dark palette (the default).
    pub const fn dark() -> Self {
        Self {
            dark: true,
            page: Color32::from_rgb(0x10, 0x11, 0x14),
            panel: Color32::from_rgb(0x1A, 0x1B, 0x20),
            card: Color32::from_rgb(0x22, 0x24, 0x2A),
            sunk: Color32::from_rgb(0x18, 0x19, 0x1D),
            edge: Color32::from_rgb(0x4E, 0x52, 0x5E),
            text: Color32::from_rgb(0xF5, 0xF5, 0xF7),
            dim: Color32::from_rgb(0xB2, 0xB6, 0xC0),
            accent: Color32::from_rgb(0x5A, 0xAF, 0xFF),
            warn: Color32::from_rgb(0xF2, 0xB5, 0x44),
            error: Color32::from_rgb(0xFF, 0x6B, 0x6B),
            ok: Color32::from_rgb(0x5B, 0xD0, 0x8C),
        }
    }

    /// The light palette.
    pub const fn light() -> Self {
        Self {
            dark: false,
            page: Color32::from_rgb(0xE8, 0xEA, 0xEE),
            panel: Color32::from_rgb(0xF7, 0xF8, 0xFA),
            card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            sunk: Color32::from_rgb(0xF0, 0xF1, 0xF4),
            edge: Color32::from_rgb(0xAA, 0xAF, 0xBA),
            text: Color32::from_rgb(0x0E, 0x0F, 0x12),
            dim: Color32::from_rgb(0x46, 0x4A, 0x54),
            accent: Color32::from_rgb(0x00, 0x6E, 0xDC),
            warn: Color32::from_rgb(0xA1, 0x5C, 0x00),
            error: Color32::from_rgb(0xC4, 0x2B, 0x2B),
            ok: Color32::from_rgb(0x17, 0x80, 0x3D),
        }
    }

    /// Text and icons drawn on a solid [`Self::accent`] fill.
    pub fn on_accent(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(0x10, 0x11, 0x14)
        } else {
            Color32::WHITE
        }
    }

    /// Fill under a hovered control that has no frame of its own.
    pub fn hover(&self) -> Color32 {
        mix(self.card, self.text, if self.dark { 0.08 } else { 0.06 })
    }

    /// Fill under a pressed control.
    pub fn pressed(&self) -> Color32 {
        mix(self.card, self.text, if self.dark { 0.14 } else { 0.11 })
    }

    /// Fill under a selected row, tab or toggled button.
    pub fn selected(&self) -> Color32 {
        mix(self.card, self.accent, if self.dark { 0.22 } else { 0.14 })
    }

    /// Faint lines: curve grids, indent guides.
    pub fn faint(&self) -> Color32 {
        mix(self.sunk, self.edge, 0.45)
    }

    /// The tag colour of axis or channel `index`: X/R red, Y/G green, Z/B blue, W/A grey.
    pub fn axis(&self, index: usize) -> Color32 {
        let colours = if self.dark {
            [
                Color32::from_rgb(0xF0, 0x6A, 0x6A),
                Color32::from_rgb(0x6C, 0xCB, 0x5F),
                Color32::from_rgb(0x5A, 0xA0, 0xFF),
            ]
        } else {
            [
                Color32::from_rgb(0xCC, 0x2E, 0x2E),
                Color32::from_rgb(0x23, 0x86, 0x2B),
                Color32::from_rgb(0x1F, 0x63, 0xD0),
            ]
        };
        colours.get(index).copied().unwrap_or(self.dim)
    }

    /// The colour of a [`Kind`]: neutral is [`Self::dim`].
    pub fn kind(&self, kind: Kind) -> Color32 {
        match kind {
            Kind::Neutral => self.dim,
            Kind::Accent => self.accent,
            Kind::Warn => self.warn,
            Kind::Error => self.error,
            Kind::Ok => self.ok,
        }
    }

    /// A fill tinted towards `colour`, for pills and notices on a [`Self::card`].
    pub fn tint(&self, colour: Color32) -> Color32 {
        mix(self.card, colour, if self.dark { 0.20 } else { 0.12 })
    }
}

/// The tone of a badge, toast or notice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Plain information.
    #[default]
    Neutral,
    /// Highlighted information.
    Accent,
    /// Something needs attention.
    Warn,
    /// Something failed.
    Error,
    /// Something succeeded.
    Ok,
}

/// Blends `a` towards `b` by `t` (0 = `a`, 1 = `b`), per sRGB channel. Alpha is taken from `a`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
        a.a(),
    )
}

fn theme_id() -> Id {
    Id::unique("eff_ui::theme")
}

fn fonts_id() -> Id {
    Id::unique("eff_ui::fonts")
}

/// Makes `theme` the look of `ctx`: visuals, spacing, text sizes and fonts (with the icon font).
/// Widgets read it back with [`current`]. Cheap to call again; fonts are only set the first time.
pub fn install(ctx: &Context, theme: &Theme) {
    let egui_theme = if theme.dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(egui_theme);
    // Both of egui's style slots get this theme, so the look cannot fall back to stock egui
    // when something else (the OS, a test harness) picks the other slot.
    for slot in [egui::Theme::Dark, egui::Theme::Light] {
        let mut style = (*ctx.style_of(slot)).clone();
        apply(&mut style, theme);
        ctx.set_style_of(slot, style);
    }
    ctx.data_mut(|d| d.insert_temp(theme_id(), *theme));

    if !ctx.data(|d| d.get_temp::<bool>(fonts_id()).unwrap_or(false)) {
        let mut fonts = FontDefinitions::default();
        add_fonts(&mut fonts);
        ctx.set_fonts(fonts);
        ctx.data_mut(|d| d.insert_temp(fonts_id(), true));
    }
}

/// The installed theme, or the stock dark or light palette (following egui's visuals) when
/// [`install`] has not run. Takes a `Ui` too, through its deref to [`Context`].
pub fn current(ctx: &Context) -> Theme {
    ctx.data(|d| d.get_temp::<Theme>(theme_id()))
        .unwrap_or_else(|| {
            if ctx.global_style().visuals.dark_mode {
                Theme::dark()
            } else {
                Theme::light()
            }
        })
}

/// Adds the icon font to `fonts` and gives proportional text the monospace font's arrows.
///
/// The icon font goes second in the proportional and monospace chains (it also maps `a`-`z` to
/// blank glyphs, so it must never come before the text font) and gets its own family,
/// [`icons::family`].
pub fn add_fonts(fonts: &mut FontDefinitions) {
    fonts.font_data.insert(
        icons::FONT_NAME.to_owned(),
        Arc::new(FontData::from_static(icons::FONT_BYTES)),
    );
    let mono_first = fonts
        .families
        .get(&FontFamily::Monospace)
        .and_then(|f| f.first())
        .cloned();
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let chain = fonts.families.entry(family).or_default();
        if !chain.iter().any(|n| n == icons::FONT_NAME) {
            let at = chain.len().min(1);
            chain.insert(at, icons::FONT_NAME.to_owned());
        }
    }
    // The proportional font has no arrows (→, ↔); borrow them from the monospace font.
    if let Some(mono) = mono_first {
        let chain = fonts.families.entry(FontFamily::Proportional).or_default();
        if !chain.contains(&mono) {
            chain.push(mono);
        }
    }
    let icon_chain = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    fonts.families.insert(icons::family(), icon_chain);
}

/// Writes `theme` into `style`: visuals, spacing and text sizes. [`install`] does this for the
/// context's style; use it directly for a style of your own.
pub fn apply(style: &mut Style, theme: &Theme) {
    use FontFamily::{Monospace, Proportional};
    style.text_styles = [
        (TextStyle::Small, FontId::new(11.0, Proportional)),
        (TextStyle::Body, FontId::new(13.0, Proportional)),
        (TextStyle::Button, FontId::new(13.0, Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, Monospace)),
        (TextStyle::Heading, FontId::new(16.0, Proportional)),
    ]
    .into();

    let spacing = &mut style.spacing;
    spacing.item_spacing = Vec2::new(8.0, 4.0);
    spacing.button_padding = Vec2::new(8.0, 3.0);
    spacing.interact_size = Vec2::new(32.0, ROW_HEIGHT);
    spacing.indent = 16.0;
    spacing.icon_width = 16.0;
    spacing.icon_width_inner = 9.0;
    spacing.icon_spacing = 6.0;
    spacing.window_margin = Margin::same(12);
    spacing.menu_margin = Margin::same(4);
    spacing.combo_width = 120.0;
    spacing.text_edit_width = 160.0;
    spacing.tooltip_width = 320.0;
    spacing.menu_spacing = 4.0;
    spacing.scroll.bar_width = 8.0;

    style.visuals = visuals(theme);
}

/// egui visuals for `theme`.
pub fn visuals(theme: &Theme) -> Visuals {
    let mut v = if theme.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let radius = CornerRadius::same(RADIUS);
    let state = |fill: Color32, stroke: Color32| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(STROKE, stroke),
        corner_radius: radius,
        fg_stroke: Stroke::new(STROKE, theme.text),
        expansion: 0.0,
    };
    v.widgets.noninteractive = state(theme.card, theme.edge);
    v.widgets.inactive = state(theme.sunk, theme.edge);
    v.widgets.hovered = state(mix(theme.sunk, theme.text, 0.06), theme.accent);
    v.widgets.active = state(mix(theme.sunk, theme.text, 0.12), theme.accent);
    v.widgets.open = state(mix(theme.sunk, theme.text, 0.06), theme.accent);

    v.selection = Selection {
        bg_fill: theme.selected(),
        stroke: Stroke::new(STROKE, theme.accent),
    };
    v.weak_text_color = Some(theme.dim);
    v.override_text_color = None;
    v.hyperlink_color = theme.accent;
    v.faint_bg_color = mix(theme.panel, theme.text, 0.03);
    v.extreme_bg_color = theme.sunk;
    v.text_edit_bg_color = Some(theme.sunk);
    v.code_bg_color = theme.sunk;
    v.warn_fg_color = theme.warn;
    v.error_fg_color = theme.error;
    v.window_corner_radius = radius;
    v.menu_corner_radius = radius;
    v.window_fill = theme.card;
    v.window_stroke = Stroke::new(STROKE, theme.edge);
    v.panel_fill = theme.panel;
    let shadow = Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if theme.dark { 96 } else { 36 }),
    };
    v.window_shadow = shadow;
    v.popup_shadow = Shadow {
        offset: [0, 2],
        blur: 8,
        ..shadow
    };
    v.text_cursor.stroke = Stroke::new(1.5, theme.accent);
    v.button_frame = true;
    v.collapsing_header_frame = false;
    v.indent_has_left_vline = true;
    v.striped = false;
    v.slider_trailing_fill = true;
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast ratio of two opaque colours.
    pub(crate) fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let rgba = egui::Rgba::from(c);
            0.2126 * rgba.r() + 0.7152 * rgba.g() + 0.0722 * rgba.b()
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn palettes_match_visionary() {
        let d = Theme::dark();
        assert_eq!(d.page, Color32::from_rgb(16, 17, 20));
        assert_eq!(d.card, Color32::from_rgb(34, 36, 42));
        assert_eq!(d.accent, Color32::from_rgb(90, 175, 255));
        let l = Theme::light();
        assert_eq!(l.page, Color32::from_rgb(232, 234, 238));
        assert_eq!(l.accent, Color32::from_rgb(0, 110, 220));
    }

    #[test]
    fn text_is_readable_on_every_surface() {
        for theme in [Theme::dark(), Theme::light()] {
            for surface in [
                theme.page,
                theme.panel,
                theme.card,
                theme.sunk,
                theme.hover(),
                theme.selected(),
            ] {
                assert!(contrast(theme.text, surface) >= 7.0, "{theme:?} text");
                assert!(contrast(theme.dim, surface) >= 4.5, "{theme:?} dim");
            }
            for colour in [theme.accent, theme.warn, theme.error, theme.ok] {
                assert!(contrast(colour, theme.card) >= 3.0, "{colour:?} on card");
                assert!(
                    contrast(colour, theme.tint(colour)) >= 3.0,
                    "{colour:?} on tint"
                );
            }
            assert!(contrast(theme.on_accent(), theme.accent) >= 4.5);
            assert!(contrast(theme.accent, theme.selected()) >= 3.0);
        }
    }

    #[test]
    fn mix_blends_per_channel() {
        let a = Color32::from_rgb(0, 100, 200);
        let b = Color32::from_rgb(100, 200, 0);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 0.5), Color32::from_rgb(50, 150, 100));
        assert_eq!(mix(a, b, 7.0), b);
    }

    #[test]
    fn install_stores_the_theme_and_fonts() {
        let ctx = Context::default();
        assert_eq!(current(&ctx), Theme::dark());
        install(&ctx, &Theme::light());
        assert_eq!(current(&ctx), Theme::light());
        assert_eq!(ctx.theme(), egui::Theme::Light);
        for slot in [egui::Theme::Dark, egui::Theme::Light] {
            let style = ctx.style_of(slot);
            assert_eq!(style.visuals.panel_fill, Theme::light().panel);
            assert!(!style.visuals.dark_mode);
        }
        let style = ctx.style_of(egui::Theme::Light);
        assert_eq!(style.visuals.widgets.hovered.expansion, 0.0);
        assert_eq!(style.spacing.interact_size.y, ROW_HEIGHT);
    }

    #[test]
    fn icon_font_is_second_in_both_chains() {
        let mut fonts = FontDefinitions::default();
        add_fonts(&mut fonts);
        add_fonts(&mut fonts); // idempotent
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let chain = &fonts.families[&family];
            assert_eq!(chain[1], icons::FONT_NAME, "{family:?}: {chain:?}");
            assert_eq!(
                chain.iter().filter(|n| *n == icons::FONT_NAME).count(),
                1,
                "{chain:?}"
            );
        }
        let proportional = &fonts.families[&FontFamily::Proportional];
        assert_eq!(proportional.last().map(String::as_str), Some("Hack"));
        assert!(fonts.families.contains_key(&icons::family()));
    }
}
