//! A playback bar: step, play/pause, loop, and a frame scrubber.

use egui::{
    pos2, vec2, Align, Align2, CornerRadius, Layout, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, TextStyle, Ui, WidgetInfo,
};

use super::buttons::{icon_button, toggle_button};
use crate::icons;
use crate::theme::{self, RADIUS};

/// Height of the scrubber track.
const TRACK_HEIGHT: f32 = 28.0;

/// Frames between ticks and between labelled ticks for a track `width` points wide showing
/// `length` frames: ticks at least 6 points apart, labels at least 48.
pub fn tick_steps(length: f32, width: f32) -> (u32, u32) {
    let px_per_frame = width / length.max(1.0);
    let steps = [
        1u32, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10_000,
    ];
    let minor = steps
        .iter()
        .copied()
        .find(|s| *s as f32 * px_per_frame >= 6.0)
        .unwrap_or(10_000);
    let major = steps
        .iter()
        .copied()
        .find(|s| *s % minor == 0 && *s as f32 * px_per_frame >= 48.0)
        .unwrap_or(minor * 10);
    (minor, major)
}

/// Moves `frame` on by `frames` while `playing`. At the end it wraps to 0 when `looping`, else
/// stops on the last frame and clears `playing`.
pub fn advance_frame(frame: &mut f32, length: f32, playing: &mut bool, looping: bool, frames: f32) {
    if !*playing || length <= 0.0 {
        return;
    }
    *frame += frames;
    if *frame > length {
        if looping {
            *frame %= length;
        } else {
            *frame = length;
            *playing = false;
        }
    }
}

/// The previous whole frame (a fractional frame goes to its own start).
fn step_back(frame: f32) -> f32 {
    let floor = frame.floor();
    if frame > floor {
        floor
    } else {
        (floor - 1.0).max(0.0)
    }
}

/// The scrubber's response is `changed()` when the frame moved by a step or a scrub. Scrubbing
/// pauses playback. Frames run from 0 to `length`.
pub fn timeline(
    ui: &mut Ui,
    frame: &mut f32,
    length: f32,
    playing: &mut bool,
    looping: &mut bool,
) -> Response {
    let theme = theme::current(ui);
    let length = length.max(1.0);
    let before = *frame;
    let width = ui.available_width();
    let response = ui
        .allocate_ui_with_layout(
            vec2(width, 32.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if icon_button(ui, icons::SKIP_BACK, "Previous frame").clicked() {
                    *frame = step_back(*frame);
                }
                let (icon, hover) = if *playing {
                    (icons::PAUSE, "Pause")
                } else {
                    (icons::PLAY, "Play")
                };
                if icon_button(ui, icon, hover).clicked() {
                    *playing = !*playing;
                    if *playing && *frame >= length && !*looping {
                        *frame = 0.0;
                    }
                }
                if icon_button(ui, icons::SKIP_FORWARD, "Next frame").clicked() {
                    *frame = (frame.floor() + 1.0).min(length);
                }
                toggle_button(ui, looping, icons::REPEAT, "Loop");
                ui.add_space(6.0);

                let readout = format!("{:.0} / {:.0}", frame.floor(), length);
                let readout_width = ui
                    .painter()
                    .layout_no_wrap(
                        format!("{0:.0} / {0:.0}", length),
                        TextStyle::Monospace.resolve(ui.style()),
                        theme.text,
                    )
                    .size()
                    .x
                    + 8.0;
                let track_width = (ui.available_width() - readout_width - 8.0).max(40.0);
                let (track, mut scrub) = ui
                    .allocate_exact_size(vec2(track_width, TRACK_HEIGHT), Sense::click_and_drag());
                let value = *frame;
                scrub.widget_info(|| WidgetInfo::slider(true, f64::from(value), "Frame"));
                if scrub.drag_started() || scrub.clicked() {
                    *playing = false;
                }
                if let Some(pos) = scrub.interact_pointer_pos() {
                    let inner = track_inner(track);
                    let t = ((pos.x - inner.left()) / inner.width()).clamp(0.0, 1.0);
                    let new = (t * length).round();
                    if new != *frame {
                        *frame = new;
                    }
                }
                paint_track(
                    ui,
                    track,
                    *frame,
                    length,
                    scrub.hovered() || scrub.dragged(),
                );
                ui.add_space(6.0);
                ui.label(RichText::new(readout).monospace().color(theme.dim));
                if *frame != before {
                    scrub.mark_changed();
                }
                scrub
            },
        )
        .inner;
    response
}

