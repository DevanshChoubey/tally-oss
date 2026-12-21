//! S25: `ledgerly export cost-centres` writes the Cost Category Summary, a Cost Centre Break-up
//! or a Ledger Break-up as CSV or XLSX.
//!
//! Source, read 2026-11-29: `help.tallysolutions.com/tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/`
//! (Cost Category Summary, Cost Centre Break-up) and
//! `help.tallysolutions.com/docs/te9rel65/Reports/MIS_Reports/Cost_Category_Summary.htm`.
//!
//! Provenance: `derived` by hand from the one journal below: Travel Dr 1,000.00 allocated to Pune
//! 600.00 and Head Office 400.00 in the Primary Cost Category, Cash Cr 1,000.00. The CSV writes a
//! debit as a positive rupee amount (ledgerly-reports export module docs).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, CompanyId, CostCategoryId, CostCentreId, GroupId, LedgerId, Outcome, Paise,
    SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, CostAllocation, CostCategory, CostCentre, EntityKind,
    Features, Ledger, LedgerLine, NegativeStockPolicy, ReservedGroup, Voucher, VoucherMode,
    VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(10);
const TRAVEL: LedgerId = LedgerId(20);
const PRIMARY: CostCategoryId = CostCategoryId(1);
const PUNE: CostCentreId = CostCentreId(31);
const HEAD_OFFICE: CostCentreId = CostCentreId(32);
const PROJECTS: CostCategoryId = CostCategoryId(2);
/// A centre of the Projects category named as a Primary one is: names are unique only within a
/// category.
const PROJECT_PUNE: CostCentreId = CostCentreId(41);

fn group_id(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

fn vtype(base: BaseVoucherKind) -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .unwrap()
        .id
}

fn ledger(id: LedgerId, name: &str, group: ReservedGroup, cost: bool) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group_id(group)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: cost,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Cost Works".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Proprietorship,
        features: Features {
            cost_centres: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn line(ledger: LedgerId, amount: SignedAmount, cost: Vec<CostAllocation>) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: cost.into(),
    }
}

fn ok<T: std::fmt::Debug>(r: &Result<Outcome<T>, ledgerly_api::ApiError>) {
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
}

fn company_file() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(), clock).unwrap();
    ok(&api.execute(Command::CreateLedger(ledger(
        CASH,
        "Cash",
        ReservedGroup::CashInHand,
        false,
    ))));
    ok(&api.execute(Command::CreateLedger(ledger(
        TRAVEL,
        "Travel",
        ReservedGroup::IndirectExpenses,
        true,
    ))));
    ok(&api.execute(Command::CreateCostCategory(CostCategory {
        id: PRIMARY,
        name: "Primary Cost Category".to_owned(),
    })));
    for (id, name) in [(PUNE, "Pune"), (HEAD_OFFICE, "Head Office")] {
        ok(&api.execute(Command::CreateCostCentre(CostCentre {
            id,
            name: name.to_owned(),
            category: PRIMARY,
            parent: None,
        })));
    }
    ok(&api.execute(Command::CreateCostCategory(CostCategory {
        id: PROJECTS,
        name: "Projects".to_owned(),
    })));
    ok(&api.execute(Command::CreateCostCentre(CostCentre {
        id: PROJECT_PUNE,
        name: "Pune".to_owned(),
        category: PROJECTS,
        parent: None,
    })));
    let journal = Voucher {
        id: VoucherId(1),
        type_id: vtype(BaseVoucherKind::Journal),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 06 - 10),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(
                TRAVEL,
                SignedAmount::dr(Paise::new(100_000)),
                vec![
                    CostAllocation {
                        category: PRIMARY,
                        centre: PUNE,
                        amount: Paise::new(60_000),
                    },
                    CostAllocation {
                        category: PRIMARY,
                        centre: HEAD_OFFICE,
                        amount: Paise::new(40_000),
                    },
                ],
            ),
            line(CASH, SignedAmount::cr(Paise::new(100_000)), Vec::new()),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    ok(&api.execute(Command::PostVoucher(journal)));
    drop(api);
    dir
}

/// The CSV line whose first field, with the row indent trimmed, is `label`.
fn row<'a>(csv: &'a str, label: &str) -> Vec<&'a str> {
    csv.lines()
        .map(|l| l.split(',').collect::<Vec<_>>())
        .find(|f| f.first().map(|s| s.trim()) == Some(label))
        .unwrap_or_else(|| panic!("no row {label} in\n{csv}"))
}

