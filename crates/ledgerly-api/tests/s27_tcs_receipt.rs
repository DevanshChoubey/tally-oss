//! S27: TCS at receipt on the sale of goods (1961 s.206C(1H)) through the API.
//!
//! Provenance: `derived` from the Income-tax Act 1961 s.206C(1H) as cited in
//! `ledgerly-tds/src/pack.rs` (incometaxindia.gov.in/income-tax-act, read 2026-11-30): 0.1 per
//! cent of the consideration received above Rs 50 lakh in the year; nothing from 1-4-2025. The
//! receipt takes the TCS duty ledger among its particulars, so the bank receives the amount and
//! the tax (help.tallysolutions.com/tally/tcs-on-advance-receipts/ and the Tally.ERP 9 "TCS
//! Changes in Budget 2020" receipt, read 2026-11-30). Form 27EQ collection code R, "Collection
//! at source on sale of goods" (file format version 6.9, Annexure 2, read 2026-11-30).
//!
//! Seen failing: each test failed before the receipt path existed (`Api::apply_tcs` left a
//! receipt unchanged), except two that passed against that: `receipts_from_1_april_2025_are_left_alone`
//! was checked by moving the engine's omission date to 2025-04-11 (it failed), and
//! `the_answer_is_set_only_on_a_buyer_and_kept_by_a_new_buyer_type`, whose setter was written
//! before the test, was checked by making `Api::set_tcs_receipt_collection` store
//! `NotApplicable` (it failed, with five others).
//!
//! s.206CCA (incometaxindia.gov.in/income-tax-act as amended by the Finance Act 2024 (No. 2),
//! read 2026-12-01): from a specified person, the higher of twice the rate or five per cent; the
//! row takes remark I, "collection is at a higher rate in view of section 206CCA" (27EQ v6.9
//! Annexure 6, to FY 2024-25). The s.206CCA tests failed against a `set_tcs_non_filer` that
//! stored nothing and an API that passed `non_filer: Some(false)` to the engine.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{
    ReceiptCollection, StatementContact, TcsLedgerRole, TcsRoleChoice,
};
use ledgerly_api::tds::rules::{DeducteeType, TcsNature, TcsStatus};
use ledgerly_api::tds::statement::StatementOptions;
use ledgerly_api::tds::voucher::stored_tcs_working;
use ledgerly_core::{Clock, Outcome, Pan, SignedAmount, StateCode, VoucherId};
use ledgerly_model::{Address, BaseVoucherKind, Voucher};
use s25_tds_fixture::*;
use time::macros::{date, datetime};

/// The fixture with TCS details answering that the company is a seller in 2024-25, and Metal
/// Recyclers' receipts collecting TCS on the sale of goods.
fn seller_file(collection: ReceiptCollection) -> (tempfile::TempDir, Api) {
    let mut details = deductor();
    details.seller_years.insert(2024, true);
    *details.statement = StatementContact {
        branch: "Pune works".to_owned(),
        email: "accounts@fictional.example".to_owned(),
        phone_country: "91".to_owned(),
        phone: "2027120000".to_owned(),
        responsible_pan: "ABCPK1234D".to_owned(),
        responsible_address: vec!["7 Lake View".to_owned()],
        responsible_state: Some(StateCode::new(27).unwrap()),
        responsible_pin: "411001".to_owned(),
        responsible_email: "asha@fictional.example".to_owned(),
        responsible_country: String::new(),
        responsible_phone_country: "91".to_owned(),
        responsible_mobile: "9800000001".to_owned(),
    };
    let mut company = company();
    company.books_begin = date!(2024 - 04 - 01);
    company.pan = Some(Pan::parse("AABCF1234E").unwrap());
    company.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    let (dir, mut api) = tds_file_with(&company, &details);
    assert_eq!(
        api.set_tcs_receipt_collection(SCRAP_BUYER, collection)
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.set_tcs_non_filer(SCRAP_BUYER, 2024, Some(false))
            .unwrap(),
        Outcome::Value(())
    );
    (dir, api)
}

/// A receipt: Dr State Bank, Cr Metal Recyclers, `rupees` each.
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

fn tcs_applied(api: &Api, v: Voucher) -> Voucher {
    match api.apply_tcs(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("TCS unsupported: {u:?}"),
    }
}

