//! Round s110: GSTR-1 Table 12 net of credit notes, with the bundled rule pack, and the JSON of a
//! month with a credit note.
//!
//! Provenance: `derived`. CGST Rules 2017, FORM GSTR-9, instruction for Tables 17 and 18
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-B-Forms.pdf>, read 2026-12-21):
//! "Quantity is to be reported net of returns. Table 12 of FORM GSTR-1 may be used for filling up
//! details in Table 17." GSTN's "FAQs and User Manual, Returns Offline Tool", question 29: the tool
//! "will not allow any negative values for value, taxable value or tax amounts".
//!
//! The figures by hand: the Widget (HSN 8501) at 18 per cent, 9 + 9 in Karnataka. The invoice of 10
//! Widgets is 10,000.00 with CGST and SGST 900.00 each; the credit note for 2 of them is 2,000.00
//! with 180.00 each. The net row: quantity 8, taxable 8,000.00, CGST and SGST 720.00 each, value
//! 8,000.00 + 720.00 + 720.00 = 9,440.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Bucket};
use ledgerly_core::{Date, Decimal, Outcome, Paise, Period, Qty, VoucherId};
use ledgerly_model::BaseVoucherKind;
use s23_fixture::{COMPANY, KA_BUYER, company_file, gstin_of, note_of, ok, save_note};
use time::macros::date;

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

/// The invoice of 5 October 2026 and its credit note dated `on`.
fn books(on: Date) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000);
    let _ = save_note(&mut api, "INV/0001", sale);
    let mut credit = note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 2, 200_000);
    credit.id = VoucherId(2);
    credit.date = on;
    credit.reference = Some("INV/0001".into());
    credit.reference_date = Some(date!(2026 - 10 - 05));
    let _ = save_note(&mut api, "CN/0001", credit);
    (dir, api)
}

#[test]
fn a_month_with_a_credit_note_has_its_json_and_a_net_table_12() {
    let (_dir, api) = books(date!(2026 - 10 - 20));
    let gstin = gstin_of(COMPANY);
    let ret = ok(api.gstr1(&gstin, october()));
    assert!(ret.is_complete(), "{:?}", ret.buckets);
    let split = ok(api.gstr1_hsn_split(&gstin, october()));
    assert_eq!(split.b2b.len(), 1);
    let row = &split.b2b[0];
    assert_eq!(row.hsn.as_str(), "8501");
    assert_eq!(row.qty, Qty(Decimal::from(8)));
    assert_eq!(row.taxable, Paise::new(800_000));
    assert_eq!(row.cgst, Paise::new(72_000));
    assert_eq!(row.sgst, Paise::new(72_000));
    assert_eq!(row.value, Paise::new(944_000));
    let json = ok(api.gstr1_json(&gstin, october()));
    assert!(json.contains("CN/0001"), "{json}");
}

// The note is dated in November, which has no sale: the net row is -2 Widgets and -2,000.00. The
// row is given with the note's Table 9B entry, and the file, which cannot hold it, is refused in
// words that say which row and what to do.
#[test]
fn a_row_below_zero_is_shown_and_the_file_is_refused() {
    let (_dir, api) = books(date!(2026 - 11 - 10));
    let gstin = gstin_of(COMPANY);
    let ret = ok(api.gstr1(&gstin, november()));
    assert_eq!(ret.gstr1.cdnr.len(), 1);
    assert_eq!(ret.gstr1.hsn[0].qty, Qty(Decimal::from(-2)));
    assert_eq!(ret.gstr1.hsn[0].taxable, Paise::new(-200_000));
    let split = api.gstr1_hsn_split(&gstin, november()).unwrap();
    let sections = ret.sections_with_hsn_split(&split).unwrap();
    let tab = sections.iter().find(|s| s.code == "12").unwrap();
    assert_eq!(tab.status, Bucket::NeedsCorrection);
    assert!(tab.note.as_deref().unwrap_or("").contains("below zero"));
    match api.gstr1_json(&gstin, november()).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("HSN 8501"), "{}", u.reason);
            assert!(u.reason.contains("-2000.00"), "{}", u.reason);
            assert!(u.reason.contains("portal by hand"), "{}", u.reason);
        }
        Outcome::Value(json) => panic!("a negative row was written: {json}"),
    }
}
