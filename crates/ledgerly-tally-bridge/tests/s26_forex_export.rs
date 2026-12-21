//! Round s26: the XML export lists the currency data it does not write (its rule: nothing is
//! dropped silently). The import form it writes
//! (<https://help.tallysolutions.com/import-data-from-xml-or-json/>, read 2026-11-27) is read
//! back by this program's file import, which does not read currencies yet, so a currency master,
//! the currency a ledger is kept in and a voucher's foreign amounts are each listed as left out.
//! The base amounts are still on the lines.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and index"
)]

#[path = "../../ledgerly-engine/tests/s26_fixture/mod.rs"]
mod s26_fixture;

use ledgerly_core::SignedAmount;
use ledgerly_model::LedgerCurrency;
use ledgerly_tally_bridge::file_export::export_books;
use s26_fixture::{
    BANK, T_JOURNAL, USD, USD_BANK, books_with_usd, fx, line, on_line, paise, voucher, with_voucher,
};
use time::macros::date;

#[test]
fn currency_data_the_export_cannot_write_is_listed() {
    let mut b = books_with_usd(Vec::new());
    b.masters.ledger_currencies.insert(
        USD_BANK,
        LedgerCurrency {
            ledger: USD_BANK,
            currency: USD,
            opening: None,
        },
    );
    // derived: $100 at 80 = 8,000.00.
    let mut v = voucher(
        1,
        T_JOURNAL,
        date!(2021 - 05 - 01),
        vec![
            line(USD_BANK, SignedAmount::dr(paise(800_000)), Vec::new()),
            line(BANK, SignedAmount::cr(paise(800_000)), Vec::new()),
        ],
    );
    v.rare.forex = vec![on_line(0, fx("100", "80"))].into();
    let out = export_books(&with_voucher(b, v));
    let objects: Vec<&str> = out.left_out.iter().map(|l| l.object.as_str()).collect();
    assert!(objects.contains(&"1 currency master(s)"), "{objects:?}");
    let ledger = out
        .left_out
        .iter()
        .find(|l| l.object == "ledger 'Dollar Bank'")
        .unwrap();
    assert!(ledger.reason.contains("currency"), "{}", ledger.reason);
    let voucher = out
        .left_out
        .iter()
        .find(|l| l.object.starts_with("voucher"))
        .unwrap();
    assert!(
        voucher.reason.contains("foreign currency"),
        "{}",
        voucher.reason
    );
}

/// A pulled voucher (it has a GUID) that was given dollar amounts here.
fn pulled_dollar_journal() -> ledgerly_model::Voucher {
    // derived: $100 at 80 = 8,000.00.
    let mut v = voucher(
        1,
        T_JOURNAL,
        date!(2021 - 05 - 01),
        vec![
            line(USD_BANK, SignedAmount::dr(paise(800_000)), Vec::new()),
            line(BANK, SignedAmount::cr(paise(800_000)), Vec::new()),
        ],
    );
    v.tally = Some(Box::new(ledgerly_core::TallyRef {
        guid: "g-1".to_owned(),
        alter_id: None,
    }));
    v.rare.forex = vec![on_line(0, fx("100", "80"))].into();
    v
}

#[test]
fn a_pull_again_keeps_dollar_amounts_the_export_does_not_carry() {
    let base = with_voucher(books_with_usd(Vec::new()), pulled_dollar_journal());
    let mut fresh = pulled_dollar_journal();
    fresh.rare.forex = Vec::new().into();
    let out = ledgerly_tally_bridge::repull::rebase(
        vec![ledgerly_store::Event::VoucherPosted(fresh)],
        &std::collections::BTreeSet::new(),
        &std::collections::BTreeMap::new(),
        &base,
        None,
    )
    .unwrap();
    assert_eq!(out.events, Vec::new());
}

#[test]
fn a_pull_again_that_changes_the_lines_of_a_voucher_with_dollar_amounts_is_refused() {
    let base = with_voucher(books_with_usd(Vec::new()), pulled_dollar_journal());
    let mut fresh = pulled_dollar_journal();
    fresh.rare.forex = Vec::new().into();
    fresh.ledger_lines[0].amount = SignedAmount::dr(paise(900_000));
    fresh.ledger_lines[1].amount = SignedAmount::cr(paise(900_000));
    let out = ledgerly_tally_bridge::repull::rebase(
        vec![ledgerly_store::Event::VoucherPosted(fresh)],
        &std::collections::BTreeSet::new(),
        &std::collections::BTreeMap::new(),
        &base,
        None,
    );
    assert!(out.is_err(), "{out:?}");
}

/// The journal without dollar amounts, stated to be raised on a customer (round s105). The merge
/// and the export read the stated fact alone; the engine checks the voucher type on saving.
fn stated_on_a_customer() -> ledgerly_model::Voucher {
    let mut v = pulled_dollar_journal();
    v.rare.forex = Vec::new().into();
    v.rare.customer_debit_note = true;
    v
}

// derived (round s105): the pull does not carry the fact, so the one stated here is kept and the
// voucher is unchanged.
#[test]
fn a_pull_again_keeps_that_a_note_was_raised_on_a_customer() {
    let base = with_voucher(books_with_usd(Vec::new()), stated_on_a_customer());
    let mut fresh = stated_on_a_customer();
    fresh.rare.customer_debit_note = false;
    let out = ledgerly_tally_bridge::repull::rebase(
        vec![ledgerly_store::Event::VoucherPosted(fresh)],
        &std::collections::BTreeSet::new(),
        &std::collections::BTreeMap::new(),
        &base,
        None,
    )
    .unwrap();
    assert_eq!(out.events, Vec::new());
}

// rule A9: the file has no field for the fact, so the export names it as left out.
#[test]
fn the_export_says_it_leaves_out_that_a_note_was_raised_on_a_customer() {
    let out = export_books(&with_voucher(
        books_with_usd(Vec::new()),
        stated_on_a_customer(),
    ));
    let voucher = out
        .left_out
        .iter()
        .find(|l| l.object.starts_with("voucher"))
        .unwrap();
    assert!(
        voucher.reason.contains("raised on a customer"),
        "{}",
        voucher.reason
    );
}
