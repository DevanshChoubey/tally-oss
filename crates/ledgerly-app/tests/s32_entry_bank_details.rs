//! Round s32: the voucher entry screen asks the bank details of every line on a bank account
//! (mock states `payment.bank-instrument`, `payment.bank-no-mode`, `contra.bank-details`).
//!
//! Provenance (`derived`): the product's Bank Allocations screen asks, for a line on a bank
//! ledger, the Transaction Type with the Inst No. and Inst Date
//! (<https://help.tallysolutions.com/record-payment-transactions/>, read 2026-12-06). No fetched
//! page names a default transaction type, so a bank line with none is refused with the reason,
//! never given one. An Inst No. or Inst date left blank stays blank: none is assumed. The
//! product asks Retain or Remove on an altered reconciled voucher when the line's amount or
//! instrument number changes (<https://help.tallysolutions.com/bank-status-during-voucher-entry/>,
//! read 2026-12-06).
//!
//! The sample's figures (assets/godavari.toml): PY/0318 pays Kaveri 50,000.00 from Saptagiri
//! Commercial Bank A/c by cheque 004512; RC/0208 is reconciled with the bank on 2 May 2026.
//!
//! Seen failing: the draft had no Inst No., Inst date or per-line bank details, and the screen no
//! fields for them (compile error); a blank Mode on a bank account saved (the refusal tests).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::Api;
use ledgerly_app::screens::voucher_entry::{BankText, Field, VoucherEntryScreen};
use ledgerly_core::{Clock, DrCr, FinancialYear, LedgerId, Outcome, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, InstrumentKind, Voucher};
use time::OffsetDateTime;
use time::macros::date;

const BANK: &str = "Saptagiri Commercial Bank A/c";

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn sample() -> (tempfile::TempDir, Books) {
    let dir = tempfile::tempdir().unwrap();
    let api: Api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    (dir, books)
}

fn open(books: &Books, base: BaseVoucherKind) -> VoucherEntryScreen {
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base && t.active)
        .unwrap()
        .id;
    match VoucherEntryScreen::open(books, id, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn ledger(books: &Books, name: &str) -> LedgerId {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id
}

fn id_of(books: &Books, number: &str) -> VoucherId {
    books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some(number))
        .unwrap()
        .id
}

fn bank_of(v: &Voucher, ledger: LedgerId) -> ledgerly_model::BankAllocation {
    v.ledger_lines
        .iter()
        .find(|l| l.ledger == ledger)
        .and_then(|l| l.rare.bank.as_ref())
        .cloned()
        .unwrap_or_else(|| panic!("no bank details on the line: {v:?}"))
}

