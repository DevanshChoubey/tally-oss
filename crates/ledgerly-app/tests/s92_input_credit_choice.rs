//! Round s92: the input credit choice of a purchase particular. The user marks a line eligible or
//! ineligible on the invoice (Alt+I), with a reason when ineligible; the engine reads the mark on
//! the line it makes from the particular, and GSTR-3B puts it in its row.
//!
//! The accounting product's "Is ineligible for input credit?" is set on the ledger, the stock item
//! and the purchase, and the purchase may change what the master says
//! (<https://help.tallysolutions.com/docs/te9rel66/Tax_India/gst/gst_accounting_for_ineligible_itc.htm>,
//! read 2026-12-20). The reasons are this app's own (CGST Act s.16(4) time limit, the intra-State
//! supply received in another State, s.17(5) blocked credit).
//!
//! Working for every figure: an intra-State purchase of 10,000.00 at 18% is CGST 900.00 and SGST
//! 900.00, that is 90,000 paise each.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command, Gstr3bTaxAmounts, Gstr3bWorking};
use ledgerly_app::screens::item_invoice::{Field, InvoiceMode, ItcChoice, ItemInvoiceScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, CompanyId, Decimal, FinancialYear, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise,
    Period, Rate, SignedAmount, StateCode, StockItemId, UnitId, VoucherId, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, GstClassification, GstHistory,
    GstRegistration, ItcMarkReason, Ledger, LineRareFields, NegativeStockPolicy, PartyDetails,
    RegistrationType, ReservedGroup, StockItem, TaxDetails, TaxLedgerKind, Taxability, Unit,
    UnitKind, ValuationMethod, Voucher,
};
use time::OffsetDateTime;
use time::macros::date;

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin(first14: &str) -> Gstin {
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

fn group(which: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(which))
        .unwrap()
        .id
}

/// A Maharashtra company, GST on, inventory off.
fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Buyer Co".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(27),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin("27ABCDE1234F1Z"),
            state: state(27),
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
            inventory: false,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn ledger(name: &str, which: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(0),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(which)),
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

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

/// The company with a Maharashtra supplier "Patil Services", "Maintenance Charges" (a purchase
/// ledger taxable at 18%, SAC 998719, marked `master` for input credit), and the tax ledgers.
fn setup(name: &str, master: Option<bool>) -> (Api, Books) {
    let file = path(name);
    let _removed = std::fs::remove_file(&file);
    let mut api = Api::create(&file, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let supplier = Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Regular,
            gstin: Some(gstin("27FGHIJ5678K1Z")),
            pan: None,
            state: Some(state(27)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..ledger("Patil Services", ReservedGroup::SundryCreditors)
    };
    let charges = Ledger {
        ineligible_itc: master,
        gst: Some(GstClassification {
            hsn: Some(Hsn::parse("998719").unwrap()),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(18))),
            nature: None,
            reverse_charge: false,
        }),
        ..ledger("Maintenance Charges", ReservedGroup::PurchaseAccounts)
    };
    let tax = |tax_name: &str, kind| Ledger {
        tax: Some(TaxDetails {
            kind,
            rate_percent: None,
        }),
        ..ledger(tax_name, ReservedGroup::DutiesAndTaxes)
    };
    for l in [
        supplier,
        charges,
        tax("Input CGST", TaxLedgerKind::Cgst),
        tax("Input SGST", TaxLedgerKind::Sgst),
    ] {
        let made = api.execute(Command::CreateLedger(l));
        assert!(matches!(made, Ok(Outcome::Value(_))), "{made:?}");
    }
    let Ok(Outcome::Value(books)) = api.books() else {
        panic!("the books did not load");
    };
    (api, books)
}

fn app(books: &Books, api: Option<Api>) -> AppCtx {
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api: api.map(|a| ApiWorker::spawn(a).unwrap()),
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    }
}

fn open_kind(books: &Books, base: BaseVoucherKind, mode: InvoiceMode) -> ItemInvoiceScreen {
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base)
        .unwrap()
        .id;
    match ItemInvoiceScreen::open_in(books, id, fy(), date!(2026 - 11 - 21), mode).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

