//! S32: the statutory payment drafts give their bank line its bank details.
//!
//! Provenance: `derived`. A payment voucher from a bank ledger records, in its Bank Allocations,
//! the Transaction Type (a cheque or an electronic transfer), the instrument number and the
//! instrument date (help.tallysolutions.com/record-payment-transactions/, read 2026-12-06). No
//! fetched page names a default transaction type, so the draft takes the one the person chose
//! and refuses a bank ledger without one. The figures repeat `s25_tds_payment` (the August
//! contract bill's TDS, 700.00).
//!
//! Seen failing (round s32): the file did not compile against the drafts that took a bare bank
//! ledger.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::{Api, Command, PaidFrom, PaymentInstrument};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::{BankAllocation, InstrumentKind, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

/// Posts the August contract bill (TDS 700.00).
fn august() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, v);
    (dir, api)
}

fn draft(api: &Api, paid_from: &PaidFrom) -> Outcome<Voucher> {
    api.stat_payment_draft(
        TaxKind::Tds,
        date!(2025 - 08 - 01),
        date!(2025 - 08 - 31),
        paid_from,
        date!(2025 - 09 - 05),
        VoucherId(3),
    )
    .unwrap()
}

fn neft() -> PaymentInstrument {
    PaymentInstrument {
        kind: InstrumentKind::Neft,
        number: Some("UTR 0042".to_owned()),
        date: Some(date!(2025 - 09 - 05)),
    }
}

#[test]
fn a_payment_from_a_bank_ledger_carries_the_chosen_transaction_type() {
    let (_dir, mut api) = august();
    let Outcome::Value(v) = draft(&api, &PaidFrom::bank(BANK, neft())) else {
        panic!("expected a draft");
    };
    let bank_line = v.ledger_lines.iter().find(|l| l.ledger == BANK).unwrap();
    let wanted = BankAllocation {
        instrument: InstrumentKind::Neft,
        instrument_number: Some("UTR 0042".to_owned()),
        instrument_date: Some(date!(2025 - 09 - 05)),
        bank_date: None,
        favouring: None,
    };
    assert_eq!(bank_line.rare.bank.as_ref(), Some(&wanted));
    // Only the bank line has bank details.
    assert!(
        v.ledger_lines
            .iter()
            .filter(|l| l.ledger != BANK)
            .all(|l| l.rare.bank.is_none())
    );
    // The posted voucher keeps them.
    assert!(matches!(
        api.execute(Command::PostVoucher(v)).unwrap(),
        Outcome::Value(_)
    ));
    let stored = &api.books().unwrap();
    let Outcome::Value(books) = stored else {
        panic!("books")
    };
    let posted = books.vouchers.get(&VoucherId(3)).unwrap();
    let line = posted
        .ledger_lines
        .iter()
        .find(|l| l.ledger == BANK)
        .unwrap();
    assert_eq!(line.rare.bank.as_ref(), Some(&wanted));
}

#[test]
fn a_payment_from_a_bank_ledger_without_a_transaction_type_is_refused() {
    let (_dir, api) = august();
    let Outcome::Unsupported(u) = draft(&api, &PaidFrom::ledger(BANK)) else {
        panic!("expected a refusal");
    };
    assert!(u.reason.contains("transaction type"), "{}", u.reason);
}

#[test]
fn a_ledger_outside_the_bank_groups_takes_no_transaction_type() {
    let (_dir, api) = august();
    let Outcome::Unsupported(u) = draft(&api, &PaidFrom::bank(BUILDER, neft())) else {
        panic!("expected a refusal");
    };
    assert!(u.reason.contains("not a bank ledger"), "{}", u.reason);
    let Outcome::Value(v) = draft(&api, &PaidFrom::ledger(BUILDER)) else {
        panic!("expected a draft");
    };
    assert!(v.ledger_lines.iter().all(|l| l.rare.bank.is_none()));
}

#[test]
fn a_cheque_keeps_its_number_and_date() {
    let (_dir, api) = august();
    let cheque = PaymentInstrument {
        kind: InstrumentKind::Cheque,
        number: Some("000117".to_owned()),
        date: Some(date!(2025 - 09 - 04)),
    };
    let Outcome::Value(v) = draft(&api, &PaidFrom::bank(BANK, cheque)) else {
        panic!("expected a draft");
    };
    let bank = v
        .ledger_lines
        .iter()
        .find(|l| l.ledger == BANK)
        .and_then(|l| l.rare.bank.as_ref())
        .unwrap();
    assert_eq!(bank.instrument, InstrumentKind::Cheque);
    assert_eq!(bank.instrument_number.as_deref(), Some("000117"));
    assert_eq!(bank.instrument_date, Some(date!(2025 - 09 - 04)));
}

/// A ledger with bank account details is a bank wherever it sits, as the TDS and payroll forms
/// list it among the banks paid from: the draft takes its transaction type rather than refusing
/// one the form asked for. Seen failing: refused as "not a bank ledger".
#[test]
fn a_ledger_with_bank_details_outside_the_bank_groups_takes_a_transaction_type() {
    let (_dir, mut api) = august();
    let mut l = ledger(
        ledgerly_core::LedgerId(41),
        "Cash credit account",
        ledgerly_model::ReservedGroup::CurrentAssets,
    );
    l.bank = Some(ledgerly_model::BankDetails {
        account_number: "000123".to_owned(),
        ifsc: "SBIN0000001".to_owned(),
        bank_name: "State Bank".to_owned(),
        branch: "Pune".to_owned(),
    });
    assert!(matches!(
        api.execute(Command::CreateLedger(l)).unwrap(),
        Outcome::Value(_)
    ));
    let Outcome::Value(v) = draft(&api, &PaidFrom::bank(ledgerly_core::LedgerId(41), neft()))
    else {
        panic!("expected a draft");
    };
    let line = v
        .ledger_lines
        .iter()
        .find(|l| l.ledger == ledgerly_core::LedgerId(41))
        .unwrap();
    assert_eq!(
        line.rare.bank.as_ref().map(|b| b.instrument),
        Some(InstrumentKind::Neft)
    );
}
