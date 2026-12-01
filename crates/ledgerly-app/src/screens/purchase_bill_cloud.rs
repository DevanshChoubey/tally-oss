//! The per-document confirmation before a bill goes to the user's cloud provider (mock
//! `ai.purchase-bill.cloud-send`), the card while the provider reads it
//! (`ai.purchase-bill.cloud-reading`) and the note after the person refused
//! (`ai.purchase-bill.cloud-declined`).
//!
//! The confirmation shows what the engine built for it ([`CloudBillConsent`]): the request
//! format, the URL and the model, the redacted text exactly as it would be sent, and the size of
//! the image. The screen chooses nothing for the person beyond the engine's default.

use egui::{Area, FontId, Frame, Key, Margin, Modifiers, Order, RichText, ScrollArea, Stroke, Ui};
use ledgerly_api::{CloudBillChoice, CloudBillConsent, CloudProvider};

use crate::i18n::{lit, t};
use crate::theme::{
    self, RADIUS_L, RADIUS_S, SPACE_3, TEXT_BODY, TEXT_H2, TEXT_META, border_width,
};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::card;
use crate::ui::icon::{Icon, icon};
use crate::ui::note::{NoteKind, note};
use crate::ui::skeleton::{form, loading};
use crate::ui::{bold_font, kind, para_text, tokens};

/// The dialog's width (mock `cloudSendDialog`, 640px).
const DIALOG_WIDTH: f32 = 640.0;
/// The dialog's distance from the top of the window.
const DIALOG_TOP: f32 = 72.0;

/// What the person answered on the confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// Nothing yet.
    None,
    /// Send the chosen thing.
    Send,
    /// Do not send.
    Decline,
}

/// The keys of the confirmation: Up and Down move between the things that can be sent, Enter
/// sends, Esc refuses. They are taken before the shell sees them.
pub(super) fn consent_keys(
    ui: &Ui,
    consent: &CloudBillConsent,
    choice: &mut Option<CloudBillChoice>,
) -> Answer {
    let (up, down, enter, esc) = ui.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::Escape),
        )
    });
    if up || down {
        let other = match choice {
            Some(CloudBillChoice::Text) => CloudBillChoice::File,
            Some(CloudBillChoice::File) | None => CloudBillChoice::Text,
        };
        if consent.can_send(other) {
            *choice = Some(other);
        }
    }
    match (esc, enter, choice) {
        (true, _, _) => Answer::Decline,
        (false, true, Some(_)) => Answer::Send,
        (false, true, None) | (false, false, _) => Answer::None,
    }
}

/// The format's name as AI and privacy shows it.
fn format_name(format: CloudProvider) -> String {
    match format {
        CloudProvider::Anthropic => t("ai.settings.cloud.format_messages"),
        CloudProvider::OpenAiCompatible => t("ai.settings.cloud.format_chat"),
    }
}

/// A size in whole kilobytes (1,024 bytes), rounded to the nearest.
fn kilobytes(bytes: usize) -> usize {
    bytes.saturating_add(512) / 1024
}

/// Draws the confirmation over the screen and returns what its buttons answered.
#[allow(clippy::float_arithmetic, reason = "placing the dialog in the window")]
pub(super) fn consent_dialog(
    ui: &Ui,
    consent: &CloudBillConsent,
    choice: &mut Option<CloudBillChoice>,
) -> Answer {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let k = kind(ui);
    let tk = tokens(ui);
    Area::new(ui.scope_id().with("cloud-bill-scrim"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(rect, 0.0, theme::scrim(k));
        });
    let width = DIALOG_WIDTH.min(screen.width() - 2.0 * SPACE_3);
    let left = screen.center().x - width / 2.0;
    let mut answer = Answer::None;
    Area::new(ui.scope_id().with("cloud-bill-dialog"))
        .order(Order::Foreground)
        .fixed_pos(egui::pos2(left, screen.top() + DIALOG_TOP))
        .show(&ctx, |ui| {
            Frame::new()
                .fill(tk.surface)
                .stroke(Stroke::new(border_width(k), tk.border_strong))
                .corner_radius(RADIUS_L)
                .shadow(theme::shadow_2(k))
                .inner_margin(Margin::symmetric(20, 18))
                .show(ui, |ui| {
                    ui.set_width(width - 40.0);
                    answer = dialog_body(ui, consent, choice);
                });
        });
    answer
}

