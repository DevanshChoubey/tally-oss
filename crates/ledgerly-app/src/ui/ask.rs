//! The question dialog (`.dialog` over `.scrim` in the mock): a heading, the words under it, and
//! the buttons that answer it. The caller reads the keys.

use egui::{Area, Frame, Id, Margin, Order, RichText, Sense, Stroke, Ui, pos2};

use crate::theme::{self, RADIUS_L, SPACE_2, SPACE_3, TEXT_BODY, TEXT_H2, border_width};
use crate::ui::button::{ButtonKind, button};
use crate::ui::{bold_font, kind, tokens};

/// The dialog's width and its distance from the window's top.
const WIDTH: f32 = 520.0;
const TOP: f32 = 72.0;

/// What was pressed in the dialog this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Answer {
    /// The button that does it.
    pub yes: bool,
    /// The button that leaves things as they are.
    pub no: bool,
}

/// A button of the dialog: its label and its key.
pub type Choice<'a> = (&'a str, &'a str);

/// Puts a dimmed background and the panel on it above every list a field has open (UX review F-07:
/// a list of ledgers was drawn over the dimming, where a click still reached it). Both are
/// `Order::Foreground` areas, drawn this frame.
pub(crate) fn over_everything(ctx: &egui::Context, scrim: Id, panel: Id) {
    ctx.move_to_top(egui::LayerId::new(Order::Foreground, scrim));
    ctx.move_to_top(egui::LayerId::new(Order::Foreground, panel));
}

/// Draws the question over the window. `yes` does what is asked, in the danger colour; `no` leaves
/// things as they are; either is left out with `None`.
pub fn ask(
    ui: &Ui,
    heading: &str,
    body: &str,
    yes: Option<Choice<'_>>,
    no: Option<Choice<'_>>,
) -> Answer {
    ask_as(ui, heading, body, yes, no, ButtonKind::Danger)
}

/// [`ask`] with the button `yes` of kind `yes_kind`, for a question whose Yes destroys nothing.
pub fn ask_as(
    ui: &Ui,
    heading: &str,
    body: &str,
    yes: Option<Choice<'_>>,
    no: Option<Choice<'_>>,
    yes_kind: ButtonKind,
) -> Answer {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let (k, t) = (kind(ui), tokens(ui));
    let mut answer = Answer::default();
    let scrim = Id::unique("ledgerly-question-scrim");
    let panel = Id::unique("ledgerly-question");
    over_everything(&ctx, scrim, panel);
    Area::new(scrim)
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::CLICK);
            ui.painter().rect_filled(rect, 0.0, theme::scrim(k));
        });
    let width = WIDTH.min(screen.width() - 2.0 * SPACE_3);
    Area::new(panel)
        .order(Order::Foreground)
        .fixed_pos(pos2(screen.center().x - width / 2.0, screen.top() + TOP))
        .show(&ctx, |ui| {
            Frame::new()
                .fill(t.surface_3)
                .stroke(Stroke::new(border_width(k), t.border_strong))
                .corner_radius(RADIUS_L)
                .shadow(theme::shadow_2(k))
                .inner_margin(Margin::symmetric(20, 18))
                .show(ui, |ui| {
                    ui.set_width(width - 40.0);
                    let heading = RichText::new(heading)
                        .font(bold_font(ui, TEXT_H2))
                        .color(t.text);
                    ui.label(heading);
                    ui.add_space(SPACE_2);
                    let body = RichText::new(body).size(TEXT_BODY).color(t.text_2);
                    ui.add(egui::Label::new(body).wrap());
                    ui.add_space(SPACE_3);
                    let layout = egui::Layout::right_to_left(egui::Align::Center);
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 28.0),
                        layout,
                        |ui| {
                            if let Some((label, key)) = yes {
                                answer.yes = button(ui, label, Some(key), yes_kind).clicked();
                            }
                            if let Some((label, key)) = no {
                                answer.no =
                                    button(ui, label, Some(key), ButtonKind::Secondary).clicked();
                            }
                        },
                    );
                });
        });
    answer
}

/// Asks whether to throw away a voucher that is not saved (Y or N, which the screen reads).
pub fn ask_discard(ui: &Ui, tr: &crate::i18n::Tr) -> Answer {
    ask(
        ui,
        &tr.t("voucher.confirm_discard"),
        &tr.t("voucher.discard_body"),
        Some((&tr.t("voucher.discard"), "Y")),
        Some((&tr.t("invoice.keep_editing"), "N")),
    )
}
