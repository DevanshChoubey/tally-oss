//! S25: the tax at source a voucher gets when it is saved from the app ([`Api::apply_tax_at_source`]).
//!
//! The app applies TDS and TCS to every voucher it saves, as the product does when a voucher has a
//! TDS-applicable expense or a TCS-applicable sales ledger (help.tallysolutions.com/tally/
//! record-tds-on-expenses/ and /tcs-transactions-tally/, read 2026-11-29). A voucher with neither
//! comes back unchanged. An item invoice on such a ledger is refused when its items do not add up to
//! the ledger's line (a purchase, since round s110) and always for TCS.
//!
//! Provenance: `derived` by hand in each test from the Income-tax Act 1961 as amended
//! (incometaxindia.gov.in, read 2026-11-29): s.194C 2% for a firm over Rs 30,000 for one sum;
//! s.206C(1)(vi) 1% on scrap.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_core::{Decimal, LedgerId, Outcome, Qty, Rate, SignedAmount, StockItemId, UnitId};
use ledgerly_model::{BaseVoucherKind, InventoryLine};
use s25_tds_fixture::*;
use time::macros::date;

#[test]
fn a_journal_saved_gets_its_tds() {
    // provenance: derived — s.194C: 35,000 > 30,000; firm 2% = 700.00; party 34,300.00.
    let (_dir, mut api) = tds_file();
    let v = journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000);
    let Outcome::Value(v) = api.apply_tax_at_source(v).unwrap() else {
        panic!("unsupported")
    };
    assert_eq!(amount_on(&v, TDS_CONTRACT), Some(SignedAmount::cr(rs(700))));
    assert_eq!(amount_on(&v, BUILDER), Some(SignedAmount::cr(rs(34_300))));
    post(&mut api, v);
}

#[test]
fn a_scrap_sale_saved_gets_its_tcs() {
    // provenance: derived — s.206C(1)(vi): 1% of 1,00,000 = 1,000.00; buyer 1,01,000.00.
    let (_dir, mut api) = tds_file();
    let mut v = voucher(
        1,
        BaseVoucherKind::Sales,
        date!(2025 - 06 - 01),
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(100_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
        ],
    );
    v.party = Some(SCRAP_BUYER);
    let Outcome::Value(v) = api.apply_tax_at_source(v).unwrap() else {
        panic!("unsupported")
    };
    assert_eq!(amount_on(&v, TCS_ANY), Some(SignedAmount::cr(rs(1_000))));
    assert_eq!(
        amount_on(&v, SCRAP_BUYER),
        Some(SignedAmount::dr(rs(101_000)))
    );
    post(&mut api, v);
}

#[test]
fn a_voucher_with_no_tds_or_tcs_ledger_is_unchanged() {
    let (_dir, api) = tds_file();
    let v = journal(1, date!(2025 - 08 - 01), BANK, BUILDER, 35_000);
    assert_eq!(
        api.apply_tax_at_source(v.clone()).unwrap(),
        Outcome::Value(v)
    );
}

#[test]
fn an_item_line_on_a_tds_or_tcs_ledger_is_refused() {
    let (_dir, api) = tds_file();
    for (base, ledger, party) in [
        (BaseVoucherKind::Purchase, CONTRACT, BUILDER),
        (BaseVoucherKind::Sales, SCRAP_SALES, SCRAP_BUYER),
    ] {
        let mut v = voucher(
            1,
            base,
            date!(2025 - 06 - 01),
            vec![line(party, SignedAmount::cr(rs(40_000)))],
        );
        v.inventory_lines.push(item_line(ledger));
        let r = api.apply_tax_at_source(v).unwrap();
        assert!(matches!(r, Outcome::Unsupported(_)), "{base:?}: {r:?}");
    }
}

fn item_line(ledger: LedgerId) -> InventoryLine {
    InventoryLine {
        item: StockItemId(1),
        qty: Qty(Decimal::ONE),
        unit: UnitId(1),
        rate: Rate(Decimal::from(40_000)),
        discount_percent: None,
        amount: rs(40_000),
        ledger: Some(ledger),
        godowns: Vec::new(),
        refs: ledgerly_model::LineRefs::default(),
    }
}