/// The dialog's contents.
#[allow(
    clippy::too_many_lines,
    reason = "one dialog of drawing code, read top to bottom"
)]
fn dialog_body(
    ui: &mut Ui,
    consent: &CloudBillConsent,
    choice: &mut Option<CloudBillChoice>,
) -> Answer {
    let tk = tokens(ui);
    let k = kind(ui);
    let mut answer = Answer::None;
    ui.horizontal(|ui| {
        icon(ui, Icon::Cloud, tk.text);
        ui.label(
            RichText::new(lit("Send this bill to your cloud provider?"))
                .font(bold_font(ui, TEXT_H2))
                .color(tk.text),
        );
    });
    ui.add_space(8.0);
    ui.add(
        egui::Label::new(para_text(
            &format!(
                "{} {}.",
                lit("Nothing has been sent. AI is set to your own cloud provider, and each bill needs your answer: this one is"),
                consent.label
            ),
            TEXT_BODY,
            tk.text_2,
        ))
        .wrap(),
    );
    ui.add_space(10.0);
    egui::Grid::new("cloud-bill-where")
        .num_columns(2)
        .spacing([24.0, 8.0])
        .show(ui, |ui| {
            for (label, value) in [
                (lit("Format"), format_name(consent.format)),
                (lit("Sent to"), consent.endpoint.clone()),
                (lit("Model"), consent.model.clone()),
            ] {
                ui.label(RichText::new(label).size(TEXT_BODY).color(tk.text_2));
                ui.label(RichText::new(value).size(TEXT_BODY).color(tk.text));
                ui.end_row();
            }
        });
    ui.add_space(12.0);
    // The read text.
    let text_on = *choice == Some(CloudBillChoice::Text);
    let text_title = format!(
        "{} ({})",
        lit("The text read on this computer, identifiers replaced"),
        lit("default")
    );
    match &consent.text {
        Ok(text) => {
            if ui
                .radio(
                    text_on,
                    RichText::new(text_title)
                        .font(bold_font(ui, TEXT_BODY))
                        .color(tk.text),
                )
                .clicked()
            {
                *choice = Some(CloudBillChoice::Text);
            }
            let replaced = text
                .redactions
                .iter()
                .map(|(kind, placeholder)| format!("{} {} {placeholder}", kind.label(), lit("as")))
                .collect::<Vec<_>>();
            let words = if replaced.is_empty() {
                lit("No identifier was found to replace.")
            } else {
                format!(
                    "{} {}: {}. {}",
                    replaced.len(),
                    lit("identifiers replaced"),
                    replaced.join(", "),
                    lit("The originals stay here.")
                )
            };
            ui.indent("cloud-bill-text-note", |ui| {
                ui.label(RichText::new(words).size(TEXT_META).color(tk.text_3));
                ui.add_space(6.0);
                Frame::new()
                    .stroke(Stroke::new(border_width(k), tk.border))
                    .corner_radius(RADIUS_S)
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::both()
                            .id_salt("cloud-bill-message")
                            .max_height(180.0)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&text.message)
                                        .font(FontId::monospace(12.0))
                                        .color(tk.text),
                                );
                            });
                    });
            });
        }
        Err(reason) => {
            ui.add_enabled_ui(false, |ui| {
                let _ = ui.radio(
                    false,
                    RichText::new(text_title).font(bold_font(ui, TEXT_BODY)),
                );
            });
            ui.indent("cloud-bill-no-text", |ui| {
                ui.label(
                    RichText::new(format!("{} {reason}", lit("Not available:")))
                        .size(TEXT_META)
                        .color(tk.text_3),
                );
            });
        }
    }
    ui.add_space(10.0);
    // The file.
    let file_title = format!(
        "{}, {} KB",
        lit("The image itself"),
        kilobytes(consent.file_bytes)
    );
    let file_on = *choice == Some(CloudBillChoice::File);
    match &consent.file_refused {
        None => {
            if ui
                .radio(
                    file_on,
                    RichText::new(file_title)
                        .font(bold_font(ui, TEXT_BODY))
                        .color(tk.text),
                )
                .clicked()
            {
                *choice = Some(CloudBillChoice::File);
            }
            ui.indent("cloud-bill-file-note", |ui| {
                ui.label(
                    RichText::new(lit(
                        "It cannot be redacted: everything printed on it is sent.",
                    ))
                    .size(TEXT_META)
                    .color(tk.text_3),
                );
            });
        }
        Some(reason) => {
            ui.add_enabled_ui(false, |ui| {
                let _ = ui.radio(
                    false,
                    RichText::new(file_title).font(bold_font(ui, TEXT_BODY)),
                );
            });
            ui.indent("cloud-bill-no-file", |ui| {
                ui.label(
                    RichText::new(format!("{} {reason}", lit("Not available:")))
                        .size(TEXT_META)
                        .color(tk.text_3),
                );
            });
        }
    }
    ui.add_space(10.0);
    ui.add(
        egui::Label::new(para_text(
            &lit("Logged: your answer, the format, the model, the file name and its SHA-256. Every value read back needs review."),
            TEXT_META,
            tk.text_3,
        ))
        .wrap(),
    );
    ui.add_space(16.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let send = ui.add_enabled_ui(choice.is_some(), |ui| {
            button(ui, &lit("Send"), Some("Enter"), ButtonKind::Primary)
        });
        if send.inner.clicked() {
            answer = Answer::Send;
        }
        if button(ui, &lit("Do not send"), Some("Esc"), ButtonKind::Secondary).clicked() {
            answer = Answer::Decline;
        }
    });
    answer
}

