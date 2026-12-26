//! S23 tests: GSTR-1 JSON with Table 12 in its two tabs.
//!
//! Provenance: `derived`.
//!
//! - **Key names.** GSTN's developer-portal release note "Release Notes – 23-January-2025"
//!   (<https://developer.gst.gov.in/pages/apiportal/data/ReleaseNotes/Release_Notes_HSN_Bifurcation_GSTR1_and_1A_G2B_API.pdf>,
//!   read 2026-11-28), items 1 and 2: Table 12 is split into "B2B Supplies" and "B2C Supplies",
//!   and "The save request payload is changed for Table 12 which would now consist of `hsn_b2b`
//!   and `hsn_b2c` list".
//! - **Rows.** The note names only the two lists. Each list entry here keeps the attributes of the
//!   combined Table 12 entry (`num`, `hsn_sc`, `desc`, `uqc`, `qty`, `txval`, the four tax
//!   amounts, `rt`), checked in `s111_gstr1_schema.rs`. `num` counts within each list. Corrected
//!   in round s111: the entries expected here also had `val`, the total value; GSTN's request
//!   schema v4.1 (developer.gst.gov.in, read 2026-12-25) allows no value but 0 there beside `rt`.
//! - **Amounts.** Worked by hand next to each row.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Decimal, Gstin, Hsn, Paise, Period, Qty, Rate};
use ledgerly_gst_formats::FormatError;
use ledgerly_gst_formats::gstr1::{Gstr1, HsnRow, gstr1_to_json_with_hsn_tabs};
use time::macros::date;

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn ret() -> Gstr1 {
    Gstr1 {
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
        hsn: vec![],
        doc_issue: vec![],
    }
}

fn row(code: &str, desc: &str, uqc: &str, taxable: i64, igst: i64) -> HsnRow {
    HsnRow {
        hsn: Hsn::parse(code).unwrap(),
        description: desc.to_owned(),
        uqc: uqc.to_owned(),
        qty: Qty(Decimal::from(2)),
        value: rupees(taxable + igst),
        taxable: rupees(taxable),
        rate: Rate(Decimal::from(18)),
        igst: rupees(igst),
        cgst: Paise::ZERO,
        sgst: Paise::ZERO,
        cess: Paise::ZERO,
    }
}

#[test]
fn table_12_is_written_as_the_hsn_b2b_and_hsn_b2c_lists() {
    // provenance: derived — B2B: HSN 8413, taxable 10,000.00, IGST 18% = 1,800.00, value
    //   11,800.00. B2C: two rows numbered from 1 again — 8424 taxable 1,000.00 + IGST 180.00 =
    //   1,180.00; 8471 taxable 500.00 + IGST 90.00 = 590.00.
    let b2b = vec![row("8413", "Pumps", "NOS", 10_000, 1_800)];
    let b2c = vec![
        row("8424", "Sprayers", "NOS", 1_000, 180),
        row("8471", "Computers", "NOS", 500, 90),
    ];
    let json = gstr1_to_json_with_hsn_tabs(&ret(), &b2b, &b2c).unwrap();
    let expected = concat!(
        r#"{"gstin":"29ABCDE1234F1ZW","fp":"112026","hsn":{"hsn_b2b":["#,
        r#"{"num":1,"hsn_sc":"8413","desc":"Pumps","uqc":"NOS","qty":2,"#,
        r#""txval":10000.00,"iamt":1800.00,"camt":0.00,"samt":0.00,"csamt":0.00,"rt":18}],"#,
        r#""hsn_b2c":["#,
        r#"{"num":1,"hsn_sc":"8424","desc":"Sprayers","uqc":"NOS","qty":2,"#,
        r#""txval":1000.00,"iamt":180.00,"camt":0.00,"samt":0.00,"csamt":0.00,"rt":18},"#,
        r#"{"num":2,"hsn_sc":"8471","desc":"Computers","uqc":"NOS","qty":2,"#,
        r#""txval":500.00,"iamt":90.00,"camt":0.00,"samt":0.00,"csamt":0.00,"rt":18}]}}"#,
    );
    assert_eq!(json, expected);
    serde_json::from_str::<serde_json::Value>(&json).unwrap();
}

#[test]
fn an_empty_tab_is_left_out_and_the_combined_list_is_never_written() {
    // provenance: derived — the writer leaves empty sections out (module docs); the B2C tab may
    // be empty (release note item 3(c): a warning only). `r.hsn` is not the post-split layout,
    // so it is not written even when set.
    let mut r = ret();
    r.hsn = vec![row("8413", "Pumps", "NOS", 10_000, 1_800)];
    let json = gstr1_to_json_with_hsn_tabs(&r, &[row("8413", "Pumps", "NOS", 10_000, 1_800)], &[])
        .unwrap();
    assert!(json.contains(r#""hsn":{"hsn_b2b":[{"num":1,"#), "{json}");
    assert!(!json.contains("hsn_b2c"), "{json}");
    assert!(!json.contains(r#""data""#), "{json}");
    let none = gstr1_to_json_with_hsn_tabs(&r, &[], &[]).unwrap();
    assert!(!none.contains("hsn"), "{none}");
}

#[test]
fn a_row_without_a_unit_code_names_its_tab() {
    // provenance: derived — as `hsn_without_unit_code_is_an_error` in f1, with the tab's path.
    let bad = row("998314", "", " ", 0, 0);
    match gstr1_to_json_with_hsn_tabs(&ret(), &[], &[bad]) {
        Err(FormatError::Field { field, .. }) => assert_eq!(field, "hsn.hsn_b2c[0].uqc"),
        other => panic!("expected a field error, got {other:?}"),
    }
}
