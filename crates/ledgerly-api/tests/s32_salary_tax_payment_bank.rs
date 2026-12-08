//! S32: the salary tax payment draft gives its bank line its bank details.
//!
//! Provenance: `derived`, as `s32_payment_draft_bank`: a payment from a bank ledger records the
//! Transaction Type, instrument number and instrument date in its Bank Allocations
//! (help.tallysolutions.com/record-payment-transactions/, read 2026-12-06); no fetched page names
//! a default, so the draft takes the person's choice and refuses a bank ledger without one. The
//! April tax repeats `s26_form_138` (13,867.00).
//!
//! Seen failing (round s32): the file did not compile against the draft that took a bare bank
//! ledger.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_payroll_fixture;

use ledgerly_api::{PaidFrom, PaymentInstrument};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::{BankAllocation, InstrumentKind};
use s26_payroll_fixture::*;
use time::macros::date;

#[test]
fn the_salary_tax_payment_carries_the_chosen_transaction_type() {
    let (_dir, mut api) = form_138_books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    let rtgs = PaymentInstrument {
        kind: InstrumentKind::Rtgs,
        number: Some("SBIN526157".to_owned()),
        date: Some(date!(2026 - 05 - 07)),
    };
    let Outcome::Value(v) = api
        .salary_tax_payment_draft(
            date!(2026 - 04 - 01),
            date!(2026 - 04 - 30),
            &PaidFrom::bank(BANK, rtgs),
            date!(2026 - 05 - 07),
            VoucherId(9301),
        )
        .unwrap()
    else {
        panic!("expected a draft");
    };
    let line = v.ledger_lines.iter().find(|l| l.ledger == BANK).unwrap();
    assert_eq!(line.amount.amount, rs(13_867));
    assert_eq!(
        line.rare.bank.as_ref(),
        Some(&BankAllocation {
            instrument: InstrumentKind::Rtgs,
            instrument_number: Some("SBIN526157".to_owned()),
            instrument_date: Some(date!(2026 - 05 - 07)),
            bank_date: None,
            favouring: None,
        })
    );
}

#[test]
fn the_salary_tax_payment_from_a_bank_ledger_without_a_transaction_type_is_refused() {
    let (_dir, mut api) = form_138_books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    let Outcome::Unsupported(u) = api
        .salary_tax_payment_draft(
            date!(2026 - 04 - 01),
            date!(2026 - 04 - 30),
            &PaidFrom::ledger(BANK),
            date!(2026 - 05 - 07),
            VoucherId(9301),
        )
        .unwrap()
    else {
        panic!("expected a refusal");
    };
    assert!(u.reason.contains("transaction type"), "{}", u.reason);
}
