//! S23: the composition sample company carries the mock's CMP-08 figures.
//!
//! Provenance: `derived` by hand, the same working as the mock's `gst.cmp08` state
//! (design/mock-v2/index.html `cmp08Screen`): bills of supply 1,18,400.00 + 86,950.00 + 42,200.00
//! = 2,47,550.00, less a credit note of 3,200.00 = 2,44,350.00. A manufacturer pays half a per
//! cent central tax and half a per cent State tax on its turnover in the State (CGST Rules rule 7
//! sl.1 and Maharashtra GST Rules rule 7 sl.1, taxinformation.cbic.gov.in and mahagst.gov.in, read
//! 2026-11-28): 1,221.75 each, rounded off to the nearest rupee by CGST Act s.170 to 1,222.00.
//! Due on the 18th of the month after the quarter (Rule 62(1)(i)): 18 October 2026.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Cmp08Amounts, CompositionCategory};
use ledgerly_core::{Clock, Gstin, Outcome, Paise};
use time::OffsetDateTime;
use time::macros::date;

#[test]
fn the_composition_sample_pays_1222_rupees_each_of_central_and_state_tax_for_july_to_september() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sahyadri.ledgerly");
    let api = ledgerly_sample::composition::create_composition(
        &path,
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    assert_eq!(
        api.composition_category().unwrap(),
        Outcome::Value(Some(CompositionCategory::Manufacturer))
    );
    let gstin = Gstin::parse(ledgerly_sample::composition::GSTIN).unwrap();
    let Outcome::Value(w) = api.cmp08(&gstin, date!(2026 - 07 - 01)).unwrap() else {
        panic!("working unsupported")
    };
    assert_eq!(
        w.tax_payable,
        Outcome::Value(Cmp08Amounts {
            value: Paise::new(24_435_000),
            integrated: Paise::ZERO,
            central: Paise::new(122_200),
            state_ut: Paise::new(122_200),
            cess: Paise::ZERO,
        })
    );
    assert_eq!(w.due, Outcome::Value(date!(2026 - 10 - 18)));
}
