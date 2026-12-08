//! S25: cost-centre reports (Cost Category Summary, Cost Centre Break-up, Ledger Break-up).
//!
//! Source, read 2026-11-29: `help.tallysolutions.com/tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/`
//! (Cost Category Summary: the cost centres of each category with their incomes, expenses and
//! balance; Cost Centre Break-up: a ledger-group-wise view of the incomes and expenses allocated
//! to one cost centre) and `help.tallysolutions.com/docs/te9rel65/Reports/MIS_Reports/Cost_Category_Summary.htm`
//! (each category with its debit and credit totals and closing balance, and its cost centres,
//! sub-centres under their parent).
//!
//! Hand-built books. Every expected figure is `derived` in a comment from the allocations below.
//! `rs(n)` is `n` rupees.
//!
//! Groups: 1 Indirect Expenses, 2 Indirect Incomes, 3 Cash-in-Hand. Ledgers: 21 Cash, 22 Travel and
//! 23 Salaries (Indirect Expenses), 24 Commission received (Indirect Incomes). Cost categories: 1
//! Primary Cost Category, 2 Projects. Cost centres: 31 Branches (category 1), 32 Pune and 33 Nashik
//! (category 1, under Branches), 34 Head Office (category 1), 41 Drip project (category 2).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, CostCategoryId, CostCentreId, Date, GroupId, LedgerId, Outcome, Paise, Period,
    SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, CostAllocation, CostCategory, CostCentre, EntityKind,
    Features, Group, Ledger, LedgerLine, Masters, NegativeStockPolicy, NumberingConfig,
    NumberingMethod, RestartPeriod, Scenario, Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use ledgerly_reports::cost_centres::{cost_category_summary, cost_centre_breakup, ledger_breakup};
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, DrillKey, Report, ReportError, ReportFilter, ReportKind,
    ReportParams, RowKind,
};
use time::macros::date;

const EXPENSES: GroupId = GroupId(1);
const INCOMES: GroupId = GroupId(2);
const CASH_GROUP: GroupId = GroupId(3);
const CASH: LedgerId = LedgerId(21);
const TRAVEL: LedgerId = LedgerId(22);
const SALARIES: LedgerId = LedgerId(23);
const COMMISSION: LedgerId = LedgerId(24);
const PRIMARY: CostCategoryId = CostCategoryId(1);
const PROJECTS: CostCategoryId = CostCategoryId(2);
const BRANCHES: CostCentreId = CostCentreId(31);
const PUNE: CostCentreId = CostCentreId(32);
const NASHIK: CostCentreId = CostCentreId(33);
const HEAD_OFFICE: CostCentreId = CostCentreId(34);
const DRIP: CostCentreId = CostCentreId(41);
const JOURNAL: VoucherTypeId = VoucherTypeId(1);
const MEMO: VoucherTypeId = VoucherTypeId(2);

fn rs(n: i64) -> Paise {
    Paise::new(n * 100)
}

fn group(id: GroupId, name: &str) -> Group {
    Group {
        id,
        name: name.to_owned(),
        aliases: vec![],
        parent: None,
        reserved: None,
        nature: None,
        affects_gross_profit: false,
        ineligible_itc: None,
        tally: None,
    }
}

fn ledger(id: LedgerId, name: &str, group: GroupId, cost: bool) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: vec![],
        group: Some(group),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: cost,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
    }
}

fn voucher_type(id: VoucherTypeId, name: &str, base: BaseVoucherKind) -> VoucherType {
    VoucherType {
        id,
        name: name.to_owned(),
        base,
        abbreviation: name.to_owned(),
        numbering: NumberingConfig {
            method: NumberingMethod::Automatic,
            prevent_renumbering: false,
            prefix: String::new(),
            suffix: String::new(),
            width: 0,
            restart: RestartPeriod::Never,
            series: vec![],
            start: 1,
            prefill_zero: true,
        },
        active: true,
        tally: None,
        print_after_save: false,
        renumber: ledgerly_model::Renumbering::Retain,
    }
}

fn centre(
    id: CostCentreId,
    name: &str,
    category: CostCategoryId,
    parent: Option<CostCentreId>,
) -> CostCentre {
    CostCentre {
        id,
        name: name.to_owned(),
        category,
        parent,
    }
}

fn alloc(category: CostCategoryId, centre: CostCentreId, amount: Paise) -> CostAllocation {
    CostAllocation {
        category,
        centre,
        amount,
    }
}

fn line(ledger: LedgerId, amount: SignedAmount, cost: Vec<CostAllocation>) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: vec![].into(),
        cost: cost.into(),
        bank: None,
    }
}

