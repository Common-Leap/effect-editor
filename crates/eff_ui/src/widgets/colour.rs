//! Colour fields that accept over-bright (HDR) values.
//!
//! Values are linear, as the renderer uses them; channels may go above 1 for over-bright
//! colours. The swatch and the colour code show sRGB, and an over-bright colour is shown at its
//! hue with its brightness divided out (its *intensity*, the largest channel).

use egui::{
    ecolor::{gamma_u8_from_linear_f32, linear_f32_from_gamma_u8, Hsva, HsvaGamma},
    pos2, vec2, Color32, CornerRadius, Id, Mesh, Popup, PopupCloseBehavior, Rect, Response,
    RichText, Role, Sense, Stroke, StrokeKind, TextEdit, TextStyle, Ui, Vec2, WidgetInfo,
};

use super::fields::drag_f32;
use super::property::PropertyGrid;
use crate::theme::{self, ROW_HEIGHT};

/// `#RRGGBB` for linear `rgb`, in sRGB, each channel clamped to 0..=1.
pub fn hex_from_rgb(rgb: [f32; 3]) -> String {
    let [r, g, b] = rgb.map(|c| gamma_u8_from_linear_f32(c.clamp(0.0, 1.0)));
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// `#RRGGBBAA` for linear `rgba`; alpha is written as-is (it is not gamma-encoded).
pub fn hex_from_rgba(rgba: [f32; 4]) -> String {
    let a = (rgba[3].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("{}{a:02X}", hex_from_rgb([rgba[0], rgba[1], rgba[2]]))
}

/// Reads `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA` (the `#` is optional) as sRGB, returning
/// linear RGB and alpha (1 when not given).
pub fn parse_hex(text: &str) -> Option<[f32; 4]> {
    let hex = text.trim().trim_start_matches('#');
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let hex: String = match hex.len() {
        3 | 4 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => hex.to_owned(),
        _ => return None,
    };
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    let alpha = if hex.len() == 8 {
        f32::from(byte(6)?) / 255.0
    } else {
        1.0
    };
    Some([
        linear_f32_from_gamma_u8(byte(0)?),
        linear_f32_from_gamma_u8(byte(2)?),
        linear_f32_from_gamma_u8(byte(4)?),
        alpha,
    ])
}

/// Splits `rgb` into a colour whose largest channel is at most 1, and the intensity that
/// multiplies it back (1 unless the colour is over-bright).
pub fn split_intensity(rgb: [f32; 3]) -> ([f32; 3], f32) {
    let max = rgb.iter().copied().fold(0.0_f32, f32::max);
    if max > 1.0 {
        (rgb.map(|c| c / max), max)
    } else {
        (rgb, 1.0)
    }
}

/// The colour a swatch shows for linear `rgba`: over-bright colours at their hue.
pub fn swatch_colour(rgba: [f32; 4]) -> Color32 {
    let ([r, g, b], _) = split_intensity([rgba[0], rgba[1], rgba[2]].map(|c| c.max(0.0)));
    Color32::from(egui::Rgba::from_rgba_unmultiplied(
        r,
        g,
        b,
        rgba[3].clamp(0.0, 1.0),
    ))
}

/// A swatch with the colour code; click to edit in a popup with a picker, R G B A numbers (no
/// upper limit), an intensity multiplier and the code.
pub fn colour_rgba(ui: &mut Ui, rgba: &mut [f32; 4]) -> Response {
    let [r, g, b, a] = rgba;
    let mut rgb = [*r, *g, *b];
    let response = colour_impl(ui, &mut rgb, Some(a));
    [*r, *g, *b] = rgb;
    response
}

/// [`colour_rgba`] without alpha.
pub fn colour_rgb(ui: &mut Ui, rgb: &mut [f32; 3]) -> Response {
    colour_impl(ui, rgb, None)
}

fn colour_impl(ui: &mut Ui, rgb: &mut [f32; 3], alpha: Option<&mut f32>) -> Response {
    let theme = theme::current(ui);
    let a = alpha.as_deref().copied().unwrap_or(1.0);
    let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, ROW_HEIGHT), Sense::click());
    let popup_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    // The code is the colour the swatch shows: over-bright colours at their hue.
    let (base, _) = split_intensity(rgb.map(|c| c.max(0.0)));
    let code = if alpha.is_some() {
        hex_from_rgba([base[0], base[1], base[2], a])
    } else {
        hex_from_rgb(base)
    };
    {
        let code = code.clone();
        response.widget_info(move || {
            let mut info = WidgetInfo::new(Role::ColorWell);
            info.current_text_value = Some(code.clone());
            info
        });
    }
    if ui.is_rect_visible(rect) {
        let swatch = Rect::from_center_size(rect.center(), vec2(44.0, 20.0));
        paint_swatch(ui, swatch, [rgb[0], rgb[1], rgb[2], a], alpha.is_some());
        let stroke = if response.hovered() || popup_open {
            theme.accent
        } else {
            theme.edge
        };
        ui.painter().rect_stroke(
            swatch,
            CornerRadius::same(4),
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
    }
    let (_, intensity) = split_intensity(*rgb);
    let code_label = ui.label(RichText::new(&code).monospace().color(theme.dim));
    if intensity > 1.0 {
        ui.label(RichText::new(format!("×{intensity:.2}")).color(theme.accent))
            .on_hover_text("Intensity: the colour is over-bright by this factor");
    }
    let code_clicked = ui
        .interact(code_label.rect, code_label.id.with("open"), Sense::click())
        .clicked();
    if code_clicked {
        Popup::toggle_id(ui.ctx(), Popup::default_response_id(&response));
    }

    let edited = Popup::from_toggle_button_response(&response)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(232.0)
        .show(|ui| editor(ui, response.id, rgb, alpha))
        .is_some_and(|inner| inner.inner);
    if edited {
        response.mark_changed();
    }
    response
}

fn paint_swatch(ui: &Ui, rect: Rect, rgba: [f32; 4], with_alpha: bool) {
    let painter = ui.painter();
    let opaque = swatch_colour([rgba[0], rgba[1], rgba[2], 1.0]);
    if !with_alpha || rgba[3] >= 1.0 {
        painter.rect_filled(rect, CornerRadius::same(4), opaque);
        return;
    }
    // Left half opaque, right half over a checkerboard at the colour's alpha.
    let (left, right) = rect.split_left_right_at_fraction(0.5);
    painter.rect_filled(
        left,
        CornerRadius {
            nw: 4,
            sw: 4,
            ne: 0,
            se: 0,
        },
        opaque,
    );
    let cell = 5.0;
    let clip = painter.with_clip_rect(right.intersect(ui.clip_rect()));
    let (light, dark) = (Color32::from_gray(200), Color32::from_gray(120));
    let mut y = right.top();
    let mut row = 0;
    while y < right.bottom() {
        let mut x = right.left();
        let mut col = row;
        while x < right.right() {
            let c = Rect::from_min_size(pos2(x, y), Vec2::splat(cell));
            clip.rect_filled(c, 0.0, if col % 2 == 0 { light } else { dark });
            x += cell;
            col += 1;
        }
        y += cell;
        row += 1;
    }
    clip.rect_filled(right, 0.0, swatch_colour(rgba));
}

/// Picker state kept while the popup is open, so hue survives grey and black.
#[derive(Clone, Copy)]
struct PickerState {
    hsv: HsvaGamma,
    base: [f32; 3],
}

fn editor(ui: &mut Ui, id: Id, rgb: &mut [f32; 3], mut alpha: Option<&mut f32>) -> bool {
    let theme = theme::current(ui);
    let mut changed = false;
    let state_id = id.with("picker");
    let (base, intensity) = split_intensity(rgb.map(|c| c.max(0.0)));
    let mut state = ui
        .data(|d| d.get_temp::<PickerState>(state_id))
        .filter(|s| s.base == base)
        .unwrap_or_else(|| PickerState {
            hsv: HsvaGamma::from(Hsva::from_rgb(base)),
            base,
        });

    let width = 216.0;
    let mut hsv = state.hsv;
    if sv_square(ui, &mut hsv, vec2(width, 132.0)) | hue_bar(ui, &mut hsv, width) {
        let new_base = Hsva::from(hsv).to_rgb();
        *rgb = new_base.map(|c| c * intensity);
        state = PickerState {
            hsv,
            base: split_intensity(*rgb).0,
        };
        changed = true;
    }
    ui.data_mut(|d| d.insert_temp(state_id, state));
    ui.add_space(4.0);

    // R G B (A): linear values, no upper limit.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let n = if alpha.is_some() { 4.0 } else { 3.0 };
        let each = (width - 4.0 * (n - 1.0)) / n;
        for (index, (tag, name)) in [("R", "Red"), ("G", "Green"), ("B", "Blue")]
            .into_iter()
            .enumerate()
        {
            changed |= drag_f32(ui, &mut rgb[index])
                .range(0.0..=f32::MAX)
                .speed(0.005)
                .decimals(3)
                .tag(tag, theme.axis(index))
                .width(each)
                .name(name)
                .show()
                .changed();
        }
        if let Some(a) = alpha.as_deref_mut() {
            changed |= drag_f32(ui, a)
                .range(0.0..=1.0)
                .speed(0.005)
                .decimals(3)
                .tag("A", theme.dim)
                .width(each)
                .name("Alpha")
                .show()
                .changed();
        }
    });
    ui.add_space(2.0);

    PropertyGrid::new(id.with("grid"))
        .label_width(84.0)
        .show(ui, |grid| {
            grid.row("Intensity")
                .hover("Multiplies the colour; above 1 is over-bright")
                .show(|ui| {
                    let mut value = intensity;
                    if drag_f32(ui, &mut value)
                        .range(1.0..=1000.0)
                        .speed(0.01)
                        .decimals(2)
                        .show()
                        .changed()
                    {
                        let (base, _) = split_intensity(rgb.map(|c| c.max(0.0)));
                        *rgb = base.map(|c| c * value);
                        changed = true;
                    }
                });
            grid.row("Code")
                .hover("sRGB colour code, like #FF8800")
                .show(|ui| {
                    let a = alpha.as_deref().copied();
                    let current = match a {
                        Some(a) => hex_from_rgba([base[0], base[1], base[2], a]),
                        None => hex_from_rgb(base),
                    };
                    let text_id = id.with("code");
                    let mut text = ui
                        .data(|d| d.get_temp::<String>(text_id))
                        .unwrap_or(current);
                    let response = ui.add(
                        TextEdit::singleline(&mut text)
                            .font(TextStyle::Monospace)
                            .desired_width(ui.available_width()),
                    );
                    if response.has_focus() {
                        let parsed = response.changed().then(|| parse_hex(&text)).flatten();
                        if let Some([r, g, b, parsed_a]) = parsed {
                            *rgb = [r, g, b].map(|c| c * intensity);
                            if let Some(a) = alpha {
                                let has_alpha =
                                    matches!(text.trim().trim_start_matches('#').len(), 4 | 8);
                                if has_alpha {
                                    *a = parsed_a;
                                }
                            }
                            changed = true;
                        }
                        ui.data_mut(|d| d.insert_temp(text_id, text));
                    } else {
                        ui.data_mut(|d| d.remove::<String>(text_id));
                    }
                });
        });
    changed
}

