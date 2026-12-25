//! Round s77: the invoice screen asks for the tax ledger of a head that several ledgers fit.
//!
//! Provenance: `derived`, as `c2_item_invoice_gst.rs`: ten Widgets at Rs 1,000.00 is Rs 10,000.00
//! taxable, intra-State (29 and 29), 18 per cent slab: CGST 9% = 900.00 and SGST 9% = 900.00, the
//! invoice 11,800.00. The company keeps an Input and an Output ledger for each head. The product
//! has the user select the tax ledgers on each sale (help.tallysolutions.com/tally-prime/
//! gst-regular-sales/gst-sales-tally/, read 2026-12-20), so the screen asks and Save waits; the
//! tax is the same whichever ledger is chosen.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::{Field, GstStatus, ItemInvoiceScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, CompanyId, Decimal, DrCr, FinancialYear, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise,
    Rate, SignedAmount, StateCode, StockItemId, UnitId, gstin_check_character,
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
const IN_CGST: LedgerId = LedgerId(33);
const IN_SGST: LedgerId = LedgerId(34);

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
        tax(CGST, "Output CGST", TaxLedgerKind::Cgst),
        tax(IN_CGST, "Input CGST", TaxLedgerKind::Cgst),
        tax(IN_SGST, "Input SGST", TaxLedgerKind::Sgst),
        tax(SGST, "Output SGST", TaxLedgerKind::Sgst),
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
    setup_with(name, ledgers())
}