fn voucher(
    id: u64,
    type_id: VoucherTypeId,
    on: Date,
    status: VoucherStatus,
    lines: Vec<LedgerLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(format!("{id}").into()),
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines,
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

/// An expense paid in cash, Dr `ledger` / Cr Cash, with the allocations on the expense line.
fn expense(
    id: u64,
    on: Date,
    status: VoucherStatus,
    ledger: LedgerId,
    amount: Paise,
    cost: Vec<CostAllocation>,
) -> Voucher {
    voucher(
        id,
        JOURNAL,
        on,
        status,
        vec![
            line(ledger, SignedAmount::dr(amount), cost),
            line(CASH, SignedAmount::cr(amount), vec![]),
        ],
    )
}

fn books() -> Books {
    let mut m = Masters::default();
    for g in [
        group(EXPENSES, "Indirect Expenses"),
        group(INCOMES, "Indirect Incomes"),
        group(CASH_GROUP, "Cash-in-Hand"),
    ] {
        m.groups.insert(g.id, g);
    }
    for l in [
        ledger(CASH, "Cash", CASH_GROUP, false),
        ledger(TRAVEL, "Travel", EXPENSES, true),
        ledger(SALARIES, "Salaries", EXPENSES, true),
        ledger(COMMISSION, "Commission received", INCOMES, true),
    ] {
        m.ledgers.insert(l.id, l);
    }
    for t in [
        voucher_type(JOURNAL, "Journal", BaseVoucherKind::Journal),
        voucher_type(MEMO, "Memorandum", BaseVoucherKind::Memorandum),
    ] {
        m.voucher_types.insert(t.id, t);
    }
    for (id, name) in [(PRIMARY, "Primary Cost Category"), (PROJECTS, "Projects")] {
        m.cost_categories.insert(
            id,
            CostCategory {
                id,
                name: name.to_owned(),
            },
        );
    }
    for c in [
        centre(BRANCHES, "Branches", PRIMARY, None),
        centre(PUNE, "Pune", PRIMARY, Some(BRANCHES)),
        centre(NASHIK, "Nashik", PRIMARY, Some(BRANCHES)),
        centre(HEAD_OFFICE, "Head Office", PRIMARY, None),
        centre(DRIP, "Drip project", PROJECTS, None),
    ] {
        m.cost_centres.insert(c.id, c);
    }
    let mut vouchers = BTreeMap::new();
    for v in [
        // Travel 10,000: Pune 6,000 + Nashik 4,000 in the primary category, and all of it to the
        // drip project in the parallel category.
        expense(
            1,
            date!(2026 - 05 - 01),
            VoucherStatus::Regular,
            TRAVEL,
            rs(10_000),
            vec![
                alloc(PRIMARY, PUNE, rs(6_000)),
                alloc(PRIMARY, NASHIK, rs(4_000)),
                alloc(PROJECTS, DRIP, rs(10_000)),
            ],
        ),
        expense(
            2,
            date!(2026 - 05 - 05),
            VoucherStatus::Regular,
            SALARIES,
            rs(25_000),
            vec![alloc(PRIMARY, HEAD_OFFICE, rs(25_000))],
        ),
        // Commission received 3,000 in cash, credited to Pune.
        voucher(
            3,
            JOURNAL,
            date!(2026 - 05 - 10),
            VoucherStatus::Regular,
            vec![
                line(CASH, SignedAmount::dr(rs(3_000)), vec![]),
                line(
                    COMMISSION,
                    SignedAmount::cr(rs(3_000)),
                    vec![alloc(PRIMARY, PUNE, rs(3_000))],
                ),
            ],
        ),
        // Not in the figures: cancelled, optional, memorandum, and after the period.
        expense(
            4,
            date!(2026 - 05 - 11),
            VoucherStatus::Cancelled,
            TRAVEL,
            rs(700),
            vec![alloc(PRIMARY, PUNE, rs(700))],
        ),
        expense(
            5,
            date!(2026 - 05 - 12),
            VoucherStatus::Optional,
            TRAVEL,
            rs(800),
            vec![alloc(PRIMARY, PUNE, rs(800))],
        ),
        voucher(
            6,
            MEMO,
            date!(2026 - 05 - 13),
            VoucherStatus::Regular,
            vec![
                line(
                    TRAVEL,
                    SignedAmount::dr(rs(900)),
                    vec![alloc(PRIMARY, PUNE, rs(900))],
                ),
                line(CASH, SignedAmount::cr(rs(900)), vec![]),
            ],
        ),
        expense(
            7,
            date!(2026 - 07 - 01),
            VoucherStatus::Regular,
            TRAVEL,
            rs(1_100),
            vec![alloc(PRIMARY, PUNE, rs(1_100))],
        ),
    ] {
        vouchers.insert(v.id, v);
    }
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Test Traders".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: vec![],
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Proprietorship,
            features: Features {
                cost_centres: true,
                ..Features::default()
            },
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters: m,
        vouchers: vouchers.into(),
        postings: vec![].into(),
        stock_moves: vec![].into(),
    }
}

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2026 - 06 - 30)).unwrap(),
        as_of: date!(2026 - 06 - 30),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn value(out: Result<Outcome<Report>, ReportError>) -> Report {
    match out.unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn refused(out: Result<Outcome<Report>, ReportError>) -> String {
    match out.unwrap() {
        Outcome::Unsupported(u) => format!("{}: {}", u.what, u.reason),
        Outcome::Value(r) => panic!("expected a refusal, got {r:?}"),
    }
}

fn dr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(n)))
}