fn run(dir: &tempfile::TempDir, extra: &[&str]) -> (std::process::Output, std::path::PathBuf) {
    let file = dir.path().join("company.ledgerly");
    let out_path = dir.path().join("cost.csv");
    let mut args = vec![
        "export".to_owned(),
        "cost-centres".to_owned(),
        file.to_str().unwrap().to_owned(),
        "--from".to_owned(),
        "2026-04-01".to_owned(),
        "--to".to_owned(),
        "2027-03-31".to_owned(),
        "--out".to_owned(),
        out_path.to_str().unwrap().to_owned(),
    ];
    args.extend(extra.iter().map(|s| (*s).to_owned()));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(&args)
        .output()
        .unwrap();
    (out, out_path)
}

#[test]
fn the_cost_category_summary_is_written_centre_by_centre() {
    // provenance: derived — Pune Dr 600.00, Head Office Dr 400.00, the category Dr 1,000.00;
    // no credit allocations, so the closing balance equals the debit.
    let dir = company_file();
    let (out, path) = run(&dir, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let csv = std::fs::read_to_string(path).unwrap();
    assert_eq!(
        row(&csv, "Pune"),
        ["  Pune", "600.00", "", "600.00"],
        "{csv}"
    );
    assert_eq!(
        row(&csv, "Head Office"),
        ["  Head Office", "400.00", "", "400.00"],
        "{csv}"
    );
    assert_eq!(
        row(&csv, "Primary Cost Category"),
        ["Primary Cost Category", "1000.00", "", "1000.00"],
        "{csv}"
    );
}

#[test]
fn a_centres_break_up_shows_its_ledgers() {
    // provenance: derived — Pune's only allocation is 600.00 of Travel.
    let dir = company_file();
    let (out, path) = run(
        &dir,
        &["--centre", "Pune", "--category", "Primary Cost Category"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let csv = std::fs::read_to_string(path).unwrap();
    assert_eq!(
        row(&csv, "Travel"),
        ["  Travel", "600.00", "", "600.00"],
        "{csv}"
    );
}

#[test]
fn a_ledgers_break_up_shows_its_centres() {
    // provenance: derived — Travel's 1,000.00 split as Pune 600.00 and Head Office 400.00.
    let dir = company_file();
    let (out, path) = run(&dir, &["--ledger", "Travel"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let csv = std::fs::read_to_string(path).unwrap();
    assert_eq!(
        row(&csv, "Pune"),
        ["  Pune", "600.00", "", "600.00"],
        "{csv}"
    );
    assert_eq!(
        row(&csv, "Head Office"),
        ["  Head Office", "400.00", "", "400.00"],
        "{csv}"
    );
}

#[test]
fn an_unknown_centre_is_an_error_and_writes_nothing() {
    let dir = company_file();
    let (out, path) = run(&dir, &["--centre", "Mumbai"]);
    assert_ne!(out.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("Mumbai"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!path.exists());
}

#[test]
fn a_centre_name_in_two_categories_needs_the_category() {
    let dir = company_file();
    let (out, path) = run(&dir, &["--centre", "Pune"]);
    assert_ne!(out.status.code(), Some(0));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--category"), "{err}");
    assert!(!path.exists());
}

#[test]
fn the_category_picks_the_centre_of_that_name() {
    // provenance: derived — the Projects category's Pune has no allocation, so its break-up has
    // no ledger row.
    let dir = company_file();
    let (out, path) = run(&dir, &["--centre", "Pune", "--category", "Projects"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let csv = std::fs::read_to_string(path).unwrap();
    assert!(!csv.contains("Travel"), "{csv}");
}

#[test]
fn a_budget_on_a_centre_name_in_two_categories_needs_the_category() {
    // derived: Pune is a centre of two categories. The first one found used to take the budget
    // without a word.
    let dir = company_file();
    let file = dir.path().join("company.ledgerly");
    let budget = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
            .arg("budget")
            .arg(args[0])
            .arg(&file)
            .args(&args[1..])
            .output()
            .unwrap()
    };
    let year = ["--from", "2026-04-01", "--to", "2027-03-31"];
    let made = budget(&[&["add", "--name", "Plan"][..], &year[..]].concat());
    assert!(made.status.success(), "{made:?}");
    let set = [
        "set",
        "--budget",
        "Plan",
        "--cost-centre",
        "Pune",
        "--figure",
        "expenses",
        "--amount",
        "500",
        "--side",
        "dr",
    ];
    let unclear = budget(&set);
    assert!(!unclear.status.success());
    let err = String::from_utf8(unclear.stderr).unwrap();
    assert!(err.contains("--category"), "{err}");
    let named = budget(&[&set[..], &["--category", "Projects"][..]].concat());
    assert!(named.status.success(), "{named:?}");
    let list = String::from_utf8(budget(&["list"]).stdout).unwrap();
    assert!(list.contains("Pune (Projects)"), "{list}");
}
