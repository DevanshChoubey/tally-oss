//! S27: TCS at receipt on the sale of goods (1961 s.206C(1H)).
//!
//! Provenance: `derived` from the Income-tax Act 1961 as shown on incometaxindia.gov.in/income-tax-act
//! (as amended by the Finance Act 2026, read 2026-11-30): s.206C(1H), a seller receiving
//! consideration for goods of the value or aggregate value above Rs 50 lakh in the year collects,
//! at the time of receipt, 0.1 per cent of the sale consideration exceeding Rs 50 lakh; first
//! proviso, without PAN s.206CC(1)(ii) reads "one per cent" for "five per cent"; second proviso,
//! not where the buyer has deducted TDS on the goods; third proviso (footnote 74, Act 7 of 2025),
//! nothing applies from 1-4-2025; Explanation (b), a seller is one whose turnover exceeded Rs 10
//! crore in the preceding financial year. s.206CC(1): the higher of twice the rate or 5%.
//! The threshold counts the amounts received, as the help's "amount received that is over the
//! threshold limit" (help.tallysolutions.com/tally/tcs-on-advance-receipts/, read 2026-11-30).
//!
//! Seen failing: written before `collect_tcs_on_receipt` had a body (it returned
//! `Outcome::Value(None)`); each test failed, except
//! `receipts_from_1_april_2025_collect_nothing`, which passed against that stub and was checked
//! by breaking the omission date (to 2025-04-02): it failed.
//!
//! s.206CCA (as amended by the Finance Act 2024 (No. 2), read 2026-12-01 on the same page; omitted
//! by the Finance Act 2025 w.e.f. 1-4-2025): tax collected under Chapter XVII-BB from a specified
//! person is at the higher of twice the rate or five per cent, at most twenty per cent (proviso);
//! where s.206CC also applies, the higher of the two (sub-section (2)); a specified person
//! (sub-section (3)) has not filed the preceding year's return within the time with TDS and TCS of
//! Rs 50,000 or more, not a non-resident without a permanent establishment in India or a notified
//! person. The `non_filer` tests failed with the answer read by nothing (the receipt taken at the
//! rule's rate).
//!
//! s.206C(9) (same page, read 2026-12-01): sub-section (1H) was added to the certificate
//! sub-section by Act 15 of 2024 w.e.f. 1-10-2024 (footnotes 79, 80) and taken out by Act 7 of
//! 2025 w.e.f. 1-4-2025. `before_1_october_2024_a_certificate_does_not_cover_receipts` failed
//! with the certificate's rate applied on 30-9-2024.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::{
    DeducteeType, LowerCertificate, RateBasis, ReceiptTcsInput, TcsNature, TcsStatus, TcsWorking,
    collect_tcs_on_receipt,
};

use time::macros::date;

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn receipt(date: time::Date, earlier: i64, amount: i64) -> ReceiptTcsInput {
    ReceiptTcsInput {
        date,
        buyer: DeducteeType::Company,
        pan_furnished: true,
        seller: Some(true),
        non_filer: Some(false),
        buyer_deducted_tds: false,
        certificate: None,
        earlier: rs(earlier),
        amount: rs(amount),
    }
}

fn working(input: &ReceiptTcsInput) -> TcsWorking {
    match collect_tcs_on_receipt(input) {
        Ok(Outcome::Value(Some(w))) => w,
        other => panic!("expected a working, got {other:?}"),
    }
}

#[test]
fn a_receipt_within_rs_50_lakh_collects_nothing() {
    // provenance: derived — 30,00,000 earlier + 20,00,000 = 50,00,000, not above the limit.
    let w = working(&receipt(date!(2024 - 10 - 01), 3_000_000, 2_000_000));
    assert_eq!(w.nature, TcsNature::SaleOfGoods);
    assert_eq!(w.section, "206C(1H)");
    assert_eq!(w.status, TcsStatus::BelowThreshold);
    assert_eq!(
        (w.base, w.taxed, w.tax),
        (rs(2_000_000), Some(Paise::ZERO), Paise::ZERO)
    );
}

