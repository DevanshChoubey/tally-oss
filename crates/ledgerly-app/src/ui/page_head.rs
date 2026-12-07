//! Page head: the title, a one-line purpose under it, and the page's actions on the right
//! (`.phead` in the mock). There is no breadcrumb here; the shell draws the breadcrumbs.

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, FontId, Layout, Rect, RichText, Ui};

use super::{bold_font, para_text, tokens};
use crate::theme::{TEXT_BODY, TEXT_H1};

/// Draws the page head, then [`HEAD_GAP`] of space: `title` in the page-title size, `sub` below
/// it when given, and `actions` laid out from the right edge. Returns where the head was drawn
/// (without the gap).
///
/// Right-to-left layout adds the first widget at the far right. Call `actions` with the primary
/// action first, or the buttons come out in reverse.
pub fn page_head(
    ui: &mut Ui,
    title: &str,
    sub: Option<&str>,
    actions: impl FnOnce(&mut Ui),
) -> Rect {
    let t = tokens(ui);
    let sub = sub.map(|sub| {
        move |ui: &mut Ui| {
            ui.label(para_text(sub, TEXT_BODY, t.text_2));
        }
    });
    head(ui, title, sub, actions)
}

/// [`page_head`] with a subtitle the caller draws, for a subtitle with keycaps in it (the day
/// book's "F2 another date", index.html:1644). `sub` draws below the title, after the same gap.
pub fn page_head_with(
    ui: &mut Ui,
    title: &str,
    sub: impl FnOnce(&mut Ui),
    actions: impl FnOnce(&mut Ui),
) -> Rect {
    head(ui, title, Some(sub), actions)
}

/// [`page_head`] with a voucher number after the title in the secondary ink and a lighter weight
/// ("Sales invoice SI/0418", index.html:1282). `number` is `None` until the number is known; the
/// head then shows the title alone.
pub fn page_head_numbered(
    ui: &mut Ui,
    title: &str,
    number: Option<&str>,
    sub: Option<&str>,
    actions: impl FnOnce(&mut Ui),
) -> Rect {
    let t = tokens(ui);
    let sub = sub.map(|sub| {
        move |ui: &mut Ui| {
            ui.label(para_text(sub, TEXT_BODY, t.text_2));
        }
    });
    head_titled(
        ui,
        &Title {
            text: title,
            number,
        },
        sub,
        actions,
    )
}

/// The page head of a saved voucher opened for alteration: the bold "{type} alteration" and
/// the voucher's number after it in the lighter span, as the mock draws every alteration head
/// (`stockAltHead` and `payDoubleAlter`, index.html: `Payment alteration <span class="t2">PY/0305</span>`).
/// The breadcrumb and the key bar keep the whole "{type} alteration {number}".
#[must_use]
pub fn alteration_head(
    tr: &crate::i18n::Tr,
    type_name: &str,
    number: Option<&str>,
) -> (String, Option<String>) {
    (
        tr.tf("voucher.alter.head", &[("type", type_name)]),
        number.map(str::to_owned),
    )
}

/// The title of a page head: the bold text and an optional number after it.
struct Title<'a> {
    text: &'a str,
    number: Option<&'a str>,
}

/// The space between the page head and what follows it (index.html:121, `.phead`).
pub const HEAD_GAP: f32 = 16.0;

/// The page head with an optional subtitle drawer; returns where the head was drawn.
fn head(
    ui: &mut Ui,
    title: &str,
    sub: Option<impl FnOnce(&mut Ui)>,
    actions: impl FnOnce(&mut Ui),
) -> Rect {
    head_titled(
        ui,
        &Title {
            text: title,
            number: None,
        },
        sub,
        actions,
    )
}

/// The content width below which the actions wrap under the title: a 1024 px window less the
/// sidebar and the stage's padding.
const HEAD_WRAP_W: f32 = 760.0;

/// [`head`] for a [`Title`].
fn head_titled(
    ui: &mut Ui,
    title: &Title<'_>,
    sub: Option<impl FnOnce(&mut Ui)>,
    actions: impl FnOnce(&mut Ui),
) -> Rect {
    let t = tokens(ui);
    let h1 = bold_font(ui, TEXT_H1);
    let words = |ui: &mut Ui| {
        ui.vertical(|ui| {
            match title.number {
                None => {
                    ui.label(RichText::new(title.text).font(h1).color(t.text));
                }
                Some(number) => {
                    let mut job = LayoutJob::default();
                    job.append(
                        title.text,
                        0.0,
                        TextFormat {
                            font_id: h1,
                            color: t.text,
                            ..TextFormat::default()
                        },
                    );
                    job.append(
                        number,
                        8.0,
                        TextFormat {
                            font_id: FontId::proportional(TEXT_H1),
                            color: t.text_2,
                            ..TextFormat::default()
                        },
                    );
                    ui.label(job);
                }
            }
            if let Some(sub) = sub {
                ui.add_space(3.0);
                sub(ui);
            }
        });
    };
    // In a narrow content column the actions go on their own row under the title, so they never
    // draw over it (UX review F-18).
    let drawn = if ui.available_width() < HEAD_WRAP_W {
        ui.vertical(|ui| {
            words(ui);
            ui.add_space(8.0);
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(width, crate::theme::INPUT_H),
                Layout::right_to_left(Align::Center),
                actions,
            );
        })
    } else {
        // The actions are laid out first, from the right, so the title and its subtitle wrap in
        // the width left of them and never run under them (round s31, the audit head's tabs).
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                actions(ui);
                ui.with_layout(Layout::left_to_right(Align::Min), words);
            });
        })
    };
    // index.html:121: `.phead` has a 16 px bottom margin, so what follows starts 16 points below.
    let gap = (HEAD_GAP - ui.spacing().item_spacing.y).max(0.0);
    ui.add_space(gap);
    drawn.response.rect
}
