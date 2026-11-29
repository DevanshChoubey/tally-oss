//! S25: two vouchers made by the voucher entry screen's draft (id 0, unassigned) and posted one
//! after the other are both saved, each under its own id.
//!
//! Provenance: `derived`. The draft posts [`UNASSIGNED_VOUCHER_ID`] and the API gives id 0 the
//! next free voucher id (one more than the largest in use, `ledgerly-api` `command.rs`). The
//! sample company's largest voucher id is read from its books, so the two new ids are that plus
//! 1 and plus 2.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::Command;
use ledgerly_app::screens::voucher_entry::{
    DraftRow, EntryKind, LedgerRef, UNASSIGNED_VOUCHER_ID, VoucherDraft,
};
use ledgerly_core::{Clock, DrCr, FinancialYear, Outcome, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, ReservedLedger};
use time::OffsetDateTime;
use time::macros::date;

fn books(api: &ledgerly_api::Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn two_journals_from_the_entry_draft_are_both_saved_under_new_ids() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s25_entry_voucher_ids");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sample.ledgerly");
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 20),
        time::Time::MIDNIGHT,
    ));
    let mut api = ledgerly_sample::create(&path, clock).unwrap();
    let b = books(&api);
    let last = b.vouchers.keys().next_back().map_or(0, |k| k.0);
    let journal = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    let cash = b
        .masters
        .ledgers
        .values()
        .find(|l| l.reserved == Some(ReservedLedger::Cash))
        .unwrap()
        .id;
    let welfare = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Staff welfare")
        .unwrap()
        .id;
    let row = |ledger, side| DraftRow {
        ledger: Some(LedgerRef::Chosen(ledger)),
        ledger_text: String::new(),
        side,
        amount_text: "100".to_owned(),
        ..DraftRow::empty(side)
    };
    let mut posted = Vec::new();
    for _ in 0..2 {
        let b = books(&api);
        let mut draft = VoucherDraft::new(journal, EntryKind::Journal, "20-11-2026".to_owned());
        draft.rows = vec![row(welfare, DrCr::Dr), row(cash, DrCr::Cr)];
        let v = match draft
            .build_voucher(
                &b.masters,
                FinancialYear::april(2026).unwrap(),
                b.company.books_begin,
            )
            .unwrap()
        {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
        assert_eq!(v.id, UNASSIGNED_VOUCHER_ID);
        let id = match api.execute(Command::PostVoucher(v)).unwrap() {
            Outcome::Value(r) => r.posted.unwrap().id,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
        posted.push(id);
    }
    assert_eq!(posted, vec![VoucherId(last + 1), VoucherId(last + 2)]);
    let b = books(&api);
    assert!(b.vouchers.contains_key(&VoucherId(last + 1)));
    assert!(b.vouchers.contains_key(&VoucherId(last + 2)));
    assert!(!b.vouchers.contains_key(&VoucherId(0)));
}
