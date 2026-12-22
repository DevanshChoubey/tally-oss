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

/// The least room the title and the line under it keep beside the actions.
const TITLE_MIN: f32 = 220.0;

/// The title's bold text and, after it, its number.
fn draw_title(ui: &mut Ui, title: &Title<'_>) {
    let t = tokens(ui);
    let h1 = bold_font(ui, TEXT_H1);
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
}

/// [`head`] for a [`Title`].
fn head_titled(
    ui: &mut Ui,
    title: &Title<'_>,
    sub: Option<impl FnOnce(&mut Ui)>,
    actions: impl FnOnce(&mut Ui),
) -> Rect {
    let t = tokens(ui);
    let words = |ui: &mut Ui| {
        ui.vertical(|ui| {
            draw_title(ui, title);
            if let Some(sub) = sub {
                ui.add_space(3.0);
                sub(ui);
            }
        });
    };
    // The room the actions leave is known once they have been drawn; until then the width of the
    // content decides.
    // The frame that measures them is shown as it is and the next one is laid out by them. It is not
    // drawn again at once (`request_discard`): a second pass has no events, so the screen's code
    // would run twice for one key.
    let id = ui.scope_id().with(("page-head-actions", title.text));
    let taken = ui.data(|d| d.get_temp::<f32>(id));
    let least = ui
        .painter()
        .layout_no_wrap(title.text.to_owned(), bold_font(ui, TEXT_H1), t.text)
        .size()
        .x
        .max(TITLE_MIN);
    // Keycaps in the line under the title do not wrap, so it can need more than the title does.
    let line_id = id.with("line");
    let line = ui.data(|d| d.get_temp::<f32>(line_id)).unwrap_or(0.0);
    let narrow = ui.available_width() < HEAD_WRAP_W
        || taken.is_some_and(|w| ui.available_width() - w < least.max(line));
    let measured = |ui: &mut Ui| {
        actions(ui);
        let used = ui.max_rect().right() - ui.min_rect().left();
        // Once they wrap they read narrower than they are: the width they need is the widest seen.
        if taken.is_none_or(|w| used > w + 0.5 || (!narrow && w - used > 0.5)) {
            ui.data_mut(|d| d.insert_temp(id, used));
            ui.ctx().request_repaint();
        }
    };
    // In a narrow content column the actions go on their own row under the title, so they never
    // draw over it (UX review F-18), nor squeeze it to a word or a letter a line (round s110).
    let drawn = if narrow {
        ui.vertical(|ui| {
            words(ui);
            ui.add_space(8.0);
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(width, crate::theme::INPUT_H),
                // Wider than the page, they take a second row rather than run off its left edge.
                Layout::right_to_left(Align::Center)
                    .with_main_wrap(taken.is_some_and(|w| w > width + 0.5)),
                measured,
            );
        })
    } else {
        // The actions are laid out first, from the right, so the title and its subtitle wrap in
        // the width left of them and never run under them (round s31, the audit head's tabs).
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                measured(ui);
                ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                    let room = ui.available_width();
                    words(ui);
                    let used = ui.min_rect().width();
                    if used > room + 0.5 {
                        ui.data_mut(|d| d.insert_temp(line_id, used));
                        ui.ctx().request_repaint();
                    }
                });
            });
        })
    };
    // index.html:121: `.phead` has a 16 px bottom margin, so what follows starts 16 points below.
    let gap = (HEAD_GAP - ui.spacing().item_spacing.y).max(0.0);
    ui.add_space(gap);
    drawn.response.rect
}

#[cfg(test)]
mod tests {
    use super::page_head;

    /// The top of the actions and the bottom of the head, for a page `width` wide with actions
    /// `taken` wide.
    fn drawn(width: f32, taken: f32) -> (f32, egui::Rect) {
        let ctx = egui::Context::default();
        let mut said = (0.0, egui::Rect::NOTHING);
        for _ in 0..3 {
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(width);
                let mut top = 0.0;
                let head = page_head(ui, "Bills receivable", Some("As at 20 Nov 2026"), |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(taken, 28.0), egui::Sense::hover());
                    top = rect.top();
                });
                said = (top - head.top(), head);
            });
            out.drop_without_applying_deltas();
        }
        said
    }

    // derived: 800 points less 700 of actions leave the title 100, under the 220 it keeps, so the
    // actions go on a row of their own; less 300 they leave 500, and share the title's row.
    #[test]
    fn actions_that_leave_the_title_no_room_go_under_it() {
        let (under, _) = drawn(800.0, 700.0);
        let (beside, _) = drawn(800.0, 300.0);
        assert!(under > 30.0, "{under}");
        assert!(beside < 20.0, "{beside}");
    }
}
