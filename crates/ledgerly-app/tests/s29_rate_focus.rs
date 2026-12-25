//! Round s29, UX review F-02: a refused Rate keeps the keyboard in the Rate cell.
//!
//! The review (F-02) found that Enter on an empty or non-numeric Rate showed "type a number" and
//! moved the keyboard out of the grid, so typing, Shift+Enter and Tab no longer reached the line.
//! The rule (the review's recommendation, DESIGN.md section 4): validation never moves focus.
//!
//! Provenance: behaviour, `derived` from that rule. The fixture is round s16's
//! (`s16_validation_state.rs`): Widget, a stock item sold by the piece.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::{Field, ItemInvoiceScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, CompanyId, Decimal, FinancialYear, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Rate,
    SignedAmount, StateCode, StockItemId, UnitId, gstin_check_character,
};
use ledgerly_model::seed_godowns::default_godowns;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, GstHistory, GstRegistration,
    Ledger, Masters, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup, StockItem,
    TaxDetails, TaxLedgerKind, Taxability, Unit, UnitKind, ValuationMethod,
};
use time::OffsetDateTime;
use time::macros::date;

const BUYER: LedgerId = LedgerId(10);
const SALES: LedgerId = LedgerId(20);
const CGST: LedgerId = LedgerId(30);
const SGST: LedgerId = LedgerId(31);
const IGST: LedgerId = LedgerId(32);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn plain(id: LedgerId, name: &str, kind: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(kind)),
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

fn tax(id: LedgerId, name: &str, kind: TaxLedgerKind) -> Ledger {
    Ledger {
        tax: Some(TaxDetails {
            kind,
            rate_percent: None,
        }),
        ..plain(id, name, ReservedGroup::DutiesAndTaxes)
    }
}

fn gstin_of(first14: &str) -> Gstin {
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

fn ledgers() -> Vec<Ledger> {
    vec![
        Ledger {
            party: Some(PartyDetails {
                registration: RegistrationType::Regular,
                gstin: Some(gstin_of("29FGHIJ5678K1Z")),
                pan: None,
                state: Some(state(29)),
                address: Address::default(),
                price_level: None,
                uin: None,
                ecommerce_operator: None,
                registration_changes: Vec::new(),
            }),
            ..plain(BUYER, "Ka Buyer", ReservedGroup::SundryDebtors)
        },
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        tax(CGST, "CGST", TaxLedgerKind::Cgst),
        tax(SGST, "SGST", TaxLedgerKind::Sgst),
        tax(IGST, "IGST", TaxLedgerKind::Igst),
    ]
}

fn unit() -> Unit {
    Unit {
        id: UnitId(1),
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: Some("PCS".to_owned()),
        tally: None,
    }
}

fn widget() -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: StockItemId(1),
        name: "Widget".to_owned(),
        aliases: Vec::new(),
        group: None,
        unit: UnitId(1),
        alt_unit: None,
        hsn: Some(Hsn::parse("8471").unwrap()),
        gst_history: vec![GstHistory {
            effective_from: date!(2025 - 09 - 22),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(18))),
        }],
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

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(29),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin_of("29ABCDE1234F1Z"),
            state: state(29),
            effective_from: date!(2026 - 04 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

/// The worker's company file and the same masters as a `Books` value for the screen.
fn setup(name: &str) -> (ApiWorker, Books) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s29_rate_focus");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.ledgerly"));
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let mut masters = Masters::default();
    for l in ledgers() {
        let out = api.execute(Command::CreateLedger(l.clone())).unwrap();
        assert!(matches!(out, Outcome::Value(_)));
        masters.ledgers.insert(l.id, l);
    }
    assert!(matches!(
        api.execute(Command::CreateUnit(unit())).unwrap(),
        Outcome::Value(_)
    ));
    assert!(matches!(
        api.execute(Command::CreateStockItem(widget())).unwrap(),
        Outcome::Value(_)
    ));
    masters.units.insert(UnitId(1), unit());
    masters.stock_items.insert(StockItemId(1), widget());
    for t in default_voucher_types() {
        masters.voucher_types.insert(t.id, t);
    }
    // The company file holds Main Location from creation (seed_godowns), so the screen's copy
    // of the masters does too.
    for g in default_godowns() {
        masters.godowns.insert(g.id, g);
    }
    let books = Books {
        company: company(),
        masters,
        vouchers: std::collections::BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    };
    (ApiWorker::spawn(api).unwrap(), books)
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx
}

fn run(
    ctx: &egui::Context,
    screen: &mut ItemInvoiceScreen,
    app: &mut AppCtx,
    events: Vec<egui::Event>,
) -> Option<String> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::new(1280.0, 800.0),
        )),
        events,
        ..egui::RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let _stay = screen.ui(ui, app);
    });
    let update = out.platform_output.accesskit_update.take();
    out.drop_without_applying_deltas();
    let update = update?;
    let focus = update.focus;
    update
        .nodes
        .iter()
        .find(|(id, _)| *id == focus)
        .and_then(|(_, n)| n.label().map(str::to_owned))
}