/// The card while the request is with the provider (mock `ai.purchase-bill.cloud-reading`).
pub(super) fn cloud_reading_card(ui: &mut Ui, model: &str) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        let tk = tokens(ui);
        ui.horizontal(|ui| {
            icon(ui, Icon::Cloud, tk.text_2);
            ui.label(
                RichText::new(lit("Reading with your cloud provider"))
                    .font(bold_font(ui, TEXT_BODY))
                    .color(tk.text_2),
            );
            ui.label(
                RichText::new(format!("· {model}"))
                    .size(TEXT_BODY)
                    .color(tk.text_2),
            );
        });
        ui.add_space(8.0);
        form(
            ui,
            &loading(&lit(crate::screens::purchase_bill::TITLE)),
            8,
            2,
        );
        ui.add_space(10.0);
        ui.label(
            RichText::new(lit(
                "Esc cancels. An answer that arrives after that is not kept.",
            ))
            .size(TEXT_META)
            .color(tk.text_3),
        );
    });
}

/// The card behind the confirmation (mock `ai.purchase-bill.cloud-send`).
pub(super) fn waiting_card(ui: &mut Ui, file: &str) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        let tk = tokens(ui);
        ui.label(
            RichText::new(lit("Read a bill"))
                .font(bold_font(ui, TEXT_H2))
                .color(tk.text),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "{file} {}",
                lit("is waiting for your answer. Nothing has been sent.")
            ))
            .size(TEXT_BODY)
            .color(tk.text_2),
        );
    });
}

/// The note after the person refused (mock `ai.purchase-bill.cloud-declined`). Returns whether
/// "Read another" or "Type the bill instead" was pressed.
pub(super) fn declined_note(ui: &mut Ui) -> (bool, bool) {
    let mut another = false;
    let mut purchase = false;
    note(
        ui,
        NoteKind::Info,
        &format!(
            "{}\n{}",
            lit("Not sent. Nothing left this computer."),
            lit("Your answer is in the AI activity log.")
        ),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if button(
            ui,
            &lit("Read another"),
            Some("Ctrl+Alt+O"),
            ButtonKind::Primary,
        )
        .clicked()
        {
            another = true;
        }
        if button(
            ui,
            &lit("Type the bill instead"),
            Some("F9"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            purchase = true;
        }
    });
    (another, purchase)
}

#[cfg(test)]
mod tests {
    use super::kilobytes;

    #[test]
    fn sizes_round_to_the_nearest_kilobyte() {
        // provenance: derived. The capture bill is 46,219 bytes: 46,219 / 1,024 = 45.14, so 45.
        assert_eq!(kilobytes(46_219), 45);
        assert_eq!(kilobytes(511), 0);
        assert_eq!(kilobytes(512), 1);
    }
}
