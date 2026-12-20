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
    Period, Rate, SignedAmount, StateCode, VoucherId, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, GstClassification,
    GstRegistration, ItcMarkReason, Ledger, LineRareFields, NegativeStockPolicy, PartyDetails,
    RegistrationType, ReservedGroup, TaxDetails, TaxLedgerKind, Taxability, Voucher,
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
fn a_sale_and_an_item_invoice_are_not_offered_the_choice() {
    let (_api, books) = setup("s92_not_offered.ledgerly", None);
    let mut sale = open_kind(&books, BaseVoucherKind::Sales, InvoiceMode::Accounting);
    let mut item = open_kind(&books, BaseVoucherKind::Purchase, InvoiceMode::Item);
    for s in [&mut sale, &mut item] {
        assert!(!s.draft().takes_itc_choice());
        s.step_itc_choice();
        assert_eq!(
            s.draft().particulars.first().unwrap().itc,
            ItcChoice::Master
        );
        assert_eq!(s.itc_notes(&books.masters), Vec::<String>::new());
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