/// Mock `payment.bank-instrument`: the account is a bank, so Enter on it goes to the Mode, then
/// the Inst No. and the Inst date, then the first particulars line; the saved bank line carries
/// all three.
#[test]
fn a_payment_from_a_bank_asks_and_saves_the_transaction_type_inst_no_and_inst_date() {
    let (_dir, b) = sample();
    let m = &b.masters;
    let mut s = open(&b, BaseVoucherKind::Payment);
    s.set_ledger_text(0, "saptagiri");
    s.submit(m);
    assert_eq!(s.focus(), Field::Mode);
    "che".clone_into(&mut s.draft_mut().mode_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::InstNo);
    "004513".clone_into(&mut s.draft_mut().inst_no_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::InstDate);
    "21-11-2026".clone_into(&mut s.draft_mut().inst_date_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    // Shift+Enter walks back through the same fields.
    s.step_back();
    assert_eq!(s.focus(), Field::InstDate);
    s.step_back();
    assert_eq!(s.focus(), Field::InstNo);
    s.step_back();
    assert_eq!(s.focus(), Field::Mode);
    s.submit(m);
    s.submit(m);
    s.submit(m);
    s.set_ledger_text(1, "rent");
    s.submit(m);
    s.set_amount_text(1, "6500");
    s.submit(m);
    s.save(m);
    let sent = s
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", s.error_text()));
    let bank = bank_of(&sent, ledger(&b, BANK));
    assert_eq!(bank.instrument, InstrumentKind::Cheque);
    assert_eq!(bank.instrument_number.as_deref(), Some("004513"));
    assert_eq!(bank.instrument_date, Some(date!(2026 - 11 - 21)));
    assert_eq!(bank.bank_date, None);
}

/// A blank Inst No. and Inst date stay blank: no number and no date is assumed.
#[test]
fn a_blank_inst_no_and_inst_date_save_as_none() {
    let (_dir, b) = sample();
    let m = &b.masters;
    let mut s = open(&b, BaseVoucherKind::Payment);
    s.set_ledger_text(0, "saptagiri");
    s.submit(m);
    "neft".clone_into(&mut s.draft_mut().mode_text);
    s.submit(m);
    s.submit(m);
    s.submit(m);
    s.set_ledger_text(1, "rent");
    s.submit(m);
    s.set_amount_text(1, "6500");
    s.submit(m);
    s.save(m);
    let sent = s
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", s.error_text()));
    let bank = bank_of(&sent, ledger(&b, BANK));
    assert_eq!(bank.instrument, InstrumentKind::Neft);
    assert_eq!(bank.instrument_number, None);
    assert_eq!(bank.instrument_date, None);
}

/// An Inst date that does not read as a date is refused on the field, and the keyboard stays.
#[test]
fn an_inst_date_that_is_not_a_date_is_refused_on_the_field() {
    let (_dir, b) = sample();
    let m = &b.masters;
    let mut s = open(&b, BaseVoucherKind::Payment);
    s.set_ledger_text(0, "saptagiri");
    s.submit(m);
    "cheque".clone_into(&mut s.draft_mut().mode_text);
    s.submit(m);
    s.submit(m);
    "31-02-2026".clone_into(&mut s.draft_mut().inst_date_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::InstDate);
    assert!(s.error_text().is_some());
}

/// Mock `payment.bank-no-mode`: Enter on a blank Mode of a bank account is refused with the bank
/// named, and so is a save that reaches it another way (Ctrl+A).
#[test]
fn a_blank_mode_on_a_bank_account_is_refused_with_the_reason() {
    let (_dir, b) = sample();
    let m = &b.masters;
    let want = format!(
        "{BANK} is a bank account: give its transaction type in Mode (Cheque, NEFT, RTGS, IMPS, UPI, Card or Other)."
    );
    let mut s = open(&b, BaseVoucherKind::Payment);
    s.set_ledger_text(0, "saptagiri");
    s.submit(m);
    assert_eq!(s.focus(), Field::Mode);
    s.submit(m);
    assert_eq!(s.focus(), Field::Mode);
    assert_eq!(s.error_text(), Some(want.as_str()));
    // Ctrl+A with the lines filled and the Mode still blank.
    s.set_ledger_text(1, "rent");
    "6500".clone_into(&mut s.draft_mut().rows[1].amount_text);
    let rent = ledger(&b, "Rent");
    s.draft_mut().rows[1].ledger = Some(ledgerly_app::screens::voucher_entry::LedgerRef::Chosen(
        rent,
    ));
    s.save(m);
    assert_eq!(s.take_save_request(), None);
    assert_eq!(s.error_text(), Some(want.as_str()));
}

/// Mock `contra.bank-details`: Enter on the amount of a contra line on a bank opens its bank
/// details (transaction type, Inst No., Inst date); Enter on the Inst date closes them and the
/// voucher goes on. The saved bank line carries them.
#[test]
fn a_contra_line_on_a_bank_asks_its_bank_details_after_the_amount() {
    let (_dir, b) = sample();
    let m = &b.masters;
    let mut s = open(&b, BaseVoucherKind::Contra);
    s.set_ledger_text(0, "cash");
    s.submit(m);
    s.set_amount_text(0, "5000");
    s.submit(m);
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    s.set_ledger_text(1, "saptagiri");
    s.submit(m);
    s.submit(m);
    assert_eq!(s.focus(), Field::BankMode(1), "{:?}", s.error_text());
    "oth".clone_into(&mut s.draft_mut().rows[1].bank.mode);
    s.submit(m);
    assert_eq!(s.focus(), Field::BankInstNo(1));
    assert_eq!(s.draft().rows[1].bank.mode, "Other");
    "ATM 4471".clone_into(&mut s.draft_mut().rows[1].bank.inst_no);
    s.submit(m);
    assert_eq!(s.focus(), Field::BankInstDate(1));
    s.submit(m);
    assert_eq!(s.focus(), Field::Narration, "{:?}", s.error_text());
    s.save(m);
    let sent = s
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", s.error_text()));
    let bank = bank_of(&sent, ledger(&b, BANK));
    assert_eq!(bank.instrument, InstrumentKind::Other);
    assert_eq!(bank.instrument_number.as_deref(), Some("ATM 4471"));
    assert_eq!(bank.instrument_date, None);
    // The cash line has none: cash is not a bank account.
    let cash = sent
        .ledger_lines
        .iter()
        .find(|l| l.amount.side == DrCr::Dr)
        .unwrap();
    assert!(cash.rare.bank.is_none());
}

/// Enter on a blank transaction type in the bank details is refused with the bank named, and a
/// journal saved with a bank line and no transaction type is refused the same way.
#[test]
fn a_journal_bank_line_with_no_transaction_type_is_refused() {
    let (_dir, b) = sample();
    let m = &b.masters;
    let want = format!(
        "{BANK} is a bank account: give its transaction type in Mode (Cheque, NEFT, RTGS, IMPS, UPI, Card or Other)."
    );
    let mut s = open(&b, BaseVoucherKind::Journal);
    s.set_ledger_text(0, "bank charges");
    s.submit(m);
    s.set_amount_text(0, "250");
    s.submit(m);
    s.set_ledger_text(1, "saptagiri");
    s.submit(m);
    s.submit(m);
    assert_eq!(s.focus(), Field::BankMode(1), "{:?}", s.error_text());
    s.submit(m);
    assert_eq!(s.focus(), Field::BankMode(1));
    assert_eq!(s.error_text(), Some(want.as_str()));
    s.save(m);
    assert_eq!(s.take_save_request(), None);
    assert_eq!(s.error_text(), Some(want.as_str()));
    // With the type given it saves.
    s.draft_mut().rows[1].bank = BankText {
        mode: "Other".to_owned(),
        inst_no: String::new(),
        inst_date: String::new(),
    };
    s.save(m);
    let sent = s
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", s.error_text()));
    assert_eq!(
        bank_of(&sent, ledger(&b, BANK)).instrument,
        InstrumentKind::Other
    );
}

/// PY/0318 opened for alteration shows its cheque number in the Inst No.; saved untouched it is
/// the stored voucher exactly.
#[test]
fn an_alteration_shows_the_stored_inst_no_and_keeps_it() {
    let (_dir, b) = sample();
    let id = id_of(&b, "PY/0318");
    let Ok(Outcome::Value(mut s)) = VoucherEntryScreen::alter(&b, id, fy()) else {
        panic!("opens")
    };
    assert_eq!(s.draft().mode_text, "Cheque");
    assert_eq!(s.draft().inst_no_text, "004512");
    s.save(&b.masters);
    assert_eq!(s.asking_reconciled(), None);
    assert_eq!(s.take_save_request().as_ref(), b.vouchers.get(&id));
}

/// RC/0208 is reconciled (2 May 2026): a new Inst No. on its bank line changes the instrument
/// number, so the save asks Retain or Remove; an untouched save does not ask.
#[test]
fn a_new_inst_no_on_a_reconciled_line_asks_retain_or_remove() {
    let (_dir, b) = sample();
    let id = id_of(&b, "RC/0208");
    let Ok(Outcome::Value(mut s)) = VoucherEntryScreen::alter(&b, id, fy()) else {
        panic!("opens")
    };
    "UTR 0208".clone_into(&mut s.draft_mut().inst_no_text);
    s.save(&b.masters);
    assert_eq!(s.asking_reconciled(), Some(date!(2026 - 05 - 02)));
    assert_eq!(s.take_save_request(), None);
}