/// Patil Services, place 27, Maintenance Charges for 10,000.00, then `steps` presses of Alt+I
/// on that line; leaves the keyboard on the blank second particular.
fn fill(s: &mut ItemInvoiceScreen, books: &Books, steps: usize) {
    let m = &books.masters;
    s.submit(m);
    s.submit(m);
    assert_eq!(s.focus(), Field::Party);
    s.set_party_text("patil");
    s.submit(m);
    "27".clone_into(&mut s.draft_mut().place_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Ledger(0));
    s.set_particular_text(0, "maint");
    s.submit(m);
    assert_eq!(s.focus(), Field::LedgerAmount(0));
    for _ in 0..steps {
        s.step_itc_choice();
    }
    "10000".clone_into(&mut s.draft_mut().particulars.get_mut(0).unwrap().amount_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
}

fn frame(screen: &mut dyn Screen, app: &mut AppCtx) {
    let ctx = egui::Context::default();
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _stay = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

/// Runs frames until the screen queues its save, and returns the voucher it would post.
fn save_now(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) -> Voucher {
    let start = Instant::now();
    loop {
        frame(screen, app);
        assert_eq!(screen.alteration_refused(), None);
        let masters = app.books.as_ref().unwrap().masters.clone();
        if screen.save_enabled(&masters) {
            screen.save(&masters);
            if let Some(v) = screen.take_save_request() {
                return v;
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "never saveable: {:?}",
            screen.error_text()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The purchase the screen's draft makes after `steps` presses, posted with the engine's lines,
/// and the November GSTR-3B of the books.
fn posted_working(name: &str, master: Option<bool>, steps: usize) -> (Api, Gstr3bWorking) {
    let (mut api, books) = setup(name, master);
    let mut s = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Accounting);
    fill(&mut s, &books, steps);
    let mut v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    let Outcome::Value(gst) = api.invoice_gst(&v).unwrap() else {
        panic!("the purchase was not computed");
    };
    v.ledger_lines = gst.ledger_lines.into();
    v.gst = Some(Box::new(gst.stored));
    let posted = api.execute(Command::PostVoucher(v));
    assert!(matches!(posted, Ok(Outcome::Value(_))), "{posted:?}");
    let november = Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap();
    let Outcome::Value(working) = api.gstr3b(&gstin("27ABCDE1234F1Z"), november).unwrap() else {
        panic!("GSTR-3B was not worked out");
    };
    (api, working)
}

fn amounts(central: i64, state_ut: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::ZERO,
        central: Paise::new(central),
        state_ut: Paise::new(state_ut),
        cess: Paise::ZERO,
    }
}

fn table_4(w: &Gstr3bWorking) -> ledgerly_api::ItcTable4 {
    match &w.itc_table_4 {
        Outcome::Value(t) => t.clone(),
        other @ Outcome::Unsupported(_) => panic!("table 4 not worked out: {other:?}"),
    }
}

#[test]
fn a_line_marked_ineligible_without_a_reason_is_blocked_credit_in_4_b_1() {
    // derived: two presses are eligible, then ineligible with no reason, which reads as s.17(5).
    // 4(A)(5) holds the 90,000 + 90,000 and 4(B)(1) takes the same back; 4(D)(2) stays nil.
    let (_api, w) = posted_working("s92_blocked.ledgerly", None, 2);
    let t = table_4(&w);
    assert_eq!(t.all_other, amounts(90_000, 90_000));
    assert_eq!(t.reversed_permanently, amounts(90_000, 90_000));
    assert_eq!(t.net_before_4b2, amounts(0, 0));
    assert_eq!(t.ineligible_other, Gstr3bTaxAmounts::default());
}

#[test]
fn the_time_limit_reason_puts_the_credit_in_4_d_2_only() {
    // derived: three presses give the time limit; 4(A)(5) and 4(B)(1) are nil, 4(D)(2) is
    // 90,000 + 90,000.
    let (_api, w) = posted_working("s92_time.ledgerly", None, 3);
    let t = table_4(&w);
    assert_eq!(t.all_other, amounts(0, 0));
    assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
    assert_eq!(t.ineligible_other, amounts(90_000, 90_000));
}

#[test]
fn the_place_of_supply_reason_puts_the_credit_in_4_d_2_only() {
    // derived: four presses give the place of supply; the same row as the time limit.
    let (_api, w) = posted_working("s92_place.ledgerly", None, 4);
    let t = table_4(&w);
    assert_eq!(t.all_other, amounts(0, 0));
    assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
    assert_eq!(t.ineligible_other, amounts(90_000, 90_000));
}

#[test]
fn eligible_on_the_line_overrides_an_ineligible_master() {
    // derived: the ledger says ineligible; one press marks the line eligible, so 4(A)(5) holds
    // 90,000 + 90,000 and nothing is reversed.
    let (_api, w) = posted_working("s92_override.ledgerly", Some(true), 1);
    let t = table_4(&w);
    assert_eq!(t.all_other, amounts(90_000, 90_000));
    assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
    assert_eq!(t.ineligible_other, Gstr3bTaxAmounts::default());
}

#[test]
fn an_untouched_line_stores_nothing_and_five_presses_come_back_to_it() {
    let (_api, books) = setup("s92_untouched.ledgerly", None);
    for steps in [0, 5] {
        let mut s = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Accounting);
        fill(&mut s, &books, steps);
        let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
        let first = v.ledger_lines.first().unwrap();
        assert_eq!(*first.rare.fields(), LineRareFields::EMPTY);
        assert_eq!(
            s.draft().particulars.first().unwrap().itc,
            ItcChoice::Master
        );
        assert_eq!(s.itc_notes(&books.masters), Vec::<String>::new());
    }
}

#[test]
fn each_press_steps_the_choice_and_the_line_stores_it() {
    let (_api, books) = setup("s92_steps.ledgerly", None);
    let expected = [
        (1, Some(false), None),
        (2, Some(true), None),
        (3, Some(true), Some(ItcMarkReason::TimeLimit)),
        (4, Some(true), Some(ItcMarkReason::PlaceOfSupply)),
    ];
    for (steps, flag, reason) in expected {
        let mut s = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Accounting);
        fill(&mut s, &books, steps);
        let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
        let first = v.ledger_lines.first().unwrap();
        assert_eq!(first.rare.ineligible_itc, flag, "{steps} presses");
        assert_eq!(first.rare.ineligible_reason, reason, "{steps} presses");
        assert_eq!(s.itc_notes(&books.masters).len(), 1);
    }
}

#[test]
fn a_sale_and_a_note_are_not_offered_the_choice_in_either_mode() {
    // Changed in the item invoice follow-up: an item purchase IS offered the choice now (see the
    // tests below); only a sale and the notes are not.
    let (_api, books) = item_setup("s92_not_offered.ledgerly", None);
    for base in [
        BaseVoucherKind::Sales,
        BaseVoucherKind::CreditNote,
        BaseVoucherKind::DebitNote,
    ] {
        for mode in [InvoiceMode::Accounting, InvoiceMode::Item] {
            let mut s = open_kind(&books, base, mode);
            assert!(!s.draft().takes_itc_choice(), "{base:?} {mode:?}");
            s.step_itc_choice();
            assert_eq!(s.draft().itc_marks.len(), 0);
            assert_eq!(
                s.draft().particulars.first().unwrap().itc,
                ItcChoice::Master
            );
            assert_eq!(s.itc_notes(&books.masters), Vec::<String>::new());
        }
    }
}

#[test]
fn the_credit_figure_follows_the_mark() {
    // derived: 18% of 10,000.00 is 1,800.00 of tax. Marked ineligible (two presses) none of it is
    // claimable; marked eligible over an ineligible master (one press) all of it is.
    for (name, master, steps, shown) in [
        (
            "s92_fig_blocked.ledgerly",
            None,
            2,
            "0.00 (1,800.00 not claimable)",
        ),
        ("s92_fig_eligible.ledgerly", Some(true), 1, "1,800.00"),
    ] {
        let (api, books) = setup(name, master);
        let mut s = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Accounting);
        fill(&mut s, &books, steps);
        let mut ctx = app(&books, Some(api));
        let start = Instant::now();
        while s.eligible_itc_line(&books.masters).is_none() {
            frame(&mut s, &mut ctx);
            assert!(start.elapsed() < Duration::from_secs(20), "no figure");
            std::thread::sleep(Duration::from_millis(2));
        }
        let (_, value) = s.eligible_itc_line(&books.masters).unwrap();
        assert_eq!(value, shown);
    }
}

#[test]
fn altering_a_marked_purchase_keeps_the_mark_and_the_reason() {
    // Post a purchase marked for the time limit, open it, save without a change: the voucher the
    // screen posts has the lines the stored one has.
    let (mut api, books) = setup("s92_alter.ledgerly", None);
    let mut s = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Accounting);
    fill(&mut s, &books, 3);
    let mut v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    let Outcome::Value(gst) = api.invoice_gst(&v).unwrap() else {
        panic!("the purchase was not computed");
    };
    v.ledger_lines = gst.ledger_lines.into();
    v.gst = Some(Box::new(gst.stored));
    let posted = api.execute(Command::PostVoucher(v));
    assert!(matches!(posted, Ok(Outcome::Value(_))), "{posted:?}");
    let Ok(Outcome::Value(after)) = api.books() else {
        panic!("the books did not load");
    };
    let stored: Voucher = after.vouchers.values().next().unwrap().clone();
    let id: VoucherId = stored.id;
    let Outcome::Value(mut again) = ItemInvoiceScreen::alter(&after, id, fy()).unwrap() else {
        panic!("the purchase did not open");
    };
    let row = again.draft().particulars.first().unwrap();
    assert_eq!(
        row.itc,
        ItcChoice::Ineligible(Some(ItcMarkReason::TimeLimit))
    );
    let mut ctx = app(&after, Some(api));
    let queued = save_now(&mut again, &mut ctx);
    assert_eq!(queued.ledger_lines, stored.ledger_lines);
    let marked = queued
        .ledger_lines
        .iter()
        .find(|l| l.rare.ineligible_itc.is_some())
        .unwrap();
    assert_eq!(
        marked.rare.ineligible_reason,
        Some(ItcMarkReason::TimeLimit)
    );
}