fn enter() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// The screen on line 1's Rate, the item and quantity given and the rate left empty.
fn on_an_empty_rate(name: &str) -> (ItemInvoiceScreen, AppCtx) {
    let (mut screen, app) = on_the_quantity(name);
    screen.submit(&app.books.as_ref().unwrap().masters);
    assert_eq!(screen.focus(), Field::Rate(0));
    (screen, app)
}

/// The screen on line 1's Qty, with the item and the quantity given.
fn on_the_quantity(name: &str) -> (ItemInvoiceScreen, AppCtx) {
    let (worker, books) = setup(name);
    let fy = FinancialYear::april(2026).unwrap();
    let Outcome::Value(mut screen) = ItemInvoiceScreen::open(
        &books,
        default_voucher_types()
            .into_iter()
            .find(|t| t.base == BaseVoucherKind::Sales)
            .unwrap()
            .id,
        fy,
        date!(2026 - 10 - 05),
    )
    .unwrap() else {
        panic!("the sales type is entered on this screen");
    };
    let m = &books.masters;
    screen.set_party_text("ka buyer");
    screen.submit(m);
    "29".clone_into(&mut screen.draft_mut().place_text);
    screen.submit(m);
    screen.set_account_text("sales");
    screen.submit(m);
    screen.submit(m);
    screen.set_item_text(0, "widget");
    screen.submit(m);
    "10".clone_into(&mut screen.draft_mut().rows[0].qty_text);
    let app = AppCtx {
        books: Some(books),
        api: Some(worker),
        ..AppCtx::default()
    };
    (screen, app)
}

#[test]
fn enter_on_an_empty_rate_keeps_the_keyboard_in_the_rate_cell() {
    let ctx = context();
    let (mut screen, mut app) = on_an_empty_rate("empty_rate");
    let mut before = None;
    for _ in 0..4 {
        before = run(&ctx, &mut screen, &mut app, Vec::new());
    }
    let before = before.expect("a field of the line has the keyboard");
    run(&ctx, &mut screen, &mut app, vec![enter()]);
    let mut after = None;
    for _ in 0..3 {
        after = run(&ctx, &mut screen, &mut app, Vec::new());
    }
    assert!(screen.error_text().is_some(), "the refusal is shown");
    assert_eq!(screen.focus(), Field::Rate(0));
    assert_eq!(
        after.as_deref(),
        Some(before.as_str()),
        "the keyboard stayed in {before:?}"
    );
}

#[test]
fn after_a_refused_rate_typing_reaches_the_rate() {
    let ctx = context();
    let (mut screen, mut app) = on_an_empty_rate("typed_rate");
    for _ in 0..4 {
        run(&ctx, &mut screen, &mut app, Vec::new());
    }
    run(&ctx, &mut screen, &mut app, vec![enter()]);
    for _ in 0..3 {
        run(&ctx, &mut screen, &mut app, Vec::new());
    }
    run(
        &ctx,
        &mut screen,
        &mut app,
        vec![egui::Event::Text("1000".to_owned())],
    );
    run(&ctx, &mut screen, &mut app, Vec::new());
    assert_eq!(screen.draft().rows[0].rate_text, "1000");
}

/// Round s30, UX review F-23: digits sent with the Enter that moves from the rate to the next
/// field, or a frame each after it, are not lost, as on the other vouchers
/// (`s29_enter_then_type.rs`).
#[test]
fn digits_typed_with_enter_reach_the_next_cell() {
    for at_once in [true, false] {
        let ctx = context();
        let name = if at_once {
            "ahead_once"
        } else {
            "ahead_frames"
        };
        let (mut screen, mut app) = on_the_quantity(name);
        for _ in 0..4 {
            run(&ctx, &mut screen, &mut app, Vec::new());
        }
        let typed: Vec<egui::Event> = ["1", "2", "3"]
            .iter()
            .map(|t| egui::Event::Text((*t).to_owned()))
            .collect();
        if at_once {
            let mut events = vec![enter()];
            events.extend(typed);
            run(&ctx, &mut screen, &mut app, events);
        } else {
            run(&ctx, &mut screen, &mut app, vec![enter()]);
            for one in typed {
                run(&ctx, &mut screen, &mut app, vec![one]);
            }
        }
        for _ in 0..4 {
            run(&ctx, &mut screen, &mut app, Vec::new());
        }
        assert_eq!(screen.draft_mut().rows[0].rate_text, "123", "{at_once}");
        assert_eq!(screen.focus(), Field::Rate(0));
    }
}