/// The part of the track frames map onto: inset so the end ticks clear the rounded corners.
fn track_inner(track: Rect) -> Rect {
    track.shrink2(vec2(8.0, 0.0))
}

fn paint_track(ui: &Ui, track: Rect, frame: f32, length: f32, hot: bool) {
    let theme = theme::current(ui);
    let painter = ui.painter();
    painter.rect(
        track,
        CornerRadius::same(RADIUS),
        theme.sunk,
        Stroke::new(1.0, if hot { theme.accent } else { theme.edge }),
        StrokeKind::Inside,
    );
    let inner = track_inner(track);
    let x_of = |f: f32| inner.left() + f / length * inner.width();
    let played = Rect::from_min_max(
        pos2(track.left() + 1.0, track.top() + 1.0),
        pos2(x_of(frame), track.bottom() - 1.0),
    );
    painter.rect_filled(
        played,
        CornerRadius {
            nw: RADIUS - 1,
            sw: RADIUS - 1,
            ne: 0,
            se: 0,
        },
        theme.tint(theme.accent),
    );

    let (minor, major) = tick_steps(length, inner.width());
    let font = TextStyle::Small.resolve(ui.style());
    let mut f = 0u32;
    while f as f32 <= length {
        let x = painter.round_to_pixel_center(x_of(f as f32));
        let is_major = f.is_multiple_of(major);
        let top = if is_major {
            track.bottom() - 9.0
        } else {
            track.bottom() - 5.0
        };
        painter.vline(
            x,
            top..=track.bottom() - 2.0,
            Stroke::new(1.0, if is_major { theme.dim } else { theme.edge }),
        );
        if is_major {
            painter.text(
                pos2(x, track.top() + 3.0),
                Align2::CENTER_TOP,
                f.to_string(),
                font.clone(),
                theme.dim,
            );
        }
        f += minor;
    }

    let x = x_of(frame);
    painter.vline(
        x,
        (track.top() + 1.0)..=(track.bottom() - 1.0),
        Stroke::new(2.0, theme.accent),
    );
    let head = Rect::from_center_size(pos2(x, track.top() + 2.0), vec2(8.0, 6.0));
    painter.rect_filled(head, CornerRadius::same(2), theme.accent);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_keep_their_distance() {
        assert_eq!(tick_steps(60.0, 600.0), (1, 5));
        assert_eq!(tick_steps(600.0, 600.0), (10, 50));
        let (minor, major) = tick_steps(37.0, 120.0);
        assert!(minor as f32 * 120.0 / 37.0 >= 6.0);
        assert!(major as f32 * 120.0 / 37.0 >= 48.0);
        assert_eq!(major % minor, 0);
    }

    #[test]
    fn playback_wraps_or_stops() {
        let (mut frame, mut playing) = (58.0, true);
        advance_frame(&mut frame, 60.0, &mut playing, true, 3.0);
        assert_eq!((frame, playing), (1.0, true));
        let (mut frame, mut playing) = (58.0, true);
        advance_frame(&mut frame, 60.0, &mut playing, false, 3.0);
        assert_eq!((frame, playing), (60.0, false));
        let (mut frame, mut playing) = (10.0, false);
        advance_frame(&mut frame, 60.0, &mut playing, false, 3.0);
        assert_eq!(frame, 10.0);
    }

    #[test]
    fn stepping_back_lands_on_whole_frames() {
        assert_eq!(step_back(12.0), 11.0);
        assert_eq!(step_back(12.4), 12.0);
        assert_eq!(step_back(0.0), 0.0);
    }
}