#[test]
fn the_receipt_crossing_rs_50_lakh_collects_on_the_excess() {
    // provenance: derived — 40,00,000 earlier + 25,00,000: 15,00,000 over the limit;
    // 15,00,000 x 0.1% = 1,500.00. The next receipt of 10,00,000 is all over: 1,000.00.
    let w = working(&receipt(date!(2024 - 10 - 01), 4_000_000, 2_500_000));
    assert_eq!(w.status, TcsStatus::Collected);
    assert_eq!(w.rate.0, Decimal::new(1, 1));
    assert_eq!((w.taxed, w.tax), (Some(rs(1_500_000)), rs(1_500)));
    let w = working(&receipt(date!(2024 - 11 - 01), 6_500_000, 1_000_000));
    assert_eq!((w.taxed, w.tax), (Some(rs(1_000_000)), rs(1_000)));
}

#[test]
fn without_a_pan_the_rate_is_one_percent() {
    // provenance: derived — s.206CC(1) with the first proviso to s.206C(1H): the higher of twice
    // 0.1% (0.2%) or 1% = 1%. 10,00,000 over the limit x 1% = 10,000.00.
    let mut i = receipt(date!(2025 - 03 - 31), 5_000_000, 1_000_000);
    i.pan_furnished = false;
    let w = working(&i);
    assert_eq!(w.rate_basis, RateBasis::NoPan);
    assert_eq!(w.rate.0, Decimal::ONE);
    assert_eq!(w.tax, rs(10_000));
}

#[test]
fn a_lower_collection_certificate_sets_the_rate() {
    // provenance: derived — s.206C(9): the certificate's rate, here 0.05%, on 10,00,000 over the
    // limit = 500.00.
    let mut i = receipt(date!(2024 - 12 - 01), 5_000_000, 1_000_000);
    i.certificate = Some(LowerCertificate {
        number: "CERT123456".to_owned(),
        rate: Rate(Decimal::new(5, 2)),
        from: date!(2024 - 04 - 01),
        to: date!(2025 - 03 - 31),
    });
    let w = working(&i);
    assert_eq!(w.rate_basis, RateBasis::LowerCertificate);
    assert_eq!(w.certificate.as_deref(), Some("CERT123456"));
    assert_eq!(w.tax, rs(500));
}

#[test]
fn before_1_october_2024_a_certificate_does_not_cover_receipts() {
    // s.206C(9) named only sub-sections (1) and (1C) until Act 15 of 2024 substituted "(1), (1C)
    // or (1H)" w.e.f. 1-10-2024 (footnotes 79 and 80, read 2026-12-01): a certificate cannot
    // lower TCS on a receipt before that date, and which certificate the buyer holds then is
    // not worked out, so the receipt is refused rather than taken at the certificate's rate.
    let mut i = receipt(date!(2024 - 09 - 30), 5_000_000, 1_000_000);
    i.certificate = Some(LowerCertificate {
        number: "CERT123456".to_owned(),
        rate: Rate(Decimal::new(5, 2)),
        from: date!(2024 - 04 - 01),
        to: date!(2025 - 03 - 31),
    });
    assert!(matches!(
        collect_tcs_on_receipt(&i),
        Ok(Outcome::Unsupported(_))
    ));
}

#[test]
fn a_buyer_who_deducted_tds_on_the_goods_is_not_collected_from() {
    // provenance: derived — the second proviso to s.206C(1H).
    let mut i = receipt(date!(2024 - 12 - 01), 5_000_000, 1_000_000);
    i.buyer_deducted_tds = true;
    let w = working(&i);
    assert_eq!(w.status, TcsStatus::BuyerDeductedTds);
    assert_eq!(w.tax, Paise::ZERO);
}

#[test]
fn a_company_that_is_not_a_seller_collects_nothing_and_an_unanswered_year_is_refused() {
    // provenance: derived — Explanation (b) to s.206C(1H): a seller's turnover exceeded Rs 10
    // crore in the preceding financial year.
    let mut i = receipt(date!(2024 - 12 - 01), 5_000_000, 1_000_000);
    i.seller = Some(false);
    assert!(matches!(
        collect_tcs_on_receipt(&i),
        Ok(Outcome::Value(None))
    ));
    i.seller = None;
    assert!(matches!(
        collect_tcs_on_receipt(&i),
        Ok(Outcome::Unsupported(_))
    ));
}

