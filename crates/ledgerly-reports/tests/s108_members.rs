//! Round s108: the reports of a group company, summed from the reports of its members.
//!
//! Sources, read 2026-12-21: the group company page
//! (<https://help.tallysolutions.com/tally-prime/tally-company/group-company-tally/>) and the Balance
//! Sheet page (<https://help.tallysolutions.com/balance-sheet-tally/>): the group's report
//! consolidates its members and Auto Column, Member Companies, compares them. The pages are silent
//! on ledgers of one name in two members and on balances between members, so ours (module notes of
//! `ledgerly_reports::members`): rows are matched by kind and by the names from the top row down.
//!
//! The members' reports are written here by hand (fictional figures, in paise), so every expected
//! value is `derived` by the working beside it.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{DrCr, Outcome, Paise, Period, SignedAmount, Unsupported};
use ledgerly_model::Scenario;
use ledgerly_reports::members::{
    BETWEEN_NOTE, MemberLayout, MemberReport, TOTAL_LABEL, consolidate,
};
use ledgerly_reports::{
    Cell, ColumnHeader, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams,
    ReportRow, RowKind,
};
use time::macros::date;

fn dr(paise: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(paise)))
}

fn cr(paise: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(Paise::new(paise)))
}

fn line(label: &str, depth: u8, kind: RowKind, cells: Vec<Cell>) -> ReportRow {
    ReportRow {
        key: None,
        label: label.to_owned(),
        depth,
        kind,
        cells,
    }
}

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2026 - 09 - 30)).unwrap(),
        as_of: date!(2026 - 09 - 30),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn headers(labels: &[&str]) -> Vec<ColumnHeader> {
    labels
        .iter()
        .map(|label| ColumnHeader {
            label: (*label).to_owned(),
            period: None,
        })
        .collect()
}

fn member(
    name: &str,
    (title, columns): (&str, &[&str]),
    rows: Vec<ReportRow>,
    totals: Vec<Cell>,
) -> MemberReport {
    MemberReport {
        name: name.to_owned(),
        report: Report {
            title: title.to_owned(),
            params: params(ReportKind::TrialBalance),
            columns: headers(columns),
            rows,
            totals,
            notes: vec!["Scenario: Actual.".to_owned()],
        },
    }
}

fn value(outcome: Outcome<Report>) -> Report {
    match outcome {
        Outcome::Value(report) => report,
        other @ Outcome::Unsupported(_) => panic!("expected a report, got {other:?}"),
    }
}

fn refusal(outcome: Outcome<Report>) -> Unsupported {
    match outcome {
        Outcome::Unsupported(refused) => refused,
        other @ Outcome::Value(_) => panic!("expected a refusal, got {other:?}"),
    }
}

fn labels(report: &Report) -> Vec<&str> {
    report.rows.iter().map(|r| r.label.as_str()).collect()
}

fn cells_of<'a>(report: &'a Report, label: &str) -> &'a [Cell] {
    &report.rows.iter().find(|r| r.label == label).unwrap().cells
}

const TB: (&str, &[&str]) = ("Trial Balance", &["Debit", "Credit"]);
const BS: (&str, &[&str]) = ("Balance Sheet", &["Liabilities", "Assets"]);
const PL: (&str, &[&str]) = ("Profit and loss account", &["01-Apr-2026 to 30-Sep-2026"]);

/// Member A: Cash 700.00 (Dr), Capital 700.00 (Cr). Member B: Cash 200.00, a ledger Debtors
/// 300.00 that only B has, Capital 500.00.
fn tb_members() -> Vec<MemberReport> {
    let first = member(
        "Alpha",
        TB,
        vec![
            line(
                "Current Assets",
                0,
                RowKind::Group,
                vec![dr(70_000), Cell::Empty],
            ),
            line("Cash", 1, RowKind::Ledger, vec![dr(70_000), Cell::Empty]),
            line(
                "Capital Account",
                0,
                RowKind::Group,
                vec![Cell::Empty, cr(70_000)],
            ),
            line("Capital", 1, RowKind::Ledger, vec![Cell::Empty, cr(70_000)]),
        ],
        vec![dr(70_000), cr(70_000)],
    );
    let second = member(
        "Beta",
        TB,
        vec![
            line(
                "Current Assets",
                0,
                RowKind::Group,
                vec![dr(50_000), Cell::Empty],
            ),
            line("Cash", 1, RowKind::Ledger, vec![dr(20_000), Cell::Empty]),
            line("Debtors", 1, RowKind::Ledger, vec![dr(30_000), Cell::Empty]),
            line(
                "Capital Account",
                0,
                RowKind::Group,
                vec![Cell::Empty, cr(50_000)],
            ),
            line("Capital", 1, RowKind::Ledger, vec![Cell::Empty, cr(50_000)]),
        ],
        vec![dr(50_000), cr(50_000)],
    );
    vec![first, second]
}

