//! Round s110: a line given another ledger does not keep the bank details, bills and cost centres
//! typed for the ledger before it.
//!
//! Provenance (`derived`): a cheque number is of the account it is drawn on, a bill reference is of
//! the party that owes it, and the product asks each of them for the ledger of the line
//! (<https://help.tallysolutions.com/record-payment-transactions/>, read 2026-12-06). The figures
//! are typed here: a journal of 250.00.
//!
//! Before the fix the popup's details stayed on the line, unseen: a bank line changed to an expense
//! could not be saved at all, since its transaction type can be cleared only on a bank account.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::Api;
use ledgerly_app::screens::voucher_entry::{BankText, BillDraft, Field, VoucherEntryScreen};
use ledgerly_core::{Clock, FinancialYear, Outcome};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

const BANK: &str = "Saptagiri Commercial Bank A/c";
const OTHER_BANK: &str = "Mula Valley Co-op Bank, current A/c";

fn sample() -> (tempfile::TempDir, Books) {
    let dir = tempfile::tempdir().unwrap();
    let api: Api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    match api.books().unwrap() {
        Outcome::Value(b) => (dir, b),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// A journal: Dr Bank charges 250.00, then line 2 (credit) on `second`, its amount typed.
fn journal(books: &Books, second: &str) -> VoucherEntryScreen {
    let m = &books.masters;
    let id = m
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal && t.active)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let Outcome::Value(mut s) =
        VoucherEntryScreen::open(books, id, fy, date!(2026 - 11 - 21)).unwrap()
    else {
        panic!("the journal opens")
    };
    s.set_ledger_text(0, "Bank charges");
    s.submit(m);
    s.set_amount_text(0, "250");
    s.submit(m);
    pick(&mut s, books, second);
    s
}

/// Types `name` as the ledger of line 2 and takes it.
fn pick(s: &mut VoucherEntryScreen, books: &Books, name: &str) {
    if s.focus() == Field::Amount(1) {
        s.step_back();
    }
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    s.set_ledger_text(1, name);
    s.submit(&books.masters);
    assert_eq!(s.focus(), Field::Amount(1), "{:?}", s.error_text());
}

fn cheque() -> BankText {
    BankText {
        mode: "Cheque".to_owned(),
        inst_no: "004512".to_owned(),
        inst_date: String::new(),
    }
}

#[test]
fn a_bank_line_changed_to_an_expense_saves_without_the_bank_details() {
    let (_dir, b) = sample();
    let mut s = journal(&b, BANK);
    s.draft_mut().rows[1].bank = cheque();
    pick(&mut s, &b, "Salaries");
    s.save(&b.masters);
    let sent = s
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", s.error_text()));
    assert!(sent.ledger_lines.iter().all(|l| l.rare.bank.is_none()));
}

#[test]
fn another_bank_account_does_not_take_the_first_ones_cheque_number() {
    let (_dir, b) = sample();
    let mut s = journal(&b, BANK);
    s.draft_mut().rows[1].bank = cheque();
    pick(&mut s, &b, OTHER_BANK);
    assert_eq!(s.draft().rows[1].bank, BankText::default());
    // Its own transaction type is asked: a save without one is refused, naming the account.
    s.save(&b.masters);
    assert_eq!(s.take_save_request(), None);
    assert!(
        s.error_text().unwrap_or_default().contains(OTHER_BANK),
        "{:?}",
        s.error_text()
    );
}

#[test]
fn another_party_does_not_take_the_first_ones_bills() {
    let (_dir, b) = sample();
    let mut s = journal(&b, "Vardhaman Logistics");
    let row = &mut s.draft_mut().rows[1];
    row.bills = vec![BillDraft {
        name: "VL/861".to_owned(),
        amount_text: "250".to_owned(),
    }];
    row.bills_done = true;
    pick(&mut s, &b, "Kaveri Packaging Pvt Ltd");
    let row = &s.draft().rows[1];
    assert!(row.bills.is_empty() && !row.bills_done, "{row:?}");
    s.save(&b.masters);
    assert_eq!(s.take_save_request(), None);
}

/// The same ledger typed again is the same line: what was typed for it stays.
#[test]
fn the_same_ledger_picked_again_keeps_its_details() {
    let (_dir, b) = sample();
    let mut s = journal(&b, BANK);
    s.draft_mut().rows[1].bank = cheque();
    let before = s.draft().rows[1].clone();
    pick(&mut s, &b, BANK);
    assert_eq!(s.draft().rows[1], before);
    s.save(&b.masters);
    let sent = s
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", s.error_text()));
    let bank = sent
        .ledger_lines
        .iter()
        .find_map(|l| l.rare.bank.clone())
        .unwrap();
    assert_eq!(bank.instrument_number.as_deref(), Some("004512"));
}
