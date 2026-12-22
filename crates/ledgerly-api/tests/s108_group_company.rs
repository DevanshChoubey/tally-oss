//! Round s108: a group company, through the API. All names and figures are fictional.
//!
//! Sources, read 2026-12-21: the group company page
//! (<https://help.tallysolutions.com/tally-prime/tally-company/group-company-tally/>) and the Balance
//! Sheet page (<https://help.tallysolutions.com/balance-sheet-tally/>); see `group_company.rs` for
//! what each settles and what is ours.
//!
//! Provenance: `derived`, by hand. Books of both members begin 1 April 2026; every voucher is a
//! journal of two lines; the reports are for 1 to 30 April 2026.
//! - Alpha Traders: Capital Cr 50,000 and Godown stock Dr 50,000 opening; 10 April Cash Dr and
//!   Sales Cr 100,000; 12 April Purchases Dr and Cash Cr 30,000; closing stock 40,000 entered for
//!   30 April. Cash 70,000 Dr. Gross profit 100,000 + 40,000 - 50,000 - 30,000 = 60,000, no
//!   indirect expense, net profit 60,000.
//! - Beta Traders (has Rent, which Alpha has not): Capital Cr 20,000 and Godown stock Dr 20,000
//!   opening; 10 April Cash Dr and Sales Cr 40,000; 12 April Purchases Dr and Cash Cr 10,000; 15
//!   April Rent Dr and Cash Cr 5,000; closing stock 25,000. Cash 25,000 Dr. Gross profit 40,000 +
//!   25,000 - 20,000 - 10,000 = 35,000; net profit 30,000.
//! - The group: Cash 95,000, Capital 70,000, Godown stock 70,000, Sales 140,000, Purchases 40,000,
//!   Rent 5,000 (only Beta's); opening stock 70,000, closing stock 65,000, gross profit 95,000, net
//!   profit 90,000; balance sheet sides 160,000 (capital 70,000 + profit 90,000; cash 95,000 + stock
//!   65,000).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::path::{Path, PathBuf};

use ledgerly_api::{
    Api, Command, ExportFormat, GroupCompany, GroupError, GroupFault, GroupRefusal, GroupReport,
    MemberFault, MemberLayout, Password,
};
use ledgerly_core::{Clock, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, ClosingValue, Company, LedgerLine, ReservedGroup, Scenario, Voucher,
    VoucherMode, VoucherStatus,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{company, ok, plain, vtype};
use time::OffsetDateTime;
use time::macros::date;

const CAPITAL: LedgerId = LedgerId(41);
const GODOWN: LedgerId = LedgerId(42);
const SALES: LedgerId = LedgerId(43);
const BUYING: LedgerId = LedgerId(44);
const RENT: LedgerId = LedgerId(45);

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn dr(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(rupees)))
}

fn cr(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(rs(rupees)))
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    }
}