fn cr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(rs(n)))
}

/// (label, depth, kind, cells) of every row.
fn rows(r: &Report) -> Vec<(String, u8, RowKind, Vec<Cell>)> {
    r.rows
        .iter()
        .map(|row| (row.label.clone(), row.depth, row.kind, row.cells.clone()))
        .collect()
}

#[test]
fn the_category_summary_lists_each_category_with_its_centres_and_sub_centres() {
    let r = value(cost_category_summary(
        &books(),
        &params(ReportKind::CostCategorySummary),
    ));
    assert_eq!(r.title, "Cost Category Summary");
    let labels: Vec<&str> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["Debit", "Credit", "Closing Balance"]);
    // Derived: Primary Cost Category Dr 10,000 (travel) + 25,000 (salaries) = 35,000, Cr 3,000
    // (commission), closing 35,000 - 3,000 = 32,000 Dr. Branches holds Pune and Nashik: Dr 6,000 +
    // 4,000 = 10,000, Cr 3,000, closing 7,000 Dr. Pune Dr 6,000, Cr 3,000, closing 3,000 Dr. Nashik
    // 4,000 Dr. Head Office 25,000 Dr. Projects and Drip project 10,000 Dr. Vouchers 4 to 7 are
    // cancelled, optional, memorandum or after the period and add nothing. Names in alphabetical
    // order within each level.
    let e = Cell::Empty;
    assert_eq!(
        rows(&r),
        vec![
            (
                "Primary Cost Category".to_owned(),
                0,
                RowKind::Group,
                vec![dr(35_000), cr(3_000), dr(32_000)]
            ),
            (
                "Branches".to_owned(),
                1,
                RowKind::Group,
                vec![dr(10_000), cr(3_000), dr(7_000)]
            ),
            (
                "Nashik".to_owned(),
                2,
                RowKind::Ledger,
                vec![dr(4_000), e.clone(), dr(4_000)]
            ),
            (
                "Pune".to_owned(),
                2,
                RowKind::Ledger,
                vec![dr(6_000), cr(3_000), dr(3_000)]
            ),
            (
                "Head Office".to_owned(),
                1,
                RowKind::Ledger,
                vec![dr(25_000), e.clone(), dr(25_000)]
            ),
            (
                "Projects".to_owned(),
                0,
                RowKind::Group,
                vec![dr(10_000), e.clone(), dr(10_000)]
            ),
            (
                "Drip project".to_owned(),
                1,
                RowKind::Ledger,
                vec![dr(10_000), e, dr(10_000)]
            ),
        ]
    );
    assert_eq!(r.rows[1].key, Some(DrillKey::CostCentre(BRANCHES)));
    assert_eq!(r.rows[0].key, None);
}

#[test]
fn the_break_up_of_a_centre_groups_its_ledgers_and_includes_its_sub_centres() {
    let r = value(cost_centre_breakup(
        &books(),
        &params(ReportKind::CostCentreBreakup(BRANCHES)),
        BRANCHES,
    ));
    assert_eq!(r.title, "Cost Centre Break-up: Branches");
    // Derived: Branches = Pune + Nashik. Indirect Expenses: Travel Dr 6,000 + 4,000 = 10,000.
    // Indirect Incomes: Commission received Cr 3,000. Totals Dr 10,000, Cr 3,000, closing 7,000 Dr.
    let e = Cell::Empty;
    assert_eq!(
        rows(&r),
        vec![
            (
                "Indirect Expenses".to_owned(),
                0,
                RowKind::Group,
                vec![dr(10_000), e.clone(), dr(10_000)]
            ),
            (
                "Travel".to_owned(),
                1,
                RowKind::Ledger,
                vec![dr(10_000), e.clone(), dr(10_000)]
            ),
            (
                "Indirect Incomes".to_owned(),
                0,
                RowKind::Group,
                vec![e.clone(), cr(3_000), cr(3_000)]
            ),
            (
                "Commission received".to_owned(),
                1,
                RowKind::Ledger,
                vec![e, cr(3_000), cr(3_000)]
            ),
        ]
    );
    assert_eq!(r.rows[1].key, Some(DrillKey::Ledger(TRAVEL)));
    assert_eq!(r.totals, vec![dr(10_000), cr(3_000), dr(7_000)]);
}

