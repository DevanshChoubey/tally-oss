//! The total of a delivery note, receipt note or rejection (round s25: the stock note screen).
//!
//! Provenance: `derived`, from the mock's receipt note state (design/mock-v2/index.html, the
//! comment above `STOCK_NOTE`): 6 sets at 5,400.00 = 32,400.00, 3240000 paise; with a second line
//! of 2 sets at 5,400.00 (1080000 paise) the total is 3240000 + 1080000 = 4320000 paise.

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use ledgerly_core::{Decimal, Paise, Qty, Rate, StockItemId, UnitId};
use ledgerly_model::validate::inventory_total;
use ledgerly_model::{InventoryLine, LineRefs, VoucherError};

fn line(paise: i64) -> InventoryLine {
    InventoryLine {
        refs: LineRefs {
            side: None,
            tracking: Some("RN/0001".to_owned()),
            ..LineRefs::default()
        },
        item: StockItemId(1),
        qty: Qty(Decimal::ONE),
        unit: UnitId(1),
        rate: Rate(Decimal::ONE),
        discount_percent: None,
        amount: Paise::new(paise),
        ledger: None,
        godowns: Vec::new(),
    }
}

#[test]
fn the_total_adds_every_line() {
    // provenance: derived (module docs).
    assert_eq!(
        inventory_total(&[line(3_240_000)]).unwrap(),
        Paise::new(3_240_000)
    );
    // provenance: derived (module docs).
    assert_eq!(
        inventory_total(&[line(3_240_000), line(1_080_000)]).unwrap(),
        Paise::new(4_320_000)
    );
}

#[test]
fn no_lines_total_zero_and_an_overflow_is_an_error() {
    // provenance: derived. An empty sum is zero.
    assert_eq!(inventory_total(&[]).unwrap(), Paise::ZERO);
    assert!(matches!(
        inventory_total(&[line(i64::MAX), line(1)]),
        Err(VoucherError::Money(_))
    ));
}
