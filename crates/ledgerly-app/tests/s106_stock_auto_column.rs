//! Round s106: Alt+N (Auto Column) on the Stock Summary, in worker mode against a real `Api`.
//!
//! Source, read 2026-12-21: the Stock Summary page (<https://help.tallysolutions.com/stock-summary/>)
//! and the Stock Valuation FAQ (<https://help.tallysolutions.com/stock-valuation-faq/>): "Alt+N
//! (Auto Column)", then "Stock Valuation Methods" in the Auto Repeat Columns screen; the report
//! then shows the value of stock under each method beside the default. What the columns hold
//! is ours (the pages are silent): the closing value, one column for each method.
//!
//! derived: the company holds Bolt (10 in stock from opening at 50.00, so 500.00) and Nut (4 at
//! 12.50, so 50.00), both without any purchase. FIFO and Average Cost give 500.00 + 50.00 =
//! 550.00. Last Purchase Cost takes the opening rate until something is purchased (round s110; it
//! was refused before), so Bolt is 500.00 there too. In the test of the columns the 4 Nuts come
//! from a stock journal, which that method cannot value (round s25), so Nut and the total are
//! refused, naming it.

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
    Clock, CompanyId, Decimal, Outcome, Paise, Period, Qty, Rate, SignedAmount, StateCode,
    StockItemId, UnitId, VoucherId,
};
use ledgerly_model::seed_godowns::MAIN_LOCATION;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, GodownAllocation,
    InventoryLine, JournalSide, LineRefs, Masters, NegativeStockPolicy, OpeningStock, Scenario,
    StockItem, Unit, UnitKind, ValuationMethod, Voucher, VoucherMode, VoucherRare, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const BOLT: StockItemId = StockItemId(1);
const NUT: StockItemId = StockItemId(2);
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

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::UNIX_EPOCH)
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

fn frames_until(
    ctx: &egui::Context,
    screen: &mut ReportViewScreen,
    app: &mut AppCtx,
    first: Option<(Key, Modifiers)>,
    done: impl Fn(&ReportViewScreen) -> bool,
) {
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

fn item(id: StockItemId, name: &str, qty: i64, rate: Decimal) -> StockItem {
    StockItem {
        id,
        name: name.to_owned(),
        opening: vec![OpeningStock {
            godown: MAIN_LOCATION,
            batch: None,
            qty: Qty(Decimal::from(qty)),
            rate: Rate(rate),
        }],
        ..plain_item()
    }
}

fn items() -> Vec<StockItem> {
    vec![
        item(BOLT, "Bolt", 10, Decimal::from(50)),
        item(NUT, "Nut", 4, Decimal::new(1250, 2)),
    ]
}

fn committed(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) {
    match out {
        Ok(Outcome::Value(_)) => {}
        other => panic!("expected a committed value, got {other:?}"),
    }
}

fn setup(name: &str, stock: Vec<StockItem>) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    committed(api.execute(Command::CreateUnit(Unit {
        id: UnitId(1),
        symbol: "Nos".to_owned(),
        formal_name: "Numbers".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: None,
        tally: None,
    })));
    for it in stock {
        committed(api.execute(Command::CreateStockItem(it)));
    }
    api
}

/// A stock journal of 1 April 2026 that produces 4 Nuts for 50.00.
fn four_nuts_made() -> Voucher {
    let journal = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::StockJournal)
        .unwrap();
    Voucher {
        id: VoucherId(1),
        type_id: journal.id,
        number: Some("SJ/1".into()),
        rare: VoucherRare::new(),
        date: date!(2026 - 04 - 01),
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new().into(),
        inventory_lines: vec![InventoryLine {
            refs: LineRefs {
                side: Some(JournalSide::Destination),
                ..LineRefs::default()
            },
            item: NUT,
            qty: Qty(Decimal::from(4)),
            unit: UnitId(1),
            rate: Rate(Decimal::new(1250, 2)),
            discount_percent: None,
            amount: rs(50),
            ledger: None,
            godowns: vec![GodownAllocation {
                godown: MAIN_LOCATION,
                batch: None,
                qty: Qty(Decimal::from(4)),
                amount: rs(50),
            }],
        }]
        .into(),
        gst: None,
        tally: None,
    }
}

