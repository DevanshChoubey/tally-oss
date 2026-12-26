//! Round s111: a purchase return with items over two years of books, at average cost and FIFO.
//!
//! Provenance: `derived` by hand beside each figure. One purchase price for the item, so the two
//! readings of a return (`ledgerly_stock::returns`) agree. All data is fictional.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, GstFiling};
use ledgerly_core::{Date, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Scenario, ValuationMethod, Voucher, VoucherMode};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    COMPANY, KA_BUYER, PURCHASE, SALES, SUPPLIER, company_file, gstin_of, invoice, items, ok,
    save_note, widget,
};
use time::macros::date;

fn report(api: &Api, kind: ReportKind, from: Date, to: Date) -> Report {
    ok(api.report(&ReportParams {
        kind,
        period: Period::new(from, to).unwrap(),
        as_of: to,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }))
}

fn cell(report: &Report, label: &str, at: usize) -> Cell {
    let row = report.rows.iter().find(|r| r.label == label);
    row.unwrap_or_else(|| panic!("no row {label}")).cells[at].clone()
}

fn dr(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(rupees * 100)))
}

/// `qty` Widgets for `rupees` in all.
fn post(api: &mut Api, id: u64, base: BaseVoucherKind, on: Date, qty: i64, rupees: i64) {
    let (party, ledger): (LedgerId, LedgerId) = if base == BaseVoucherKind::Sales {
        (KA_BUYER, SALES)
    } else {
        (SUPPLIER, PURCHASE)
    };
    let supplier = party == SUPPLIER;
    let draft = Voucher {
        id: VoucherId(id),
        date: on,
        reference: supplier.then(|| if id == 4 { "SUP-4" } else { "SUP-1" }.into()),
        reference_date: supplier.then_some(date!(2027 - 03 - 05)),
        inventory_lines: items(qty, rupees * 100, ledger).into(),
        ..invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new())
    };
    let _ = save_note(api, &format!("V/{id}"), draft);
}

/// Bought 10 for 1,000.00 each on 5 March 2027, sold 4 for 1,500.00 each on 20 March, 2 sent back
/// at 1,000.00 on 10 April 2027, 3 more bought at 1,000.00 on 12 April.
///
/// 31 March: 6 left = 6,000. Profit of 2026-27: 6,000 + 6,000 - 10,000 = 2,000 (4 x 500).
/// 30 April: 6 - 2 + 3 = 7 = 7,000. Purchases of April 3,000 - 2,000 = 1,000, so April's profit is
/// 7,000 - 6,000 - 1,000 = nil: sending goods back at cost earns nothing.
/// April's credit: 9% of 3,000 is 270 a head less 9% of 2,000, 180: 90 a head.
#[test]
fn goods_bought_in_one_year_and_sent_back_in_the_next() {
    for method in [ValuationMethod::AverageCost, ValuationMethod::Fifo] {
        let (_dir, mut api) = company_file();
        ok(api.set_gst_filing(GstFiling::Monthly));
        let mut item = widget();
        item.valuation = method;
        ok(api.execute(Command::AlterStockItem(item)));
        post(
            &mut api,
            1,
            BaseVoucherKind::Purchase,
            date!(2027 - 03 - 05),
            10,
            10_000,
        );
        post(
            &mut api,
            2,
            BaseVoucherKind::Sales,
            date!(2027 - 03 - 20),
            4,
            6_000,
        );
        post(
            &mut api,
            3,
            BaseVoucherKind::DebitNote,
            date!(2027 - 04 - 10),
            2,
            2_000,
        );
        post(
            &mut api,
            4,
            BaseVoucherKind::Purchase,
            date!(2027 - 04 - 12),
            3,
            3_000,
        );
        for (from, to, stock, profit) in [
            (date!(2026 - 04 - 01), date!(2027 - 03 - 31), 6_000, 2_000),
            (date!(2027 - 04 - 01), date!(2027 - 04 - 30), 7_000, 0),
        ] {
            let summary = report(&api, ReportKind::StockSummary, from, to);
            assert_eq!(cell(&summary, "Widget", 7), dr(stock), "{method:?} {to}");
            let pl = report(&api, ReportKind::ProfitAndLoss, from, to);
            let nett = Cell::Signed(Paise::new(profit * 100));
            assert_eq!(cell(&pl, "Net profit", 0), nett, "{method:?} {to}");
            let bs = report(&api, ReportKind::BalanceSheet, from, to);
            assert_eq!(cell(&bs, "Closing stock", 1), dr(stock), "{method:?} {to}");
        }
        let april = Period::new(date!(2027 - 04 - 01), date!(2027 - 04 - 30)).unwrap();
        let w = ok(api.gstr3b(&gstin_of(COMPANY), april));
        let Outcome::Value(table_4) = w.itc_table_4 else {
            panic!("{:?}", w.itc_table_4);
        };
        assert_eq!(table_4.all_other.central, Paise::new(9_000));
        assert_eq!(table_4.all_other.state_ut, Paise::new(9_000));
    }
}