#[test]
fn the_receipt_crossing_rs_50_lakh_collects_on_the_excess() {
    // provenance: derived — 40,00,000 received in June, within the limit; 25,00,000 in July
    // takes the year to 65,00,000: 15,00,000 above the limit x 0.1% = 1,500.00. The bank takes
    // 25,01,500.00.
    let (_dir, mut api) = seller_file(ReceiptCollection::Collect);
    let first = tcs_applied(&api, receipt(1, date!(2024 - 06 - 03), 4_000_000));
    assert_eq!(amount_on(&first, TCS_ANY), None);
    let w = stored_tcs_working(&first).unwrap().unwrap();
    assert_eq!(w.status, TcsStatus::BelowThreshold);
    post(&mut api, first);
    let second = tcs_applied(&api, receipt(2, date!(2024 - 07 - 01), 2_500_000));
    assert_eq!(
        amount_on(&second, TCS_ANY),
        Some(SignedAmount::cr(rs(1_500)))
    );
    assert_eq!(
        amount_on(&second, BANK),
        Some(SignedAmount::dr(rs(2_501_500)))
    );
    assert_eq!(
        amount_on(&second, SCRAP_BUYER),
        Some(SignedAmount::cr(rs(2_500_000)))
    );
    let w = stored_tcs_working(&second).unwrap().unwrap();
    assert_eq!(
        (w.nature, w.section.as_str(), w.taxed),
        (TcsNature::SaleOfGoods, "206C(1H)", Some(rs(1_500_000)))
    );
    // Applying again gives the same voucher.
    assert_eq!(tcs_applied(&api, second.clone()), second);
}

#[test]
fn receipts_from_1_april_2025_are_left_alone() {
    // provenance: derived — the third proviso to s.206C(1H) (Act 7 of 2025).
    let (_dir, api) = seller_file(ReceiptCollection::Collect);
    let v = receipt(1, date!(2025 - 04 - 10), 6_000_000);
    let after = tcs_applied(&api, v.clone());
    assert_eq!(after, v);
}

#[test]
fn an_unanswered_seller_year_is_refused() {
    let (_dir, mut api) = seller_file(ReceiptCollection::Collect);
    let mut details = api.deductor_details(TaxKind::Tcs).unwrap().unwrap();
    details.seller_years.clear();
    assert_eq!(
        api.set_deductor_details(TaxKind::Tcs, Some(&details))
            .unwrap(),
        Outcome::Value(())
    );
    assert!(matches!(
        api.apply_tcs(receipt(1, date!(2024 - 06 - 03), 6_000_000))
            .unwrap(),
        Outcome::Unsupported(_)
    ));
}

#[test]
fn a_buyer_who_deducts_tds_is_not_collected_from() {
    // provenance: derived — the second proviso to s.206C(1H).
    let (_dir, api) = seller_file(ReceiptCollection::BuyerDeductsTds);
    let v = tcs_applied(&api, receipt(1, date!(2024 - 06 - 03), 6_000_000));
    assert_eq!(amount_on(&v, TCS_ANY), None);
    assert_eq!(
        stored_tcs_working(&v).unwrap().unwrap().status,
        TcsStatus::BuyerDeductedTds
    );
}

#[test]
fn a_sale_of_206c_1_goods_to_a_buyer_collected_from_at_receipt_is_refused_until_april_2025() {
    // provenance: derived — s.206C(1H) excludes goods of s.206C(1); a receipt cannot tell which
    // goods it pays for. From 1-4-2025 the scrap sale collects 1% as before (1,000.00 on
    // 1,00,000).
    let (_dir, api) = seller_file(ReceiptCollection::Collect);
    let sale = |on| {
        let mut v = voucher(
            1,
            BaseVoucherKind::Sales,
            on,
            vec![
                line(SCRAP_BUYER, SignedAmount::dr(rs(100_000))),
                line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
            ],
        );
        v.party = Some(SCRAP_BUYER);
        v
    };
    assert!(matches!(
        api.apply_tcs(sale(date!(2025 - 03 - 31))).unwrap(),
        Outcome::Unsupported(_)
    ));
    let v = tcs_applied(&api, sale(date!(2025 - 04 - 01)));
    assert_eq!(amount_on(&v, TCS_ANY), Some(SignedAmount::cr(rs(1_000))));
}

