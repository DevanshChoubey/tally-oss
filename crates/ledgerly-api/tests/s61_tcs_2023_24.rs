//! Round s61: a 2023-24 sale or receipt through the API takes the 2023-24 TCS rule and the
//! party's and company's answers for 2023-24, never those for another year.
//!
//! provenance: derived from s.206C(1)(vi), s.206C(1H) and s.206CCA as they stood in 2023
//! (wm.incometaxindia.gov.in/w/section-206c-33 and section-206cca-2, read 2026-12-08; cited in
//! `ledgerly-tds/tests/s61_tcs_fy_2023_24.rs`): scrap 1% of the amount payable; 0.1% of the
//! consideration received above Rs 50 lakh in the year; from a specified person the higher of
//! twice the rate and 5%.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::masters::ReceiptCollection;
use ledgerly_core::{Outcome, SignedAmount};
use ledgerly_model::{BaseVoucherKind, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

fn file(seller_2023: Option<bool>) -> (tempfile::TempDir, Api) {
    let mut company = company();
    company.books_begin = date!(2023 - 04 - 01);
    let mut details = deductor();
    if let Some(s) = seller_2023 {
        details.seller_years.insert(2023, s);
    }
    details.seller_years.insert(2024, true);
    tds_file_with(&company, &details)
}

fn scrap_sale(id: u64) -> Voucher {
    let mut v = voucher(
        id,
        BaseVoucherKind::Sales,
        date!(2023 - 08 - 01),
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(100_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
        ],
    );
    v.party = Some(SCRAP_BUYER);
    v
}

fn receipt(id: u64, on: time::Date, rupees: i64) -> Voucher {
    voucher(
        id,
        BaseVoucherKind::Receipt,
        on,
        vec![
            line(BANK, SignedAmount::dr(rs(rupees))),
            line(SCRAP_BUYER, SignedAmount::cr(rs(rupees))),
        ],
    )
}

fn tcs(api: &Api, v: Voucher) -> Outcome<Voucher> {
    api.apply_tcs(v).unwrap()
}

#[test]
fn a_2023_24_scrap_sale_takes_the_2023_24_rate_and_answer() {
    let (_dir, mut api) = file(None);
    // Answered for 2024-25 only: refused, never read for 2023-24.
    api.set_tcs_non_filer(SCRAP_BUYER, 2024, Some(false))
        .unwrap();
    assert!(tcs(&api, scrap_sale(1)).is_unsupported());
    // Answered for 2023-24: 1,00,000 x 1% = 1,000.00.
    api.set_tcs_non_filer(SCRAP_BUYER, 2023, Some(false))
        .unwrap();
    match tcs(&api, scrap_sale(1)) {
        Outcome::Value(v) => {
            assert_eq!(amount_on(&v, TCS_ANY), Some(SignedAmount::cr(rs(1_000))));
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    // A specified person in 2023-24: higher of 2% and 5%; 5,000.00.
    api.set_tcs_non_filer(SCRAP_BUYER, 2023, Some(true))
        .unwrap();
    match tcs(&api, scrap_sale(1)) {
        Outcome::Value(v) => {
            assert_eq!(amount_on(&v, TCS_ANY), Some(SignedAmount::cr(rs(5_000))));
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_2023_24_receipt_reads_the_2023_24_seller_answer() {
    // The company answered it was a seller for 2024-25 only: a 2023-24 receipt is refused.
    let (_dir, mut api) = file(None);
    api.set_tcs_receipt_collection(SCRAP_BUYER, ReceiptCollection::Collect)
        .unwrap();
    api.set_tcs_non_filer(SCRAP_BUYER, 2023, Some(false))
        .unwrap();
    assert!(
        tcs(&api, receipt(1, date!(2023 - 06 - 03), 6_000_000)).is_unsupported(),
        "a 2023-24 receipt must not read the 2024-25 seller answer"
    );
}

#[test]
fn a_2023_24_receipt_collects_on_the_part_above_fifty_lakh() {
    let (_dir, mut api) = file(Some(true));
    api.set_tcs_receipt_collection(SCRAP_BUYER, ReceiptCollection::Collect)
        .unwrap();
    api.set_tcs_non_filer(SCRAP_BUYER, 2023, Some(false))
        .unwrap();
    // 40,00,000 in June: within the limit.
    let first = match tcs(&api, receipt(1, date!(2023 - 06 - 03), 4_000_000)) {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(amount_on(&first, TCS_ANY), None);
    post(&mut api, first);
    // 25,00,000 in July: 15,00,000 above the limit x 0.1% = 1,500.00.
    match tcs(&api, receipt(2, date!(2023 - 07 - 03), 2_500_000)) {
        Outcome::Value(v) => {
            assert_eq!(amount_on(&v, TCS_ANY), Some(SignedAmount::cr(rs(1_500))));
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}