// ---- item invoices ---------------------------------------------------------------------------

/// The item "Widget", HSN 8471 at 18%.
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

/// The company of `setup` with inventory, a unit, the item "Widget" (HSN 8471, 18%), the supplier
/// "Patil Services" (Maharashtra 27) and two purchase ledgers, "Purchases A" (marked `master` for
/// input credit) and "Purchases B" (not marked), both SAC 8471 taxable at 18%.
fn item_setup(name: &str, master: Option<bool>) -> (Api, Books) {
    let file = path(name);
    let _removed = std::fs::remove_file(&file);
    let mut co = company();
    co.features.inventory = true;
    let mut api = Api::create(&file, &co, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let supplier = Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Regular,
            gstin: Some(gstin("27FGHIJ5678K1Z")),
            pan: None,
            state: Some(state(27)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..ledger("Patil Services", ReservedGroup::SundryCreditors)
    };
    let purchases = |purchase_name: &str, flag: Option<bool>| Ledger {
        ineligible_itc: flag,
        gst: Some(GstClassification {
            hsn: Some(Hsn::parse("8471").unwrap()),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(18))),
            nature: None,
            reverse_charge: false,
        }),
        ..ledger(purchase_name, ReservedGroup::PurchaseAccounts)
    };
    let tax = |tax_name: &str, kind| Ledger {
        tax: Some(TaxDetails {
            kind,
            rate_percent: None,
        }),
        ..ledger(tax_name, ReservedGroup::DutiesAndTaxes)
    };
    for l in [
        supplier,
        purchases("Purchases A", master),
        purchases("Purchases B", None),
        tax("Input CGST", TaxLedgerKind::Cgst),
        tax("Input SGST", TaxLedgerKind::Sgst),
        tax("Input IGST", TaxLedgerKind::Igst),
    ] {
        let made = api.execute(Command::CreateLedger(l));
        assert!(matches!(made, Ok(Outcome::Value(_))), "{made:?}");
    }
    let unit = Unit {
        id: UnitId(1),
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: Some("PCS".to_owned()),
        tally: None,
    };
    let made = api.execute(Command::CreateUnit(unit));
    assert!(matches!(made, Ok(Outcome::Value(_))), "{made:?}");
    let made = api.execute(Command::CreateStockItem(widget()));
    assert!(matches!(made, Ok(Outcome::Value(_))), "{made:?}");
    let Ok(Outcome::Value(books)) = api.books() else {
        panic!("the books did not load");
    };
    (api, books)
}

