//! S23 tests: the GSTR-1 section table shows Table 12 as its "B2B Supplies" and "B2C Supplies"
//! tabs when the engine gives the split.
//!
//! Provenance: `derived`. GSTN advisory "Reporting of HSN codes in Table 12 of GSTR-1/1A"
//! (<https://tutorial.gst.gov.in/downloads/news/updated_advisory_hsn_table12_25042025.pdf>, read
//! 2026-11-28): from the May 2025 return period Table 12 has a "B2B Supplies" and a "B2C
//! Supplies" tab. The rows follow the mock (`design/mock-v2/index.html`, `gstr1()`): "12 HSN
//! summary, B2B supplies" and "12 HSN summary, B2C supplies", each counting its HSN rows with its
//! taxable value, `Needs correction` when a voucher of its recipients is short of an HSN.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Bucket, Gstr1, Gstr1Return};
use ledgerly_core::{Decimal, Gstin, Hsn, Outcome, Paise, Period, Qty, Rate, VoucherId};
use ledgerly_gst::gstr1::{HsnGap, HsnSplit};
use ledgerly_gst_formats::gstr1::HsnRow;
use time::macros::date;

fn hsn_row(code: &str, taxable: i64) -> HsnRow {
    HsnRow {
        hsn: Hsn::parse(code).unwrap(),
        description: String::new(),
        uqc: "NOS".to_owned(),
        qty: Qty(Decimal::ONE),
        value: Paise::new(taxable),
        taxable: Paise::new(taxable),
        rate: Rate(Decimal::ZERO),
        igst: Paise::ZERO,
        cgst: Paise::ZERO,
        sgst: Paise::ZERO,
        cess: Paise::ZERO,
    }
}

fn ret(hsn: Vec<HsnRow>) -> Gstr1Return {
    Gstr1Return {
        gstr1: Gstr1 {
            // Fictional GSTIN from ledgerly-core's test vectors.
            gstin: Gstin::parse("29ABCDE1234F1ZW").unwrap(),
            period: Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap(),
            aggregate_turnover: None,
            current_turnover: None,
            b2b: vec![],
            b2cl: vec![],
            b2cs: vec![],
            cdnr: vec![],
            cdnur: vec![],
            exp: vec![],
            nil: vec![],
            hsn,
            doc_issue: vec![],
        },
        buckets: vec![],
        table13_notes: vec![],
        to_check: vec![],
        advances: ledgerly_gst::advance_book::AdvanceTables::default(),
        ecommerce: ledgerly_gst::gstr1::EcoTables::default(),
    }
}

fn names(sections: &[ledgerly_api::Gstr1Section]) -> Vec<&'static str> {
    sections.iter().map(|s| s.name).collect()
}

#[test]
fn with_the_split_table_12_is_two_rows_one_per_tab() {
    // provenance: derived — B2B: two HSN rows, 1,000.00 + 500.00 = 1,500.00; B2C: one row of
    // 200.00 held back by voucher 7, whose item has no HSN.
    let r = ret(vec![
        hsn_row("8471", 100_000),
        hsn_row("8413", 50_000),
        hsn_row("8424", 20_000),
    ]);
    let split = Outcome::Value(HsnSplit {
        b2b: vec![hsn_row("8471", 100_000), hsn_row("8413", 50_000)],
        b2c: vec![hsn_row("8424", 20_000)],
        b2b_gaps: vec![],
        b2c_gaps: vec![HsnGap {
            voucher: VoucherId(7),
            reason: "item `Steel pickaxe` has no HSN or SAC code".to_owned(),
        }],
    });
    let sections = r.sections_with_hsn_split(&split).unwrap();
    let tabs: Vec<_> = sections.iter().filter(|s| s.code == "12").collect();
    assert_eq!(
        tabs.iter().map(|s| s.name).collect::<Vec<_>>(),
        ["HSN summary, B2B supplies", "HSN summary, B2C supplies"]
    );
    let (b2b, b2c) = (tabs[0], tabs[1]);
    assert_eq!(b2b.records, 2);
    assert_eq!(b2b.taxable, Some(Paise::new(150_000)));
    assert_eq!(b2b.status, Bucket::Ready);
    assert_eq!(b2c.records, 1);
    assert_eq!(b2c.taxable, Some(Paise::new(20_000)));
    assert_eq!(b2c.status, Bucket::NeedsCorrection);
    assert!(b2c.note.as_deref().unwrap().contains("Steel pickaxe"));
}

#[test]
fn an_empty_tab_is_not_relevant() {
    // provenance: derived — the mock marks a table with no rows "Not relevant".
    let r = ret(vec![hsn_row("8471", 100_000)]);
    let split = Outcome::Value(HsnSplit {
        b2b: vec![hsn_row("8471", 100_000)],
        b2c: vec![],
        b2b_gaps: vec![],
        b2c_gaps: vec![],
    });
    let sections = r.sections_with_hsn_split(&split).unwrap();
    let b2c = sections
        .iter()
        .find(|s| s.name == "HSN summary, B2C supplies")
        .unwrap();
    assert_eq!(b2c.status, Bucket::NotRelevant);
}

#[test]
fn without_the_split_table_12_stays_one_row() {
    // provenance: derived — before the May 2025 period the portal had one Table 12, and the
    // engine says so; the section table is then as before.
    let r = ret(vec![hsn_row("8471", 100_000)]);
    let split = Outcome::unsupported("Table 12 in B2B and B2C tabs", "before May 2025");
    let sections = r.sections_with_hsn_split(&split).unwrap();
    assert_eq!(names(&sections), names(&r.sections().unwrap()));
    assert!(names(&sections).contains(&"HSN summary"));
}