#[test]
fn trial_balance_adds_shared_ledgers_and_keeps_the_one_only_a_member_has() {
    // derived: Current Assets 700.00 + 500.00 = 1,200.00 Dr; Cash 700.00 + 200.00 = 900.00 Dr;
    // Debtors only Beta's 300.00 Dr; Capital 700.00 + 500.00 = 1,200.00 Cr; totals add the same.
    let report = value(
        consolidate(
            &params(ReportKind::TrialBalance),
            &tb_members(),
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(
        labels(&report),
        vec![
            "Current Assets",
            "Cash",
            "Debtors",
            "Capital Account",
            "Capital"
        ]
    );
    assert_eq!(
        cells_of(&report, "Current Assets"),
        [dr(120_000), Cell::Empty]
    );
    assert_eq!(cells_of(&report, "Cash"), [dr(90_000), Cell::Empty]);
    assert_eq!(cells_of(&report, "Debtors"), [dr(30_000), Cell::Empty]);
    assert_eq!(cells_of(&report, "Capital"), [Cell::Empty, cr(120_000)]);
    assert_eq!(report.totals, vec![dr(120_000), cr(120_000)]);
    assert_eq!(report.columns, headers(&["Debit", "Credit"]));
    assert_eq!(
        report.notes,
        vec!["Scenario: Actual.".to_owned(), BETWEEN_NOTE.to_owned()]
    );
}

#[test]
fn trial_balance_columns_hold_each_members_own_cells_then_the_total() {
    // derived: Alpha's Cash is its own 700.00 Dr; Beta's 200.00 Dr; the total column 900.00 Dr.
    // Debtors is blank under Alpha, which does not have it.
    let members = tb_members();
    let report = value(
        consolidate(
            &params(ReportKind::TrialBalance),
            &members,
            MemberLayout::ByMember,
        )
        .unwrap(),
    );
    let names: Vec<&str> = report.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "Alpha Debit",
            "Alpha Credit",
            "Beta Debit",
            "Beta Credit",
            "Total Debit",
            "Total Credit"
        ]
    );
    assert_eq!(
        cells_of(&report, "Cash"),
        [
            dr(70_000),
            Cell::Empty,
            dr(20_000),
            Cell::Empty,
            dr(90_000),
            Cell::Empty
        ]
    );
    assert_eq!(
        cells_of(&report, "Debtors"),
        [
            Cell::Empty,
            Cell::Empty,
            dr(30_000),
            Cell::Empty,
            dr(30_000),
            Cell::Empty
        ]
    );
    assert_eq!(report.totals.len(), 6);
    assert_eq!(TOTAL_LABEL, "Total");
    for (index, own) in members.iter().enumerate() {
        let offset = index * 2;
        assert_eq!(report.totals[offset..offset + 2], own.report.totals[..]);
    }
}

