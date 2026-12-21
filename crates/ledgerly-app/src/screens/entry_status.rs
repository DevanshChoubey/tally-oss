//! Marking a voucher Optional or Post-Dated on the entry screens (round s110).
//!
//! "To mark a voucher as Optional: Ctrl+L" and "To mark a voucher as Post-Dated: Ctrl+T"
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-21). An
//! optional voucher does not affect the books, and the same key on the opened voucher makes it
//! regular again (<https://help.tallysolutions.com/create-optional-voucher/>, read 2026-12-21). A
//! post-dated payment, receipt or contra affects the books from its date
//! (<https://help.tallysolutions.com/tally-prime/banking-utilities/post-dated-cheque-managment-tally/>,
//! read 2026-12-21).
//!
//! Ctrl+T opens a new tab here, so Post-Dated is Ctrl+Shift+T.

use egui::{InputState, Key, Modifiers};
use ledgerly_model::VoucherStatus;

use crate::i18n::Tr;
use crate::screen::KeyHint;
use crate::screens::item_invoice::consume_exact;

/// Which marks a voucher on the screen can be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Marks {
    /// Ctrl+L.
    pub(crate) optional: bool,
    /// Ctrl+Shift+T.
    pub(crate) post_dated: bool,
}

/// Takes the press of a mark's key and answers the status it asks for. A key whose mark the
/// voucher cannot have is left alone.
pub(crate) fn read(input: &mut InputState, marks: Marks) -> Option<VoucherStatus> {
    if marks.optional && consume_exact(input, Key::L, Modifiers::COMMAND) {
        return Some(VoucherStatus::Optional);
    }
    let shifted = Modifiers::COMMAND | Modifiers::SHIFT;
    if marks.post_dated && consume_exact(input, Key::T, shifted) {
        return Some(VoucherStatus::PostDated);
    }
    None
}

/// The status after the key of `mark` on a voucher that is `now`: the mark, or Regular when it
/// already has it.
#[must_use]
pub(crate) fn toggled(now: VoucherStatus, mark: VoucherStatus) -> VoucherStatus {
    if now == mark {
        VoucherStatus::Regular
    } else {
        mark
    }
}

/// The key bar's entries for the marks: each says what its key does now.
pub(crate) fn hints(tr: &Tr, now: VoucherStatus, marks: Marks) -> Vec<KeyHint> {
    let label = |mark: VoucherStatus, key: &str| {
        if now == mark {
            tr.t("entry_status.key.regular")
        } else {
            tr.t(key)
        }
    };
    let mut out = Vec::new();
    if marks.optional {
        out.push(KeyHint::new(
            "Ctrl+L",
            label(VoucherStatus::Optional, "entry_status.key.optional"),
        ));
    }
    if marks.post_dated {
        out.push(KeyHint::new(
            "Ctrl+Shift+T",
            label(VoucherStatus::PostDated, "entry_status.key.post_dated"),
        ));
    }
    out
}

/// What the voucher's mark means for the books, for the note on the sheet; `None` for a regular
/// voucher (a cancelled one never opens here).
pub(crate) fn meaning(tr: &Tr, now: VoucherStatus) -> Option<String> {
    match now {
        VoucherStatus::Optional => Some(tr.t("entry_status.note.optional")),
        VoucherStatus::PostDated => Some(tr.t("entry_status.note.post_dated")),
        VoucherStatus::Regular | VoucherStatus::Cancelled => None,
    }
}
