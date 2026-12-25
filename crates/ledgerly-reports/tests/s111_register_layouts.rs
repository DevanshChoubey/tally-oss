//! S111: the columnar view and the extract of a register, and how a register prints.
//!
//! Source, read 2026-12-25: help.tallysolutions.com/how-to-work-with-sales-register-in-tallyprime/
//! ("All items (automatic columns): Displays each ledger account in a separate column", "All items
//! (in one column)", "Group", "Ledger"; the extract "groups the details and displays the totals for
//! each group"). The choices the page leaves open are listed in `ledgerly_reports::register_layouts`.
//!
//! Provenance: `derived` from four sales vouchers of May 2026 by plain addition (rupees):
//!
//! ```text
//! 21  5 May  party Customer One  Dr Customer One 1,180         Cr Sales 1,000, Freight Inward 180
//! 22 10 May  party Customer One  Dr Customer One 500, Rent 10  Cr Sales 510
//! 23 12 May  party Customer One  cancelled, no lines
//! 24 15 May  no party            Dr Cash 200                   Cr Sales 200
//! ```
//!
//! A voucher's amount is its party's: 1,180 + 500 + 0; without a party its debits: 200. Total 1,880.
//! Sales 1,000 + 510 + 200 = 1,710 Cr; Freight Inward 180 Cr; Rent 10 Dr; Cash 200 Dr; Customer One
//! 1,680 Dr. Debits 10 + 200 + 1,680 = 1,890 = 1,710 + 180, the credits.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use ledgerly_core::{Date, LedgerId, Outcome, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, Books, LedgerLine, LineRare, Voucher, VoucherMode, VoucherRare, VoucherStatus,
};
use ledgerly_reports::layouts::{
    Columnar, ColumnarDetail, ColumnarPick, ReportLayout, RestColumns,
};
use ledgerly_reports::print_text::print_text;
use ledgerly_reports::registers::{day_book, register};
use ledgerly_reports::{Cell, ColumnSpec, Detail, DrillKey, Report, ReportKind, ReportParams};
use s26_fixture::*;
use time::macros::date;

fn dr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(n)))
}

fn cr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(rs(n)))
}

