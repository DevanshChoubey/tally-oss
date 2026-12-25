//! S111: scenarios kept in the company file and used by the reports, and a register printed.
//!
//! Source, read 2026-12-25: help.tallysolutions.com/scenarios/ (a scenario is a Name and the voucher
//! types it includes beside the actual vouchers; it can be altered and deleted).
//!
//! Provenance: `derived`. The books hold one receipt, Cash Dr 1,000 / Sales Cr 1,000, and one
//! memorandum, Cash Dr 250 / Sales Cr 250. Actual: Cash 1,000. With memorandum vouchers: 1,250.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Columnar, Command, PageItem, ReportLayout, ScenarioMaster};
use ledgerly_core::{LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId, VoucherTypeId};
use ledgerly_model::{
    BaseVoucherKind, LedgerLine, ReservedGroup, Scenario, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{SALES, company_file, ok, plain, vtype};
use time::macros::date;

const CASH: LedgerId = LedgerId(40);

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn voucher(id: u64, base: BaseVoucherKind, rupees: i64) -> Voucher {
    let line = |ledger, amount| LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    };
    Voucher {
        id: VoucherId(id),
        type_id: vtype(base),
        number: Some(format!("{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 06 - 15),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(CASH, SignedAmount::dr(rs(rupees))),
            line(SALES, SignedAmount::cr(rs(rupees))),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn company() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let cash = plain(CASH, "Cash", ReservedGroup::CashInHand);
    ok(api.execute(Command::CreateLedger(cash)));
    let receipt = voucher(1, BaseVoucherKind::Receipt, 1_000);
    ok(api.execute(Command::PostVoucher(receipt)));
    let memorandum = voucher(2, BaseVoucherKind::Memorandum, 250);
    ok(api.execute(Command::PostVoucher(memorandum)));
    (dir, api)
}

fn params(kind: ReportKind, columns: ColumnSpec, scenario: Scenario) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario,
        detail: Detail::Detailed,
        columns,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn cash_in_trial_balance(api: &Api, scenario: Scenario) -> Cell {
    let p = params(ReportKind::TrialBalance, ColumnSpec::Single, scenario);
    let report = ok(api.report(&p));
    let row = report.rows.iter().find(|r| r.label == "Cash").unwrap();
    row.cells[0].clone()
}

fn reason(out: Result<Outcome<()>, ledgerly_api::ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_scenario_is_kept_in_the_file_and_a_report_runs_under_it() {
    let (dir, mut api) = company();
    let memo = vtype(BaseVoucherKind::Memorandum);
    ok(api.add_scenario("  With memos ", &[memo, memo]));
    drop(api);
    let api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    let kept = api.scenarios().unwrap();
    assert_eq!(
        kept,
        [ScenarioMaster {
            name: "With memos".to_owned(),
            types: vec![memo],
        }]
    );
    let dr = |n| Cell::Amount(SignedAmount::dr(rs(n)));
    assert_eq!(cash_in_trial_balance(&api, Scenario::Actual), dr(1_000));
    assert_eq!(cash_in_trial_balance(&api, kept[0].scenario()), dr(1_250));
}

#[test]
fn a_scenario_is_altered_in_place_and_removed() {
    let (_dir, mut api) = company();
    let memo = vtype(BaseVoucherKind::Memorandum);
    let journal = vtype(BaseVoucherKind::Journal);
    ok(api.add_scenario("One", &[memo]));
    ok(api.add_scenario("Two", &[memo]));
    ok(api.alter_scenario("one", "First", &[journal, memo]));
    let names = |api: &Api| -> Vec<String> {
        let all = api.scenarios().unwrap();
        all.into_iter().map(|s| s.name).collect()
    };
    assert_eq!(names(&api), ["First", "Two"]);
    let mut both = vec![journal, memo];
    both.sort_unstable();
    assert_eq!(api.scenarios().unwrap()[0].types, both);
    // Its own name in other capitals is not taken.
    ok(api.alter_scenario("First", "FIRST", &[memo]));
    ok(api.remove_scenario("first"));
    assert_eq!(names(&api), ["Two"]);
}

#[test]
fn a_scenario_that_says_nothing_is_refused() {
    let (_dir, mut api) = company();
    let memo = vtype(BaseVoucherKind::Memorandum);
    assert!(reason(api.add_scenario(" ", &[memo])).contains("name"));
    assert!(reason(api.add_scenario("Empty", &[])).contains("at least one"));
    let missing = VoucherTypeId(9_999);
    assert!(reason(api.add_scenario("Missing", &[missing])).contains("9999"));
    ok(api.add_scenario("Plan", &[memo]));
    assert!(reason(api.add_scenario("PLAN", &[memo])).contains("already"));
    assert!(reason(api.alter_scenario("Other", "Other", &[memo])).contains("no scenario"));
    assert!(reason(api.remove_scenario("Other")).contains("no scenario"));
    assert_eq!(api.scenarios().unwrap().len(), 1);
}

#[test]
fn a_register_prints_in_each_of_its_layouts() {
    let (_dir, api) = company();
    let kind = ReportKind::Register(BaseVoucherKind::Receipt);
    // The receipt of 1,000: its amount bare; in columns, Cash 1,000.00 Dr and Sales 1,000.00 Cr; in
    // the extract, a debit and a credit of 1,000.00 for a group, its ledger and the total.
    for (columns, figure, times) in [
        (ColumnSpec::Single, "1,000.00", 2),
        (
            ColumnSpec::Layout(ReportLayout::Columnar(Columnar::default())),
            "1,000.00 Cr",
            2,
        ),
        (ColumnSpec::Layout(ReportLayout::Extract), "1,000.00", 6),
    ] {
        let p = params(kind.clone(), columns.clone(), Scenario::Actual);
        let doc = ok(api.print_report_document(&p));
        assert!(doc.pdf.starts_with(b"%PDF"));
        let items = doc.pages.iter().flat_map(|page| page.items.iter());
        let found = items
            .filter(|i| matches!(i, PageItem::Text { text, .. } if text == figure))
            .count();
        assert_eq!(found, times, "{columns:?}");
    }
}
