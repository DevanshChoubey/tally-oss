//! Round s41: Alt+N (Auto Column) on the trial balance, in worker mode against a real `Api`.
//!
//! Sources, read 2026-12-07: `help.tallysolutions.com/balance-sheet-tally/` ("Alt+N (Auto
//! Column)", "Monthly, Weekly, Fortnightly, and so on") and the Dashboard FAQ ("Closing Balance is
//! a cumulative balance for each month"). What a column holds is ours (the pages are silent): the
//! closing balances at the column's end; a row nil in a month is blank there. Every expected
//! figure is derived by hand from the two vouchers below.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{
    Api, ApiError, ColumnSpec, Command, Detail, ReportFilter, ReportKind, ReportParams,
};
use ledgerly_app::screens::report_view::auto_column::AutoColumns;
use ledgerly_app::screens::report_view::{ReportSource, ReportViewScreen, ViewCell};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, CompanyId, Date, GroupId, LedgerId, Outcome, Paise, Period, SignedAmount, StateCode,
    VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, Ledger, LedgerLine,
    NegativeStockPolicy, ReservedGroup, Scenario, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(1);
const SALES: LedgerId = LedgerId(2);
const RENT: LedgerId = LedgerId(3);
const KARNATAKA: u8 = 29;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(KARNATAKA).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn plain(id: LedgerId, name: &str, reserved: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(reserved)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

fn journal(id: u64, on: Date, lines: Vec<LedgerLine>) -> Voucher {
    let type_id = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    Voucher {
        id: VoucherId(id),
        type_id,
        number: None,
        series: None,
        date: on,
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
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: std::collections::BTreeMap::new(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

fn value(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) {
    match out {
        Ok(Outcome::Value(_)) => {}
        other => panic!("expected a committed value, got {other:?}"),
    }
}

fn settle(screen: &mut ReportViewScreen, worker: &ApiWorker) {
    for _ in 0..2000 {
        screen.tick(Some(worker));
        if !screen.is_loading() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the report did not arrive within the bound");
}

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::UNIX_EPOCH)
}

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn frames_until(
    screen: &mut ReportViewScreen,
    app: &mut AppCtx,
    first: Option<(Key, Modifiers)>,
    done: impl Fn(&ReportViewScreen) -> bool,
) {
    let ctx = egui::Context::default();
    let mut key = first;
    for _ in 0..2000 {
        let events = key
            .take()
            .map(|(key, modifiers)| Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            })
            .into_iter()
            .collect();
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = screen.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if done(screen) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the screen did not settle within the bound");
}

/// Sales of 10,000 in cash on 10 April; rent of 3,000 paid in cash on 20 May.
fn setup(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    for ledger in [
        plain(CASH, "Cash", ReservedGroup::CashInHand),
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        plain(RENT, "Rent", ReservedGroup::IndirectExpenses),
    ] {
        value(api.execute(Command::CreateLedger(ledger)));
    }
    value(api.execute(Command::PostVoucher(journal(
        1,
        date!(2026 - 04 - 10),
        vec![
            line(CASH, SignedAmount::dr(rs(10_000))),
            line(SALES, SignedAmount::cr(rs(10_000))),
        ],
    ))));
    value(api.execute(Command::PostVoucher(journal(
        2,
        date!(2026 - 05 - 20),
        vec![
            line(RENT, SignedAmount::dr(rs(3_000))),
            line(CASH, SignedAmount::cr(rs(3_000))),
        ],
    ))));
    api
}

fn trial_balance(period: Period) -> ReportParams {
    ReportParams {
        kind: ReportKind::TrialBalance,
        period,
        as_of: period.to(),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn cells(screen: &ReportViewScreen, label: &str) -> Vec<ViewCell> {
    screen
        .report()
        .rows
        .iter()
        .find(|r| r.label == label)
        .map_or_else(|| panic!("no row {label}"), |r| r.cells.clone())
}

fn dr(rupees: i64) -> ViewCell {
    ViewCell::Amount(SignedAmount::dr(rs(rupees)))
}

fn cr(rupees: i64) -> ViewCell {
    ViewCell::Amount(SignedAmount::cr(rs(rupees)))
}

#[test]
fn monthly_trial_balance_shows_each_months_closing_balances() {
    // provenance: derived. End of April: cash Dr 10,000, sales Cr 10,000, rent nil. End of May:
    // cash 10,000 - 3,000 = Dr 7,000, sales Cr 10,000, rent Dr 3,000.
    let worker = ApiWorker::spawn(setup("s41_tb_monthly.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(trial_balance(period))).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Monthly);
    settle(&mut screen, &worker);
    assert_eq!(
        screen.report().columns,
        [
            "Apr 2026 Debit",
            "Apr 2026 Credit",
            "May 2026 Debit",
            "May 2026 Credit"
        ]
    );
    let e = ViewCell::Empty;
    assert_eq!(
        cells(&screen, "Cash"),
        [dr(10_000), e.clone(), dr(7_000), e.clone()]
    );
    assert_eq!(
        cells(&screen, "Sales"),
        [e.clone(), cr(10_000), e.clone(), cr(10_000)]
    );
    assert_eq!(cells(&screen, "Rent"), [e.clone(), e.clone(), dr(3_000), e]);
}

#[test]
fn alt_n_opens_the_auto_column_list_on_the_trial_balance() {
    // provenance: the Balance Sheet page's "Alt+N (Auto Column)"; the list is the mock's
    // `trial-balance.auto-column`.
    let mut app = AppCtx {
        api: Some(ApiWorker::spawn(setup("s41_tb_alt_n.ledgerly")).unwrap()),
        ..AppCtx::default()
    };
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(trial_balance(period))).unwrap();
    frames_until(&mut screen, &mut app, None, |s| !s.is_loading());
    frames_until(&mut screen, &mut app, Some((Key::N, Modifiers::ALT)), |s| {
        s.auto_column_list_open()
    });
}

#[test]
fn monthly_balance_sheet_shows_each_months_sheet_with_the_profit_on_its_side() {
    // provenance: derived. End of April: cash Dr 10,000, profit (sales) Cr 10,000 on the
    // liabilities side. End of May: cash Dr 7,000, profit 10,000 - rent 3,000 = Cr 7,000.
    let worker = ApiWorker::spawn(setup("s41_bs_monthly.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut params = trial_balance(period);
    params.kind = ReportKind::BalanceSheet;
    let mut screen = ReportViewScreen::worker(ReportSource::worker(params)).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Monthly);
    settle(&mut screen, &worker);
    assert_eq!(
        screen.report().columns,
        [
            "Apr 2026 Liabilities",
            "Apr 2026 Assets",
            "May 2026 Liabilities",
            "May 2026 Assets"
        ]
    );
    let e = ViewCell::Empty;
    assert_eq!(
        cells(&screen, "Profit and Loss A/c"),
        [cr(10_000), e.clone(), cr(7_000), e.clone()]
    );
    assert_eq!(
        cells(&screen, "Cash"),
        [e.clone(), dr(10_000), e, dr(7_000)]
    );
}

/// The Group Summary of Cash-in-Hand over April and May.
fn cash_group_summary() -> ReportParams {
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut params = trial_balance(period);
    params.kind = ReportKind::GroupSummary(group(ReservedGroup::CashInHand));
    params
}

#[test]
fn alt_n_opens_the_auto_column_list_on_a_group_summary() {
    // provenance: round s42, the Balance Sheet page's "Alt+N (Auto Column)"
    // (help.tallysolutions.com/balance-sheet-tally/, read 2026-12-07); the list is the mock's
    // `balance-sheet.group-auto-column`, on the Sundry Debtors drill (a Group Summary).
    let mut app = AppCtx {
        api: Some(ApiWorker::spawn(setup("s42_group_alt_n.ledgerly")).unwrap()),
        ..AppCtx::default()
    };
    let mut screen = ReportViewScreen::worker(ReportSource::worker(cash_group_summary())).unwrap();
    frames_until(&mut screen, &mut app, None, |s| !s.is_loading());
    assert!(
        screen
            .keys(&ledgerly_app::i18n::Tr::default())
            .iter()
            .any(|k| k.keys == "Alt+N" && k.label == "Auto Column"),
        "the key bar names Alt+N, as the mock's group states do"
    );
    frames_until(&mut screen, &mut app, Some((Key::N, Modifiers::ALT)), |s| {
        s.auto_column_list_open()
    });
}

#[test]
fn monthly_group_summary_shows_each_months_closing_balances() {
    // provenance: derived, round s42 (mock `balance-sheet.group-monthly`). Cash is the only
    // ledger under Cash-in-Hand: Dr 10,000 at the end of April, 10,000 - 3,000 = Dr 7,000 at the
    // end of May.
    let worker = ApiWorker::spawn(setup("s42_group_monthly.ledgerly")).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(cash_group_summary())).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Monthly);
    settle(&mut screen, &worker);
    assert_eq!(
        screen.report().columns,
        [
            "Apr 2026 Debit",
            "Apr 2026 Credit",
            "May 2026 Debit",
            "May 2026 Credit"
        ]
    );
    let e = ViewCell::Empty;
    assert_eq!(
        cells(&screen, "Cash"),
        [dr(10_000), e.clone(), dr(7_000), e]
    );
}

#[test]
fn a_groups_drill_shows_its_group_summarys_columns_and_none_brings_it_back() {
    // provenance: derived, round s42. A group's drill is the group ledgers report (GSTIN,
    // Opening, Debit, Credit, Closing); Auto Column shows the group summary's columns (mock
    // `balance-sheet.group-monthly`), and None brings the drill back. Cash: Dr 10,000 at the end
    // of April, Dr 7,000 at the end of May.
    let worker = ApiWorker::spawn(setup("s42_group_ledgers_monthly.ledgerly")).unwrap();
    let mut params = cash_group_summary();
    params.kind = ReportKind::GroupLedgers(group(ReservedGroup::CashInHand));
    let mut screen = ReportViewScreen::worker(ReportSource::worker(params)).unwrap();
    settle(&mut screen, &worker);
    let single = screen.report().columns.clone();
    assert_eq!(single, ["GSTIN", "Opening", "Debit", "Credit", "Closing"]);
    screen.set_auto_columns(AutoColumns::Monthly);
    settle(&mut screen, &worker);
    assert_eq!(
        screen.report().columns,
        [
            "Apr 2026 Debit",
            "Apr 2026 Credit",
            "May 2026 Debit",
            "May 2026 Credit"
        ]
    );
    let e = ViewCell::Empty;
    assert_eq!(
        cells(&screen, "Cash"),
        [dr(10_000), e.clone(), dr(7_000), e]
    );
    screen.set_auto_columns(AutoColumns::None);
    settle(&mut screen, &worker);
    assert_eq!(screen.report().columns, single);
}
