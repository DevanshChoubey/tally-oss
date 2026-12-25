//! Round s39: Alt+N (Auto Column) on the profit and loss, in worker mode against a real `Api`.
//!
//! Source, read 2026-12-07: `help.tallysolutions.com/profit-and-loss-statement-tally/`: "Profit &
//! Loss A/c > Alt+N (Auto Column)", "Select Quarterly in the Auto Column field". What a column
//! holds is ours (the page is silent): the report for that column's period alone. Every expected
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
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Ledger, LedgerLine, Masters,
    NegativeStockPolicy, ReservedGroup, Scenario, StockItem, ValuationMethod, Voucher, VoucherMode,
    VoucherStatus,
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

fn profit_and_loss(period: Period) -> ReportParams {
    ReportParams {
        kind: ReportKind::ProfitAndLoss,
        period,
        as_of: period.to(),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn net_profit(screen: &ReportViewScreen) -> Vec<ViewCell> {
    screen
        .report()
        .rows
        .iter()
        .find(|r| r.label == "Net profit")
        .map(|r| r.cells.clone())
        .unwrap()
}

fn signed(rupees: i64) -> ViewCell {
    ViewCell::Signed(rs(rupees))
}

#[test]
fn monthly_shows_each_months_own_profit() {
    // provenance: derived. April: sales 10,000, so net profit 10,000. May: rent 3,000 and no
    // sales, so a net loss of 3,000.
    let worker = ApiWorker::spawn(setup("s39_monthly.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut screen =
        ReportViewScreen::worker(ReportSource::worker(profit_and_loss(period))).unwrap();
    settle(&mut screen, &worker);
    assert_eq!(net_profit(&screen), [signed(7_000)]);
    screen.set_auto_columns(AutoColumns::Monthly);
    settle(&mut screen, &worker);
    assert_eq!(screen.auto_columns(), AutoColumns::Monthly);
    assert_eq!(screen.report().columns, ["Apr 2026", "May 2026"]);
    assert_eq!(net_profit(&screen), [signed(10_000), signed(-3_000)]);
    // None goes back to the one column for the whole period: 10,000 - 3,000.
    screen.set_auto_columns(AutoColumns::None);
    settle(&mut screen, &worker);
    assert_eq!(net_profit(&screen), [signed(7_000)]);
}

#[test]
fn quarterly_shows_each_quarter_of_the_year_clipped_to_the_period() {
    // provenance: derived. 1 April to 31 July: the first quarter (April to June) holds both
    // vouchers, 10,000 - 3,000 = 7,000; the second, clipped to July, has none.
    let worker = ApiWorker::spawn(setup("s39_quarterly.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 07 - 31)).unwrap();
    let mut screen =
        ReportViewScreen::worker(ReportSource::worker(profit_and_loss(period))).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Quarterly);
    settle(&mut screen, &worker);
    assert_eq!(screen.report().columns.len(), 2);
    assert_eq!(net_profit(&screen), [signed(7_000), signed(0)]);
}

#[test]
fn alt_n_opens_the_auto_column_list_and_esc_leaves_the_report_as_it_was() {
    // provenance: the page's "Alt+N (Auto Column)"; the list is the mock's
    // `profit-and-loss.auto-column` (None first, the cursor on what is shown).
    let mut app = AppCtx {
        api: Some(ApiWorker::spawn(setup("s39_alt_n.ledgerly")).unwrap()),
        ..AppCtx::default()
    };
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut screen =
        ReportViewScreen::worker(ReportSource::worker(profit_and_loss(period))).unwrap();
    frames_until(&mut screen, &mut app, None, |s| !s.is_loading());
    frames_until(&mut screen, &mut app, Some((Key::N, Modifiers::ALT)), |s| {
        s.auto_column_list_open()
    });
    frames_until(
        &mut screen,
        &mut app,
        Some((Key::Escape, Modifiers::NONE)),
        |s| !s.auto_column_list_open(),
    );
    assert_eq!(screen.auto_columns(), AutoColumns::None);
    assert_eq!(screen.report().columns.len(), 1);
}

#[test]
fn daily_shows_each_day_of_the_period_alone() {
    // provenance: derived, round s43 (Daily: the Balance Sheet page's "daily, weekly, monthly,
    // quarterly", read 2026-12-07). 10 and 11 April: the sale of 10,000 on the 10th is that
    // day's profit; the 11th has no voucher, so nil.
    let worker = ApiWorker::spawn(setup("s43_pl_daily.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 10), date!(2026 - 04 - 11)).unwrap();
    let mut screen =
        ReportViewScreen::worker(ReportSource::worker(profit_and_loss(period))).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::Daily);
    settle(&mut screen, &worker);
    assert_eq!(screen.report().columns, ["10-Apr-2026", "11-Apr-2026"]);
    assert_eq!(net_profit(&screen), [signed(10_000), signed(0)]);
}

fn plain_item() -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: ledgerly_core::StockItemId(1),
        name: "Widget".to_owned(),
        aliases: Vec::new(),
        group: None,
        unit: ledgerly_core::UnitId(1),
        alt_unit: None,
        hsn: None,
        gst_history: Vec::new(),
        valuation: ValuationMethod::AverageCost,
        batches_enabled: false,
        track_mfg_date: false,
        use_expiry_dates: false,
        reverse_charge: false,
        opening: Vec::new(),
        standard_costs: Vec::new(),
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
    }
}

fn books_with_items(items: Vec<StockItem>) -> Books {
    let mut masters = Masters::default();
    for item in items {
        masters.stock_items.insert(item.id, item);
    }
    Books {
        company: company(),
        masters,
        vouchers: std::collections::BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

#[test]
fn stock_valuation_methods_is_offered_last_when_the_company_has_stock_items() {
    // provenance: the Balance Sheet page (read 2026-12-20): "Select Stock Valuation Methods in
    // the Auto Column field"; mock `profit-and-loss.auto-column`. With stock items the list is
    // None, Daily, Monthly, Quarterly, Half Yearly, Yearly, then Stock Valuation Methods; with no
    // stock item to value (or no books at hand) that last one is not there. Round s111 added Half
    // Yearly and Yearly, which the TDL reference's Auto Column example lists after Monthly and
    // Quarterly (help.tallysolutions.com, reports_printing_and_validation.htm, read 2026-12-25).
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let with_items = vec![
        AutoColumns::None,
        AutoColumns::Daily,
        AutoColumns::Monthly,
        AutoColumns::Quarterly,
        AutoColumns::HalfYearly,
        AutoColumns::Yearly,
        AutoColumns::ValuationMethods,
    ];
    let without = &with_items[..6];
    for (name, books, expected) in [
        (
            "s101_list_items.ledgerly",
            Some(books_with_items(vec![plain_item()])),
            with_items.as_slice(),
        ),
        (
            "s101_list_none.ledgerly",
            Some(books_with_items(Vec::new())),
            without,
        ),
    ] {
        let mut app = AppCtx {
            api: Some(ApiWorker::spawn(setup(name)).unwrap()),
            books,
            ..AppCtx::default()
        };
        let mut screen =
            ReportViewScreen::worker(ReportSource::worker(profit_and_loss(period))).unwrap();
        frames_until(&mut screen, &mut app, None, |s| !s.is_loading());
        frames_until(&mut screen, &mut app, Some((Key::N, Modifiers::ALT)), |s| {
            s.auto_column_list_open()
        });
        assert_eq!(screen.auto_column_choices(), expected, "{name}");
    }
}

#[test]
fn stock_valuation_methods_of_a_company_with_no_stock_items_is_refused_in_words() {
    // provenance: derived. The company has no stock item, so no method has anything to value
    // and every column would repeat one figure; the engine refuses, and the screen says so
    // instead of showing a column.
    let worker = ApiWorker::spawn(setup("s101_refused.ledgerly")).unwrap();
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 05 - 31)).unwrap();
    let mut screen =
        ReportViewScreen::worker(ReportSource::worker(profit_and_loss(period))).unwrap();
    settle(&mut screen, &worker);
    screen.set_auto_columns(AutoColumns::ValuationMethods);
    settle(&mut screen, &worker);
    let text = screen
        .notice()
        .map_or_else(String::new, |n| n.text().to_owned());
    assert!(text.contains("no stock items"), "{text}");
}
