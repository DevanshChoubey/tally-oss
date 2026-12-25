//! Round s111: the Cash Flow Projection, and the drill from the Nett Profit or Nett Loss of the
//! Funds Flow Summary down to the vouchers, over a company file.
//!
//! Provenance: `derived` from the rules of
//! <https://help.tallysolutions.com/tally-prime/accounting-financial-reports/cash-flow-and-projection-report-tally/>
//! and
//! <https://help.tallysolutions.com/tally-prime/accounting-financial-reports/funds-flow-report-tally/>
//! (both read 2026-12-25), worked out by hand from the books below.
//!
//! On 1 April 2026: Bank Dr 10,000, Cash Dr 500, Capital Cr 10,500. The last entry is on 20
//! December 2026, so the columns are December (from the 20th) to March. Bills:
//!
//! ```text
//! B1  buyer     4,000  due 20 Dec 2026   December
//! B2  buyer     1,000  due 31 Jan 2027   January
//! B3  buyer       700  due  1 Dec 2026   overdue (entered 15 November)
//! B4  buyer       300  no due date       in no month
//! S1  supplier  6,000  due 10 Feb 2027   February
//! S2  supplier    900  due  5 Apr 2027   after the year
//!
//!                 Dec      Jan      Feb     Mar
//! Current      10,000   14,000   15,000   9,000
//! Receivables   4,000    1,000        0       0
//! Payables          0        0    6,000       0
//! Nett         14,000   15,000    9,000   9,000
//! ```
//!
//! With cash and overdue bills December starts at 10,500 and receives 4,700, so every balance
//! after it is 1,200 more.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, Date, LedgerId, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, LedgerLine, ReservedGroup,
    Scenario, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::drill::drill_down;
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, DrillKey, Report, ReportFilter, ReportKind, ReportParams,
};
use s23_fixture::{company, ok, plain, vtype};
use time::OffsetDateTime;
use time::macros::date;

const BANK: LedgerId = LedgerId(40);
const CASH: LedgerId = LedgerId(41);
const CAPITAL: LedgerId = LedgerId(42);
const SALES: LedgerId = LedgerId(43);
const BUYING: LedgerId = LedgerId(44);
const BUYER: LedgerId = LedgerId(45);
const SUPPLIER: LedgerId = LedgerId(46);

const LAST: Date = date!(2026 - 12 - 20);

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