/// Patil Services' bill, place 29 (not the supplier's State 27, so the supply is inter-State),
/// through `purchases`, 10 Widgets at 1,000.00; then `steps` presses of Alt+I on the blank
/// second item row. Leaves the keyboard on that row.
fn fill_items(s: &mut ItemInvoiceScreen, books: &Books, purchases: &str, steps: usize) {
    let m = &books.masters;
    "PS/0231".clone_into(&mut s.draft_mut().reference_text);
    s.submit(m);
    "18-11-2026".clone_into(&mut s.draft_mut().reference_date_text);
    s.submit(m);
    s.set_party_text("patil");
    s.submit(m);
    s.set_account_text(purchases);
    s.submit(m);
    "29".clone_into(&mut s.draft_mut().place_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(0), "{:?}", s.error_text());
    s.set_item_text(0, "widget");
    s.submit(m);
    "10".clone_into(&mut s.draft_mut().rows.get_mut(0).unwrap().qty_text);
    s.submit(m);
    "1000".clone_into(&mut s.draft_mut().rows.get_mut(0).unwrap().rate_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(1), "{:?}", s.error_text());
    for _ in 0..steps {
        s.step_itc_choice();
    }
}

/// Posts the voucher the draft of `s` makes with the engine's lines, as the screen does.
fn post_item_purchase(api: &mut Api, s: &ItemInvoiceScreen, books: &Books) {
    let mut v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    let Outcome::Value(gst) = api.invoice_gst(&v).unwrap() else {
        panic!("the purchase was not computed");
    };
    v.ledger_lines = gst.ledger_lines.into();
    v.gst = Some(Box::new(gst.stored));
    let posted = api.execute(Command::PostVoucher(v));
    assert!(matches!(posted, Ok(Outcome::Value(_))), "{posted:?}");
}