#[test]
fn receipts_from_1_april_2025_collect_nothing() {
    // provenance: derived — the third proviso to s.206C(1H) (Act 7 of 2025, w.e.f. 1-4-2025).
    let i = receipt(date!(2025 - 04 - 01), 5_000_000, 1_000_000);
    assert!(matches!(
        collect_tcs_on_receipt(&i),
        Ok(Outcome::Value(None))
    ));
    let i = receipt(date!(2026 - 06 - 01), 5_000_000, 1_000_000);
    assert!(matches!(
        collect_tcs_on_receipt(&i),
        Ok(Outcome::Value(None))
    ));
}

#[test]
fn receipts_before_2023_24_are_unsupported() {
    // provenance: derived — Ledgerly's rule versions start with 2023-24 since round s61 (this
    // test used 31-3-2024, the day before 2024-25, while TCS started with 2024-25).
    let i = receipt(date!(2023 - 03 - 31), 5_000_000, 1_000_000);
    assert!(matches!(
        collect_tcs_on_receipt(&i),
        Ok(Outcome::Unsupported(_))
    ));
}

#[test]
fn a_negative_receipt_is_invalid() {
    let mut i = receipt(date!(2024 - 12 - 01), 0, 0);
    i.amount = rs(-1);
    assert!(collect_tcs_on_receipt(&i).is_err());
}

#[test]
fn a_specified_person_pays_five_per_cent_on_the_excess() {
    // provenance: derived — s.206CCA(1): higher of twice 0.1% (0.2%) or 5%: 5%; 15,00,000 x 5% =
    // 75,000.00. Remark I (27EQ v6.9 Annexure 6).
    let mut input = receipt(date!(2024 - 10 - 01), 4_000_000, 2_500_000);
    input.non_filer = Some(true);
    let w = working(&input);
    assert_eq!(w.status, TcsStatus::Collected);
    assert_eq!(
        (w.rate.0, w.rate_basis),
        (Decimal::from(5), RateBasis::NonFiler)
    );
    assert_eq!((w.taxed, w.tax), (Some(rs(1_500_000)), rs(75_000)));
}

#[test]
fn a_specified_person_without_a_pan_pays_the_higher_of_the_two() {
    // provenance: derived — s.206CCA(2): the higher of 5% (s.206CCA) and 1% (s.206CC with the
    // first proviso to s.206C(1H)): 5%.
    let mut input = receipt(date!(2024 - 10 - 01), 4_000_000, 2_500_000);
    input.non_filer = Some(true);
    input.pan_furnished = false;
    let w = working(&input);
    assert_eq!(
        (w.rate.0, w.rate_basis),
        (Decimal::from(5), RateBasis::NonFiler)
    );
    assert_eq!(w.tax, rs(75_000));
}

#[test]
fn an_unanswered_specified_person_question_is_refused() {
    let mut input = receipt(date!(2024 - 10 - 01), 4_000_000, 2_500_000);
    input.non_filer = None;
    assert!(matches!(
        collect_tcs_on_receipt(&input),
        Ok(Outcome::Unsupported(_))
    ));
}

#[test]
fn a_certificate_for_a_specified_person_is_refused() {
    // s.206CCA(1) applies "notwithstanding anything contained in any other provisions": which of
    // it and a s.206C(9) certificate governs is not worked out.
    let mut input = receipt(date!(2024 - 10 - 01), 4_000_000, 2_500_000);
    input.non_filer = Some(true);
    input.certificate = Some(LowerCertificate {
        number: "CERT0000001".to_owned(),
        rate: Rate(Decimal::new(5, 2)),
        from: date!(2024 - 04 - 01),
        to: date!(2025 - 03 - 31),
    });
    assert!(matches!(
        collect_tcs_on_receipt(&input),
        Ok(Outcome::Unsupported(_))
    ));
}
