//! The vouchers an import from the other app left out, on the import screen (round s111).
//!
//! The list stands above the import's own summary and is drawn as an error: the books are not
//! complete without these vouchers, so nothing on the screen may read as a finished import.

use egui::Ui;
use ledgerly_api::{ImportSummary, LeftOutVoucher};

use crate::ui::note::{NoteKind, note};

/// What the note says, one voucher to a line; `None` when nothing was left out.
pub(super) fn left_out_text(vouchers: &[LeftOutVoucher]) -> Option<String> {
    if vouchers.is_empty() {
        return None;
    }
    let mut text = crate::i18n::tf(
        "import.left_out.title",
        &[("n", &vouchers.len().to_string())],
    );
    for v in vouchers {
        for part in ["\n  ", &v.object(), ": ", &v.reason] {
            text.push_str(part);
        }
        if v.kept {
            text.push_str(". ");
            text.push_str(&crate::i18n::t("import.left_out.kept"));
        }
    }
    text.push('\n');
    text.push_str(&crate::i18n::t("import.left_out.what_to_do"));
    Some(text)
}

/// Draws the note above a preview or a finished import, when there is something to say.
pub(super) fn draw_left_out(ui: &mut Ui, vouchers: &[LeftOutVoucher]) {
    if let Some(text) = left_out_text(vouchers) {
        note(ui, NoteKind::Bad, &text);
        ui.add_space(8.0);
    }
}

/// A finished import: what was left out, then the rest of its summary.
pub(super) fn draw_summary(ui: &mut Ui, summary: &ImportSummary) {
    draw_left_out(ui, &summary.left_out);
    let kind = if summary.left_out.is_empty() {
        NoteKind::Ok
    } else {
        NoteKind::Info
    };
    note(ui, kind, &summary.rest());
}

#[cfg(test)]
mod tests {
    use ledgerly_api::LeftOutVoucher;

    use super::left_out_text;

    // derived: the note names the voucher and the reason, says the books are not complete, and that a
    // voucher held from before stays; with nothing left out there is no note.
    #[test]
    fn the_note_names_each_voucher_and_says_the_books_are_not_complete() {
        assert_eq!(left_out_text(&[]), None);
        let left = LeftOutVoucher {
            voucher_type: "Sales".to_owned(),
            number: Some("S-7".to_owned()),
            date: None,
            guid: None,
            reason: "it has no rate".to_owned(),
            kept: true,
        };
        let text = left_out_text(&[left]).unwrap_or_default();
        assert!(text.starts_with("Not complete: 1 "), "{text}");
        assert!(text.contains("Sales voucher S-7"), "{text}");
        assert!(text.contains("it has no rate"), "{text}");
        assert!(text.contains("stays as it was"), "{text}");
    }
}
