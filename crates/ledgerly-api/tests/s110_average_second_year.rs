//! Round s110: average cost in the second year of the books, through the reports.
//!
//! Provenance: `derived`, by hand, from the definition in `ledgerly_stock::avg` ("Year ends", pages
//! read 2026-12-21): the year's pool opens with the last year's closing quantity and value. The
//! Widget is received and delivered on notes with no tracking number, which move stock and post to
//! no ledger:
//! - 2026-27: 100 for 1,000.00, 50 for 600.00 and 80 for 1,200.00 in; 120 and 40 out. 2,800.00 for
//!   230; 70 left: 70 x 2,800 / 230 = 852.1739 -> 852.17.
//! - 2027-28: 30 for 600.00 in, 60 out. 852.17 + 600.00 = 1,452.17 for 100; 40 left: 580.868 ->
//!   580.87. Consumed: 1,452.17 - 580.87 = 871.30.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Decimal, Outcome, Paise, Period, Qty, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, InventoryLine, Scenario, Voucher, VoucherMode};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{KA_BUYER, PURCHASE, SUPPLIER, company_file, invoice, items, ok};
use time::Date;
use time::macros::date;

fn params(kind: ReportKind, from: Date, to: Date) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(from, to).unwrap(),
        as_of: to,
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn note(api: &mut Api, id: u64, on: Date, received: bool, qty: i64, rupees: i64) {
    let (base, party) = if received {
        (BaseVoucherKind::ReceiptNote, SUPPLIER)
    } else {
        (BaseVoucherKind::DeliveryNote, KA_BUYER)
    };
    let lines: Vec<InventoryLine> = items(qty, rupees * 100, PURCHASE)
        .into_iter()
        .map(|line| InventoryLine {
            ledger: None,
            ..line
        })
        .collect();
    ok(api.execute(Command::PostVoucher(Voucher {
        id: VoucherId(id),
        number: Some(format!("N/{id}").into()),
        date: on,
        place_of_supply: None,
        inventory_lines: lines.into(),
        ..invoice(base, VoucherMode::ItemInvoice, party, None, Vec::new())
    })));
}

fn books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    note(&mut api, 1, date!(2026 - 04 - 02), true, 100, 1_000);
    note(&mut api, 2, date!(2026 - 05 - 02), true, 50, 600);
    note(&mut api, 3, date!(2026 - 06 - 02), false, 120, 2_400);
    note(&mut api, 4, date!(2026 - 07 - 02), true, 80, 1_200);
    note(&mut api, 5, date!(2026 - 08 - 02), false, 40, 800);
    note(&mut api, 6, date!(2027 - 05 - 02), true, 30, 600);
    note(&mut api, 7, date!(2027 - 06 - 02), false, 60, 1_200);
    (dir, api)
}

fn shown(api: &Api, p: &ReportParams) -> Report {
    match api.report(p).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("refused: {u:?}"),
    }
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

fn dr(paise: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(paise)))
}

fn cr(paise: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(Paise::new(paise)))
}

fn qty(n: i64) -> Cell {
    Cell::Qty(Qty(Decimal::from(n)))
}

#[test]
fn the_second_year_opens_at_the_first_years_closing_value() {
    let (_dir, api) = books();
    let first = params(
        ReportKind::StockSummary,
        date!(2026 - 04 - 01),
        date!(2027 - 03 - 31),
    );
    let row = cells(&shown(&api, &first), "Widget");
    assert_eq!(row[6..8], [qty(70), dr(85_217)]);
    let second = params(
        ReportKind::StockSummary,
        date!(2027 - 04 - 01),
        date!(2028 - 03 - 31),
    );
    let row = cells(&shown(&api, &second), "Widget");
    assert_eq!(row[0..2], [qty(70), dr(85_217)]);
    assert_eq!(row[2..4], [qty(30), dr(60_000)]);
    assert_eq!(row[4..6], [qty(60), dr(87_130)]);
    assert_eq!(row[6..8], [qty(40), dr(58_087)]);
}

#[test]
fn the_second_years_profit_and_loss_takes_both_values() {
    // derived: opening stock 852.17, closing stock 580.87 (module notes); nothing else is posted.
    let (_dir, api) = books();
    let report = shown(
        &api,
        &params(
            ReportKind::ProfitAndLoss,
            date!(2027 - 04 - 01),
            date!(2028 - 03 - 31),
        ),
    );
    assert_eq!(cells(&report, "Opening stock"), vec![dr(85_217)]);
    assert_eq!(cells(&report, "Closing stock"), vec![cr(58_087)]);
}