fn journal(id: u64, on: time::Date, debit: LedgerId, credit: LedgerId, rupees: i64) -> Voucher {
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
        ledger_lines: vec![
            line(debit, SignedAmount::dr(rs(rupees))),
            line(credit, SignedAmount::cr(rs(rupees))),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

/// What one member company holds beyond the ledgers all of them have.
struct Spec {
    name: &'static str,
    file: &'static str,
    begins: time::Date,
    capital: i64,
    closing: i64,
    rent: bool,
    /// Voucher id, date, ledger name debited, ledger name credited, rupees.
    entries: &'static [(u64, time::Date, &'static str, &'static str, i64)],
}

const ALPHA: Spec = Spec {
    name: "Alpha Traders",
    file: "alpha.ledgerly",
    begins: date!(2026 - 04 - 01),
    capital: 50_000,
    closing: 40_000,
    rent: false,
    entries: &[
        (1, date!(2026 - 04 - 10), "Cash", "Sales", 100_000),
        (2, date!(2026 - 04 - 12), "Purchases", "Cash", 30_000),
    ],
};

const BETA: Spec = Spec {
    name: "Beta Traders",
    file: "beta.ledgerly",
    begins: date!(2026 - 04 - 01),
    capital: 20_000,
    closing: 25_000,
    rent: true,
    entries: &[
        (1, date!(2026 - 04 - 10), "Cash", "Sales", 40_000),
        (2, date!(2026 - 04 - 12), "Purchases", "Cash", 10_000),
        (3, date!(2026 - 04 - 15), "Rent", "Cash", 5_000),
    ],
};

fn id_of(api: &Api, name: &str) -> LedgerId {
    let books = ok(api.books());
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id
}

/// Makes the company file of `spec` in `dir`, closes it, and gives its path.
fn make_member(dir: &Path, spec: &Spec) -> PathBuf {
    let path = dir.join(spec.file);
    let own = Company {
        name: spec.name.to_owned(),
        books_begin: spec.begins,
        fy_start: spec.begins,
        ..company()
    };
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = ok(Api::create_company(&path, &own, clock));
    let mut capital = plain(CAPITAL, "Capital", ReservedGroup::CapitalAccount);
    capital.opening = SignedAmount::cr(rs(spec.capital));
    let mut godown = plain(GODOWN, "Godown stock", ReservedGroup::StockInHand);
    godown.opening = SignedAmount::dr(rs(spec.capital));
    let mut ledgers = vec![
        capital,
        godown.clone(),
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        plain(BUYING, "Purchases", ReservedGroup::PurchaseAccounts),
    ];
    if spec.rent {
        ledgers.push(plain(RENT, "Rent", ReservedGroup::IndirectExpenses));
    }
    for ledger in ledgers {
        ok(api.execute(Command::CreateLedger(ledger)));
    }
    if spec.closing != 0 {
        godown.closing_values = vec![ClosingValue {
            date: date!(2026 - 04 - 30),
            amount: rs(spec.closing),
        }];
        ok(api.execute(Command::AlterLedger(godown)));
    }
    for (id, on, debit, credit, rupees) in spec.entries {
        let voucher = journal(*id, *on, id_of(&api, debit), id_of(&api, credit), *rupees);
        ok(api.execute(Command::PostVoucher(voucher)));
    }
    path
}

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2026 - 04 - 30)).unwrap(),
        as_of: date!(2026 - 04 - 30),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

/// The two members and the group file in a fresh folder.
fn group_of_two() -> (tempfile::TempDir, GroupCompany, [PathBuf; 2]) {
    let dir = tempfile::tempdir().unwrap();
    let paths = [
        make_member(dir.path(), &ALPHA),
        make_member(dir.path(), &BETA),
    ];
    let group = GroupCompany::new("Traders Group", &paths, date!(2026 - 04 - 01)).unwrap();
    (dir, group, paths)
}

fn cells(report: &Report, label: &str) -> Vec<Cell> {
    report
        .rows
        .iter()
        .find(|r| r.label == label)
        .unwrap_or_else(|| panic!("no row {label:?} in {:#?}", report.rows))
        .cells
        .clone()
}