#[test]
fn the_answer_is_set_only_on_a_buyer_and_kept_by_a_new_buyer_type() {
    let (_dir, mut api) = seller_file(ReceiptCollection::Collect);
    assert!(matches!(
        api.set_tcs_receipt_collection(SCRAP_SALES, ReceiptCollection::Collect)
            .unwrap(),
        Outcome::Unsupported(_)
    ));
    assert_eq!(
        api.alter_tcs_ledger_role(SCRAP_BUYER, TcsRoleChoice::Buyer(DeducteeType::Firm))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.tcs_ledger_roles().unwrap().get(&SCRAP_BUYER),
        Some(&TcsLedgerRole::Buyer {
            buyer: DeducteeType::Firm,
            manufacturing_declaration: false,
            certificates: Vec::new(),
            sale_of_goods: ReceiptCollection::Collect,
            non_filer_years: BTreeMap::from([(2024, false)]),
        })
    );
}

/// Q2 of 2024-25: the July receipt's row takes the tax 1500.00, the amount received
/// 2500000.00, the rate 0.1000 and collection code R (27EQ v6.9 DD fields 14, 22, 26 and 33).
#[test]
fn the_receipts_row_takes_collection_code_r() {
    let (_dir, mut api) = seller_file(ReceiptCollection::Collect);
    let v = tcs_applied(&api, receipt(1, date!(2024 - 06 - 03), 4_000_000));
    post(&mut api, v);
    let v = tcs_applied(&api, receipt(2, date!(2024 - 07 - 01), 2_500_000));
    post(&mut api, v);
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tcs,
            date!(2024 - 07 - 01),
            date!(2024 - 07 - 31),
            &by_neft(BANK),
            date!(2024 - 08 - 05),
            VoucherId(3),
        )
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(3), "0510308", "00456", date!(2024 - 08 - 05))
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2024-10-15 10:00 UTC)));
    let options = StatementOptions {
        sequence: 1,
        earlier_regular: false,
        previous_token: None,
        address_changed: false,
        responsible_address_changed: false,
        collectees_confirmed: true,
        opted_out: BTreeSet::new(),
        ..StatementOptions::default()
    };
    let f = match api.statement_file(TaxKind::Tcs, 2024, 2, &options).unwrap() {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(f.form, "Form 27EQ");
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    let dd: Vec<&str> = lines[3].split('^').collect();
    assert_eq!(
        (dd[13], dd[21], dd[25], dd[32]),
        ("1500.00", "2500000.00", "0.1000", "R")
    );
}

#[test]
fn a_hand_entered_tcs_line_on_a_receipt_from_1_april_2025_is_kept() {
    // Nothing applies from 1-4-2025, so a TCS line the user entered (for another provision) is
    // left as entered, with the bank's debit.
    let (_dir, api) = seller_file(ReceiptCollection::Collect);
    let v = voucher(
        1,
        BaseVoucherKind::Receipt,
        date!(2025 - 04 - 10),
        vec![
            line(BANK, SignedAmount::dr(rs(6_006_000))),
            line(SCRAP_BUYER, SignedAmount::cr(rs(6_000_000))),
            line(TCS_ANY, SignedAmount::cr(rs(6_000))),
        ],
    );
    assert_eq!(tcs_applied(&api, v.clone()), v);
}

#[test]
fn receipts_on_one_day_count_in_the_order_they_were_entered() {
    // provenance: derived — two receipts of 30,00,000 on 3 June: the first is within Rs 50
    // lakh; the second takes the year to 60,00,000 and collects on 10,00,000 x 0.1% = 1,000.00.
    // Applying the first again leaves it as it was; a third on the same day, not yet entered
    // (id 0), counts both: 5,00,000 x 0.1% = 500.00.
    let (_dir, mut api) = seller_file(ReceiptCollection::Collect);
    let first = tcs_applied(&api, receipt(1, date!(2024 - 06 - 03), 3_000_000));
    post(&mut api, first.clone());
    let second = tcs_applied(&api, receipt(2, date!(2024 - 06 - 03), 3_000_000));
    assert_eq!(
        amount_on(&second, TCS_ANY),
        Some(SignedAmount::cr(rs(1_000)))
    );
    post(&mut api, second);
    assert_eq!(tcs_applied(&api, first.clone()), first);
    let third = tcs_applied(&api, receipt(0, date!(2024 - 06 - 03), 500_000));
    assert_eq!(amount_on(&third, TCS_ANY), Some(SignedAmount::cr(rs(500))));
}