fn sv_square(ui: &mut Ui, hsv: &mut HsvaGamma, size: Vec2) -> bool {
    let theme = theme::current(ui);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let (s, v) = (hsv.s, hsv.v);
    response.widget_info(|| WidgetInfo::slider(true, f64::from(s), "Saturation and brightness"));
    let mut changed = false;
    if let Some(pos) = response.interact_pointer_pos() {
        hsv.s = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        hsv.v = (1.0 - (pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        changed = (hsv.s, hsv.v) != (s, v);
    }
    if ui.is_rect_visible(rect) {
        let n = 16;
        let mut mesh = Mesh::default();
        for yi in 0..=n {
            for xi in 0..=n {
                let fx = xi as f32 / n as f32;
                let fy = yi as f32 / n as f32;
                let colour: Color32 = HsvaGamma {
                    h: hsv.h,
                    s: fx,
                    v: 1.0 - fy,
                    a: 1.0,
                }
                .into();
                mesh.colored_vertex(
                    pos2(
                        rect.left() + fx * rect.width(),
                        rect.top() + fy * rect.height(),
                    ),
                    colour,
                );
                if xi < n && yi < n {
                    let i = (yi * (n + 1) + xi) as u32;
                    let row = (n + 1) as u32;
                    mesh.add_triangle(i, i + 1, i + row);
                    mesh.add_triangle(i + 1, i + row + 1, i + row);
                }
            }
        }
        ui.painter().add(mesh);
        ui.painter()
            .rect_stroke(rect, 0.0, Stroke::new(1.0, theme.edge), StrokeKind::Outside);
        let marker = pos2(
            rect.left() + hsv.s * rect.width(),
            rect.top() + (1.0 - hsv.v) * rect.height(),
        );
        let ring = if hsv.v > 0.6 && hsv.s < 0.5 {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        ui.painter()
            .circle_stroke(marker, 5.0, Stroke::new(1.5, ring));
    }
    changed
}

fn hue_bar(ui: &mut Ui, hsv: &mut HsvaGamma, width: f32) -> bool {
    let theme = theme::current(ui);
    ui.add_space(4.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 14.0), Sense::click_and_drag());
    let h = hsv.h;
    response.widget_info(|| WidgetInfo::slider(true, f64::from(h), "Hue"));
    let mut changed = false;
    if let Some(pos) = response.interact_pointer_pos() {
        hsv.h = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        changed = hsv.h != h;
    }
    if ui.is_rect_visible(rect) {
        let n = 36;
        let mut mesh = Mesh::default();
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let colour: Color32 = HsvaGamma {
                h: t,
                s: 1.0,
                v: 1.0,
                a: 1.0,
            }
            .into();
            let x = rect.left() + t * rect.width();
            mesh.colored_vertex(pos2(x, rect.top()), colour);
            mesh.colored_vertex(pos2(x, rect.bottom()), colour);
            if i < n {
                let k = (2 * i) as u32;
                mesh.add_triangle(k, k + 1, k + 2);
                mesh.add_triangle(k + 1, k + 3, k + 2);
            }
        }
        ui.painter().add(mesh);
        ui.painter()
            .rect_stroke(rect, 0.0, Stroke::new(1.0, theme.edge), StrokeKind::Outside);
        let x = rect.left() + hsv.h * rect.width();
        let marker =
            Rect::from_center_size(pos2(x, rect.center().y), vec2(4.0, rect.height() + 4.0));
        ui.painter().rect(
            marker,
            CornerRadius::same(2),
            Color32::WHITE,
            Stroke::new(1.0, Color32::BLACK),
            StrokeKind::Outside,
        );
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        for code in ["#FF8800", "#000000", "#FFFFFF", "#1E90FF"] {
            let [r, g, b, a] = parse_hex(code).unwrap();
            assert_eq!(a, 1.0);
            assert_eq!(hex_from_rgb([r, g, b]), code);
        }
        let rgba = parse_hex("#11223380").unwrap();
        assert_eq!(hex_from_rgba(rgba), "#11223380");
    }

    #[test]
    fn hex_accepts_short_forms_and_rejects_junk() {
        assert_eq!(parse_hex("f80"), parse_hex("#FF8800"));
        assert_eq!(parse_hex("#f808"), parse_hex("#FF880088"));
        assert_eq!(parse_hex("  #ff8800 "), parse_hex("#FF8800"));
        for junk in ["", "#", "#12", "#12345", "#GG0000", "#1234567", "#+12345"] {
            assert_eq!(parse_hex(junk), None, "{junk:?}");
        }
    }

    #[test]
    fn hex_is_srgb_of_linear_values() {
        // Linear 0.5 is sRGB 188 (0xBC).
        assert_eq!(hex_from_rgb([0.5, 0.0, 1.0]), "#BC00FF");
        // Over-bright channels clamp.
        assert_eq!(hex_from_rgb([4.0, -1.0, 1.0]), "#FF00FF");
    }

    #[test]
    fn intensity_splits_over_bright_colours() {
        assert_eq!(split_intensity([0.2, 0.5, 1.0]), ([0.2, 0.5, 1.0], 1.0));
        let (base, intensity) = split_intensity([0.5, 1.0, 2.0]);
        assert_eq!(intensity, 2.0);
        assert_eq!(base, [0.25, 0.5, 1.0]);
        assert_eq!(split_intensity([0.0; 3]), ([0.0; 3], 1.0));
    }

    #[test]
    fn swatch_shows_hue_of_over_bright_colours() {
        assert_eq!(
            swatch_colour([2.0, 0.0, 0.0, 1.0]),
            swatch_colour([1.0, 0.0, 0.0, 1.0])
        );
    }
}