fn item_working(name: &str, master: Option<bool>, steps: usize) -> Gstr3bWorking {
    let (mut api, books) = item_setup(name, master);
    let mut s = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Item);
    fill_items(&mut s, &books, "purchases a", steps);
    post_item_purchase(&mut api, &s, &books);
    let november = Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap();
    let Outcome::Value(working) = api.gstr3b(&gstin("27ABCDE1234F1Z"), november).unwrap() else {
        panic!("GSTR-3B was not worked out");
    };
    working
}

fn igst(paise: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(paise),
        central: Paise::ZERO,
        state_ut: Paise::ZERO,
        cess: Paise::ZERO,
    }
}

#[test]
fn an_item_purchase_marked_without_a_reason_is_blocked_credit_in_4_b_1() {
    // derived: 10 Widgets at 1,000.00 = 10,000.00; the supplier is in 27 and the place of supply
    // is 29, so IGST 18% = 1,800.00 = 180,000 paise. Two presses: ineligible, no reason, so
    // s.17(5): 4(A)(5) holds the 180,000 and 4(B)(1) takes the same back.
    let t = table_4(&item_working("s92_item_blocked.ledgerly", None, 2));
    assert_eq!(t.all_other, igst(180_000));
    assert_eq!(t.reversed_permanently, igst(180_000));
    assert_eq!(t.ineligible_other, Gstr3bTaxAmounts::default());
}

#[test]
fn an_item_purchase_marked_for_either_other_reason_is_in_4_d_2_only() {
    // derived: the same 180,000 paise; three presses give the time limit, four the place of
    // supply. Neither is in 4(A)(5) or 4(B)(1); both are in 4(D)(2).
    for (steps, name) in [
        (3, "s92_item_time.ledgerly"),
        (4, "s92_item_place.ledgerly"),
    ] {
        let t = table_4(&item_working(name, None, steps));
        assert_eq!(t.all_other, igst(0), "{steps} presses");
        assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
        assert_eq!(t.ineligible_other, igst(180_000), "{steps} presses");
    }
}

