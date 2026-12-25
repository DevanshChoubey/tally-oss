//! Round s111: the GST in an advance payment is typed on the Alt+J card, kept with the payment and
//! shown again when it is altered.
//!
//! provenance: derived. The text kept is the JSON of `ledgerly_api::tds::voucher::AdvanceTds` with
//! the GST beside it in paise: 7,627.12 is 762712. The payment is the one of
//! `s98_advance_tds_entry.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::Api;
use ledgerly_api::tds::rules::TdsNature;
use ledgerly_api::tds::voucher::ADVANCE_TDS_KEY;
use ledgerly_app::screens::voucher_entry::{DraftRow, LedgerRef, RefDraft, VoucherEntryScreen};
use ledgerly_core::{Clock, DrCr, FinancialYear, Outcome};
use ledgerly_model::{BaseVoucherKind, Books, Voucher};
use time::OffsetDateTime;
use time::macros::date;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn company(dir: &tempfile::TempDir) -> Api {
    ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
}

/// A payment screen of 21 Nov 2026 with 50,000.00 to the party, on an Advance reference ADV-1.
fn payment(books: &Books) -> VoucherEntryScreen {
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id;
    let mut s = VoucherEntryScreen::open(books, type_id, fy(), date!(2026 - 11 - 21))
        .unwrap()
        .value()
        .unwrap();
    let named = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name.starts_with(name))
            .unwrap()
    };
    let (bank, party) = (named("Saptagiri"), named("Shree Ganesh"));
    let mut party_row = DraftRow::empty(DrCr::Dr);
    party_row.ledger = Some(LedgerRef::Chosen(party.id));
    party_row.ledger_text.clone_from(&party.name);
    "50000".clone_into(&mut party_row.amount_text);
    party_row.refs = vec![RefDraft {
        kind_text: "Advance".to_owned(),
        name: "ADV-1".to_owned(),
        amount_text: "50000".to_owned(),
        due_text: String::new(),
    }];
    party_row.bills_done = true;
    let mut bank_row = DraftRow::empty(DrCr::Cr);
    bank_row.ledger = Some(LedgerRef::Chosen(bank.id));
    bank_row.ledger_text.clone_from(&bank.name);
    "50000".clone_into(&mut bank_row.amount_text);
    "NEFT".clone_into(&mut s.draft_mut().mode_text);
    s.draft_mut().rows = vec![bank_row, party_row];
    s.draft_mut().double_entry = false;
    s
}

/// What saving the screen hands to the engine.
fn saved(s: &mut VoucherEntryScreen, books: &Books) -> Voucher {
    s.save(&books.masters);
    s.take_save_request()
        .unwrap_or_else(|| panic!("not saved: {:?}", s.error_text()))
}

fn kept(v: &Voucher) -> Option<&str> {
    v.rare.extra.get(ADVANCE_TDS_KEY).map(String::as_str)
}

#[test]
fn the_gst_typed_is_kept_with_the_payment() {
    let dir = tempfile::tempdir().unwrap();
    let books = books_of(&company(&dir));
    let with = |gst: &str, includes: bool| {
        let mut s = payment(&books);
        s.set_advance_tds_nature(TdsNature::Contractor);
        s.set_advance_tds_includes_gst(includes);
        s.set_advance_tds_gst(gst);
        kept(&saved(&mut s, &books)).map(str::to_owned)
    };
    assert_eq!(
        with("7,627.12", true).as_deref(),
        Some(r#"{"nature":"contractor","includes_gst":true,"gst":762712}"#)
    );
    // No figure, or one that cannot be read, is not kept: the engine then refuses the payment.
    for text in ["", "0", "18%"] {
        assert_eq!(
            with(text, true).as_deref(),
            Some(r#"{"nature":"contractor","includes_gst":true}"#),
            "{text}"
        );
    }
    // An amount without GST has none, whatever was typed before.
    assert_eq!(
        with("7,627.12", false).as_deref(),
        Some(r#"{"nature":"contractor","includes_gst":false}"#)
    );
}
