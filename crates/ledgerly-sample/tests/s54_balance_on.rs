//! Round s54: an account's balance on a date, without a voucher (`Api::balance_on`), for the
//! "balance now" line of a payment whose line still has its cost centres open.
//!
//! Provenance: `derived` by hand in `s9_bank.rs`: Saptagiri Commercial Bank A/c holds 7,27,524.50
//! Dr on 20 Nov 2026 (opening 8,41,274.50 Dr, receipts and payments of the year to that day). The
//! cost centres sample adds three journals against Cash only, so the bank's balance is the same
//! there. A ledger's balance on a date is the trial balance's closing balance on it, as the
//! payment screen's "balance now ... after saving" line gives it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, LedgerClosing};
use ledgerly_core::{Clock, DrCr, LedgerId, Outcome, Paise, SignedAmount};
use time::OffsetDateTime;
use time::macros::date;

fn bank(api: &Api) -> LedgerId {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported")
    };
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Saptagiri Commercial Bank A/c")
        .unwrap()
        .id
}

#[test]
fn the_bank_s_balance_on_20_november_is_the_derived_figure_in_both_samples() {
    let dir = tempfile::tempdir().unwrap();
    let plain = ledgerly_sample::create(
        &dir.path().join("plain.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let costs = ledgerly_sample::cost_centres::create_with_cost_centres(
        &dir.path().join("costs.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let want = LedgerClosing::Balance(SignedAmount {
        amount: Paise::new(72_752_450),
        side: DrCr::Dr,
    });
    for api in [&plain, &costs] {
        let got = api.balance_on(bank(api), date!(2026 - 11 - 20)).unwrap();
        assert_eq!(got, Outcome::Value(want));
    }
}

#[test]
fn a_ledger_that_is_not_in_the_books_has_no_balance() {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("plain.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let got = api
        .balance_on(LedgerId(u64::MAX), date!(2026 - 11 - 20))
        .unwrap();
    assert!(matches!(got, Outcome::Unsupported(_)), "{got:?}");
}