#[test]
fn eligible_on_an_item_purchase_overrides_an_ineligible_ledger() {
    // derived: "Purchases A" is marked ineligible; one press marks the purchase eligible, so
    // 4(A)(5) holds the 180,000 and nothing is reversed.
    let t = table_4(&item_working("s92_item_override.ledgerly", Some(true), 1));
    assert_eq!(t.all_other, igst(180_000));
    assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
}

#[test]
fn the_choice_belongs_to_the_ledger_and_a_ledger_the_items_left_stores_nothing() {
    let (_api, books) = item_setup("s92_item_ledgers.ledgerly", None);
    let mut s = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Item);
    fill_items(&mut s, &books, "purchases a", 3);
    let on_a = s.draft().build_voucher(&books.masters, fy()).unwrap();
    let line = on_a.ledger_lines.first().unwrap();
    assert_eq!(line.rare.ineligible_itc, Some(true));
    assert_eq!(line.rare.ineligible_reason, Some(ItcMarkReason::TimeLimit));
    assert_eq!(s.itc_notes(&books.masters).len(), 1);
    // The items now post to "Purchases B": nothing was chosen for it, and nothing is stored.
    let b_id = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Purchases B")
        .unwrap()
        .id;
    s.set_account_text("Purchases B");
    s.draft_mut().account = Some(b_id);
    let on_b = s.draft().build_voucher(&books.masters, fy()).unwrap();
    assert_eq!(on_b.ledger_lines.len(), 0);
    assert_eq!(s.itc_notes(&books.masters), Vec::<String>::new());
    // A different choice for it is stored for it alone.
    s.draft_mut().itc_marks.insert(b_id, ItcChoice::Eligible);
    let marked_b = s.draft().build_voucher(&books.masters, fy()).unwrap();
    assert_eq!(marked_b.ledger_lines.len(), 1);
    let b_line = marked_b.ledger_lines.first().unwrap();
    assert_eq!(b_line.ledger, b_id);
    assert_eq!(b_line.rare.ineligible_itc, Some(false));
    assert_ne!(b_line.ledger, line.ledger);
}

#[test]
fn an_unmarked_item_purchase_stores_nothing_and_five_presses_come_back_to_it() {
    let (_api, books) = item_setup("s92_item_untouched.ledgerly", None);
    let mut s = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Item);
    assert!(s.draft().takes_itc_choice());
    fill_items(&mut s, &books, "purchases a", 0);
    let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    assert_eq!(v.ledger_lines.len(), 0);
    // Five presses come back to the masters.
    let mut again = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Item);
    fill_items(&mut again, &books, "purchases a", 5);
    let back = again.draft().build_voucher(&books.masters, fy()).unwrap();
    assert_eq!(back.ledger_lines.len(), 0);
}

#[test]
fn altering_a_marked_item_purchase_keeps_the_mark_and_the_reason() {
    // Post an item purchase marked for the place of supply, open it, save without a change: the
    // voucher the screen posts has the lines the stored one has.
    let (mut api, books) = item_setup("s92_item_alter.ledgerly", None);
    let mut s = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Item);
    fill_items(&mut s, &books, "purchases a", 4);
    post_item_purchase(&mut api, &s, &books);
    let Ok(Outcome::Value(after)) = api.books() else {
        panic!("the books did not load");
    };
    let stored: Voucher = after.vouchers.values().next().unwrap().clone();
    let Outcome::Value(mut again) = ItemInvoiceScreen::alter(&after, stored.id, fy()).unwrap()
    else {
        panic!("the purchase did not open");
    };
    let (_, choice) = again.draft().item_itc_choice().unwrap();
    assert_eq!(
        choice,
        ItcChoice::Ineligible(Some(ItcMarkReason::PlaceOfSupply))
    );
    let mut ctx = app(&after, Some(api));
    let queued = save_now(&mut again, &mut ctx);
    assert_eq!(queued.ledger_lines, stored.ledger_lines);
    let marked = queued
        .ledger_lines
        .iter()
        .find(|l| l.rare.ineligible_itc.is_some())
        .unwrap();
    assert_eq!(
        marked.rare.ineligible_reason,
        Some(ItcMarkReason::PlaceOfSupply)
    );
}
