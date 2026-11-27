//! Round s23: the causes that may explain a 2B value difference, each checked by the engine
//! against the row's own figures (coordinator decision 2026-11-27: the assistant names a cause from
//! a fixed list with no payload; every figure shown is the engine's).
//!
//! Provenance (derived, hand arithmetic). Nilgiri Steel Traders NST/1145 (the sample's G2, the
//! figures of `s11_recon_rows`): 2B taxable 1,02,500.00 and IGST 18,450.00 against books taxable
//! 1,00,000.00 and IGST 18,000.00, so 2B is higher by 2,500.00 taxable (250000 paise), 450.00 tax
//! (45000 paise) and 2,950.00 in total (295000 paise). The other rows are made-up figures whose
//! gaps are subtracted by hand in each test.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::Paise;
use ledgerly_gst::recon2b::{DifferenceCause, DifferenceGaps, DocAmounts, difference_gaps};
use time::macros::date;

fn side(taxable: i64, tax: i64) -> DocAmounts {
    DocAmounts {
        date: date!(2026 - 11 - 20),
        taxable: Some(Paise::new(taxable)),
        tax: Some(Paise::new(tax)),
        total: Some(Paise::new(taxable + tax)),
    }
}

fn fitting(gaps: &DifferenceGaps) -> Vec<DifferenceCause> {
    DifferenceCause::ALL
        .into_iter()
        .filter(|c| c.fits(gaps))
        .collect()
}

#[test]
fn nilgiri_is_higher_in_2b_on_both_taxable_value_and_tax() {
    let gaps = difference_gaps(&side(10_250_000, 1_845_000), &side(10_000_000, 1_800_000))
        .unwrap()
        .unwrap();
    assert_eq!(
        gaps,
        DifferenceGaps {
            taxable: Paise::new(250_000),
            tax: Paise::new(45_000),
            total: Paise::new(295_000),
        }
    );
    assert_eq!(
        fitting(&gaps),
        vec![
            DifferenceCause::LineMissingFromVoucher,
            DifferenceCause::CannotTell
        ]
    );
}

#[test]
fn lower_in_2b_on_both_fits_a_line_the_supplier_did_not_bill() {
    // 2B 9,000.00 + 1,620.00 against books 10,000.00 + 1,800.00: gaps -1,000.00 and -180.00.
    let gaps = difference_gaps(&side(900_000, 162_000), &side(1_000_000, 180_000))
        .unwrap()
        .unwrap();
    assert_eq!(gaps.taxable, Paise::new(-100_000));
    assert_eq!(gaps.tax, Paise::new(-18_000));
    assert_eq!(gaps.total, Paise::new(-118_000));
    assert_eq!(
        fitting(&gaps),
        vec![
            DifferenceCause::LineMissingFromInvoice,
            DifferenceCause::CannotTell
        ]
    );
}

#[test]
fn the_same_taxable_value_with_other_tax_fits_tax_entered_differently() {
    // 2B 10,000.00 + 1,800.00 against books 10,000.00 + 1,200.00 (12% for 18%).
    let gaps = difference_gaps(&side(1_000_000, 180_000), &side(1_000_000, 120_000))
        .unwrap()
        .unwrap();
    assert_eq!(gaps.taxable, Paise::ZERO);
    assert_eq!(gaps.tax, Paise::new(60_000));
    assert_eq!(
        fitting(&gaps),
        vec![
            DifferenceCause::TaxEnteredDifferently,
            DifferenceCause::CannotTell
        ]
    );
}

#[test]
fn the_same_tax_with_another_taxable_value_fits_taxable_entered_differently() {
    let gaps = difference_gaps(&side(1_000_000, 180_000), &side(1_010_000, 180_000))
        .unwrap()
        .unwrap();
    assert_eq!(gaps.taxable, Paise::new(-10_000));
    assert_eq!(gaps.tax, Paise::ZERO);
    assert_eq!(
        fitting(&gaps),
        vec![
            DifferenceCause::TaxableEnteredDifferently,
            DifferenceCause::CannotTell
        ]
    );
}

#[test]
fn gaps_in_opposite_directions_fit_only_cannot_tell() {
    let gaps = difference_gaps(&side(1_100_000, 170_000), &side(1_000_000, 180_000))
        .unwrap()
        .unwrap();
    assert_eq!(fitting(&gaps), vec![DifferenceCause::CannotTell]);
}

#[test]
fn a_side_without_a_tax_split_has_no_gaps() {
    let mut books = side(1_000_000, 180_000);
    books.tax = None;
    books.total = None;
    assert_eq!(
        difference_gaps(&side(1_000_000, 180_000), &books).unwrap(),
        None
    );
}

#[test]
fn every_cause_has_a_stable_name_and_reads_back() {
    for cause in DifferenceCause::ALL {
        assert_eq!(DifferenceCause::from_name(cause.name()), Some(cause));
    }
    // provenance: derived, the names the cloud prompt lists (snake case of each variant).
    assert_eq!(
        DifferenceCause::ALL.map(DifferenceCause::name),
        [
            "line_missing_from_voucher",
            "line_missing_from_invoice",
            "tax_entered_differently",
            "taxable_entered_differently",
            "cannot_tell",
        ]
    );
    assert_eq!(DifferenceCause::from_name("cannot_tell 2950"), None);
    assert_eq!(DifferenceCause::from_name("Cannot_Tell"), None);
}
