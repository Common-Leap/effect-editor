//! Modal dialogs.

use egui::{
    Align, Context, CornerRadius, Frame, Id, Key, Layout, Margin, Modal, ModalResponse, RichText,
    Stroke, Ui,
};

use super::buttons::{button, primary_button};
use crate::theme::{self, RADIUS};

/// A centred dialog, 360 wide, with a title over a dimmed backdrop. Close it by no longer calling this;
/// `should_close()` on the result reports Escape or a click on the backdrop.
pub fn modal<R>(
    ctx: &Context,
    id_salt: impl egui::AsIdSalt,
    title: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> ModalResponse<R> {
    let theme = theme::current(ctx);
    Modal::new(Id::unique(("eff_ui::modal", id_salt)))
        .backdrop_color(egui::Color32::from_black_alpha(if theme.dark {
            140
        } else {
            90
        }))
        .frame(
            Frame::new()
                .fill(theme.card)
                .stroke(Stroke::new(1.0, theme.edge))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::same(16))
                .shadow(ctx.global_style().visuals.window_shadow),
        )
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(RichText::new(title).size(16.0).color(theme.text));
            ui.add_space(12.0);
            add_contents(ui)
        })
}

/// The answer from a [`confirm`] dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    /// No answer yet; keep showing the dialog.
    Waiting,
    /// The confirm button was clicked (or Enter pressed).
    Yes,
    /// Cancelled: the cancel button, Escape, or a click outside.
    No,
}

/// A yes/no dialog: optional `add_contents` (say, what will be lost), then Cancel and a primary
/// button labelled `confirm_label` (an imperative such as "Delete emitter").
pub fn confirm(
    ctx: &Context,
    id_salt: impl egui::AsIdSalt,
    title: &str,
    confirm_label: &str,
    add_contents: impl FnOnce(&mut Ui),
) -> Confirm {
    let response = modal(ctx, id_salt, title, |ui| {
        add_contents(ui);
        ui.add_space(16.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if primary_button(ui, confirm_label).clicked() {
                return Confirm::Yes;
            }
            if button(ui, "Cancel").clicked() {
                return Confirm::No;
            }
            Confirm::Waiting
        })
        .inner
    });
    let enter = ctx.input(|i| i.key_pressed(Key::Enter)) && !ctx.egui_wants_keyboard_input();
    match response.inner {
        Confirm::Waiting if enter => Confirm::Yes,
        Confirm::Waiting if response.should_close() => Confirm::No,
        answer => answer,
    }
}