/// A journal opening the bill `name` of a party against the sales or the purchases.
fn bill(id: u64, on: Date, name: &str, rupees: i64, due: Option<Date>) -> Voucher {
    let sale = name.starts_with('B');
    let line = |ledger, amount, bills: Vec<BillAllocation>| LedgerLine {
        ledger,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    };
    let new = |amount| {
        vec![BillAllocation {
            kind: BillRefKind::New,
            name: name.to_owned(),
            due_date: due,
            credit_days: None,
            amount,
        }]
    };
    let (dr, cr) = (SignedAmount::dr(rs(rupees)), SignedAmount::cr(rs(rupees)));
    let lines = if sale {
        vec![line(BUYER, dr, new(dr)), line(SALES, cr, Vec::new())]
    } else {
        vec![line(BUYING, dr, Vec::new()), line(SUPPLIER, cr, new(cr))]
    };
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Journal),
        number: Some(format!("{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn books() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(), clock).unwrap();
    let mut bank = plain(BANK, "Bank", ReservedGroup::BankAccounts);
    bank.opening = SignedAmount::dr(rs(10_000));
    let mut cash = plain(CASH, "Cash", ReservedGroup::CashInHand);
    cash.opening = SignedAmount::dr(rs(500));
    let mut capital = plain(CAPITAL, "Capital", ReservedGroup::CapitalAccount);
    capital.opening = SignedAmount::cr(rs(10_500));
    let party = |id, name, kind| {
        let mut ledger = plain(id, name, kind);
        ledger.bill_wise = Some(BillWiseConfig {
            default_credit_days: None,
        });
        ledger
    };
    for l in [
        bank,
        cash,
        capital,
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        plain(BUYING, "Purchases", ReservedGroup::PurchaseAccounts),
        party(BUYER, "Buyer", ReservedGroup::SundryDebtors),
        party(SUPPLIER, "Supplier", ReservedGroup::SundryCreditors),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    let november = date!(2026 - 11 - 15);
    for v in [
        bill(1, november, "B3", 700, Some(date!(2026 - 12 - 01))),
        bill(2, LAST, "B1", 4_000, Some(LAST)),
        bill(3, LAST, "B2", 1_000, Some(date!(2027 - 01 - 31))),
        bill(4, LAST, "B4", 300, None),
        bill(5, LAST, "S1", 6_000, Some(date!(2027 - 02 - 10))),
        bill(6, LAST, "S2", 900, Some(date!(2027 - 04 - 05))),
    ] {
        ok(api.execute(Command::PostVoucher(v)));
    }
    (dir, api)
}

fn params(kind: AnalysisKind, from: Date) -> ReportParams {
    ReportParams {
        kind: ReportKind::Analysis(kind),
        period: Period::new(from, LAST).unwrap(),
        as_of: LAST,
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn projection(api: &Api, all: bool, detail: Detail) -> Report {
    let kind = AnalysisKind::CashFlowProjection {
        cash: all,
        overdue: all,
    };
    ok(api.report(&ReportParams {
        detail,
        ..params(kind, date!(2026 - 04 - 01))
    }))
}

fn rupees(report: &Report, label: &str) -> Vec<i64> {
    let row = report.rows.iter().find(|r| r.label == label);
    let row = row.unwrap_or_else(|| panic!("no {label} in {:#?}", report.rows));
    let cells = row.cells.iter();
    cells
        .map(|c| match c {
            Cell::Signed(p) => p.get() / 100,
            Cell::Empty => 0,
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn each_bill_falls_in_the_month_it_is_due() {
    let (_dir, api) = books();
    let report = projection(&api, false, Detail::Condensed);
    let months: Vec<&str> = report.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(months, ["Dec 2026", "Jan 2027", "Feb 2027", "Mar 2027"]);
    assert_eq!(
        rupees(&report, "Current Balance"),
        [10_000, 14_000, 15_000, 9_000]
    );
    assert_eq!(rupees(&report, "Receivables"), [4_000, 1_000, 0, 0]);
    assert_eq!(rupees(&report, "Payables"), [0, 0, 6_000, 0]);
    assert_eq!(
        rupees(&report, "Nett Balance"),
        [14_000, 15_000, 9_000, 9_000]
    );
    // What is in no month is said, with its amount.
    for note in [
        "Left out, overdue bills: receivable 700.00, payable 0.00.",
        "Left out, bills without a due date: receivable 300.00, payable 0.00.",
        "Left out, bills due after this financial year: receivable 0.00, payable 900.00.",
    ] {
        assert!(report.notes.iter().any(|n| n == note), "{:?}", report.notes);
    }
}

#[test]
fn the_cash_account_and_the_overdue_bills_are_added_when_asked_for() {
    let (_dir, api) = books();
    let report = projection(&api, true, Detail::Detailed);
    assert_eq!(
        rupees(&report, "Current Balance"),
        [10_500, 15_200, 16_200, 10_200]
    );
    assert_eq!(rupees(&report, "Cash-in-Hand"), [500, 0, 0, 0]);
    assert_eq!(rupees(&report, "Overdue Receivables"), [700, 0, 0, 0]);
    assert_eq!(rupees(&report, "Receivables"), [4_700, 1_000, 0, 0]);
    assert_eq!(
        rupees(&report, "Nett Balance"),
        [15_200, 16_200, 10_200, 10_200]
    );
    // The detailed form names the party, the bill and its due date.
    assert_eq!(
        rupees(&report, "Supplier: S1 (10-Feb-2027)"),
        [0, 0, 6_000, 0]
    );
    assert!(!report.notes.iter().any(|n| n.contains("overdue")));
}

/// "You can drill down further from the Nett Profit or Nett Loss till you reach the exact
/// transactions": the Nett Loss of December opens the Profit & Loss A/c of December, its Sales
/// Accounts the ledgers, and Sales its vouchers of that month. December's sales are 4,000 + 1,000
/// + 300 and its purchases 6,000 + 900: a loss of 1,600. November's B3 is not among them.
#[test]
fn the_nett_loss_of_a_month_drills_to_its_transactions() {
    let (_dir, api) = books();
    let mut report = ok(api.report(&params(
        AnalysisKind::FundsFlowSummary,
        date!(2026 - 12 - 01),
    )));
    assert_eq!(rupees(&report, "Nett Loss"), [0, 1_600]);
    for label in ["Nett Loss", "Sales Accounts", "Sales"] {
        let at = report.rows.iter().position(|r| r.label == label).unwrap();
        let next = drill_down(&report, at).unwrap();
        assert_eq!(next.period.from(), date!(2026 - 12 - 01));
        report = ok(api.report(&next));
    }
    let vouchers: Vec<VoucherId> = report
        .rows
        .iter()
        .filter_map(|r| match r.key {
            Some(DrillKey::Voucher(id)) => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(vouchers, [VoucherId(2), VoucherId(3), VoucherId(4)]);
}
