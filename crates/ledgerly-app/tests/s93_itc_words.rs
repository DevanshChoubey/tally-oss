//! Round s93: the GSTR-3B rows for input credit reversed and reclaimed by a journal, and the
//! journal card's words, exist in Hindi. Not built or run when written.
//!
//! Provenance: `derived` — a word with no key in the table of words is drawn in English, and a
//! missing key is drawn as the key in brackets (`Tr::t`), so each label must come back changed
//! and without the bracket marks.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_app::i18n::Catalog;
use ledgerly_app::screens::gst::look::text_in;

const ROWS: [&str; 4] = [
    "4(B)(2) Reversed: not received, supplier unpaid or other",
    "4(A)(5) Reclaimed credit",
    "4(D)(1) Reclaimed credit",
    "journals",
];

const CARD_KEYS: [&str; 15] = [
    "voucher.itc.nature_rcm",
    "voucher.itc.nature_itc",
    "voucher.itc.kind_reversal",
    "voucher.itc.kind_reclaim",
    "voucher.itc.reason",
    "voucher.itc.reason_not_received",
    "voucher.itc.reason_supplier_unpaid",
    "voucher.itc.reason_other",
    "voucher.itc.reason_rule42_monthly",
    "voucher.itc.reason_rule42_excess",
    "voucher.itc.reason_rule42_reclaim",
    "voucher.itc.other",
    "voucher.itc.bad_amount",
    "voucher.itc.room",
    "voucher.itc.fill_help",
];

#[test]
fn the_new_gstr3b_rows_are_in_hindi() {
    let hi = Catalog::builtin().unwrap().tr("hi");
    for row in ROWS {
        let shown = text_in(row, &hi);
        assert_ne!(shown, row, "{row} stays English");
        assert!(!shown.contains('\u{27E6}'), "{shown}");
    }
}

#[test]
fn the_journal_card_words_are_in_both_languages() {
    let catalog = Catalog::builtin().unwrap();
    let (en, hi) = (catalog.tr("en"), catalog.tr("hi"));
    for key in CARD_KEYS {
        assert!(!en.t(key).contains('\u{27E6}'), "{key} missing in English");
        assert!(!hi.t(key).contains('\u{27E6}'), "{key} missing in Hindi");
        assert_ne!(en.t(key), hi.t(key), "{key} is English in Hindi");
    }
}