fn sale(id: u64, on: Date, party: Option<LedgerId>, lines: &[(LedgerId, SignedAmount)]) -> Voucher {
    let lines: Vec<LedgerLine> = lines
        .iter()
        .map(|(ledger, amount)| LedgerLine {
            rare: LineRare::new(),
            ledger: *ledger,
            amount: *amount,
            bills: vec![].into(),
            cost: vec![].into(),
        })
        .collect();
    Voucher {
        id: VoucherId(id),
        type_id: SALES_TYPE,
        number: Some(format!("S{id}").into()),
        rare: VoucherRare::new(),
        date: on,
        status: if lines.is_empty() {
            VoucherStatus::Cancelled
        } else {
            VoucherStatus::Regular
        },
        mode: VoucherMode::AsVoucher,
        party,
        place_of_supply: None,
        reverse_charge: false,
        reference: (id == 21).then(|| "PO 7".into()),
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines.into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
}

fn with_sales() -> Books {
    let d = |n| SignedAmount::dr(rs(n));
    let c = |n| SignedAmount::cr(rs(n));
    let buyer = Some(CUSTOMER);
    let mut b = books();
    for v in [
        sale(
            21,
            date!(2026 - 05 - 05),
            buyer,
            &[(CUSTOMER, d(1_180)), (SALES, c(1_000)), (FREIGHT, c(180))],
        ),
        sale(
            22,
            date!(2026 - 05 - 10),
            buyer,
            &[(CUSTOMER, d(500)), (RENT, d(10)), (SALES, c(510))],
        ),
        sale(23, date!(2026 - 05 - 12), buyer, &[]),
        sale(
            24,
            date!(2026 - 05 - 15),
            None,
            &[(CASH, d(200)), (SALES, c(200))],
        ),
    ] {
        b.vouchers.insert(v.id, v);
    }
    b
}

fn asked(columns: ColumnSpec, detail: Detail) -> ReportParams {
    ReportParams {
        columns,
        ..params(ReportKind::Register(BaseVoucherKind::Sales), detail)
    }
}

fn run(b: &Books, columns: ColumnSpec, detail: Detail) -> Report {
    match register(b, &asked(columns, detail), BaseVoucherKind::Sales).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn columnar(b: &Books, spec: Columnar) -> Report {
    let columns = ColumnSpec::Layout(ReportLayout::Columnar(spec));
    run(b, columns, Detail::Condensed)
}

fn headings(report: &Report) -> Vec<&str> {
    report.columns.iter().map(|c| c.label.as_str()).collect()
}

/// The cells of voucher `id` after its date, type and number.
fn figures(report: &Report, id: u64) -> &[Cell] {
    let key = Some(DrillKey::Voucher(VoucherId(id)));
    let row = report.rows.iter().find(|r| r.key == key).unwrap();
    &row.cells[3..]
}

#[test]
fn every_ledger_but_the_party_gets_a_column_of_its_own() {
    let b = with_sales();
    let report = columnar(&b, Columnar::default());
    assert_eq!(
        headings(&report),
        [
            "Date",
            "Voucher type",
            "Voucher no.",
            "Amount",
            "Sales",
            "Freight Inward",
            "Rent",
            "Cash",
            "Status"
        ]
    );
    let none = Cell::Empty;
    assert_eq!(
        figures(&report, 21),
        [
            dr(1_180),
            cr(1_000),
            cr(180),
            none.clone(),
            none.clone(),
            none.clone()
        ]
    );
    assert_eq!(
        figures(&report, 22),
        [
            dr(500),
            cr(510),
            none.clone(),
            dr(10),
            none.clone(),
            none.clone()
        ]
    );
    // A cancelled voucher is listed at zero, with nothing on any ledger.
    assert_eq!(
        figures(&report, 23),
        [
            dr(0),
            none.clone(),
            none.clone(),
            none.clone(),
            none.clone(),
            Cell::Text("Cancelled".to_owned())
        ]
    );
    assert_eq!(
        figures(&report, 24),
        [
            dr(200),
            cr(200),
            none.clone(),
            none.clone(),
            dr(200),
            none.clone()
        ]
    );
    assert_eq!(
        report.totals[3..],
        [dr(1_880), cr(1_710), cr(180), dr(10), dr(200), none]
    );
}

#[test]
fn all_the_ledgers_fit_in_one_column() {
    let b = with_sales();
    let spec = Columnar {
        rest: RestColumns::One,
        ..Columnar::default()
    };
    let report = columnar(&b, spec);
    assert_eq!(headings(&report)[3..], ["Amount", "All ledgers", "Status"]);
    // 1,000 + 180; 510 - 10; and 200 Cr against 200 Dr, which nets to nil.
    assert_eq!(figures(&report, 21)[1], cr(1_180));
    assert_eq!(figures(&report, 22)[1], cr(500));
    assert_eq!(figures(&report, 24)[1], dr(0));
    // 1,180 + 500.
    assert_eq!(report.totals[4], cr(1_680));
}

#[test]
fn a_picked_group_and_ledger_stand_beside_the_others() {
    let b = with_sales();
    let spec = Columnar {
        picked: vec![
            ColumnarPick::Group(SALES_ACCOUNTS),
            ColumnarPick::Ledger(CASH),
        ],
        rest: RestColumns::One,
        details: vec![ColumnarDetail::Reference],
    };
    let report = columnar(&b, spec);
    let group = b.masters.groups[&SALES_ACCOUNTS].name.as_str();
    assert_eq!(
        headings(&report)[3..],
        [
            "Reference",
            "Amount",
            group,
            "Cash",
            "Other ledgers",
            "Status"
        ]
    );
    assert_eq!(figures(&report, 21)[0], Cell::Text("PO 7".to_owned()));
    assert_eq!(figures(&report, 22)[0], Cell::Empty);
    // The others: Freight Inward 180 Cr and Rent 10 Dr; the picked ledgers are not counted again.
    assert_eq!(report.totals[5..8], [cr(1_710), dr(200), cr(170)]);
}

#[test]
fn a_picked_group_counts_the_party() {
    let b = with_sales();
    let spec = Columnar {
        picked: vec![ColumnarPick::Group(SUNDRY_DEBTORS)],
        rest: RestColumns::Hidden,
        details: Vec::new(),
    };
    let report = columnar(&b, spec);
    assert_eq!(headings(&report).len(), 6);
    assert_eq!(report.totals[3..5], [dr(1_880), dr(1_680)]);
}

#[test]
fn the_extract_gives_each_group_and_then_its_ledgers() {
    let b = with_sales();
    let layout = || ColumnSpec::Layout(ReportLayout::Extract);
    let groups = run(&b, layout(), Detail::Condensed);
    let none = Cell::Empty;
    let got: Vec<_> = groups
        .rows
        .iter()
        .map(|r| (r.key.clone().unwrap(), r.cells.clone()))
        .collect();
    let group = DrillKey::Group;
    assert_eq!(
        got,
        [
            (group(DIRECT_EXPENSES), vec![none.clone(), cr(180)]),
            (group(INDIRECT_EXPENSES), vec![dr(10), none.clone()]),
            (group(SALES_ACCOUNTS), vec![none.clone(), cr(1_710)]),
            (group(CASH_IN_HAND), vec![dr(200), none.clone()]),
            (group(SUNDRY_DEBTORS), vec![dr(1_680), none]),
        ]
    );
    assert_eq!(groups.totals, [dr(1_890), cr(1_890)]);

    let ledgers = run(&b, layout(), Detail::Detailed);
    // Each of the five groups has one ledger here.
    assert_eq!(ledgers.rows.len(), 10);
    assert_eq!(ledgers.rows[5].label, "Sales");
    assert_eq!(ledgers.rows[5].cells, [Cell::Empty, cr(1_710)]);
    assert_eq!(ledgers.totals, groups.totals);
}

#[test]
fn a_register_prints_its_amounts_bare_and_leaves_out_what_says_nothing() {
    let mut b = with_sales();
    let printed = print_text(&run(&b, ColumnSpec::Single, Detail::Condensed)).unwrap();
    // One voucher type, so its column says nothing; one voucher is cancelled, so Status stays.
    assert_eq!(
        printed.headings,
        ["Particulars", "Date", "Voucher no.", "Amount", "Status"]
    );
    assert_eq!(
        printed.rows[0].cells,
        ["Customer One", "05-May-2026", "S21", "1,180.00", ""]
    );
    assert_eq!(printed.rows[4].cells[3], "1,880.00");

    b.vouchers.remove(&VoucherId(23));
    let text = print_text(&columnar(&b, Columnar::default())).unwrap();
    assert_eq!(text.headings.last().unwrap(), "Cash");
    // A ledger's column writes the side.
    assert_eq!(text.rows[0].cells[4], "1,000.00 Cr");
}

#[test]
fn a_layout_of_another_report_is_refused() {
    let b = with_sales();
    let params = asked(
        ColumnSpec::Layout(ReportLayout::AgeByBillDate),
        Detail::Condensed,
    );
    let refused = register(&b, &params, BaseVoucherKind::Sales).unwrap();
    assert!(matches!(refused, Outcome::Unsupported(_)), "{refused:?}");
    let params = ReportParams {
        kind: ReportKind::DayBook,
        columns: ColumnSpec::Layout(ReportLayout::Extract),
        ..params
    };
    let refused = day_book(&b, &params).unwrap();
    assert!(matches!(refused, Outcome::Unsupported(_)), "{refused:?}");
}