fn refusal(outcome: Result<Outcome<Report>, ledgerly_api::ApiError>) -> ledgerly_core::Unsupported {
    match outcome.unwrap() {
        Outcome::Unsupported(refused) => refused,
        other @ Outcome::Value(_) => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn trial_balance_of_the_group_adds_the_members_and_keeps_rent_which_only_beta_has() {
    let (_dir, group, _paths) = group_of_two();
    let report = ok(group.report(&params(ReportKind::TrialBalance), MemberLayout::Total));
    assert_eq!(cells(&report, "Cash"), vec![dr(95_000), Cell::Empty]);
    assert_eq!(cells(&report, "Capital"), vec![Cell::Empty, cr(70_000)]);
    assert_eq!(
        cells(&report, "Godown stock"),
        vec![dr(70_000), Cell::Empty]
    );
    assert_eq!(cells(&report, "Sales"), vec![Cell::Empty, cr(140_000)]);
    assert_eq!(cells(&report, "Purchases"), vec![dr(40_000), Cell::Empty]);
    assert_eq!(cells(&report, "Rent"), vec![dr(5_000), Cell::Empty]);
    assert_eq!(report.totals, vec![dr(210_000), cr(210_000)]);
}

#[test]
fn profit_and_loss_of_the_group_has_opening_closing_stock_and_profit() {
    let (_dir, group, _paths) = group_of_two();
    let report = ok(group.report(&params(ReportKind::ProfitAndLoss), MemberLayout::Total));
    assert_eq!(cells(&report, "Opening stock"), vec![dr(70_000)]);
    assert_eq!(cells(&report, "Closing stock"), vec![cr(65_000)]);
    assert_eq!(
        cells(&report, "Gross profit"),
        vec![Cell::Signed(rs(95_000))]
    );
    assert_eq!(cells(&report, "Net profit"), vec![Cell::Signed(rs(90_000))]);
    // derived: debit side 70,000 + 40,000 + gross profit 95,000 = 205,000 = credit side 140,000 +
    // 65,000; the account: indirect expense 5,000 + net profit 90,000 = 95,000.
    assert_eq!(cells(&report, "Trading total"), vec![dr(205_000)]);
    assert_eq!(cells(&report, "Profit and loss total"), vec![dr(95_000)]);
    assert_eq!(report.totals, vec![Cell::Signed(rs(90_000))]);
}

#[test]
fn balance_sheet_of_the_group_balances_at_the_sum_of_the_members() {
    let (_dir, group, _paths) = group_of_two();
    let report = ok(group.report(&params(ReportKind::BalanceSheet), MemberLayout::Total));
    assert_eq!(
        cells(&report, "Closing stock"),
        vec![Cell::Empty, dr(65_000)]
    );
    assert_eq!(cells(&report, "Cash"), vec![Cell::Empty, dr(95_000)]);
    assert_eq!(cells(&report, "Capital"), vec![cr(70_000), Cell::Empty]);
    assert_eq!(
        cells(&report, "Profit and Loss A/c"),
        vec![cr(90_000), Cell::Empty]
    );
    assert_eq!(report.totals, vec![cr(160_000), dr(160_000)]);
    assert!(
        report
            .notes
            .iter()
            .any(|n| n == ledgerly_api::GROUP_BETWEEN_NOTE),
        "{:?}",
        report.notes
    );
}

/// Each member's own report, as opened on its own.
fn own_report(path: &Path, kind: ReportKind) -> Report {
    let api = Api::open(path).unwrap();
    ok(api.report(&params(kind)))
}

#[test]
fn member_columns_equal_the_members_own_reports_row_for_row() {
    let (_dir, group, paths) = group_of_two();
    for kind in [
        ReportKind::TrialBalance,
        ReportKind::BalanceSheet,
        ReportKind::ProfitAndLoss,
    ] {
        let report = ok(group.report(&params(kind.clone()), MemberLayout::ByMember));
        let width = report.columns.len() / 3;
        for (index, path) in paths.iter().enumerate() {
            let own = own_report(path, kind.clone());
            for row in &report.rows {
                let mine = &row.cells[index * width..(index + 1) * width];
                let expected = own
                    .rows
                    .iter()
                    .find(|r| r.label == row.label)
                    .map_or_else(|| vec![Cell::Empty; width], |r| r.cells.clone());
                assert_eq!(mine, expected.as_slice(), "{} / {}", row.label, index);
            }
            assert_eq!(
                report.totals[index * width..(index + 1) * width],
                own.totals[..]
            );
        }
    }
}

#[test]
fn a_member_changed_after_the_group_was_made_is_in_the_next_report() {
    let (_dir, group, paths) = group_of_two();
    let before = ok(group.report(&params(ReportKind::ProfitAndLoss), MemberLayout::Total));
    assert_eq!(
        cells(&before, "Gross profit"),
        vec![Cell::Signed(rs(95_000))]
    );
    let mut alpha = Api::open(&paths[0]).unwrap();
    let cash = id_of(&alpha, "Cash");
    let sales = id_of(&alpha, "Sales");
    ok(alpha.execute(Command::PostVoucher(journal(
        5,
        date!(2026 - 04 - 20),
        cash,
        sales,
        10_000,
    ))));
    drop(alpha);
    // derived: 10,000 more sales add 10,000 to the gross profit: 95,000 + 10,000 = 105,000.
    let after = ok(group.report(&params(ReportKind::ProfitAndLoss), MemberLayout::Total));
    assert_eq!(
        cells(&after, "Gross profit"),
        vec![Cell::Signed(rs(105_000))]
    );
    assert_eq!(cells(&after, "Sales Accounts"), vec![cr(150_000)]);
}

#[test]
fn creating_saving_and_deleting_a_group_leaves_the_members_files_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let paths = [
        make_member(dir.path(), &ALPHA),
        make_member(dir.path(), &BETA),
    ];
    let bytes_before: Vec<Vec<u8>> = paths.iter().map(|p| std::fs::read(p).unwrap()).collect();
    let group = GroupCompany::new("Traders Group", &paths, date!(2026 - 04 - 01)).unwrap();
    let saved = dir.path().join("traders.ledgerly-group");
    group.save(&saved).unwrap();
    assert_eq!(GroupCompany::load(&saved).unwrap(), group);
    ok(group.report(&params(ReportKind::TrialBalance), MemberLayout::Total));
    GroupCompany::delete(&saved).unwrap();
    assert!(!saved.exists());
    let bytes_after: Vec<Vec<u8>> = paths.iter().map(|p| std::fs::read(p).unwrap()).collect();
    assert_eq!(bytes_before, bytes_after);
}

#[test]
fn a_group_needs_two_distinct_members_a_name_and_a_start_inside_their_books() {
    let dir = tempfile::tempdir().unwrap();
    let alpha = make_member(dir.path(), &ALPHA);
    let from = date!(2026 - 04 - 01);
    let say = |result: Result<GroupCompany, GroupError>| result.unwrap_err().to_string();
    assert_eq!(
        say(GroupCompany::new("G", std::slice::from_ref(&alpha), from)),
        "Choose at least two member companies."
    );
    assert_eq!(
        say(GroupCompany::new(
            "G",
            &[alpha.clone(), alpha.clone()],
            from
        )),
        "A company is chosen twice."
    );
    let beta = make_member(dir.path(), &BETA);
    assert_eq!(
        say(GroupCompany::new(" ", &[alpha.clone(), beta.clone()], from)),
        "Enter a name for the group company."
    );
    assert_eq!(
        say(GroupCompany::new(
            "G",
            &[alpha, beta],
            date!(2026 - 03 - 01)
        )),
        "The books of Alpha Traders begin on 2026-04-01. Start the group on or after that day."
    );
}

#[test]
fn a_member_that_is_missing_refuses_the_report_and_is_named() {
    let (_dir, group, paths) = group_of_two();
    std::fs::remove_file(&paths[1]).unwrap();
    let refused = refusal(group.report(&params(ReportKind::TrialBalance), MemberLayout::Total));
    assert_eq!(refused.what, "Beta Traders");
    assert_eq!(
        refused.reason,
        "Beta Traders: its company file cannot be found"
    );
}

#[test]
fn a_member_protected_with_a_password_refuses_the_report_and_is_named() {
    let (_dir, group, paths) = group_of_two();
    let mut beta = Api::open(&paths[1]).unwrap();
    beta.encrypt_company("test-vault-pass").unwrap();
    drop(beta);
    let refused = refusal(group.report(&params(ReportKind::BalanceSheet), MemberLayout::ByMember));
    assert_eq!(refused.what, "Beta Traders");
    assert!(
        refused.reason.contains("protected with a password"),
        "{}",
        refused.reason
    );
}

#[test]
fn a_member_with_security_control_refuses_the_report_and_is_named() {
    let (_dir, group, paths) = group_of_two();
    let mut alpha = Api::open(&paths[0]).unwrap();
    alpha
        .enable_security("Meera", &Password::new("test-admin-pass"))
        .unwrap();
    drop(alpha);
    let refused = refusal(group.report(&params(ReportKind::ProfitAndLoss), MemberLayout::Total));
    assert_eq!(refused.what, "Alpha Traders");
    assert!(
        refused.reason.contains("security control"),
        "{}",
        refused.reason
    );
}

#[test]
fn a_member_of_a_newer_version_refuses_the_report_and_is_named() {
    let (_dir, group, paths) = group_of_two();
    let conn = rusqlite::Connection::open(&paths[1]).unwrap();
    conn.pragma_update(None, "user_version", 99).unwrap();
    drop(conn);
    let refused = refusal(group.report(&params(ReportKind::TrialBalance), MemberLayout::Total));
    assert_eq!(refused.what, "Beta Traders");
    assert!(
        refused.reason.contains("newer version"),
        "{}",
        refused.reason
    );
}

#[test]
fn a_damaged_member_refuses_the_report_and_is_named() {
    let (_dir, group, paths) = group_of_two();
    std::fs::write(&paths[0], b"this is text, not a company file at all").unwrap();
    let refused = refusal(group.report(&params(ReportKind::TrialBalance), MemberLayout::Total));
    assert_eq!(refused.what, "Alpha Traders");
    assert!(refused.reason.contains("damaged"), "{}", refused.reason);
}

#[test]
fn a_member_held_by_another_program_is_in_use_and_not_damaged() {
    // derived: another connection holds Beta's file with an exclusive lock (the rollback journal
    // is used, as a WAL file is read past its writer), so nobody can read it until it is released;
    // the file is sound, and once the lock is gone the group's report comes. The refusal takes the
    // store's busy timeout of 5 seconds.
    let (_dir, group, paths) = group_of_two();
    let holder = rusqlite::Connection::open(&paths[1]).unwrap();
    let mode: String = holder
        .pragma_update_and_check(None, "journal_mode", "DELETE", |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "delete");
    holder.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let typed = group
        .report_typed(&params(ReportKind::TrialBalance), MemberLayout::Total)
        .unwrap();
    assert_eq!(
        typed,
        GroupReport::Refused(GroupRefusal::Member {
            member: "Beta Traders".to_owned(),
            fault: MemberFault::InUse,
        })
    );
    holder.execute_batch("ROLLBACK").unwrap();
    drop(holder);
    let report = ok(group.report(&params(ReportKind::TrialBalance), MemberLayout::Total));
    assert_eq!(report.totals, vec![dr(210_000), cr(210_000)]);
}

#[test]
fn dates_before_the_group_or_a_members_books_and_other_reports_are_refused() {
    let (dir, group, _paths) = group_of_two();
    let early = ReportParams {
        period: Period::new(date!(2026 - 03 - 01), date!(2026 - 04 - 30)).unwrap(),
        ..params(ReportKind::ProfitAndLoss)
    };
    let refused = refusal(group.report(&early, MemberLayout::Total));
    assert_eq!(
        refused.reason,
        "Traders Group starts on 2026-04-01. Choose dates from then."
    );
    let june = Spec {
        name: "Gamma Traders",
        file: "gamma.ledgerly",
        begins: date!(2026 - 06 - 01),
        capital: 10_000,
        closing: 0,
        rent: false,
        entries: &[],
    };
    let gamma = make_member(dir.path(), &june);
    let mut mixed = group.clone();
    mixed.members.push(ledgerly_api::GroupMember {
        name: "Gamma Traders".to_owned(),
        path: gamma,
    });
    let refused = refusal(mixed.report(&params(ReportKind::TrialBalance), MemberLayout::Total));
    assert_eq!(refused.what, "Gamma Traders");
    assert_eq!(
        refused.reason,
        "Gamma Traders: its books begin on 2026-06-01, after 2026-04-30. Choose dates from then."
    );
    let day_book = refusal(group.report(&params(ReportKind::DayBook), MemberLayout::Total));
    assert!(
        day_book.reason.contains("Trial Balance, the Balance Sheet"),
        "{}",
        day_book.reason
    );
    let monthly = ReportParams {
        columns: ColumnSpec::Monthly,
        ..params(ReportKind::TrialBalance)
    };
    let refused = refusal(group.report(&monthly, MemberLayout::Total));
    assert!(
        refused.reason.contains("one column for each member"),
        "{}",
        refused.reason
    );
}

#[test]
fn export_carries_the_member_columns_and_print_is_refused_in_words() {
    let (dir, group, _paths) = group_of_two();
    let csv = dir.path().join("group.csv");
    let wrote = group
        .export(
            &params(ReportKind::ProfitAndLoss),
            MemberLayout::ByMember,
            ExportFormat::Csv,
            &csv,
        )
        .unwrap();
    assert!(matches!(wrote, Outcome::Value(())));
    let text = std::fs::read_to_string(&csv).unwrap();
    assert!(
        text.contains("Alpha Traders") && text.contains("Beta Traders") && text.contains("Total"),
        "{text}"
    );
    let pdf = dir.path().join("group.pdf");
    match group
        .export(
            &params(ReportKind::ProfitAndLoss),
            MemberLayout::Total,
            ExportFormat::Pdf,
            &pdf,
        )
        .unwrap()
    {
        Outcome::Unsupported(refused) => {
            assert!(refused.reason.contains("not printed"), "{}", refused.reason);
        }
        other @ Outcome::Value(()) => panic!("expected a refusal, got {other:?}"),
    }
    assert!(!pdf.exists());
}

// Round s109: the refusals are typed, so a screen words them in either language. The English
// words (`to_unsupported`) are what `report` has always given.

#[test]
fn a_missing_member_is_a_typed_refusal_that_gives_the_same_english_as_report() {
    // derived: the file of Beta Traders is gone, so the group names Beta Traders with the kind
    // Missing, and the English refusal is the one the report gave before it was typed.
    let (_dir, group, paths) = group_of_two();
    std::fs::remove_file(&paths[1]).unwrap();
    let typed = group
        .report_typed(&params(ReportKind::TrialBalance), MemberLayout::Total)
        .unwrap();
    let expected = GroupRefusal::Member {
        member: "Beta Traders".to_owned(),
        fault: MemberFault::Missing,
    };
    assert_eq!(typed, GroupReport::Refused(expected.clone()));
    let said = refusal(group.report(&params(ReportKind::TrialBalance), MemberLayout::Total));
    assert_eq!(said, expected.to_unsupported());
}

#[test]
fn dates_before_the_group_starts_are_a_typed_refusal_naming_the_group() {
    // derived: the group starts 1 April 2026, so a period from 1 March is refused with the group's
    // name and its start day.
    let (_dir, group, _paths) = group_of_two();
    let mut early = params(ReportKind::TrialBalance);
    early.period = Period::new(date!(2026 - 03 - 01), date!(2026 - 04 - 30)).unwrap();
    let typed = group.report_typed(&early, MemberLayout::Total).unwrap();
    assert_eq!(
        typed,
        GroupReport::Refused(GroupRefusal::BeforeStart {
            group: "Traders Group".to_owned(),
            from: date!(2026 - 04 - 01),
        })
    );
}

#[test]
fn a_group_that_starts_before_a_members_books_names_that_member() {
    // derived: the group file says it starts 1 March 2026 while both members' books begin on
    // 1 April 2026, so a period from 1 March passes the group's own check and the first member,
    // Alpha Traders, is named with the day its books begin and the day asked.
    let (_dir, group, _paths) = group_of_two();
    let early = GroupCompany {
        from: date!(2026 - 03 - 01),
        ..group
    };
    let mut asked = params(ReportKind::TrialBalance);
    asked.period = Period::new(date!(2026 - 03 - 01), date!(2026 - 03 - 31)).unwrap();
    asked.as_of = date!(2026 - 03 - 31);
    let typed = early.report_typed(&asked, MemberLayout::Total).unwrap();
    assert_eq!(
        typed,
        GroupReport::Refused(GroupRefusal::BooksBegin {
            member: "Alpha Traders".to_owned(),
            begins: date!(2026 - 04 - 01),
            day: date!(2026 - 03 - 31),
        })
    );
}

#[test]
fn a_group_fault_gives_the_english_the_form_always_gave() {
    // derived: the fault of a name that is empty reads as the sentence the API gave before.
    let dir = tempfile::tempdir().unwrap();
    let paths = [
        make_member(dir.path(), &ALPHA),
        make_member(dir.path(), &BETA),
    ];
    match GroupCompany::new(" ", &paths, date!(2026 - 04 - 01)) {
        Err(GroupError::Invalid(fault)) => {
            assert_eq!(fault, GroupFault::NoName);
            assert_eq!(fault.english(), "Enter a name for the group company.");
        }
        Err(other @ GroupError::File { .. }) => panic!("expected a refused name, got {other:?}"),
        Ok(group) => panic!("expected a refused name, got {group:?}"),
    }
}