/// [`setup`] with `ledgers` as the company's ledgers.
fn setup_with(name: &str, ledgers: Vec<Ledger>) -> (ApiWorker, Books) {
    let dir =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s77_item_invoice_tax_ledgers");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.ledgerly"));
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let mut masters = Masters::default();
    for g in reserved_groups() {
        masters.groups.insert(g.id, g);
    }
    for l in ledgers {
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

fn frame(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) {
    let ctx = egui::Context::default();
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _stay = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

fn fill(s: &mut ItemInvoiceScreen, m: &Masters) {
    s.set_party_text("ka buyer");
    s.submit(m);
    assert_eq!(s.focus(), Field::Place);
    "29".clone_into(&mut s.draft_mut().place_text);
    s.submit(m);
    s.set_account_text("sales");
    s.submit(m);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(0));
    s.set_item_text(0, "widget");
    s.submit(m);
    "10".clone_into(&mut s.draft_mut().rows[0].qty_text);
    s.submit(m);
    "1000".clone_into(&mut s.draft_mut().rows[0].rate_text);
    s.submit(m);
    s.submit(m);
}

/// Runs frames until `done` holds, or fails after ten seconds.
fn until(
    screen: &mut ItemInvoiceScreen,
    app: &mut AppCtx,
    what: &str,
    done: impl Fn(&ItemInvoiceScreen, &Masters) -> bool,
) {
    let start = Instant::now();
    loop {
        frame(screen, app);
        let masters = &app.books.as_ref().unwrap().masters;
        if done(screen, masters) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open_screen(books: &Books) -> ItemInvoiceScreen {
    let Outcome::Value(screen) = ItemInvoiceScreen::open(
        books,
        default_voucher_types()
            .into_iter()
            .find(|t| t.base == BaseVoucherKind::Sales)
            .unwrap()
            .id,
        FinancialYear::april(2026).unwrap(),
        date!(2026 - 10 - 05),
    )
    .unwrap() else {
        panic!("the sales type is entered on this screen");
    };
    screen
}

fn app_of(worker: ApiWorker, books: Books) -> AppCtx {
    AppCtx {
        books: Some(books),
        api: Some(worker),
        ..AppCtx::default()
    }
}

#[test]
fn two_ledgers_for_a_head_ask_and_the_invoice_waits_for_the_choice() {
    let (worker, books) = setup("asks");
    let mut screen = open_screen(&books);
    fill(&mut screen, &books.masters);
    let mut app = app_of(worker, books);
    until(&mut screen, &mut app, "the question", |s, m| {
        matches!(s.gst_status(m), GstStatus::Unsupported(_))
    });
    let masters = &app.books.as_ref().unwrap().masters;
    let GstStatus::Unsupported(u) = screen.gst_status(masters) else {
        panic!("the engine waits for the choice");
    };
    assert!(u.reason.contains("has several ledgers"), "{}", u.reason);
    let asked = screen.tax_ledger_questions(masters);
    let heads: Vec<(&str, usize, Option<LedgerId>)> = asked
        .iter()
        .map(|q| (q.head.as_str(), q.candidates.len(), q.chosen))
        .collect();
    assert_eq!(heads, vec![("CGST", 2, None), ("SGST", 2, None)]);
}

#[test]
fn choosing_each_ledger_gives_the_same_tax_on_the_chosen_ledgers() {
    let (worker, books) = setup("chosen");
    let mut screen = open_screen(&books);
    fill(&mut screen, &books.masters);
    let mut app = app_of(worker, books);
    until(&mut screen, &mut app, "the question", |s, m| {
        !s.tax_ledger_questions(m).is_empty()
    });
    let masters = &app.books.as_ref().unwrap().masters;
    let questions = screen.tax_ledger_questions(masters).to_vec();
    screen.choose_tax_ledger(&questions[0], Some(CGST));
    screen.choose_tax_ledger(&questions[1], Some(SGST));
    // The old answer is not shown for the new choice.
    assert!(matches!(
        screen.gst_status(masters),
        GstStatus::NotComputedYet
    ));
    until(&mut screen, &mut app, "tax block", |s, m| {
        matches!(s.gst_status(m), GstStatus::Computed(_))
    });
    let masters = &app.books.as_ref().unwrap().masters;
    let GstStatus::Computed(block) = screen.gst_status(masters) else {
        panic!("the block was computed");
    };
    let rupees = |r: i64| Paise::new(r * 100);
    assert_eq!(block.invoice_total, rupees(11_800));
    let on: Vec<(LedgerId, DrCr, Paise)> = block
        .ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount.side, l.amount.amount))
        .collect();
    assert_eq!(
        on,
        vec![
            (BUYER, DrCr::Dr, rupees(11_800)),
            (SALES, DrCr::Cr, rupees(10_000)),
            (CGST, DrCr::Cr, rupees(900)),
            (SGST, DrCr::Cr, rupees(900)),
        ]
    );
    // Choosing the input ledgers moves the tax lines and changes no amount.
    let questions = screen.tax_ledger_questions(masters).to_vec();
    screen.choose_tax_ledger(&questions[0], Some(IN_CGST));
    screen.choose_tax_ledger(&questions[1], Some(IN_SGST));
    until(
        &mut screen,
        &mut app,
        "tax block again",
        |s, m| matches!(s.gst_status(m), GstStatus::Computed(b) if b.ledger_lines.iter().any(|l| l.ledger == IN_CGST)),
    );
    let masters = &app.books.as_ref().unwrap().masters;
    let GstStatus::Computed(block) = screen.gst_status(masters) else {
        panic!("the block was computed");
    };
    assert_eq!(block.invoice_total, rupees(11_800));
    assert_eq!(block.ledger_lines[3].ledger, IN_SGST);
    assert_eq!(block.ledger_lines[3].amount.amount, rupees(900));
}

/// The buyer and the sales ledger alone: a new company, whose tax ledgers the user has not made
/// (help.tallysolutions.com/set-up-tax-ledgers-for-gst/, read 2026-12-21).
fn without_tax_ledgers() -> Vec<Ledger> {
    ledgers().into_iter().filter(|l| l.tax.is_none()).collect()
}

fn tax_names(app: &AppCtx) -> Vec<(String, Option<TaxDetails>)> {
    let mut ticket = app.api.as_ref().unwrap().run(|api| {
        let Ok(Outcome::Value(books)) = api.books() else {
            panic!("the books are read");
        };
        books
            .masters
            .ledgers
            .values()
            .filter(|l| l.tax.is_some())
            .map(|l| (l.name.clone(), l.tax))
            .collect()
    });
    let start = Instant::now();
    loop {
        if let ledgerly_app::worker::Poll::Ready(names) = ticket.poll() {
            return names;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn missing_tax_ledgers_are_named_and_created_only_after_a_yes() {
    let (worker, books) = setup_with("missing", without_tax_ledgers());
    let mut screen = open_screen(&books);
    fill(&mut screen, &books.masters);
    let mut app = app_of(worker, books);
    until(&mut screen, &mut app, "the missing ledgers", |s, m| {
        !s.missing_tax_ledgers(m).is_empty()
    });
    let masters = app.books.as_ref().unwrap().masters.clone();
    // A refused save names both and asks; a No creates nothing.
    screen.save(&masters);
    let text = screen.error_text().unwrap().to_owned();
    assert!(text.contains("CGST") && text.contains("SGST"), "{text}");
    assert!(screen.is_offering_tax_ledgers());
    screen.answer_tax_ledgers(false);
    for _ in 0..3 {
        frame(&mut screen, &mut app);
    }
    assert_eq!(tax_names(&app), Vec::new());
    // A Yes creates the two the invoice needs and no IGST ledger, and the tax is worked out:
    // 10,000.00 + 900.00 + 900.00.
    screen.offer_tax_ledgers(&masters);
    screen.answer_tax_ledgers(true);
    until(&mut screen, &mut app, "the tax", |s, m| {
        matches!(s.gst_status(m), GstStatus::Computed(_))
    });
    let any_rate = |kind| {
        Some(TaxDetails {
            kind,
            rate_percent: None,
        })
    };
    assert_eq!(
        tax_names(&app),
        vec![
            ("CGST".to_owned(), any_rate(TaxLedgerKind::Cgst)),
            ("SGST".to_owned(), any_rate(TaxLedgerKind::Sgst)),
        ]
    );
    let GstStatus::Computed(block) = screen.gst_status(&masters) else {
        panic!("the block was computed");
    };
    assert_eq!(block.invoice_total, Paise::new(1_180_000));
}

// Round s110: a party whose registration is not set. `derived`: a ledger with no party details
// carries no registration type, and GSTR-1 refuses it for that ("has no registration details").

/// The buyer with no party details, and the rest as they are.
fn buyer_without_details() -> Vec<Ledger> {
    ledgers()
        .into_iter()
        .map(|l| Ledger {
            party: l.party.filter(|_| l.id != BUYER),
            ..l
        })
        .collect()
}

/// Draws one frame with `keys` pressed and says what the screen asked the shell for.
fn pressed(
    screen: &mut ItemInvoiceScreen,
    app: &mut AppCtx,
    events: Vec<egui::Event>,
) -> (ledgerly_app::ScreenAction, String) {
    fn walk(shape: &egui::Shape, into: &mut String) {
        if let egui::Shape::Text(t) = shape {
            into.push_str(t.galley.text());
            into.push('\n');
        } else if let egui::Shape::Vec(shapes) = shape {
            for inner in shapes {
                walk(inner, into);
            }
        }
    }
    let ctx = egui::Context::default();
    let mut action = ledgerly_app::ScreenAction::Stay;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 900.0),
        )),
        events,
        ..egui::RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        action = screen.ui(ui, app);
    });
    let mut text = String::new();
    for clipped in &out.shapes {
        walk(&clipped.shape, &mut text);
    }
    out.drop_without_applying_deltas();
    (action, text)
}

