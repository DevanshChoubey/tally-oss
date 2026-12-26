//! Round s111: goods returned to a supplier under FIFO, in every report that shows closing stock.
//!
//! Provenance: `derived`, by hand, from the readings in `ledgerly_stock::returns`. The Widget is
//! valued at FIFO: 10 for 1,000.00 on 5 May 2026 and 10 for 1,200.00 on 10 May, 5 returned for
//! 600.00 on 12 May. All data is fictional.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, LedgerId, Outcome, Paise, Period, SignedAmount, StockItemId, VoucherId};
use ledgerly_model::{BaseVoucherKind, Scenario, StockItem, ValuationMethod, Voucher, VoucherMode};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    KA_BUYER, PURCHASE, SALES, SUPPLIER, company_file, invoice, items, ok, save_note, widget,
};
use time::macros::date;

const GADGET: StockItemId = StockItemId(2);

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

/// Saves `qty` of `item` for `paise` on `on` with the party and ledger of `with`.
fn post(
    api: &mut Api,
    id: u64,
    base: BaseVoucherKind,
    with: (LedgerId, LedgerId),
    on: Date,
    (item, qty, paise): (StockItemId, i64, i64),
) {
    let (party, ledger) = with;
    let mut lines = items(qty, paise, ledger);
    lines[0].item = item;
    let draft = Voucher {
        id: VoucherId(id),
        date: on,
        inventory_lines: lines.into(),
        ..invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new())
    };
    let _ = save_note(api, &format!("V/{id:04}"), draft);
}

const BOUGHT: (LedgerId, LedgerId) = (SUPPLIER, PURCHASE);
const SOLD: (LedgerId, LedgerId) = (KA_BUYER, SALES);

fn books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(StockItem {
        valuation: ValuationMethod::Fifo,
        ..widget()
    })));
    ok(api.execute(Command::CreateStockItem(StockItem {
        id: GADGET,
        name: "Gadget".to_owned(),
        ..widget()
    })));
    let w = s23_fixture::ITEM;
    let buy = BaseVoucherKind::Purchase;
    post(
        &mut api,
        1,
        buy,
        BOUGHT,
        date!(2026 - 05 - 05),
        (w, 10, 100_000),
    );
    post(
        &mut api,
        2,
        buy,
        BOUGHT,
        date!(2026 - 05 - 10),
        (w, 10, 120_000),
    );
    let note = BaseVoucherKind::DebitNote;
    post(
        &mut api,
        3,
        note,
        BOUGHT,
        date!(2026 - 05 - 12),
        (w, 5, 60_000),
    );
    (dir, api)
}

fn shown(api: &Api, kind: ReportKind) -> Report {
    match api.report(&params(kind)).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("refused: {u:?}"),
    }
}

/// The amounts on the rows labelled `label`, in paise.
fn amounts(report: &Report, label: &str) -> Vec<Paise> {
    report
        .rows
        .iter()
        .filter(|row| row.label == label)
        .flat_map(|row| &row.cells)
        .filter_map(|cell| match cell {
            Cell::Amount(a) => Some(a.amount),
            Cell::Signed(p) => Some(*p),
            Cell::Qty(_)
            | Cell::Text(_)
            | Cell::Date(_)
            | Cell::Empty
            | Cell::Unsupported(_)
            | Cell::Provisional { .. } => None,
        })
        .collect()
}

fn reason(cell: &Cell) -> &str {
    match cell {
        Cell::Unsupported(u) => &u.reason,
        Cell::Amount(_)
        | Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Text(_)
        | Cell::Date(_)
        | Cell::Empty
        | Cell::Provisional { .. } => panic!("expected a refusal, got {cell:?}"),
    }
}

#[test]
fn once_the_goods_are_sold_every_report_has_the_one_closing_stock() {
    // derived: the 15 left are sold on 15 May and 8 bought for 1,100.00 on 20 May (with 18%
    // GST 1,298.00, whole rupees, so the invoice needs no rounding). None of the goods of before the
    // note is left in any reading, so the closing stock is 1,100.00 = 110,000 paise in
    // the stock summary, the godown summary, the profit and loss, the balance sheet and the
    // ratio analysis.
    let (_dir, mut api) = books();
    let w = s23_fixture::ITEM;
    let sale = BaseVoucherKind::Sales;
    post(
        &mut api,
        4,
        sale,
        SOLD,
        date!(2026 - 05 - 15),
        (w, 15, 300_000),
    );
    let buy = BaseVoucherKind::Purchase;
    post(
        &mut api,
        5,
        buy,
        BOUGHT,
        date!(2026 - 05 - 20),
        (w, 8, 110_000),
    );
    let value = Paise::new(110_000);
    for kind in [ReportKind::StockSummary, ReportKind::GodownSummary] {
        let report = shown(&api, kind);
        assert_eq!(report.totals[7], Cell::Amount(SignedAmount::dr(value)));
    }
    for (kind, label) in [
        (ReportKind::ProfitAndLoss, "Closing stock"),
        (ReportKind::BalanceSheet, "Closing stock"),
        (
            ReportKind::Analysis(AnalysisKind::RatioAnalysis),
            "Stock-in-Hand",
        ),
    ] {
        let report = shown(&api, kind);
        let found = amounts(&report, label);
        assert!(found.contains(&value), "{label}: {found:?}");
    }
}

#[test]
fn a_refused_item_stops_the_statements_and_only_its_own_stock_figures() {
    // derived: the 15 left are in stock: 5 / 500.00 + 10 / 1,200.00 = 1,700.00 as an issue, or
    // 1,600.00 off either purchase (400.00 + 1,200.00, or 1,000.00 + 600.00). Gadget, average cost,
    // is 4 for 200.00. The three stock reports show Gadget's 200.00 and the Widget's 15 with the
    // reason; no total leaves the Widget out; the statements, which need every item, refuse with
    // the same reason.
    let (_dir, mut api) = books();
    let buy = BaseVoucherKind::Purchase;
    post(
        &mut api,
        4,
        buy,
        BOUGHT,
        date!(2026 - 05 - 20),
        (GADGET, 4, 20_000),
    );
    let same = |words: &str| {
        for part in ["V/0003", "'Widget'", "1700.00", "1600.00", "100.00 apart"] {
            assert!(words.contains(part), "{part}: {words}");
        }
    };
    for kind in [ReportKind::StockSummary, ReportKind::GodownSummary] {
        let report = shown(&api, kind);
        let row = |label: &str| report.rows.iter().find(|r| r.label == label).unwrap();
        assert!(amounts(&report, "Gadget").contains(&Paise::new(20_000)));
        same(reason(&row("Widget").cells[7]));
        assert!(reason(&report.totals[7]).contains("Widget"));
    }
    // The ratio analysis reads its stock from the balance sheet, and gives its reason there.
    let ratios = shown(&api, ReportKind::Analysis(AnalysisKind::RatioAnalysis));
    let stock = ratios.rows.iter().find(|r| r.label == "Stock-in-Hand");
    same(reason(&stock.unwrap().cells[0]));
    for kind in [ReportKind::ProfitAndLoss, ReportKind::BalanceSheet] {
        match api.report(&params(kind.clone())).unwrap() {
            Outcome::Unsupported(u) => same(&format!("{} {}", u.what, u.reason)),
            Outcome::Value(_) => panic!("{kind:?} leaves the Widget out"),
        }
    }
}
