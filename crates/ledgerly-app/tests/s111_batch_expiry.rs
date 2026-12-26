//! Round s111: an expiry typed as a shelf life, and what a sale from a batch past its recorded
//! expiry says.
//!
//! Provenance: derived. Three months from 15 January 2026 is 15 April 2026 (the shelf life's
//! sources are in `ledgerly_model::shelf_life`). Nothing is refused for an expired batch; the
//! sentence states the recorded date (`batch_expiry` module docs).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_app::screens::batch_expiry::{expiry_date, past_expiry, settle};
use ledgerly_core::{BatchId, StockItemId};
use ledgerly_model::{Batch, Masters};
use time::macros::date;

#[test]
fn a_period_becomes_the_date_it_comes_to() {
    assert_eq!(
        expiry_date("15-01-2026", "3 months"),
        Ok(Some(date!(2026 - 04 - 15)))
    );
    assert_eq!(
        expiry_date("", "31-03-2027"),
        Ok(Some(date!(2027 - 03 - 31)))
    );
    assert_eq!(expiry_date("15-01-2026", ""), Ok(None));
    // No date to count from, and a day February does not have.
    assert!(expiry_date("", "3 months").is_err());
    assert!(expiry_date("30-11-2026", "3 months").is_err());

    let mut text = "3 months".to_owned();
    settle("15-01-2026", &mut text);
    assert_eq!(text, "15-04-2026");
    for kept in ["31-03-2027", "3 moons", ""] {
        let mut text = kept.to_owned();
        settle("15-01-2026", &mut text);
        assert_eq!(text, kept);
    }
    let mut text = "3 months".to_owned();
    settle("30-11-2026", &mut text);
    assert_eq!(text, "3 months");
}

// derived: recorded expiry 30 June 2026. A sale on 1 July is after it; one on 30 June is not, and
// a batch with no expiry says nothing. The batch is named once, however many lines sell from it.
#[test]
fn a_sale_after_the_recorded_expiry_says_the_date() {
    let mut m = Masters::default();
    for (id, name, expiry) in [(1, "OLD", Some(date!(2026 - 06 - 30))), (2, "OPEN", None)] {
        m.batches.insert(
            BatchId(id),
            Batch {
                id: BatchId(id),
                item: StockItemId(1),
                name: name.to_owned(),
                mfg: None,
                expiry,
            },
        );
    }
    let sold = [BatchId(1), BatchId(2), BatchId(1)];
    let said = past_expiry(&m, sold, date!(2026 - 07 - 01));
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("OLD"), "{said:?}");
    assert!(said[0].contains("recorded expiry date"), "{said:?}");
    assert_eq!(
        past_expiry(&m, sold, date!(2026 - 06 - 30)),
        Vec::<String>::new()
    );
}
