//! Round s110: one item below zero no longer takes the profit and loss and the balance sheet away.
//!
//! Provenance: `derived`, by hand, from `ledgerly_stock::other_methods` ("Stock below zero", pages
//! read 2026-12-21). The company allows negative stock. Widget is at average cost: 10 received for
//! 1,000.00 on 1 May 2026, 15 delivered on 1 June, on notes that post to no ledger. Closing -5 at
//! 100.00 = -500.00, provisional. Nothing else is posted, so the profit is the closing stock,
//! a loss of 500.00: 15 delivered cost 1,500.00, of which 1,000.00 is not billed yet.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, Decimal, Outcome, Paise, Period, Qty, SignedAmount, StockItemId, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Company, InventoryLine, NegativeStockPolicy, Scenario, StockItem, Unit,
    UnitKind, Voucher, VoucherMode,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    ITEM, KA_BUYER, PURCHASE, SUPPLIER, UNIT, company, invoice, items, ok, plain, widget,
};
use time::macros::date;
use time::{Date, OffsetDateTime};

const GADGET: StockItemId = StockItemId(2);

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn note(api: &mut Api, id: u64, on: Date, item: StockItemId, received: bool, lot: (i64, i64)) {
    let (base, party) = if received {
        (BaseVoucherKind::ReceiptNote, SUPPLIER)
    } else {
        (BaseVoucherKind::DeliveryNote, KA_BUYER)
    };
    let lines: Vec<InventoryLine> = items(lot.0, lot.1 * 100, PURCHASE)
        .into_iter()
        .map(|line| InventoryLine {
            item,
            ledger: None,
            ..line
        })
        .collect();
    ok(api.execute(Command::PostVoucher(Voucher {
        id: VoucherId(id),
        number: Some(format!("N/{id}").into()),
        date: on,
        inventory_lines: lines.into(),
        ..invoice(base, VoucherMode::ItemInvoice, party, None, Vec::new())
    })));
}

fn books() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let company = Company {
        negative_stock: NegativeStockPolicy::Allow,
        ..company()
    };
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&dir.path().join("company.ledgerly"), &company, clock).unwrap();
    for (id, name, kind) in [
        (
            KA_BUYER,
            "Buyer",
            ledgerly_model::ReservedGroup::SundryDebtors,
        ),
        (
            SUPPLIER,
            "Supplier",
            ledgerly_model::ReservedGroup::SundryCreditors,
        ),
    ] {
        ok(api.execute(Command::CreateLedger(plain(id, name, kind))));
    }
    ok(api.execute(Command::CreateUnit(Unit {
        id: UNIT,
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: Some("PCS".to_owned()),
        tally: None,
    })));
    ok(api.execute(Command::CreateStockItem(widget())));
    note(&mut api, 1, date!(2026 - 05 - 01), ITEM, true, (10, 1_000));
    note(&mut api, 2, date!(2026 - 06 - 01), ITEM, false, (15, 3_000));
    (dir, api)
}

fn shown(api: &Api, kind: ReportKind) -> Report {
    match api.report(&params(kind)).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("refused: {u:?}"),
    }
}

/// The provisional amount of a cell, with a reason that names the Widget.
fn provisional(cell: &Cell) -> SignedAmount {
    let Cell::Provisional { amount, reason } = cell else {
        panic!("not provisional: {cell:?}")
    };
    assert!(reason.contains("Widget"), "{reason}");
    *amount
}

fn cells(report: &Report, label: &str) -> Vec<Cell> {
    report
        .rows
        .iter()
        .find(|row| row.label == label)
        .unwrap_or_else(|| panic!("no row {label:?}"))
        .cells
        .clone()
}

#[test]
fn the_statements_show_a_provisional_figure_below_zero() {
    let (_dir, api) = books();
    let five_hundred = Paise::new(50_000);
    // On the profit and loss a closing stock is a credit, so one below zero is a debit; the loss
    // is a debit too.
    let profit = shown(&api, ReportKind::ProfitAndLoss);
    assert_eq!(
        provisional(&cells(&profit, "Closing stock")[0]),
        SignedAmount::dr(five_hundred)
    );
    assert_eq!(
        provisional(&cells(&profit, "Net profit")[0]),
        SignedAmount::dr(five_hundred)
    );
    // On the balance sheet it is a credit among the assets, and the loss of 500.00 beside it is a
    // debit: both sides are nil.
    let sheet = shown(&api, ReportKind::BalanceSheet);
    assert_eq!(
        provisional(&cells(&sheet, "Profit and Loss A/c")[1]),
        SignedAmount::dr(five_hundred)
    );
    for total in &sheet.totals {
        assert_eq!(provisional(total).amount, Paise::ZERO);
    }
}

#[test]
fn the_stock_summary_shows_what_was_consumed() {
    // derived: inwards 10 for 1,000.00, outwards 15 at 0 + 1,000.00 - (-500.00) = 1,500.00, closing
    // -5 for 500.00 on the credit side.
    let (_dir, api) = books();
    let row = cells(&shown(&api, ReportKind::StockSummary), "Widget");
    assert_eq!(provisional(&row[5]), SignedAmount::dr(Paise::new(150_000)));
    assert_eq!(row[6], Cell::Qty(Qty(Decimal::from(-5))));
    assert_eq!(provisional(&row[7]), SignedAmount::cr(Paise::new(50_000)));
}

#[test]
fn an_item_with_no_cost_at_all_is_named_with_what_to_do() {
    // derived: 3 Gadgets delivered that were never received and have no opening stock. No rate
    // exists, so the statements are refused, naming Gadget and never its number in the file.
    let (_dir, mut api) = books();
    ok(api.execute(Command::CreateStockItem(StockItem {
        id: GADGET,
        name: "Gadget".to_owned(),
        ..widget()
    })));
    note(&mut api, 3, date!(2026 - 07 - 01), GADGET, false, (3, 300));
    for kind in [ReportKind::ProfitAndLoss, ReportKind::BalanceSheet] {
        match api.report(&params(kind)).unwrap() {
            Outcome::Unsupported(u) => {
                let words = format!("{} {}", u.what, u.reason);
                assert!(words.contains("'Gadget' is 3 below zero"), "{words}");
                assert!(words.contains("record the missing purchase"), "{words}");
                assert!(!words.contains("StockItemId"), "{words}");
            }
            Outcome::Value(_) => panic!("expected a refusal"),
        }
    }
}
