//! Round s31: the TDS sample's Form 27Q variant, for the capture of the mock's `tds.statement-27q`
//! (design/mock-v2/index.html: "Ctrl+E on Form 27Q rows of a 1961 Act quarter (January to March
//! 2026)").
//!
//! Provenance: `derived`, as in `ledgerly-app/tests/s27_tds_27q_screen.rs`: Al Noor Fabrication
//! LLC (a firm) in the United Arab Emirates, other income, 50,000.00 x 30% = 15,000.00
//! income-tax, surcharge nil, cess 4% = 600.00, so 15,600.00 (Part II of the First Schedule to the
//! Finance Act 2025, read 2026-12-01 on incometaxindia.gov.in). 14 Jan 2026 is in quarter 4 of
//! 2025-26 (January to March), under the Income-tax Act 1961, so the return is Form 27Q.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Clock, Outcome, Paise};
use time::OffsetDateTime;

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

#[test]
fn the_27q_variant_has_its_form_27q_row_paid_in_january_to_march_2026() {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::tds::create_tds_abroad_27q(
        &dir.path().join("indrayani-27q.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(r) = api.non_resident_return(2025, 4).unwrap() else {
        panic!("return unsupported")
    };
    assert_eq!(r.form, "Form 27Q");
    assert_eq!(r.deductees.len(), 1);
    let d = &r.deductees[0];
    assert_eq!(
        (d.party_name.as_str(), d.pan.as_str()),
        ("Al Noor Fabrication LLC", "ZZZFZ0021Z")
    );
    assert_eq!((d.amount, d.tax), (rs(50_000), rs(15_600)));
    assert_eq!(r.challans.len(), 1);
    assert_eq!(r.challans[0].challan_number.as_deref(), Some("00043"));
    assert_eq!(r.challans[0].amount, rs(15_600));
}
