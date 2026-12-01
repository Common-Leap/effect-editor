//! Harness helpers shared by the behaviour tests.

#![allow(dead_code)]

use eff_ui::{theme, Theme};
use egui::{Event, Modifiers, PointerButton, Pos2, Vec2};
use egui_kittest::Harness;

/// A harness of `size` with the dark theme installed, running `app` over `state`.
pub fn harness<S: 'static>(
    size: Vec2,
    state: S,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    Harness::builder()
        .with_size(size)
        .with_context_setup(|ctx| theme::install(ctx, &Theme::dark()))
        .build_ui_state(app, state)
}

/// Presses the primary button at `from`, moves to `to` in steps, and releases, holding
/// `modifiers` throughout.
pub fn drag<S>(harness: &mut Harness<'_, S>, from: Pos2, to: Pos2, modifiers: Modifiers) {
    harness.event(Event::ModifiersChanged(modifiers));
    harness.event(Event::PointerMoved(from));
    harness.run();
    harness.event(Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers,
    });
    harness.run();
    for i in 1..=6 {
        let p = from + (to - from) * (i as f32 / 6.0);
        harness.event(Event::PointerMoved(p));
        harness.run();
    }
    harness.event(Event::PointerButton {
        pos: to,
        button: PointerButton::Primary,
        pressed: false,
        modifiers,
    });
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run();
}

/// Clicks the primary button at `pos`, holding `modifiers`.
pub fn click_at<S>(harness: &mut Harness<'_, S>, pos: Pos2, modifiers: Modifiers) {
    harness.event(Event::ModifiersChanged(modifiers));
    harness.event(Event::PointerMoved(pos));
    harness.run();
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        });
    }
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run();
}
