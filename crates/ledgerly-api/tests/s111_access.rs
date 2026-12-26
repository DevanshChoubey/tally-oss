//! Round s111: a new report that shows the figures of another report is shown, printed and written
//! out only to a user who may see that other report too.
//!
//! Provenance: `derived` from the security pages, read 2026-12-21: "Control which reports users can
//! view, print, or modify ... select the report you want to restrict, such as Day Book, Trial
//! Balance, Profit & Loss A/c" (<https://help.tallysolutions.com/security-levels/>). A level denied
//! the Balance Sheet must not read it in another form. What each report shows is in its own module
//! note in `ledgerly-reports`; the reports each needs follow from that.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::security::{Access, Facility, ReportFacility, Rule, SecurityLevel};
use ledgerly_api::{
    AnalysisKind, Api, ApiError, ColumnSpec, CurrencyStatement, Detail, ExportFormat, Password,
    ReportFilter, ReportKind, ReportParams,
};
use ledgerly_core::{CurrencyId, Decimal, LedgerId, Outcome, Period, Rate};
use ledgerly_model::Scenario;
use s23_fixture::company_file;
use time::macros::date;

use ReportFacility as F;

/// The company with security control on, and Asha signed in at a level that is Owner less
/// `disallow`.
fn signed_in(disallow: F) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let password = Password::new("p");
    api.enable_security("Meera", &password).unwrap();
    api.save_security_level(&SecurityLevel {
        name: "Desk".to_owned(),
        base: Some("Owner".to_owned()),
        disallow: vec![Rule {
            access: Access::FullAccess,
            facility: Facility::Report(disallow),
        }],
        allow: Vec::new(),
        back_dated_days: 0,
        cut_off: None,
    })
    .unwrap();
    api.create_user("Asha", "Desk", &password).unwrap();
    api.sign_out();
    api.sign_in("Asha", &password).unwrap();
    (dir, api)
}

fn params(kind: ReportKind) -> ReportParams {
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 10 - 31)).unwrap();
    ReportParams {
        kind,
        period,
        as_of: period.to(),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

/// Every report of the round, with the reports whose figures it shows.
fn needs() -> Vec<(ReportKind, Vec<F>)> {
    let analysis = ReportKind::Analysis;
    let in_currency = |statement| {
        let rate = Rate(Decimal::from(84));
        analysis(AnalysisKind::InCurrency(statement, CurrencyId(1), rate))
    };
    let mut out = vec![
        (
            analysis(AnalysisKind::Schedule3BalanceSheet),
            vec![F::Analysis, F::BalanceSheet],
        ),
        (
            analysis(AnalysisKind::Schedule3ProfitAndLoss),
            vec![F::Analysis, F::ProfitAndLoss],
        ),
        // The bills of each supplier, and what was paid of them.
        (
            analysis(AnalysisKind::MsmeInterest),
            vec![F::Analysis, F::Outstandings],
        ),
        (
            analysis(AnalysisKind::MsmePaidLater),
            vec![F::Analysis, F::Outstandings],
        ),
        // The balance of any ledger; the workings list its bills too.
        (analysis(AnalysisKind::Interest), vec![F::Ledger]),
        (
            analysis(AnalysisKind::LedgerInterest(LedgerId(1))),
            vec![F::Ledger, F::Outstandings],
        ),
        (analysis(AnalysisKind::CashBankBook), vec![F::Ledger]),
        (
            in_currency(CurrencyStatement::TrialBalance),
            vec![F::TrialBalance],
        ),
        (
            in_currency(CurrencyStatement::BalanceSheet),
            vec![F::BalanceSheet],
        ),
        (
            in_currency(CurrencyStatement::ProfitAndLoss),
            vec![F::ProfitAndLoss],
        ),
    ];
    // The bills falling due, and the balances of the bank and cash ledgers.
    for (cash, overdue) in [(false, false), (true, true)] {
        out.push((
            analysis(AnalysisKind::CashFlowProjection { cash, overdue }),
            vec![F::Analysis, F::Outstandings, F::Ledger],
        ));
    }
    out
}

fn is_denied<T>(out: &Result<Outcome<T>, ApiError>) -> bool {
    matches!(out, Err(ApiError::AccessDenied(_)))
}

#[test]
fn a_report_is_refused_to_a_user_denied_a_report_whose_figures_it_shows() {
    let mut open = Vec::new();
    for facility in [
        F::Analysis,
        F::BalanceSheet,
        F::ProfitAndLoss,
        F::TrialBalance,
        F::Outstandings,
        F::Ledger,
    ] {
        let (dir, api) = signed_in(facility);
        for (kind, needed) in needs() {
            let p = params(kind.clone());
            let file = dir.path().join("out.csv");
            let ways = [
                ("shown", is_denied(&api.report(&p))),
                (
                    "written out",
                    is_denied(&api.export_report(&p, ExportFormat::Csv, &file)),
                ),
                ("printed", is_denied(&api.print_report_document(&p))),
            ];
            for (way, denied) in ways {
                if denied != needed.contains(&facility) {
                    open.push(format!("{kind:?} {way} without {facility:?}: {denied}"));
                }
            }
            assert!(!needed.contains(&facility) || !file.exists(), "{kind:?}");
            let _none = std::fs::remove_file(&file);
        }
    }
    assert!(open.is_empty(), "{}", open.join("\n"));
}

#[test]
fn nothing_the_round_keeps_is_read_before_a_sign_in() {
    let (_dir, mut api) = signed_in(F::Analysis);
    api.sign_out();
    assert!(matches!(
        api.schedule3_heads(),
        Err(ApiError::SignInRequired)
    ));
    assert!(matches!(
        api.interest_terms(),
        Err(ApiError::SignInRequired)
    ));
    assert!(matches!(
        api.interest_ledgers(),
        Err(ApiError::SignInRequired)
    ));
    assert!(matches!(
        api.msme_bank_rates(),
        Err(ApiError::SignInRequired)
    ));
    assert!(matches!(api.scenarios(), Err(ApiError::SignInRequired)));
    assert!(matches!(api.cost_classes(), Err(ApiError::SignInRequired)));
    assert!(matches!(
        api.party_terms(LedgerId(1)),
        Err(ApiError::SignInRequired)
    ));
}
