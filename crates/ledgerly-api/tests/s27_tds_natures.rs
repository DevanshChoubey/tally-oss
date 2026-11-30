//! S27: the natures of payment added in S27 reach a voucher's TDS working through the API.
//!
//! Provenance: `derived` from the Acts as cited in `ledgerly-tds/src/pack.rs` (read 2026-11-30 on
//! incometaxindia.gov.in): 1961 s.194Q, 0.1 per cent of the sum exceeding fifty lakh rupees, by
//! a buyer (turnover above ten crore rupees in the preceding year).
//!
//! Seen failing: `purchase_of_goods_deducts_only_for_a_year_the_company_is_a_buyer` failed with
//! the API passing no buyer answer to the engine (every year refused) before the answer was
//! read from the TDS details.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::{DeductionStatus, TdsNature};
use ledgerly_core::Outcome;
use s25_tds_fixture::*;
use time::macros::date;

#[test]
fn purchase_of_goods_deducts_only_for_a_year_the_company_is_a_buyer() {
    // provenance: derived — 1961 s.194Q(1): one bill of 60,00,000 to a resident seller; the
    // sum exceeding fifty lakh is 10,00,000, x 0.1% = 1,000.00.
    let (_dir, mut api) = tds_file();
    assert_eq!(
        api.set_tds_ledger_role(
            PROFESSIONAL,
            Some(&TdsLedgerRole::Expense {
                nature: TdsNature::PurchaseOfGoods,
            }),
        )
        .unwrap(),
        Outcome::Value(())
    );
    let bill = journal(1, date!(2025 - 08 - 01), PROFESSIONAL, BUILDER, 6_000_000);

    // Not answered for 2025-26: refused.
    assert!(matches!(
        api.tds_working(&bill).unwrap(),
        Outcome::Unsupported(_)
    ));

    // Answered for 2024-25 only: 2025-26 is still unanswered.
    let mut details = deductor();
    details.buyer_years.insert(2024, true);
    api.set_deductor_details(TaxKind::Tds, Some(&details))
        .unwrap();
    assert!(matches!(
        api.tds_working(&bill).unwrap(),
        Outcome::Unsupported(_)
    ));

    details.buyer_years.insert(2025, true);
    api.set_deductor_details(TaxKind::Tds, Some(&details))
        .unwrap();
    let Outcome::Value(Some(w)) = api.tds_working(&bill).unwrap() else {
        panic!("expected a working")
    };
    assert_eq!(w.section, "194Q");
    assert_eq!(w.total_tax, rs(1_000));

    details.buyer_years.insert(2025, false);
    api.set_deductor_details(TaxKind::Tds, Some(&details))
        .unwrap();
    let Outcome::Value(Some(w)) = api.tds_working(&bill).unwrap() else {
        panic!("expected a working")
    };
    assert_eq!(w.status, DeductionStatus::NotRequired);
}
