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
use ledgerly_app::screens::report_view::{ReportSource, ReportViewScreen, ViewCell, ViewKey};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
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
        closing_values: Vec::new(),
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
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
fn columns_chosen_while_an_older_answer_waits_are_the_ones_shown() {
    // provenance: derived, the figures of the monthly trial balance above. The answer without
    // columns is made and waits to be read when Monthly is chosen: it must neither come on screen
    // nor take the choice back.
    let worker = ApiWorker::spawn(setup("s41_tb_older_waits.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(trial_balance(period))).unwrap();
    screen.tick(Some(&worker));
    let mut queued = worker.run(|_api| ());
    let start = std::time::Instant::now();
    while !matches!(queued.poll(), ledgerly_app::worker::Poll::Ready(())) {
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
    screen.set_auto_columns(AutoColumns::Monthly);
    let held = worker.hold();
    screen.tick(Some(&worker));
    assert!(
        screen.report().rows.is_empty(),
        "the older answer is not shown"
    );
    assert!(screen.is_loading());
    drop(held);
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

/// Selects the row on show labelled `label` whose key `wanted` accepts, and presses Enter on it.
fn enter_on(
    screen: &mut ReportViewScreen,
    label: &str,
    wanted: impl Fn(&ViewKey) -> bool,
) -> Box<dyn Screen> {
    // The rows on show (the mock layouts redraw the engine's rows), walked with the cursor.
    let found = (0..500).find(|&i| {
        screen.select(i);
        screen.selected() == i
            && screen
                .selected_row()
                .is_some_and(|r| r.label == label && r.key.as_ref().is_some_and(&wanted))
    });
    let Some(index) = found else {
        let shown: Vec<_> = (0..500)
            .map_while(|i| {
                screen.select(i);
                (screen.selected() == i).then(|| screen.selected_row().cloned())
            })
            .collect();
        panic!("no row {label} on show: {shown:?}");
    };
    screen.select(index);
    match screen.drill() {
        ScreenAction::Push(next) => next,
        ScreenAction::Stay | ScreenAction::Replace(_) | ScreenAction::Pop => {
            panic!("the drill opened nothing: {:?}", screen.notice())
        }
    }
}

/// Draws a drilled screen for a bounded number of frames, until its report has arrived; its
/// title then. A drill whose report never arrives (an `Unsupported` answer) keeps the pending
/// title, "Report".
fn drilled_title(mut screen: Box<dyn Screen>, worker: ApiWorker) -> String {
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let tr = ledgerly_app::i18n::Tr::default();
    let mut title = screen.title(&tr);
    for _ in 0..600 {
        let out = ctx.run_ui(RawInput::default(), |ui| {
            let _stay = screen.ui(ui, &mut app);
        });
        out.drop_without_applying_deltas();
        title = screen.title(&tr);
        if title != "Report" {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    title
}

fn is_ledger(key: &ViewKey) -> bool {
    matches!(key, ViewKey::Ledger(_))
}

#[test]
fn enter_on_a_ledger_of_the_monthly_trial_balance_opens_its_vouchers_in_one_column() {
    // provenance: derived, round s43. The ledger report has no columns, so a ledger opened from
    // a report with Auto Column opens in one column (remote.rs `drill_params`); before round s42
    // the drill passed Monthly on and the engine answered Unsupported, so the report never came.
    // A drill level reads as the name drilled (`drill_title`): "Cash".
    let worker = ApiWorker::spawn(setup("s43_tb_monthly_drill.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(trial_balance(period))).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Monthly);
    settle(&mut screen, &worker);
    let next = enter_on(&mut screen, "Cash", is_ledger);
    assert_eq!(drilled_title(next, worker), "Cash");
}

#[test]
fn enter_on_a_ledger_of_the_monthly_balance_sheet_opens_its_vouchers_in_one_column() {
    // provenance: derived, round s43, as the trial balance test above.
    let worker = ApiWorker::spawn(setup("s43_bs_monthly_drill.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut params = trial_balance(period);
    params.kind = ReportKind::BalanceSheet;
    let mut screen = ReportViewScreen::worker(ReportSource::worker(params)).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Monthly);
    settle(&mut screen, &worker);
    let next = enter_on(&mut screen, "Cash", is_ledger);
    assert_eq!(drilled_title(next, worker), "Cash");
}

#[test]
fn enter_on_a_ledger_of_a_monthly_group_summary_opens_its_vouchers_in_one_column() {
    // provenance: derived, round s43 (mock `balance-sheet.group-monthly`: a group's drill with
    // Auto Column); a ledger opened from it opens in one column, titled by its name.
    let worker = ApiWorker::spawn(setup("s43_group_monthly_drill.ledgerly")).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(cash_group_summary())).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Monthly);
    settle(&mut screen, &worker);
    let next = enter_on(&mut screen, "Cash", is_ledger);
    assert_eq!(drilled_title(next, worker), "Cash");
}

#[test]
fn enter_on_a_group_of_the_monthly_balance_sheet_opens_its_ledgers_in_one_column() {
    // provenance: derived, round s43. The group ledgers report has no columns either, so a group
    // opened from a report with Auto Column opens in one column, titled by the group's name.
    let worker = ApiWorker::spawn(setup("s43_bs_monthly_group_drill.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut params = trial_balance(period);
    params.kind = ReportKind::BalanceSheet;
    let mut screen = ReportViewScreen::worker(ReportSource::worker(params)).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Monthly);
    settle(&mut screen, &worker);
    let next = enter_on(&mut screen, "Current Assets", |k| {
        matches!(k, ViewKey::Group(_))
    });
    assert_eq!(drilled_title(next, worker), "Current Assets");
}

#[test]
fn daily_trial_balance_shows_each_days_closing_balances() {
    // provenance: derived, round s43. Source for the choice: the Balance Sheet page's "You can
    // choose different time periods such as daily, weekly, monthly, quarterly, and so on" (read
    // 2026-12-07). 9 to 11 April: cash and sales nil on the 9th; the sale of 10,000 on the 10th
    // gives cash Dr 10,000 and sales Cr 10,000 at the end of the 10th and of the 11th.
    let worker = ApiWorker::spawn(setup("s43_tb_daily.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 09), date!(2026 - 04 - 11)).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(trial_balance(period))).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Daily);
    settle(&mut screen, &worker);
    assert_eq!(
        screen.report().columns,
        [
            "09-Apr-2026 Debit",
            "09-Apr-2026 Credit",
            "10-Apr-2026 Debit",
            "10-Apr-2026 Credit",
            "11-Apr-2026 Debit",
            "11-Apr-2026 Credit"
        ]
    );
    let e = ViewCell::Empty;
    assert_eq!(
        cells(&screen, "Cash"),
        [
            e.clone(),
            e.clone(),
            dr(10_000),
            e.clone(),
            dr(10_000),
            e.clone()
        ]
    );
    assert_eq!(
        cells(&screen, "Sales"),
        [e.clone(), e.clone(), e.clone(), cr(10_000), e, cr(10_000)]
    );
}

#[test]
fn daily_columns_follow_a_new_period() {
    // provenance: derived, round s43. A new period has its own days, as quarters do (s39): 20
    // and 21 May give two days, the rent of 3,000 paid on the 20th.
    let worker = ApiWorker::spawn(setup("s43_tb_daily_period.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 09), date!(2026 - 04 - 11)).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(trial_balance(period))).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Daily);
    settle(&mut screen, &worker);
    screen.set_period(Period::new(date!(2026 - 05 - 20), date!(2026 - 05 - 21)).unwrap());
    settle(&mut screen, &worker);
    assert_eq!(
        screen.report().columns,
        [
            "20-May-2026 Debit",
            "20-May-2026 Credit",
            "21-May-2026 Debit",
            "21-May-2026 Credit"
        ]
    );
    let e = ViewCell::Empty;
    assert_eq!(cells(&screen, "Rent"), [dr(3_000), e.clone(), dr(3_000), e]);
}

#[test]
fn daily_balance_sheet_and_group_drill_show_each_days_closing_balances() {
    // provenance: derived, round s43. 9 to 11 April: cash nil on the 9th, Dr 10,000 at the end
    // of the 10th and the 11th (the sale on the 10th), on the balance sheet's assets side and in
    // Cash-in-Hand's drill.
    let worker = ApiWorker::spawn(setup("s43_bs_daily.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 09), date!(2026 - 04 - 11)).unwrap();
    let mut params = trial_balance(period);
    params.kind = ReportKind::BalanceSheet;
    let mut screen = ReportViewScreen::worker(ReportSource::worker(params.clone())).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Daily);
    settle(&mut screen, &worker);
    assert_eq!(
        screen.report().columns,
        [
            "09-Apr-2026 Liabilities",
            "09-Apr-2026 Assets",
            "10-Apr-2026 Liabilities",
            "10-Apr-2026 Assets",
            "11-Apr-2026 Liabilities",
            "11-Apr-2026 Assets"
        ]
    );
    let e = ViewCell::Empty;
    assert_eq!(
        cells(&screen, "Cash"),
        [
            e.clone(),
            e.clone(),
            e.clone(),
            dr(10_000),
            e.clone(),
            dr(10_000)
        ]
    );
    params.kind = ReportKind::GroupLedgers(group(ReservedGroup::CashInHand));
    let mut drill = ReportViewScreen::worker(ReportSource::worker(params)).unwrap();
    settle(&mut drill, &worker);
    drill.set_auto_columns(AutoColumns::Daily);
    settle(&mut drill, &worker);
    assert_eq!(
        cells(&drill, "Cash"),
        [e.clone(), e.clone(), dr(10_000), e.clone(), dr(10_000), e]
    );
}

// Round s44: the Ledger Monthly Summary. The Accounting FAQ
// (<https://help.tallysolutions.com/accounting-faq/>, read 2026-12-07): F6 (Monthly) on a ledger's
// vouchers shows the monthly summary; the Cash/Bank Book page
// (<https://help.tallysolutions.com/cash-bank-book-tally/>, read 2026-12-07): it shows the Debit and
// Credit amounts and the closing balance of each month. Mock `balance-sheet.ledger-monthly`.

fn cash_vouchers(period: Period) -> ReportParams {
    let mut p = trial_balance(period);
    p.kind = ReportKind::LedgerVouchers(CASH);
    p
}

/// Draws `screen` with `key` pressed once and returns the screen its frames push.
fn pushed_by(
    screen: &mut ReportViewScreen,
    app: &mut AppCtx,
    key: (Key, Modifiers),
) -> Option<Box<dyn Screen>> {
    let ctx = egui::Context::default();
    let mut first = Some(key);
    for _ in 0..50 {
        let events = first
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
        let mut action = ScreenAction::Stay;
        let out = ctx.run_ui(input, |ui| {
            action = screen.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if let ScreenAction::Push(next) = action {
            return Some(next);
        }
    }
    None
}

#[test]
fn f6_on_a_ledgers_vouchers_opens_its_monthly_summary() {
    let worker = ApiWorker::spawn(setup("s44_lms_f6.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(cash_vouchers(period))).unwrap();
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    frames_until(&mut screen, &mut app, None, |s| !s.is_loading());
    assert!(
        screen
            .keys(&ledgerly_app::i18n::Tr::default())
            .iter()
            .any(|k| k.keys == "F6"),
        "the key bar offers F6"
    );
    let next = pushed_by(&mut screen, &mut app, (Key::F6, Modifiers::NONE));
    let Some(next) = next else {
        panic!("F6 opened nothing: {:?}", screen.notice());
    };
    let worker = app.api.take().unwrap();
    assert_eq!(drilled_title(next, worker), "Ledger Monthly Summary: Cash");
}

#[test]
fn the_monthly_summary_shows_each_months_debit_credit_and_closing() {
    let worker = ApiWorker::spawn(setup("s44_lms_rows.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let screen = ReportViewScreen::worker(ReportSource::worker(cash_vouchers(period))).unwrap();
    let Some(mut monthly) = screen.monthly_summary() else {
        panic!("no monthly summary of a ledger's vouchers");
    };
    settle(&mut monthly, &worker);
    // provenance: derived. Cash opens at nil; April: sales of 10,000 in, closing Dr 10,000; May:
    // rent of 3,000 out, closing 10,000 - 3,000 = Dr 7,000.
    assert_eq!(
        cells(&monthly, "Apr 2026"),
        vec![dr(10_000), ViewCell::Empty, dr(10_000)]
    );
    assert_eq!(
        cells(&monthly, "May 2026"),
        vec![ViewCell::Empty, cr(3_000), dr(7_000)]
    );
}

#[test]
fn enter_on_a_month_of_the_summary_opens_that_months_vouchers() {
    let worker = ApiWorker::spawn(setup("s44_lms_drill.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let screen = ReportViewScreen::worker(ReportSource::worker(cash_vouchers(period))).unwrap();
    let mut monthly = screen.monthly_summary().unwrap();
    settle(&mut monthly, &worker);
    // provenance: derived. May's row opens the ledger's vouchers for May alone, in one column,
    // as at the month's end.
    let at = (0..monthly.report().rows.len())
        .find(|&i| monthly.report().rows[i].label == "May 2026")
        .unwrap();
    monthly.select(at);
    let Some(Ok(params)) = monthly.selected_drill_params() else {
        panic!("May opens no report");
    };
    assert_eq!(params.kind, ReportKind::LedgerVouchers(CASH));
    assert_eq!(params.columns, ColumnSpec::Single);
    assert_eq!(
        (params.period, params.as_of),
        (
            Period::new(date!(2026 - 05 - 01), date!(2026 - 05 - 31)).unwrap(),
            date!(2026 - 05 - 31)
        )
    );
    let next = enter_on(&mut monthly, "May 2026", is_ledger);
    assert_eq!(drilled_title(next, worker), "Cash");
}

// Round s56: the Daily Breakup of Ledger. The Cash/Bank Book page
// (<https://help.tallysolutions.com/cash-bank-book-tally/>, read 2026-12-08), "Daily Breakup of
// Ledgers": select the Cash ledger, "drill down to the required month" and "Press Ctrl+F6 (Daily)
// to view the Daily Breakup of the Ledger". Ctrl+F6 is taken on a month of the Ledger Monthly
// Summary (that month) and on the ledger's vouchers (their period). The page names no columns and
// no Enter on a day: Debit, Credit and Closing Balance and Enter opening the day's vouchers are
// carried over from the summary. Mock `balance-sheet.ledger-daily`.

/// The cash summary over April and May with the cursor on `month`.
fn summary_on(worker: &ApiWorker, month: &str) -> ReportViewScreen {
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let screen = ReportViewScreen::worker(ReportSource::worker(cash_vouchers(period))).unwrap();
    let mut monthly = screen.monthly_summary().unwrap();
    settle(&mut monthly, worker);
    let at = monthly
        .report()
        .rows
        .iter()
        .position(|r| r.label == month)
        .unwrap();
    monthly.select(at);
    monthly
}

#[test]
fn ctrl_f6_on_a_month_of_the_summary_opens_its_daily_breakup() {
    let worker = ApiWorker::spawn(setup("s56_daily_key.ledgerly")).unwrap();
    let mut monthly = summary_on(&worker, "May 2026");
    assert!(
        monthly
            .keys(&ledgerly_app::i18n::Tr::default())
            .iter()
            .any(|k| k.keys == "Ctrl+F6"),
        "the summary's key bar offers Ctrl+F6"
    );
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let next = pushed_by(&mut monthly, &mut app, (Key::F6, Modifiers::COMMAND));
    let Some(next) = next else {
        panic!("Ctrl+F6 opened nothing: {:?}", monthly.notice());
    };
    let worker = app.api.take().unwrap();
    assert_eq!(drilled_title(next, worker), "Daily Breakup of Ledger: Cash");
}

#[test]
fn ctrl_f6_on_a_ledgers_vouchers_opens_its_daily_breakup_and_f6_its_summary() {
    let worker = ApiWorker::spawn(setup("s56_daily_ledger.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 05 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(cash_vouchers(period))).unwrap();
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    frames_until(&mut screen, &mut app, None, |s| !s.is_loading());
    assert!(
        screen
            .keys(&ledgerly_app::i18n::Tr::default())
            .iter()
            .any(|k| k.keys == "Ctrl+F6"),
        "the ledger's key bar offers Ctrl+F6"
    );
    let daily = pushed_by(&mut screen, &mut app, (Key::F6, Modifiers::COMMAND));
    let Some(daily) = daily else {
        panic!("Ctrl+F6 opened nothing: {:?}", screen.notice());
    };
    let monthly = pushed_by(&mut screen, &mut app, (Key::F6, Modifiers::NONE)).unwrap();
    let worker = app.api.take().unwrap();
    let again = ApiWorker::spawn(setup("s56_daily_ledger2.ledgerly")).unwrap();
    assert_eq!(
        drilled_title(daily, worker),
        "Daily Breakup of Ledger: Cash"
    );
    assert_eq!(
        drilled_title(monthly, again),
        "Ledger Monthly Summary: Cash"
    );
}

#[test]
fn the_daily_breakup_shows_each_day_of_the_month() {
    let worker = ApiWorker::spawn(setup("s56_daily_rows.ledgerly")).unwrap();
    let monthly = summary_on(&worker, "May 2026");
    let Some(mut daily) = monthly.daily_breakup() else {
        panic!("no daily breakup of May: {:?}", monthly.notice());
    };
    settle(&mut daily, &worker);
    // provenance: derived. May only: the opening is April's closing, Dr 10,000; each of the 31
    // days is a row; 20 May: rent of 3,000 out, closing 10,000 - 3,000 = Dr 7,000; the days
    // before hold Dr 10,000 and those after Dr 7,000.
    let labels: Vec<&str> = daily
        .report()
        .rows
        .iter()
        .map(|r| r.label.as_str())
        .collect();
    assert_eq!(labels.len(), 32, "the opening and 31 days");
    assert_eq!(
        (labels.first(), labels.get(1), labels.last()),
        (
            Some(&"Opening Balance"),
            Some(&"01-May-2026"),
            Some(&"31-May-2026")
        )
    );
    let e = ViewCell::Empty;
    assert_eq!(
        cells(&daily, "19-May-2026"),
        vec![e.clone(), e.clone(), dr(10_000)]
    );
    assert_eq!(
        cells(&daily, "20-May-2026"),
        vec![e.clone(), cr(3_000), dr(7_000)]
    );
    assert_eq!(cells(&daily, "31-May-2026"), vec![e.clone(), e, dr(7_000)]);
}

#[test]
fn enter_on_a_day_of_the_breakup_opens_that_days_vouchers() {
    let worker = ApiWorker::spawn(setup("s56_daily_drill.ledgerly")).unwrap();
    let monthly = summary_on(&worker, "May 2026");
    let Some(mut daily) = monthly.daily_breakup() else {
        panic!("no daily breakup of May: {:?}", monthly.notice());
    };
    settle(&mut daily, &worker);
    // provenance: derived. 20 May's row opens the ledger's vouchers for 20 May alone, in one
    // column, as at the day's end.
    let at = daily
        .report()
        .rows
        .iter()
        .position(|r| r.label == "20-May-2026")
        .unwrap();
    daily.select(at);
    let Some(Ok(params)) = daily.selected_drill_params() else {
        panic!("20 May opens no report");
    };
    assert_eq!(params.kind, ReportKind::LedgerVouchers(CASH));
    assert_eq!(params.columns, ColumnSpec::Single);
    assert_eq!(
        (params.period, params.as_of),
        (
            Period::new(date!(2026 - 05 - 20), date!(2026 - 05 - 20)).unwrap(),
            date!(2026 - 05 - 20)
        )
    );
    let next = enter_on(&mut daily, "20-May-2026", is_ledger);
    assert_eq!(drilled_title(next, worker), "Cash");
}

#[test]
fn the_summary_and_breakup_read_as_the_mocks_crumbs() {
    // provenance: derived, round s56: the mock's crumbs for `balance-sheet.ledger-monthly` and
    // `.ledger-daily` read "Monthly summary" and "Daily breakup"; the page title stays the
    // engine's ("Ledger Monthly Summary: Cash"), so a long ledger name no longer widens the trail.
    let worker = ApiWorker::spawn(setup("s56_daily_crumb.ledgerly")).unwrap();
    let monthly = summary_on(&worker, "May 2026");
    let mut daily = monthly.daily_breakup().unwrap();
    settle(&mut daily, &worker);
    let tr = ledgerly_app::i18n::Tr::default();
    assert_eq!(
        (monthly.crumb(&tr), daily.crumb(&tr)),
        ("Monthly summary".to_owned(), "Daily breakup".to_owned())
    );
    assert_eq!(monthly.title(&tr), "Ledger Monthly Summary: Cash");
}

#[test]
fn the_daily_breakup_follows_a_new_period_twice() {
    // provenance: derived, round s56. F2 on the breakup brings the new period's days, and a
    // second change does too: 19 to 20 May, then 20 to 22 May (rent of 3,000 paid on the 20th,
    // Cash Dr 10,000 before it, Dr 7,000 after). The crumb stays "Daily breakup".
    let worker = ApiWorker::spawn(setup("s56_daily_f2.ledgerly")).unwrap();
    let monthly = summary_on(&worker, "May 2026");
    let mut daily = monthly.daily_breakup().unwrap();
    settle(&mut daily, &worker);
    let tr = ledgerly_app::i18n::Tr::default();
    let labels = |s: &ReportViewScreen| -> Vec<String> {
        s.report().rows.iter().map(|r| r.label.clone()).collect()
    };
    daily.set_period(Period::new(date!(2026 - 05 - 19), date!(2026 - 05 - 20)).unwrap());
    settle(&mut daily, &worker);
    assert_eq!(
        labels(&daily),
        ["Opening Balance", "19-May-2026", "20-May-2026"]
    );
    daily.set_period(Period::new(date!(2026 - 05 - 20), date!(2026 - 05 - 22)).unwrap());
    settle(&mut daily, &worker);
    assert_eq!(
        labels(&daily),
        [
            "Opening Balance",
            "20-May-2026",
            "21-May-2026",
            "22-May-2026"
        ]
    );
    let e = ViewCell::Empty;
    assert_eq!(
        cells(&daily, "20-May-2026"),
        vec![e.clone(), cr(3_000), dr(7_000)]
    );
    assert_eq!(daily.crumb(&tr), "Daily breakup");
}

// Round s57: the Ledger Monthly Summary's Auto Column (Quarterly) with Show Total Column, and the
// Daily Breakup's Show Highest Balance & Lowest Balance. The Cash/Bank Book page
// (<https://help.tallysolutions.com/cash-bank-book-tally/>, read 2026-12-08): "Press Alt+N (Auto
// Column) and select Quarterly"; the summary "displays the Closing Balance of both the quarters
// side-by-side"; "Set the Show Total Column to Yes if you want the total of Closing Balances to
// appear"; on the Daily Breakup of Ledger, F12 "Show Highest Balance & Lowest Balance". Mock states
// `balance-sheet.ledger-monthly-auto-column`, `.ledger-quarterly`, `.ledger-quarterly-configure`,
// `.ledger-quarterly-total`, `.ledger-daily-configure`, `.ledger-daily-highlow`.

fn shown_cells(screen: &ReportViewScreen, label: &str) -> Vec<ViewCell> {
    screen
        .shown_report()
        .rows
        .iter()
        .find(|r| r.label == label)
        .map_or_else(|| panic!("no row {label}"), |r| r.cells.clone())
}

fn has_key(screen: &ReportViewScreen, keys: &str) -> bool {
    screen
        .keys(&ledgerly_app::i18n::Tr::default())
        .iter()
        .any(|k| k.keys == keys)
}

/// The cash summary from April to July (two quarters: April to June, and July).
fn summary_to_july(worker: &ApiWorker) -> ReportViewScreen {
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 07 - 31)).unwrap();
    let screen = ReportViewScreen::worker(ReportSource::worker(cash_vouchers(period))).unwrap();
    let mut monthly = screen.monthly_summary().unwrap();
    settle(&mut monthly, worker);
    monthly
}

#[test]
fn quarterly_on_the_monthly_summary_shows_each_quarters_closing_and_the_total_when_set() {
    let worker = ApiWorker::spawn(setup("s57_quarterly.ledgerly")).unwrap();
    let mut monthly = summary_to_july(&worker);
    assert!(
        has_key(&monthly, "Alt+N"),
        "the summary's key bar offers Alt+N"
    );
    monthly.set_auto_columns(AutoColumns::Quarterly);
    settle(&mut monthly, &worker);
    // provenance: derived. Cash: April Dr 10,000, 20 May rent of 3,000 out: Dr 7,000 at 30 June
    // and still Dr 7,000 at 31 July. The Total column waits for Show Total Column.
    assert_eq!(
        monthly.shown_report().columns,
        ["01-Apr-2026 to 30-Jun-2026", "01-Jul-2026 to 31-Jul-2026"]
    );
    assert_eq!(
        shown_cells(&monthly, "Closing Balance"),
        vec![dr(7_000), dr(7_000)]
    );
    assert!(has_key(&monthly, "F12"), "the quarterly summary offers F12");
    monthly.set_show_total_column(true);
    // provenance: derived. The total of the closing balances, as the page words it: 7,000 + 7,000.
    assert_eq!(
        monthly.shown_report().columns.last().map(String::as_str),
        Some("Total")
    );
    assert_eq!(
        shown_cells(&monthly, "Closing Balance"),
        vec![dr(7_000), dr(7_000), dr(14_000)]
    );
    // Enter on the row opens the ledger's vouchers over the whole period in one column.
    monthly.select(0);
    let Some(Ok(params)) = monthly.selected_drill_params() else {
        panic!("the closing balance opens no report");
    };
    assert_eq!(
        (params.kind, params.columns),
        (ReportKind::LedgerVouchers(CASH), ColumnSpec::Single)
    );
    // None brings the months back.
    monthly.set_auto_columns(AutoColumns::None);
    settle(&mut monthly, &worker);
    assert_eq!(
        cells(&monthly, "May 2026"),
        vec![ViewCell::Empty, cr(3_000), dr(7_000)]
    );
    assert!(
        !has_key(&monthly, "F12"),
        "the months have nothing to configure"
    );
}

#[test]
fn alt_n_on_the_summary_lists_none_and_quarterly_and_f12_opens_the_option() {
    let worker = ApiWorker::spawn(setup("s57_quarterly_keys.ledgerly")).unwrap();
    let mut monthly = summary_to_july(&worker);
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    frames_until(
        &mut monthly,
        &mut app,
        Some((Key::N, Modifiers::ALT)),
        ReportViewScreen::auto_column_list_open,
    );
    assert_eq!(
        monthly.auto_column_choices(),
        vec![AutoColumns::None, AutoColumns::Quarterly]
    );
    let worker = app.api.take().unwrap();
    monthly.set_auto_columns(AutoColumns::Quarterly);
    settle(&mut monthly, &worker);
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    frames_until(
        &mut monthly,
        &mut app,
        Some((Key::F12, Modifiers::NONE)),
        ReportViewScreen::configure_list_open,
    );
    assert_eq!(monthly.configure_option(), Some("Show Total Column"));
}

#[test]
fn the_daily_breakup_shows_the_highest_and_lowest_balance_when_set() {
    let worker = ApiWorker::spawn(setup("s57_highlow.ledgerly")).unwrap();
    let monthly = summary_on(&worker, "May 2026");
    let mut daily = monthly.daily_breakup().unwrap();
    settle(&mut daily, &worker);
    assert!(has_key(&daily, "F12"), "the breakup offers F12");
    let labels = |s: &ReportViewScreen| -> Vec<String> {
        s.shown_report()
            .rows
            .iter()
            .map(|r| r.label.clone())
            .collect()
    };
    assert!(
        !labels(&daily).iter().any(|l| l.starts_with("Highest")),
        "off until set"
    );
    daily.set_show_highest_lowest(true);
    // provenance: derived. Closings: 1 to 19 May Dr 10,000; 20 to 31 May Dr 7,000 (rent paid on
    // the 20th). Every day of a tie is named.
    let all = labels(&daily);
    let highest = all
        .iter()
        .find(|l| l.starts_with("Highest Balance"))
        .unwrap();
    let lowest = all
        .iter()
        .find(|l| l.starts_with("Lowest Balance"))
        .unwrap();
    assert!(
        highest.starts_with("Highest Balance · 01-May-2026, 02-May-2026"),
        "{highest}"
    );
    assert!(highest.ends_with("19-May-2026"), "{highest}");
    assert_eq!(highest.matches("-May-2026").count(), 19, "{highest}");
    assert!(
        lowest.starts_with("Lowest Balance · 20-May-2026,"),
        "{lowest}"
    );
    assert!(lowest.ends_with("31-May-2026"), "{lowest}");
    assert_eq!(
        shown_cells(&daily, highest),
        vec![ViewCell::Empty, ViewCell::Empty, dr(10_000)]
    );
    assert_eq!(
        shown_cells(&daily, lowest),
        vec![ViewCell::Empty, ViewCell::Empty, dr(7_000)]
    );
    // The engine's own report is untouched: the rows are added for the screen.
    assert_eq!(daily.report().rows.len(), 32);
}

#[test]
fn the_highest_and_lowest_follow_a_new_period_and_never_show_over_another() {
    // provenance: derived. After F2 to 20 to 22 May every day closes on Dr 7,000, so both name
    // all three days. While the new days are on their way the old ones stay on screen, and a
    // highest or lowest shown then names only days the table shows.
    let worker = ApiWorker::spawn(setup("s57_highlow_f2.ledgerly")).unwrap();
    let monthly = summary_on(&worker, "May 2026");
    let mut daily = monthly.daily_breakup().unwrap();
    settle(&mut daily, &worker);
    daily.set_show_highest_lowest(true);
    daily.set_period(Period::new(date!(2026 - 05 - 20), date!(2026 - 05 - 22)).unwrap());
    let named_days_are_shown = |s: &ReportViewScreen| {
        let rows = &s.shown_report().rows;
        rows.iter()
            .filter_map(|r| {
                r.label
                    .strip_prefix("Highest Balance · ")
                    .or_else(|| r.label.strip_prefix("Lowest Balance · "))
            })
            .flat_map(|days| days.split(", "))
            .all(|day| rows.iter().any(|r| r.label == day))
    };
    assert!(
        named_days_are_shown(&daily),
        "while the new days are on their way"
    );
    settle(&mut daily, &worker);
    assert!(named_days_are_shown(&daily), "once they arrive");
    let days = "20-May-2026, 21-May-2026, 22-May-2026";
    assert_eq!(
        shown_cells(&daily, &format!("Highest Balance · {days}")),
        vec![ViewCell::Empty, ViewCell::Empty, dr(7_000)]
    );
    assert_eq!(
        shown_cells(&daily, &format!("Lowest Balance · {days}")),
        vec![ViewCell::Empty, ViewCell::Empty, dr(7_000)]
    );
}

#[test]
fn the_quarterly_summary_reads_as_the_mocks_crumb() {
    // provenance: derived, round s57: the mock's `balance-sheet.ledger-quarterly` keeps the
    // summary's crumb, "Monthly summary".
    let worker = ApiWorker::spawn(setup("s57_quarterly_crumb.ledgerly")).unwrap();
    let mut monthly = summary_to_july(&worker);
    monthly.set_auto_columns(AutoColumns::Quarterly);
    settle(&mut monthly, &worker);
    assert_eq!(
        monthly.crumb(&ledgerly_app::i18n::Tr::default()),
        "Monthly summary"
    );
}