/// The statement row of Metal Recyclers' July receipt (DD fields), after a June receipt of
/// 40,00,000 and a July one of 25,00,000, with the challan paid in August.
fn july_row(api: &mut Api) -> Vec<String> {
    let v = tcs_applied(api, receipt(1, date!(2024 - 06 - 03), 4_000_000));
    post(api, v);
    let v = tcs_applied(api, receipt(2, date!(2024 - 07 - 01), 2_500_000));
    post(api, v);
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tcs,
            date!(2024 - 07 - 01),
            date!(2024 - 07 - 31),
            &by_neft(BANK),
            date!(2024 - 08 - 05),
            VoucherId(3),
        )
        .unwrap()
    else {
        panic!()
    };
    post(api, payment);
    api.set_challan(VoucherId(3), "0510308", "00456", date!(2024 - 08 - 05))
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2024-10-15 10:00 UTC)));
    let options = StatementOptions {
        sequence: 1,
        earlier_regular: false,
        previous_token: None,
        address_changed: false,
        responsible_address_changed: false,
        collectees_confirmed: true,
        opted_out: BTreeSet::new(),
        ..StatementOptions::default()
    };
    let f = match api.statement_file(TaxKind::Tcs, 2024, 2, &options).unwrap() {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    lines[3].split('^').map(str::to_owned).collect()
}

/// A specified person (s.206CCA): 15,00,000 above the limit x 5% = 75,000.00; the row takes the
/// rate 5.0000 and remark I (27EQ v6.9 DD fields 14, 26 and 30).
#[test]
fn a_specified_buyer_pays_five_per_cent_and_its_row_takes_remark_i() {
    let (_dir, mut api) = seller_file(ReceiptCollection::Collect);
    assert_eq!(
        api.set_tcs_non_filer(SCRAP_BUYER, 2024, Some(true))
            .unwrap(),
        Outcome::Value(())
    );
    let dd = july_row(&mut api);
    assert_eq!(
        (
            dd[13].as_str(),
            dd[25].as_str(),
            dd[29].as_str(),
            dd[32].as_str()
        ),
        ("75000.00", "5.0000", "I", "R")
    );
}

#[test]
fn an_unanswered_specified_person_year_is_refused() {
    let (_dir, mut api) = seller_file(ReceiptCollection::Collect);
    assert_eq!(
        api.set_tcs_non_filer(SCRAP_BUYER, 2024, None).unwrap(),
        Outcome::Value(())
    );
    assert!(matches!(
        api.apply_tcs(receipt(1, date!(2024 - 06 - 03), 4_000_000))
            .unwrap(),
        Outcome::Unsupported(_)
    ));
}

#[test]
fn the_specified_person_answer_is_set_only_on_a_buyer_and_kept() {
    let (_dir, mut api) = seller_file(ReceiptCollection::Collect);
    assert!(matches!(
        api.set_tcs_non_filer(SCRAP_SALES, 2024, Some(true))
            .unwrap(),
        Outcome::Unsupported(_)
    ));
    assert_eq!(
        api.set_tcs_non_filer(SCRAP_BUYER, 2024, Some(true))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.alter_tcs_ledger_role(SCRAP_BUYER, TcsRoleChoice::Buyer(DeducteeType::Firm))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.set_tcs_receipt_collection(SCRAP_BUYER, ReceiptCollection::BuyerDeductsTds)
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.tcs_ledger_roles().unwrap().get(&SCRAP_BUYER),
        Some(&TcsLedgerRole::Buyer {
            buyer: DeducteeType::Firm,
            manufacturing_declaration: false,
            certificates: Vec::new(),
            sale_of_goods: ReceiptCollection::BuyerDeductsTds,
            non_filer_years: BTreeMap::from([(2024, true)]),
        })
    );
}
