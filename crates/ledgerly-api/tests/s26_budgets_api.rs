//! Round s26: budgets kept in the company file and their variance through the API.
//!
//! A budget is a Name, Under, a Period of Budget and budgets for groups, ledgers and cost centres
//! (`help.tallysolutions.com/tally-prime/financial-controlling/budgets-tally/`, read 2026-11-30).
//! The engine's own tests (`ledgerly-reports/tests/s26_budgets.rs`) cover the variance rules; this
//! test checks that the API keeps the budgets as audited setting changes, refuses what cannot be
//! set, and runs the variance of a stored budget. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::BTreeMap;

use ledgerly_api::{Budget, BudgetBasis, BudgetLine, BudgetTarget, Command};
use ledgerly_core::{GroupId, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, LedgerLine, ReservedGroup, Scenario, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{SALES, company_file, ok, plain, vtype};
use time::macros::date;

const CASH: LedgerId = LedgerId(40);
const CAPITAL: LedgerId = LedgerId(41);

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: Vec::new(),
        cost: Vec::new(),
        bank: None,
        ineligible_itc: None,
    }
}

fn voucher(id: u64, base: BaseVoucherKind, lines: Vec<LedgerLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(base),
        number: Some(format!("{id}")),
        series: None,
        date: date!(2026 - 06 - 15),
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: String::new(),
        ledger_lines: lines,
        inventory_lines: Vec::new(),
        gst: None,
        tally: None,
        extra: BTreeMap::new(),
        price_level: None,
        additional_costs: Vec::new(),
        forex: Vec::new(),
    }
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn year() -> Period {
    Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap()
}

fn params(name: &str) -> ReportParams {
    ReportParams {
        kind: ReportKind::Analysis(AnalysisKind::BudgetVariance(name.to_owned())),
        period: year(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn company_with_one_sale() -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::CreateLedger(plain(
        CASH,
        "Cash",
        ReservedGroup::CashInHand,
    ))));
    ok(api.execute(Command::CreateLedger(plain(
        CAPITAL,
        "Capital",
        ReservedGroup::CapitalAccount,
    ))));
    ok(api.execute(Command::PostVoucher(voucher(
        1,
        BaseVoucherKind::Receipt,
        vec![
            line(CASH, SignedAmount::dr(rs(1_000))),
            line(SALES, SignedAmount::cr(rs(1_000))),
        ],
    ))));
    (dir, api)
}

fn sales_line(amount: i64) -> BudgetLine {
    BudgetLine {
        target: BudgetTarget::Ledger {
            ledger: SALES,
            basis: BudgetBasis::NettTransactions,
        },
        amount: SignedAmount::cr(rs(amount)),
    }
}

#[test]
fn a_budget_is_kept_and_its_line_replaced_on_the_same_ledger() {
    let (_dir, mut api) = company_with_one_sale();
    ok(api.add_budget("Plan", None, year()));
    ok(api.set_budget_line("plan", sales_line(800)));
    ok(api.set_budget_line("Plan", sales_line(1_500)));
    assert_eq!(
        api.budgets().unwrap(),
        vec![Budget {
            name: "Plan".to_owned(),
            under: None,
            period: year(),
            lines: vec![sales_line(1_500)],
        }]
    );
}

#[test]
fn the_variance_of_a_stored_budget_runs_over_the_books() {
    let (_dir, mut api) = company_with_one_sale();
    ok(api.add_budget("Plan", None, year()));
    ok(api.set_budget_line("Plan", sales_line(1_500)));
    let report = ok(api.report(&params("PLAN")));
    assert_eq!(report.title, "Budget Variance");
    // provenance: derived. Sales Cr 1,000 for the year against a Cr 1,500 budget: on the credit
    // side 1,500 - 1,000 = 500 still to come.
    assert_eq!(
        report.rows[0].cells[2],
        Cell::Amount(SignedAmount::cr(rs(1_000)))
    );
    assert_eq!(report.rows[0].cells[3], Cell::Signed(rs(500)));
}

#[test]
fn what_cannot_be_set_is_refused_with_the_reason() {
    let (_dir, mut api) = company_with_one_sale();
    ok(api.add_budget("Plan", None, year()));
    let refused = |out: Outcome<()>| match out {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(()) => panic!("expected a refusal"),
    };
    let taken = refused(api.add_budget("plan", None, year()).unwrap());
    assert!(taken.contains("already exists"), "{taken}");
    let orphan = refused(api.add_budget("Branch", Some("Nothing"), year()).unwrap());
    assert!(orphan.contains("Nothing"), "{orphan}");
    let no_budget = refused(api.set_budget_line("Other", sales_line(1)).unwrap());
    assert!(no_budget.contains("Other"), "{no_budget}");
    let no_group = refused(
        api.set_budget_line(
            "Plan",
            BudgetLine {
                target: BudgetTarget::Group {
                    group: GroupId(9_999),
                    basis: BudgetBasis::ClosingBalance,
                },
                amount: SignedAmount::dr(rs(1)),
            },
        )
        .unwrap(),
    );
    assert!(no_group.contains("9999"), "{no_group}");
    ok(api.add_budget("Branch", Some("Plan"), year()));
    let parent = refused(api.remove_budget("Plan").unwrap());
    assert!(parent.contains("Branch"), "{parent}");
    ok(api.remove_budget("Branch"));
    ok(api.remove_budget("Plan"));
    assert_eq!(api.budgets().unwrap(), Vec::new());
    match api.report(&params("Plan")).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("no budget named Plan"), "{}", u.reason);
        }
        Outcome::Value(r) => panic!("expected a refusal, got {r:?}"),
    }
}