#[test]
fn a_party_with_no_registration_is_not_called_unregistered() {
    let (worker, books) = setup_with("no_registration", buyer_without_details());
    let mut screen = open_screen(&books);
    fill(&mut screen, &books.masters);
    assert_eq!(
        screen.party_without_registration(&books.masters),
        Some(BUYER)
    );
    let mut app = app_of(worker, books);
    let (action, text) = pressed(&mut screen, &mut app, Vec::new());
    assert!(matches!(action, ledgerly_app::ScreenAction::Stay));
    assert!(text.contains("Registration not set"), "{text}");
    assert!(!text.contains("B2C"), "{text}");
    // Ctrl+Enter opens the ledger over the invoice, which keeps what was typed.
    let ctrl_enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::CTRL | egui::Modifiers::COMMAND,
    };
    let (action, _) = pressed(&mut screen, &mut app, vec![ctrl_enter]);
    assert!(matches!(action, ledgerly_app::ScreenAction::Push(_)));
    assert_eq!(screen.draft_mut().rows[0].qty_text, "10");
}

#[test]
fn a_party_with_its_registration_set_has_no_such_line() {
    let (_worker, books) = setup("has_registration");
    let mut screen = open_screen(&books);
    fill(&mut screen, &books.masters);
    assert_eq!(screen.party_without_registration(&books.masters), None);
}

#[test]
fn cash_as_the_party_needs_no_registration() {
    let cash = ledgers()
        .into_iter()
        .map(|l| {
            if l.id == BUYER {
                plain(BUYER, "Ka Buyer", ReservedGroup::CashInHand)
            } else {
                l
            }
        })
        .collect();
    let (_worker, books) = setup_with("cash_party", cash);
    let mut screen = open_screen(&books);
    screen.draft_mut().party = Some(BUYER);
    assert_eq!(screen.party_without_registration(&books.masters), None);
}
