//! Round s25: item invoices in a company with more than one godown.
//!
//! The product's godown pages (<https://help.tallysolutions.com/tally/inventory-storage-using-godowns-locations-tally/>
//! and <https://help.tallysolutions.com/godown-summary-tally/>, read 2026-11-29): an item line of
//! a purchase or sales invoice is allocated to godowns, and the Godown Summary shows the stock in
//! each godown. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{ApiError, Command};
use ledgerly_core::{Decimal, GodownId, Outcome, Paise, Period, Qty, Rate};
use ledgerly_model::{
    BaseVoucherKind, Godown, GodownAllocation, InventoryLine, Scenario, VoucherMode,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, invoice, ok,
};
use time::macros::date;

const STORE: GodownId = GodownId(2);

/// A report row's label with its inwards, outwards and closing quantity cells.
type RowCells<'a> = (
    &'a str,
    Option<&'a Cell>,
    Option<&'a Cell>,
    Option<&'a Cell>,
);

fn alloc(godown: GodownId, qty: i64, rupees: i64) -> GodownAllocation {
    GodownAllocation {
        godown,
        batch: None,
        qty: Qty(Decimal::from(qty)),
        amount: Paise::new(rupees * 100),
    }
}

fn line(
    qty: i64,
    rupees: i64,
    ledger: ledgerly_core::LedgerId,
    godowns: Vec<GodownAllocation>,
) -> InventoryLine {
    InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: ITEM,
        qty: Qty(Decimal::from(qty)),
        unit: UNIT,
        rate: Rate(Decimal::from(rupees) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(rupees * 100),
        ledger: Some(ledger),
        godowns,
    }
}

fn save(
    api: &mut ledgerly_api::Api,
    base: BaseVoucherKind,
    party: ledgerly_core::LedgerId,
    number: &str,
    lines: Vec<InventoryLine>,
) -> Result<Outcome<ledgerly_api::CommandResult>, ApiError> {
    let mut draft = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    draft.inventory_lines = lines.into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(number.to_owned().into());
    draft.id = ledgerly_core::VoucherId(if base == BaseVoucherKind::Sales { 2 } else { 1 });
    api.execute(Command::PostVoucher(draft))
}

fn godowns_report(detail: Detail) -> ReportParams {
    ReportParams {
        kind: ReportKind::GodownSummary,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn qty(n: i64) -> Cell {
    Cell::Qty(Qty(Decimal::from(n)))
}

#[test]
fn a_purchase_split_across_two_godowns_shows_in_the_godown_summary() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::CreateGodown(Godown {
        id: STORE,
        name: "Store Room".to_owned(),
        parent: None,
        tally: None,
        gst_place: None,
    })));
    // provenance: derived. Purchase of 100 Widgets at 100.00 = 10,000.00: 60 (6,000.00) to the
    // Store Room and 40 (4,000.00) to Main Location. Sale of 30 from the Store Room at 150.00 =
    // 4,500.00. Closing: Main Location 40, Store Room 60 - 30 = 30.
    ok(save(
        &mut api,
        BaseVoucherKind::Purchase,
        SUPPLIER,
        "P/1",
        vec![line(
            100,
            10_000,
            PURCHASE,
            vec![alloc(STORE, 60, 6_000), alloc(MAIN, 40, 4_000)],
        )],
    ));
    ok(save(
        &mut api,
        BaseVoucherKind::Sales,
        KA_BUYER,
        "S/1",
        vec![line(30, 4_500, SALES, vec![alloc(STORE, 30, 4_500)])],
    ));
    let report = ok(api.report(&godowns_report(Detail::Condensed)));
    let rows: Vec<RowCells<'_>> = report
        .rows
        .iter()
        .map(|r| {
            (
                r.label.as_str(),
                r.cells.get(2),
                r.cells.get(4),
                r.cells.get(6),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "Main Location",
                Some(&qty(40)),
                Some(&qty(0)),
                Some(&qty(40))
            ),
            ("Store Room", Some(&qty(60)), Some(&qty(30)), Some(&qty(30))),
        ]
    );
    // The item is held in both godowns, so neither godown's closing value is shown as a number.
    for row in &report.rows {
        assert!(matches!(row.cells.get(7), Some(Cell::Unsupported(_))));
    }
    // provenance: derived, average cost with one purchase: 30 left x 100.00 = 3,000.00 + 40 x
    // 100.00 = 4,000.00, so the item's closing value is 7,000.00, and that is the total.
    assert_eq!(
        report.totals.get(7),
        Some(&Cell::Amount(ledgerly_core::SignedAmount::dr(Paise::new(
            700_000
        ))))
    );
}

#[test]
fn allocations_that_do_not_add_up_to_the_line_are_refused() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::CreateGodown(Godown {
        id: STORE,
        name: "Store Room".to_owned(),
        parent: None,
        tally: None,
        gst_place: None,
    })));
    // 60 + 30 = 90, but the line is for 100.
    let out = save(
        &mut api,
        BaseVoucherKind::Purchase,
        SUPPLIER,
        "P/1",
        vec![line(
            100,
            10_000,
            PURCHASE,
            vec![alloc(STORE, 60, 6_000), alloc(MAIN, 30, 3_000)],
        )],
    );
    let text = format!("{out:?}");
    assert!(!matches!(out, Ok(Outcome::Value(_))), "{text}");
    assert!(text.contains("quantit"), "{text}");
}