#[test]
fn the_ledger_break_up_shows_the_centres_a_ledger_was_allocated_to() {
    let r = value(ledger_breakup(
        &books(),
        &params(ReportKind::CostLedgerBreakup(TRAVEL)),
        TRAVEL,
    ));
    assert_eq!(r.title, "Ledger Break-up: Travel");
    // Derived: voucher 1 only (4 to 7 are out). Primary: Branches 10,000 = Nashik 4,000 + Pune
    // 6,000. Projects: Drip project 10,000. All debits.
    let e = Cell::Empty;
    assert_eq!(
        rows(&r),
        vec![
            (
                "Primary Cost Category".to_owned(),
                0,
                RowKind::Group,
                vec![dr(10_000), e.clone(), dr(10_000)]
            ),
            (
                "Branches".to_owned(),
                1,
                RowKind::Group,
                vec![dr(10_000), e.clone(), dr(10_000)]
            ),
            (
                "Nashik".to_owned(),
                2,
                RowKind::Ledger,
                vec![dr(4_000), e.clone(), dr(4_000)]
            ),
            (
                "Pune".to_owned(),
                2,
                RowKind::Ledger,
                vec![dr(6_000), e.clone(), dr(6_000)]
            ),
            (
                "Projects".to_owned(),
                0,
                RowKind::Group,
                vec![dr(10_000), e.clone(), dr(10_000)]
            ),
            (
                "Drip project".to_owned(),
                1,
                RowKind::Ledger,
                vec![dr(10_000), e, dr(10_000)]
            ),
        ]
    );
}

#[test]
fn a_centre_with_no_allocation_in_the_period_is_left_out() {
    let mut b = books();
    b.masters.cost_centres.insert(
        CostCentreId(35),
        centre(CostCentreId(35), "Aurangabad", PRIMARY, Some(BRANCHES)),
    );
    let r = value(cost_category_summary(
        &b,
        &params(ReportKind::CostCategorySummary),
    ));
    assert!(r.rows.iter().all(|row| row.label != "Aurangabad"));
}

#[test]
fn an_allocation_to_a_centre_of_another_category_is_refused() {
    let mut b = books();
    b.vouchers.get_mut(&VoucherId(2)).unwrap().ledger_lines[0].cost =
        vec![alloc(PROJECTS, HEAD_OFFICE, rs(25_000))].into();
    let why = refused(cost_category_summary(
        &b,
        &params(ReportKind::CostCategorySummary),
    ));
    assert!(why.contains("Head Office"), "{why}");
    assert!(why.contains("Projects"), "{why}");
}

#[test]
fn allocations_over_the_line_amount_are_refused() {
    // Derived: 25,000 + 1 paisa allocated in one category against a 25,000 line.
    let mut b = books();
    b.vouchers.get_mut(&VoucherId(2)).unwrap().ledger_lines[0].cost = vec![
        alloc(PRIMARY, HEAD_OFFICE, rs(25_000)),
        alloc(PRIMARY, PUNE, Paise::new(1)),
    ]
    .into();
    let why = refused(cost_category_summary(
        &b,
        &params(ReportKind::CostCategorySummary),
    ));
    assert!(why.contains("more than the line"), "{why}");
}

#[test]
fn other_scenarios_columns_and_filters_are_refused_and_unknown_masters_are_errors() {
    let b = books();
    let mut p = params(ReportKind::CostCategorySummary);
    p.scenario = Scenario::Including(vec![VoucherStatus::Optional]);
    refused(cost_category_summary(&b, &p));
    let mut p = params(ReportKind::CostCategorySummary);
    p.columns = ColumnSpec::Monthly;
    refused(cost_category_summary(&b, &p));
    let mut p = params(ReportKind::CostCategorySummary);
    p.filter.ledgers = vec![TRAVEL];
    refused(cost_category_summary(&b, &p));
    let missing = CostCentreId(99);
    assert!(matches!(
        cost_centre_breakup(&b, &params(ReportKind::CostCentreBreakup(missing)), missing),
        Err(ReportError::NotFound { .. })
    ));
    assert!(matches!(
        ledger_breakup(
            &b,
            &params(ReportKind::CostLedgerBreakup(LedgerId(98))),
            LedgerId(98)
        ),
        Err(ReportError::NotFound { .. })
    ));
}
