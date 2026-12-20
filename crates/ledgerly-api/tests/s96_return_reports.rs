//! Round s96: a purchase return in the books and the reports that value stock.
//!
//! Provenance: `derived`. The fixture item is valued at average cost. 10 widgets are bought for
//! 10,000.00 on 5 October 2026 (one price). Returned at that price (4 for 4,000.00) the pool is
//! 6 / 6,000.00 under either reading, so the balance sheet shows a value. Returned at another price
//! (4 for 4,500.00) reading A gives 6 x 1,000.00 = 6,000.00 and reading B 6 / 5,500.00 = 5,500.00:
//! the balance sheet refuses, naming the item and the note. The trial balance and GSTR-1 never
//! needed the stock value, so they show in both.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::Api;
use ledgerly_core::{Outcome, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, Scenario, Voucher, VoucherMode};
use ledgerly_reports::{ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{PURCHASE, SUPPLIER, company_file, invoice, items, save_note};
use time::macros::date;

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2026 - 12 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn post_item_voucher(
    api: &mut Api,
    base: BaseVoucherKind,
    id: u64,
    number: &str,
    back: (i64, i64),
) {
    let draft = invoice(
        base,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    let draft = Voucher {
        id: VoucherId(id),
        inventory_lines: items(back.0, back.1, PURCHASE).into(),
        ..draft
    };
    let _ = save_note(api, number, draft);
}

fn books_with_return(paise: i64) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    post_item_voucher(
        &mut api,
        BaseVoucherKind::Purchase,
        1,
        "P/0001",
        (10, 1_000_000),
    );
    post_item_voucher(
        &mut api,
        BaseVoucherKind::DebitNote,
        2,
        "DN/0001",
        (4, paise),
    );
    (dir, api)
}

#[test]
fn a_return_at_the_purchase_price_shows_the_balance_sheet() {
    let (_dir, api) = books_with_return(400_000);
    for kind in [
        ReportKind::TrialBalance,
        ReportKind::BalanceSheet,
        ReportKind::ProfitAndLoss,
    ] {
        match api.report(&params(kind)).unwrap() {
            Outcome::Value(_) => {}
            Outcome::Unsupported(u) => panic!("refused: {u:?}"),
        }
    }
}

#[test]
fn a_return_at_another_price_refuses_the_balance_sheet_naming_item_and_note() {
    let (_dir, api) = books_with_return(450_000);
    match api.report(&params(ReportKind::TrialBalance)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("trial balance refused: {u:?}"),
    }
    match api.report(&params(ReportKind::BalanceSheet)).unwrap() {
        Outcome::Unsupported(u) => {
            let words = format!("{} {}", u.what, u.reason);
            assert!(words.contains("DN/0001"), "{words}");
            assert!(words.contains("Widget"), "{words}");
        }
        Outcome::Value(_) => panic!("expected a refusal"),
    }
}