// ---- Round s45 (coordinator ruling 2026-12-07): TDS on an advance ----
//
// provenance: derived. Income-tax Act 1961 s.194C(1) as it stands (wm.incometaxindia.gov.in/w/
// section-194c, read 2026-12-07): tax is deducted "at the time of credit of such sum to the account
// of the contractor or at the time of payment thereof ..., whichever is earlier". A payment to the
// contractor before any bill is credited is the earlier event, so the deduction falls on it.

fn payment_to_builder(bills: Vec<ledgerly_model::BillAllocation>) -> ledgerly_model::Voucher {
    let mut party = line(BUILDER, SignedAmount::dr(rs(50_000)));
    party.bills = bills.into();
    voucher(
        1,
        BaseVoucherKind::Payment,
        date!(2025 - 08 - 01),
        vec![party, line(BANK, SignedAmount::cr(rs(50_000)))],
    )
}

fn bill(kind: ledgerly_model::BillRefKind) -> ledgerly_model::BillAllocation {
    ledgerly_model::BillAllocation {
        kind,
        name: "B-1".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::dr(rs(50_000)),
    }
}

#[test]
fn a_payment_to_a_deductee_with_no_bill_against_it_is_refused_as_an_advance() {
    let (_dir, api) = tds_file();
    for bills in [
        Vec::new(),
        vec![bill(ledgerly_model::BillRefKind::Advance)],
        vec![bill(ledgerly_model::BillRefKind::OnAccount)],
    ] {
        match api.apply_tax_at_source(payment_to_builder(bills)).unwrap() {
            Outcome::Unsupported(u) => assert!(u.what.contains("advance"), "{u:?}"),
            Outcome::Value(v) => panic!("expected Unsupported, got {v:?}"),
        }
    }
}

#[test]
fn a_payment_that_settles_a_deductees_bill_is_unchanged() {
    // The bill's credit was the earlier event: its TDS was deducted there.
    let (_dir, api) = tds_file();
    let v = payment_to_builder(vec![bill(ledgerly_model::BillRefKind::Against)]);
    assert_eq!(
        api.apply_tax_at_source(v.clone()).unwrap(),
        Outcome::Value(v)
    );
}

// Coordinator ruling (2026-12-07, second): only the part of a payment beyond the party's credit
// balance on its date is an advance. provenance: derived — s.194C: the journal of 1.8.2025 credits
// 35,000 less 2% (700.00) = 34,300.00 to the builder, deducted at that credit.

fn on_account_payment(id: u64, rupees: i64) -> ledgerly_model::Voucher {
    let mut party = line(BUILDER, SignedAmount::dr(rs(rupees)));
    party.bills = vec![ledgerly_model::BillAllocation {
        kind: ledgerly_model::BillRefKind::OnAccount,
        name: String::new(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::dr(rs(rupees)),
    }]
    .into();
    voucher(
        id,
        BaseVoucherKind::Payment,
        date!(2025 - 08 - 10),
        vec![party, line(BANK, SignedAmount::cr(rs(rupees)))],
    )
}

#[test]
fn an_on_account_payment_within_the_partys_credit_balance_is_not_an_advance() {
    let (_dir, mut api) = tds_file();
    let bill = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, bill);
    let v = on_account_payment(2, 34_300);
    assert_eq!(
        api.apply_tax_at_source(v.clone()).unwrap(),
        Outcome::Value(v)
    );
}

#[test]
fn an_on_account_payment_beyond_the_partys_credit_balance_is_refused_as_an_advance() {
    // 34,301.00 paid against a credit balance of 34,300.00: 1.00 is paid in advance.
    let (_dir, mut api) = tds_file();
    let bill = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, bill);
    match api
        .apply_tax_at_source(on_account_payment(2, 34_301))
        .unwrap()
    {
        Outcome::Unsupported(u) => assert!(u.what.contains("advance"), "{u:?}"),
        Outcome::Value(v) => panic!("expected Unsupported, got {v:?}"),
    }
}
