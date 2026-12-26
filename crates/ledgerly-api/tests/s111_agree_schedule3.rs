//! Round s111, review: the Schedule III statements against our own Profit & Loss A/c and Balance
//! Sheet over two years with a tax charge in each.
//!
//! Provenance: `derived`. Schedule III to the Companies Act, 2013, Division I, Part II, page 296 of
//! India Code's copy as on 1 September 2026 (item 123456789/496128 of indiacode.gov.in, read
//! 2026-12-25): X is the tax expense, XV the profit for the period; Part I, instruction 6 B (i)(h):
//! the Surplus is the balance of the statement of profit and loss. By hand, in rupees:
//!
//! ```text
//! 1 April 2026      Cash Dr 20,000, Capital Cr 20,000
//!                                                       2026-27    2027-28
//! Sales, in cash, on 15 June                              9,000     12,000
//! Rent, in cash, on 15 July / 29 February                 2,000      3,000
//! IX   profit before tax                                  7,000      9,000
//! X    current tax, provided for on 31 March              1,500      2,000
//!      deferred tax, a liability                              -        400
//! XI   IX less X                                          5,500      6,600
//! XV   XI + XIV, no discontinuing operations              5,500      6,600
//! Surplus on 31 March                                     5,500     12,100 (5,500 + 6,600)
//! Cash on 31 March         20,000 + 9,000 - 2,000 =      27,000     36,000 (+ 12,000 - 3,000)
//! Short-term provisions                                   1,500      3,500
//! Deferred tax liabilities                                    -        400
//! Total    20,000 + 5,500 + 1,500 =                      27,000     36,000
//!          20,000 + 12,100 + 3,500 + 400
//! ```
//!
//! With "(VII-VIII)" taken by Division I's own numbers XV would be 7,000 and 9,000, and the Surplus
//! would not move by it.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::schedule3_form::{Head, Target};
use ledgerly_api::{
    AnalysisKind, Api, Cell, ColumnSpec, Command, Detail, ExportFormat, Report, ReportFilter,
    ReportKind, ReportParams,
};
use ledgerly_core::{Clock, Date, LedgerId, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, LedgerLine, LineRare, ReservedGroup, Scenario, Voucher, VoucherMode,
    VoucherRare, VoucherStatus,
};
use s23_fixture::{company, group, ok, plain, vtype};
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(40);
const CAPITAL: LedgerId = LedgerId(41);
const SALES: LedgerId = LedgerId(42);
const RENT: LedgerId = LedgerId(43);
const TAX: LedgerId = LedgerId(44);
const DEFERRED: LedgerId = LedgerId(45);
const PROVISION: LedgerId = LedgerId(46);
const LIABILITY: LedgerId = LedgerId(47);

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn journal(id: u64, on: Date, dr: LedgerId, cr: LedgerId, rupees: i64) -> Voucher {
    let line = |ledger, amount| LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: LineRare::new(),
    };
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Journal),
        number: Some(format!("{id}").into()),
        rare: VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(dr, SignedAmount::dr(rs(rupees))),
            line(cr, SignedAmount::cr(rs(rupees))),
        ]
        .into(),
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
    let mut cash = plain(CASH, "Cash", ReservedGroup::CashInHand);
    cash.opening = SignedAmount::dr(rs(20_000));
    let mut capital = plain(CAPITAL, "Capital", ReservedGroup::CapitalAccount);
    capital.opening = SignedAmount::cr(rs(20_000));
    let under_liabilities = ReservedGroup::CurrentLiabilities;
    for l in [
        cash,
        capital,
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        plain(RENT, "Rent", ReservedGroup::IndirectExpenses),
        plain(TAX, "Income tax", ReservedGroup::IndirectExpenses),
        plain(DEFERRED, "Deferred tax", ReservedGroup::IndirectExpenses),
        plain(PROVISION, "Provision for tax", under_liabilities),
        plain(LIABILITY, "Deferred tax liability", under_liabilities),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    let (first, second) = (date!(2027 - 03 - 31), date!(2028 - 03 - 31));
    for v in [
        journal(1, date!(2026 - 06 - 15), CASH, SALES, 9_000),
        journal(2, date!(2026 - 07 - 15), RENT, CASH, 2_000),
        journal(3, first, TAX, PROVISION, 1_500),
        journal(4, date!(2027 - 06 - 15), CASH, SALES, 12_000),
        journal(5, date!(2028 - 02 - 29), RENT, CASH, 3_000),
        journal(6, second, TAX, PROVISION, 2_000),
        journal(7, second, DEFERRED, LIABILITY, 400),
    ] {
        ok(api.execute(Command::PostVoucher(v)));
    }
    let of = |kind| Target::Group(group(kind));
    for (target, head) in [
        (of(ReservedGroup::CapitalAccount), Head::ShareCapital),
        (Target::Ledger(CASH), Head::CashAndCashEquivalents),
        (Target::Ledger(SALES), Head::RevenueFromOperations),
        (of(ReservedGroup::IndirectExpenses), Head::OtherExpenses),
        (Target::Ledger(TAX), Head::CurrentTax),
        (Target::Ledger(DEFERRED), Head::DeferredTax),
        (Target::Ledger(PROVISION), Head::ShortTermProvisions),
        (Target::Ledger(LIABILITY), Head::DeferredTaxLiabilities),
    ] {
        ok(api.set_schedule3_head(target, Some(head)));
    }
    (dir, api)
}