#[test]
fn a_ledger_one_member_owes_and_the_other_is_owed_keeps_both_sides_and_the_totals() {
    // derived: the group's report is the sum of the members' own reports, and balances between
    // members are not removed (`BETWEEN_NOTE`: "what one member owes another shows in both").
    // Alpha has Loan Dr 100.00 and Beta Loan Cr 100.00, so Loan shows Dr 100.00 and Cr 100.00.
    // Debits: Loan 100.00 + Cash 700.00 + 600.00 = 1,400.00; credits: Loan 100.00 + Capital 800.00 +
    // 500.00 = 1,400.00; the members' own totals add to the same: 800.00 + 600.00 a side.
    let first = member(
        "Alpha",
        TB,
        vec![
            line("Loan", 0, RowKind::Ledger, vec![dr(10_000), Cell::Empty]),
            line("Capital", 0, RowKind::Ledger, vec![Cell::Empty, cr(80_000)]),
            line("Cash", 0, RowKind::Ledger, vec![dr(70_000), Cell::Empty]),
        ],
        vec![dr(80_000), cr(80_000)],
    );
    let second = member(
        "Beta",
        TB,
        vec![
            line("Loan", 0, RowKind::Ledger, vec![Cell::Empty, cr(10_000)]),
            line("Capital", 0, RowKind::Ledger, vec![Cell::Empty, cr(50_000)]),
            line("Cash", 0, RowKind::Ledger, vec![dr(60_000), Cell::Empty]),
        ],
        vec![dr(60_000), cr(60_000)],
    );
    let report = value(
        consolidate(
            &params(ReportKind::TrialBalance),
            &[first, second],
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(cells_of(&report, "Loan"), [dr(10_000), cr(10_000)]);
    assert_eq!(report.totals, vec![dr(140_000), cr(140_000)]);
}

/// Current Assets holding Cash and Bank, then Capital, in rupees given as paise: `cells` are those
/// of Current Assets, Cash and Bank, and `capital` and `total` the capital and each side's total.
fn two_sided(name: &str, cells: [Vec<Cell>; 3], capital: i64, total: i64) -> MemberReport {
    let [assets, cash, bank] = cells;
    let owned = || vec![Cell::Empty, cr(capital)];
    member(
        name,
        TB,
        vec![
            line("Current Assets", 0, RowKind::Group, assets),
            line("Cash", 1, RowKind::Ledger, cash),
            line("Bank", 1, RowKind::Ledger, bank),
            line("Capital Account", 0, RowKind::Group, owned()),
            line("Capital", 1, RowKind::Ledger, owned()),
        ],
        vec![dr(total), cr(total)],
    )
}

/// Alpha: Cash Dr 1,000.00 and an overdrawn Bank Cr 200.00 under Current Assets, Capital Cr 800.00.
fn overdrawn_alpha() -> MemberReport {
    two_sided(
        "Alpha",
        [
            vec![dr(100_000), cr(20_000)],
            vec![dr(100_000), Cell::Empty],
            vec![Cell::Empty, cr(20_000)],
        ],
        80_000,
        100_000,
    )
}

#[test]
fn one_member_and_an_empty_one_give_the_first_members_trial_balance() {
    // derived: Beta has no row and nil totals, so every row and total is Alpha's own: Current Assets
    // Dr 1,000.00 and Cr 200.00 (not Dr 800.00), and 1,000.00 a side (Cr 200.00 + 800.00).
    let alpha = overdrawn_alpha();
    let beta = member("Beta", TB, Vec::new(), vec![dr(0), cr(0)]);
    let report = value(
        consolidate(
            &params(ReportKind::TrialBalance),
            &[alpha.clone(), beta],
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(report.rows, alpha.report.rows);
    assert_eq!(report.totals, alpha.report.totals);
    assert_eq!(
        cells_of(&report, "Current Assets"),
        [dr(100_000), cr(20_000)]
    );
}

#[test]
fn a_group_with_ledgers_on_both_sides_keeps_the_sum_of_each_side() {
    // derived: Beta has Cash Dr 200.00 and Bank Dr 300.00 (Current Assets Dr 500.00), Capital Cr
    // 500.00. Group, side by side: Cash Dr 1,000.00 + 200.00 = 1,200.00; Bank Dr 300.00 and Cr
    // 200.00; Current Assets Dr 1,000.00 + 500.00 = 1,500.00 and Cr 200.00, which is its ledgers' Dr
    // 1,200.00 + 300.00 and Cr 200.00; Capital Cr 1,300.00. Debits 1,500.00 = credits 200.00 +
    // 1,300.00 = the members' totals 1,000.00 + 500.00.
    let beta = two_sided(
        "Beta",
        [
            vec![dr(50_000), Cell::Empty],
            vec![dr(20_000), Cell::Empty],
            vec![dr(30_000), Cell::Empty],
        ],
        50_000,
        50_000,
    );
    let report = value(
        consolidate(
            &params(ReportKind::TrialBalance),
            &[overdrawn_alpha(), beta],
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(
        cells_of(&report, "Current Assets"),
        [dr(150_000), cr(20_000)]
    );
    assert_eq!(cells_of(&report, "Cash"), [dr(120_000), Cell::Empty]);
    assert_eq!(cells_of(&report, "Bank"), [dr(30_000), cr(20_000)]);
    assert_eq!(cells_of(&report, "Capital"), [Cell::Empty, cr(130_000)]);
    assert_eq!(report.totals, vec![dr(150_000), cr(150_000)]);
}

#[test]
fn a_group_only_one_member_has_does_not_split_another_groups_rows() {
    // derived: Alpha has Sales Accounts > Sales, Service income; Beta has Sales Accounts > Sales and
    // Direct Incomes > Commission. Service income belongs to Sales Accounts, so Direct Incomes
    // comes after it: the rows under each group add to it (Sales Accounts 100.00 + 50.00 + 40.00 =
    // 190.00; Direct Incomes 10.00).
    let credit = |label: &str, depth: u8, kind: RowKind, paise: i64| {
        line(label, depth, kind, vec![Cell::Empty, cr(paise)])
    };
    let cash = |paise: i64| line("Cash", 0, RowKind::Ledger, vec![dr(paise), Cell::Empty]);
    let alpha = member(
        "Alpha",
        TB,
        vec![
            credit("Sales Accounts", 0, RowKind::Group, 15_000),
            credit("Sales", 1, RowKind::Ledger, 10_000),
            credit("Service income", 1, RowKind::Ledger, 5_000),
            cash(15_000),
        ],
        vec![dr(15_000), cr(15_000)],
    );
    let beta = member(
        "Beta",
        TB,
        vec![
            credit("Sales Accounts", 0, RowKind::Group, 4_000),
            credit("Sales", 1, RowKind::Ledger, 4_000),
            credit("Direct Incomes", 0, RowKind::Group, 1_000),
            credit("Commission", 1, RowKind::Ledger, 1_000),
            cash(5_000),
        ],
        vec![dr(5_000), cr(5_000)],
    );
    let report = value(
        consolidate(
            &params(ReportKind::TrialBalance),
            &[alpha, beta],
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(
        labels(&report),
        vec![
            "Sales Accounts",
            "Sales",
            "Service income",
            "Direct Incomes",
            "Commission",
            "Cash"
        ]
    );
    assert_eq!(
        cells_of(&report, "Sales Accounts"),
        [Cell::Empty, cr(19_000)]
    );
    assert_eq!(
        cells_of(&report, "Direct Incomes"),
        [Cell::Empty, cr(1_000)]
    );
}

fn sheet_member(
    name: &str,
    capital: Cell,
    assets: Cell,
    profit: Cell,
    totals: Vec<Cell>,
) -> MemberReport {
    member(
        name,
        BS,
        vec![
            line(
                "Capital Account",
                0,
                RowKind::Group,
                vec![capital, Cell::Empty],
            ),
            line(
                "Current Assets",
                0,
                RowKind::Group,
                vec![Cell::Empty, assets],
            ),
            line("Profit & Loss A/c", 0, RowKind::Item, profit_cells(profit)),
        ],
        totals,
    )
}

/// A profit and loss row stands on the liabilities side with a credit and on the assets side with
/// a debit.
fn profit_cells(profit: Cell) -> Vec<Cell> {
    let credit = matches!(&profit, Cell::Amount(amount) if amount.side == DrCr::Cr);
    if credit {
        vec![profit, Cell::Empty]
    } else {
        vec![Cell::Empty, profit]
    }
}

#[test]
fn balance_sheet_row_that_takes_its_side_from_its_sign_goes_by_the_sum() {
    // derived: Alpha: Capital Cr 1,000.00, Current Assets Dr 800.00, Profit & Loss A/c Dr 200.00
    // (a loss, on the assets side): both sides 1,000.00. Beta: Capital Cr 900.00, Current Assets
    // Dr 1,300.00, Profit & Loss A/c Cr 400.00 (a profit, on the liabilities side): both sides
    // 1,300.00. Group: Capital Cr 1,900.00 and Current Assets Dr 2,100.00 stay on their sides;
    // Profit & Loss A/c: Dr 200.00 - Cr 400.00 = Cr 200.00, on the liabilities side. Liabilities
    // 1,900.00 + 200.00 = 2,100.00 = assets 2,100.00 (the members' totals add to 2,300.00 each, 200.00
    // too much on each side, because the row stood on different sides in them).
    let first = sheet_member(
        "Alpha",
        cr(100_000),
        dr(80_000),
        dr(20_000),
        vec![cr(100_000), dr(100_000)],
    );
    let second = sheet_member(
        "Beta",
        cr(90_000),
        dr(130_000),
        cr(40_000),
        vec![cr(130_000), dr(130_000)],
    );
    let report = value(
        consolidate(
            &params(ReportKind::BalanceSheet),
            &[first, second],
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(
        cells_of(&report, "Capital Account"),
        [cr(190_000), Cell::Empty]
    );
    assert_eq!(
        cells_of(&report, "Current Assets"),
        [Cell::Empty, dr(210_000)]
    );
    assert_eq!(
        cells_of(&report, "Profit & Loss A/c"),
        [cr(20_000), Cell::Empty]
    );
    assert_eq!(report.totals, vec![cr(210_000), dr(210_000)]);
}

#[test]
fn a_provisional_figure_makes_the_sum_provisional_with_its_reason() {
    // derived: Alpha's stock 100.00 is provisional ("average cost"), Beta's 50.00 is final; the sum
    // 150.00 is provisional for Alpha's reason.
    let provisional = Cell::Provisional {
        amount: SignedAmount::dr(Paise::new(10_000)),
        reason: "average cost".to_owned(),
    };
    let first = member(
        "Alpha",
        BS,
        vec![line(
            "Closing stock",
            0,
            RowKind::Item,
            vec![Cell::Empty, provisional],
        )],
        vec![Cell::Empty, dr(10_000)],
    );
    let second = member(
        "Beta",
        BS,
        vec![line(
            "Closing stock",
            0,
            RowKind::Item,
            vec![Cell::Empty, dr(5_000)],
        )],
        vec![Cell::Empty, dr(5_000)],
    );
    let report = value(
        consolidate(
            &params(ReportKind::BalanceSheet),
            &[first, second],
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(
        cells_of(&report, "Closing stock"),
        [
            Cell::Empty,
            Cell::Provisional {
                amount: SignedAmount::dr(Paise::new(15_000)),
                reason: "average cost".to_owned()
            }
        ]
    );
}

#[test]
fn a_provisional_profit_that_nets_to_nil_keeps_its_mark() {
    // derived: Alpha's profit Cr 500.00 is provisional (average cost), Beta's loss is Dr 500.00:
    // nil, still provisional, on the assets side as a nil has no credit. Sides: Alpha Capital Cr
    // 100.00 + 500.00 = 600.00 = Current Assets; Beta Capital Cr 900.00 = 400.00 + 500.00. Group:
    // Capital 1,000.00 = Current Assets 600.00 + 400.00 (the members' 600.00 + 900.00 less the 500.00
    // set off on each side).
    let provisional = Cell::Provisional {
        amount: SignedAmount::cr(Paise::new(50_000)),
        reason: "average cost".to_owned(),
    };
    let mut first = sheet_member(
        "Alpha",
        cr(10_000),
        dr(60_000),
        Cell::Empty,
        vec![cr(60_000), dr(60_000)],
    );
    first.report.rows[2].cells = vec![provisional, Cell::Empty];
    let second = sheet_member(
        "Beta",
        cr(90_000),
        dr(40_000),
        dr(50_000),
        vec![cr(90_000), dr(90_000)],
    );
    let report = value(
        consolidate(
            &params(ReportKind::BalanceSheet),
            &[first, second],
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(
        cells_of(&report, "Profit & Loss A/c"),
        [
            Cell::Empty,
            Cell::Provisional {
                amount: SignedAmount::dr(Paise::ZERO),
                reason: "average cost".to_owned()
            }
        ]
    );
    assert_eq!(report.totals, vec![cr(100_000), dr(100_000)]);
}

/// The twelve rows of a profit and loss account of one member, the three worded by sign given
/// first; `figures` are the cells of the ten rows that hold one.
fn pnl_member(name: &str, words: [&str; 3], figures: [Cell; 10]) -> MemberReport {
    let [
        purchases,
        sales,
        gross,
        gross_co,
        trading,
        gross_bf,
        indirect,
        net,
        net_co,
        closing,
    ] = figures;
    let net_total = net.clone();
    member(
        name,
        PL,
        vec![
            line("Trading account", 0, RowKind::Text, vec![Cell::Empty]),
            line("Purchase Accounts", 0, RowKind::Group, vec![purchases]),
            line("Sales Accounts", 0, RowKind::Group, vec![sales]),
            line("Gross profit", 0, RowKind::Subtotal, vec![gross]),
            line(words[0], 0, RowKind::Item, vec![gross_co]),
            line("Trading total", 0, RowKind::Subtotal, vec![trading]),
            line(
                "Profit and loss account",
                0,
                RowKind::Text,
                vec![Cell::Empty],
            ),
            line(words[1], 0, RowKind::Item, vec![gross_bf]),
            line("Indirect Expenses", 0, RowKind::Group, vec![indirect]),
            line("Net profit", 0, RowKind::Subtotal, vec![net]),
            line(words[2], 0, RowKind::Item, vec![net_co]),
            line("Profit and loss total", 0, RowKind::Subtotal, vec![closing]),
        ],
        vec![net_total],
    )
}

fn pnl_members() -> Vec<MemberReport> {
    // Alpha: purchases Dr 100.00, sales Cr 150.00, indirect expenses Dr 20.00: gross profit 50.00,
    // net profit 30.00; trading total 100.00 + 50.00 = 150.00; profit and loss total 20.00 + 30.00
    // = 50.00. Beta: purchases Dr 200.00, sales Cr 150.00, indirect Dr 10.00: gross loss 50.00, net
    // loss 60.00; trading total 200.00; profit and loss total 10.00 + 50.00 (loss carried) = 60.00.
    let alpha = pnl_member(
        "Alpha",
        ["Gross profit c/o", "Gross profit b/f", "Net profit c/o"],
        [
            dr(10_000),
            cr(15_000),
            Cell::Signed(Paise::new(5_000)),
            dr(5_000),
            dr(15_000),
            cr(5_000),
            dr(2_000),
            Cell::Signed(Paise::new(3_000)),
            dr(3_000),
            dr(5_000),
        ],
    );
    let beta = pnl_member(
        "Beta",
        ["Gross loss c/o", "Gross loss b/f", "Net loss c/o"],
        [
            dr(20_000),
            cr(15_000),
            Cell::Signed(Paise::new(-5_000)),
            cr(5_000),
            dr(20_000),
            dr(5_000),
            dr(1_000),
            Cell::Signed(Paise::new(-6_000)),
            cr(6_000),
            dr(6_000),
        ],
    );
    vec![alpha, beta]
}

#[test]
fn profit_and_loss_totals_are_worked_when_one_member_makes_a_loss() {
    // derived: purchases 100.00 + 200.00 = 300.00 Dr; sales 150.00 + 150.00 = 300.00 Cr; gross
    // 50.00 - 50.00 = nil, so the group's trading account is 300.00 a side: trading total 300.00
    // (the members' totals 150.00 + 200.00 = 350.00 would be wrong). Indirect 20.00 + 10.00 =
    // 30.00 Dr; net 30.00 - 60.00 = loss 30.00; profit and loss total 30.00 a side (the members'
    // 50.00 + 60.00 = 110.00 would be wrong). "Net loss c/o" is Cr 30.00.
    let report = value(
        consolidate(
            &params(ReportKind::ProfitAndLoss),
            &pnl_members(),
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(cells_of(&report, "Purchase Accounts"), [dr(30_000)]);
    assert_eq!(cells_of(&report, "Sales Accounts"), [cr(30_000)]);
    assert_eq!(
        cells_of(&report, "Gross profit"),
        [Cell::Signed(Paise::ZERO)]
    );
    assert_eq!(cells_of(&report, "Gross profit c/o"), [dr(0)]);
    assert_eq!(cells_of(&report, "Trading total"), [dr(30_000)]);
    assert_eq!(cells_of(&report, "Net loss c/o"), [cr(3_000)]);
    assert_eq!(cells_of(&report, "Profit and loss total"), [dr(3_000)]);
    assert_eq!(report.totals, vec![Cell::Signed(Paise::new(-3_000))]);
}

#[test]
fn profit_and_loss_columns_read_each_members_wording_once() {
    // derived: the row Alpha words "Gross profit c/o" and Beta "Gross loss c/o" reads both, joined,
    // and the group's gross (nil, so a profit) is already one of them.
    let report = value(
        consolidate(
            &params(ReportKind::ProfitAndLoss),
            &pnl_members(),
            MemberLayout::ByMember,
        )
        .unwrap(),
    );
    let names: Vec<&str> = report.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(names, vec!["Alpha", "Beta", "Total"]);
    assert_eq!(
        cells_of(&report, "Gross profit c/o / Gross loss c/o"),
        [dr(5_000), cr(5_000), dr(0)]
    );
    assert_eq!(
        cells_of(&report, "Net profit c/o / Net loss c/o"),
        [dr(3_000), cr(6_000), cr(3_000)]
    );
    assert_eq!(
        report.totals,
        vec![
            Cell::Signed(Paise::new(3_000)),
            Cell::Signed(Paise::new(-6_000)),
            Cell::Signed(Paise::new(-3_000))
        ]
    );
}

#[test]
fn two_rows_with_one_place_in_a_member_refuse_naming_the_member() {
    // The second Cash stands inside Beta's Current Assets (after Cash and Debtors, before Capital
    // Account), so both have the place Current Assets > Cash. After Capital it would be Capital
    // Account > Cash, another place.
    let mut members = tb_members();
    members[1].report.rows.insert(
        3,
        line("Cash", 1, RowKind::Ledger, vec![dr(100), Cell::Empty]),
    );
    let refused = refusal(
        consolidate(
            &params(ReportKind::TrialBalance),
            &members,
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(refused.what, "Beta");
    assert!(
        refused.reason.contains("two rows named Cash"),
        "{}",
        refused.reason
    );
}

#[test]
fn a_row_with_no_row_above_it_refuses_naming_the_member() {
    let mut members = tb_members();
    members[0].report.rows.insert(
        0,
        line("Orphan", 2, RowKind::Ledger, vec![dr(100), Cell::Empty]),
    );
    let refused = refusal(
        consolidate(
            &params(ReportKind::TrialBalance),
            &members,
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(refused.what, "Alpha");
    assert!(
        refused.reason.contains("no row above it"),
        "{}",
        refused.reason
    );
}

#[test]
fn other_columns_in_a_member_refuse_naming_the_member() {
    let mut members = tb_members();
    members[1].report.columns = headers(&["Dr", "Cr"]);
    let refused = refusal(
        consolidate(
            &params(ReportKind::TrialBalance),
            &members,
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(refused.what, "Beta");
    assert!(
        refused.reason.contains("other columns"),
        "{}",
        refused.reason
    );
}

#[test]
fn a_cell_a_member_cannot_work_out_refuses_the_whole_report() {
    let mut members = tb_members();
    members[1].report.rows[1].cells[0] = Cell::Unsupported(Unsupported {
        what: "stock valuation".to_owned(),
        reason: "item Widget has no cost".to_owned(),
    });
    let refused = refusal(
        consolidate(
            &params(ReportKind::TrialBalance),
            &members,
            MemberLayout::Total,
        )
        .unwrap(),
    );
    assert_eq!(refused.what, "stock valuation (Beta)");
    assert!(
        refused.reason.contains("item Widget has no cost"),
        "{}",
        refused.reason
    );
}

#[test]
fn fewer_than_two_members_and_other_reports_are_errors() {
    let one = tb_members().into_iter().take(1).collect::<Vec<_>>();
    let error =
        consolidate(&params(ReportKind::TrialBalance), &one, MemberLayout::Total).unwrap_err();
    assert_eq!(
        error.to_string(),
        "members: a group needs at least two member companies"
    );
    let error = consolidate(
        &params(ReportKind::DayBook),
        &tb_members(),
        MemberLayout::Total,
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("kind: only the Trial Balance"),
        "{error}"
    );
}
