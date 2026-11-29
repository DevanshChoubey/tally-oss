//! The Source and Destination totals of a stock journal (round s25: the stock journal screen).
//!
//! Provenance: `derived`, from the mock's production state (design/mock-v2/index.html, the comment
//! above `SCREENS['stock-journal']`): 2 rolls at 3,120.00 = 6,240.00 and 4 sets at 395.00 =
//! 1,580.00 on the Source side, 624000 + 158000 = 782000 paise; one kit at 7,820.00 on the
//! Destination side, 782000 paise.

use ledgerly_core::{Decimal, Paise, Qty, Rate, StockItemId, UnitId};
use ledgerly_model::validate::JournalTotals;
use ledgerly_model::{InventoryLine, JournalSide, LineRefs, VoucherError};

fn line(side: Option<JournalSide>, paise: i64) -> InventoryLine {
    InventoryLine {
        refs: LineRefs {
            side,
            tracking: None,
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
fn totals_are_kept_per_side() {
    let lines = [
        line(Some(JournalSide::Source), 624_000),
        line(Some(JournalSide::Source), 158_000),
        line(Some(JournalSide::Destination), 782_000),
    ];
    let t = JournalTotals::of(&lines).unwrap();
    assert_eq!(t.source, Paise::new(782_000));
    assert_eq!(t.destination, Paise::new(782_000));
}

#[test]
fn a_line_with_no_side_has_no_total() {
    let lines = [line(None, 100)];
    assert!(matches!(
        JournalTotals::of(&lines),
        Err(VoucherError::Invalid { .. })
    ));
}