const SHEET: ReportKind = ReportKind::Analysis(AnalysisKind::Schedule3BalanceSheet);
const PROFIT: ReportKind = ReportKind::Analysis(AnalysisKind::Schedule3ProfitAndLoss);

fn asked(kind: ReportKind, from: Date, to: Date) -> ReportParams {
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

fn report(api: &Api, kind: ReportKind, from: Date, to: Date) -> Report {
    ok(api.report(&asked(kind, from, to)))
}

/// The rupees of the first row `label`.
fn row(report: &Report, label: &str) -> Vec<i64> {
    let row = report.rows.iter().find(|r| r.label == label);
    let row = row.unwrap_or_else(|| panic!("no {label} in {:#?}", report.rows));
    let cells = row.cells.iter();
    cells
        .map(|c| match c {
            Cell::Signed(p) => p.get() / 100,
            other => panic!("{label}: {other:?}"),
        })
        .collect()
}

const XV: &str = "XV. Profit (Loss) for the period (XI + XIV)";

#[test]
fn line_xv_is_our_profit_and_the_movement_of_the_surplus() {
    let (_dir, api) = books();
    let first = (date!(2026 - 04 - 01), date!(2027 - 03 - 31));
    let (from, to) = (date!(2027 - 04 - 01), date!(2028 - 03 - 31));
    let profit = report(&api, PROFIT, from, to);
    // This year, then the one before.
    for (label, figures) in [
        ("IX. Profit before tax (VII - VIII)", [9_000, 7_000]),
        ("(1) Current tax", [2_000, 1_500]),
        ("(2) Deferred tax", [400, 0]),
        (
            "XI. Profit (Loss) for the period from continuing operations",
            [6_600, 5_500],
        ),
        (XV, [6_600, 5_500]),
    ] {
        assert_eq!(row(&profit, label), figures, "{label}");
    }
    let said = |note: &str| profit.notes.iter().any(|n| n.contains(note));
    assert!(said("Line XI is IX less X."));
    // Two whole years, the second of 366 days: nothing to warn of.
    assert!(!said("different lengths"), "{:?}", profit.notes);

    // Our own Profit & Loss A/c of each year.
    let ours = report(&api, ReportKind::ProfitAndLoss, from, to);
    assert_eq!(ours.totals, [Cell::Signed(rs(6_600))]);
    let ours = report(&api, ReportKind::ProfitAndLoss, first.0, first.1);
    assert_eq!(ours.totals, [Cell::Signed(rs(5_500))]);

    let sheet = report(&api, SHEET, from, to);
    let surplus = row(&sheet, "(b) Reserves and surplus");
    assert_eq!(surplus, [12_100, 5_500]);
    assert_eq!(surplus[0] - surplus[1], 6_600);
    assert_eq!(row(&sheet, "TOTAL"), [36_000, 27_000]);
    let ours = report(&api, ReportKind::BalanceSheet, from, to);
    assert_eq!(ours.totals.len(), 2);
    for total in &ours.totals {
        assert!(
            matches!(total, Cell::Amount(a) if a.amount == rs(36_000)),
            "{total:?}"
        );
    }

    // The first year's Surplus is all its own: the books opened with none.
    let sheet = report(&api, SHEET, first.0, first.1);
    assert_eq!(row(&sheet, "(b) Reserves and surplus"), [5_500, 0]);
}

/// 1 April to 30 September 2027 has the sale of 12,000 and nothing else; the year before it is
/// whole. Each column says what it covers, and a note that they are not alike, on the report and in
/// the file the command line writes too.
#[test]
fn a_part_of_a_year_beside_a_whole_one_says_so() {
    let (dir, api) = books();
    let (from, to) = (date!(2027 - 04 - 01), date!(2027 - 09 - 30));
    let half = report(&api, PROFIT, from, to);
    let (this, last) = ("01-Apr-2027 to 30-Sep-2027", "01-Apr-2026 to 31-Mar-2027");
    let labels: Vec<&str> = half.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, [this, last]);
    assert_eq!(row(&half, XV), [12_000, 5_500]);
    let note = format!(
        "The two columns cover periods of different lengths, {this} and the whole year {last}, so \
         they cannot be compared like for like."
    );
    assert!(half.notes.contains(&note), "{:?}", half.notes);

    let file = dir.path().join("half.csv");
    ok(api.export_report(&asked(PROFIT, from, to), ExportFormat::Csv, &file));
    let text = std::fs::read_to_string(&file).unwrap();
    for words in [this, last, note.as_str()] {
        assert!(text.contains(words), "{words} in {text}");
    }
}