fn stock_summary() -> ReportParams {
    let period = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    ReportParams {
        kind: ReportKind::StockSummary,
        period,
        as_of: period.to(),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn row(screen: &ReportViewScreen, label: &str) -> Vec<ViewCell> {
    let shown = screen.shown_report();
    shown.rows.iter().find(|r| r.label == label).map_or_else(
        || panic!("no row {label:?} in {:?}", shown.rows),
        |r| r.cells.clone(),
    )
}

fn dr(rupees: i64) -> ViewCell {
    ViewCell::Amount(SignedAmount::dr(rs(rupees)))
}

fn is_refused(cell: &ViewCell) -> bool {
    matches!(cell, ViewCell::Unsupported(_))
}

fn names_the_item(cell: &ViewCell, name: &str) -> bool {
    match cell {
        ViewCell::Unsupported(u) => format!("{} {}", u.what, u.reason).contains(name),
        ViewCell::Amount(_)
        | ViewCell::Signed(_)
        | ViewCell::Qty(_)
        | ViewCell::Text(_)
        | ViewCell::Date(_)
        | ViewCell::Empty
        | ViewCell::Provisional { .. } => false,
    }
}

fn app_with(name: &str, stock: Vec<StockItem>) -> AppCtx {
    AppCtx {
        api: Some(ApiWorker::spawn(setup(name, stock.clone())).unwrap()),
        books: Some(books_with_items(stock)),
        ..AppCtx::default()
    }
}

#[test]
fn alt_n_on_the_stock_summary_offers_none_and_stock_valuation_methods() {
    // derived: the report has no columns by day, month or quarter, so the list holds None first
    // and Stock Valuation Methods; Esc leaves the report as it was, with the nine columns of the
    // summary and its HSN, quantity, unit, cost and value shown.
    let mut app = app_with("s106_list.ledgerly", items());
    // One context for the whole test: the keyboard focus lives in it.
    let ctx = egui::Context::default();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(stock_summary())).unwrap();
    frames_until(&ctx, &mut screen, &mut app, None, |s| !s.is_loading());
    let before = screen.shown_report().columns.clone();
    frames_until(
        &ctx,
        &mut screen,
        &mut app,
        Some((Key::N, Modifiers::ALT)),
        ReportViewScreen::auto_column_list_open,
    );
    assert_eq!(
        screen.auto_column_choices(),
        [AutoColumns::None, AutoColumns::ValuationMethods]
    );
    frames_until(
        &ctx,
        &mut screen,
        &mut app,
        Some((Key::Escape, Modifiers::NONE)),
        |s| !s.auto_column_list_open(),
    );
    assert_eq!(screen.auto_columns(), AutoColumns::None);
    assert_eq!(screen.shown_report().columns, before);
}

#[test]
fn choosing_stock_valuation_methods_with_the_keys_adds_the_columns() {
    // derived: Alt+N opens the list on None; Down moves to Stock Valuation Methods and Enter
    // chooses it, and the report is run again with a column for each method after the five it
    // had (FIFO and Average Cost: Bolt 500.00, Nut 50.00, total 550.00; see the module notes).
    let mut app = app_with("s106_keys.ledgerly", items());
    // One context for the whole test: the keyboard focus lives in it.
    let ctx = egui::Context::default();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(stock_summary())).unwrap();
    frames_until(&ctx, &mut screen, &mut app, None, |s| !s.is_loading());
    frames_until(
        &ctx,
        &mut screen,
        &mut app,
        Some((Key::N, Modifiers::ALT)),
        ReportViewScreen::auto_column_list_open,
    );
    // Two frames for the field to take the keyboard, then Down, then Enter.
    for _ in 0..2 {
        frames_until(&ctx, &mut screen, &mut app, None, |_| true);
    }
    frames_until(
        &ctx,
        &mut screen,
        &mut app,
        Some((Key::ArrowDown, Modifiers::NONE)),
        |_| true,
    );
    frames_until(
        &ctx,
        &mut screen,
        &mut app,
        Some((Key::Enter, Modifiers::NONE)),
        |s| !s.auto_column_list_open(),
    );
    frames_until(&ctx, &mut screen, &mut app, None, |s| !s.is_loading());
    assert_eq!(screen.auto_columns(), AutoColumns::ValuationMethods);
    assert_eq!(screen.shown_report().columns.len(), 8);
    assert_eq!(row(&screen, "Bolt").get(5), Some(&dr(500)));
    assert_eq!(screen.shown_report().totals.get(6), Some(&dr(550)));
}

#[test]
fn stock_valuation_methods_adds_a_column_of_values_for_each_method() {
    // derived: see the module notes. FIFO and Average Cost: Bolt 500.00, Nut 50.00, total 550.00;
    // Last Purchase Cost is 500.00 for Bolt and refused for Nut and for the total, which never
    // leaves an item out; the report as it stands (Value Dr) is unchanged at 500.00 and 50.00.
    let stock = vec![
        item(BOLT, "Bolt", 10, Decimal::from(50)),
        StockItem {
            opening: Vec::new(),
            ..item(NUT, "Nut", 4, Decimal::new(1250, 2))
        },
    ];
    let mut api = setup("s106_columns.ledgerly", stock);
    committed(api.execute(Command::PostVoucher(four_nuts_made())));
    let worker = ApiWorker::spawn(api).unwrap();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(stock_summary())).unwrap();
    settle(&mut screen, &worker);
    assert_eq!(screen.shown_report().columns.len(), 5);
    screen.set_auto_columns(AutoColumns::ValuationMethods);
    settle(&mut screen, &worker);
    assert_eq!(screen.auto_columns(), AutoColumns::ValuationMethods);
    let columns = screen.shown_report().columns.clone();
    assert_eq!(columns.get(4).map(String::as_str), Some("Value Dr"));
    assert_eq!(columns.get(5).map(String::as_str), Some("FIFO Dr"));
    assert_eq!(columns.get(6).map(String::as_str), Some("Average Cost Dr"));
    assert_eq!(
        columns.get(7).map(String::as_str),
        Some("Last Purchase Cost Dr")
    );
    let bolt = row(&screen, "Bolt");
    assert_eq!(bolt.get(4), Some(&dr(500)));
    assert_eq!(bolt.get(5), Some(&dr(500)));
    assert_eq!(bolt.get(6), Some(&dr(500)));
    assert_eq!(bolt.get(7), Some(&dr(500)));
    let nut = row(&screen, "Nut");
    assert_eq!(nut.get(5), Some(&dr(50)));
    assert_eq!(nut.get(6), Some(&dr(50)));
    assert!(names_the_item(nut.get(7).unwrap(), "Nut"));
    let totals = screen.shown_report().totals.clone();
    assert_eq!(totals.get(4), Some(&dr(550)));
    assert_eq!(totals.get(5), Some(&dr(550)));
    assert_eq!(totals.get(6), Some(&dr(550)));
    assert!(is_refused(totals.get(7).unwrap()));
    // None brings the report back as it was.
    screen.set_auto_columns(AutoColumns::None);
    settle(&mut screen, &worker);
    assert_eq!(screen.shown_report().columns.len(), 5);
}
