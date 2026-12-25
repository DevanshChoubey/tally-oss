//! Sprint 23: a purchase marked reverse charge on the purchase screen.
//!
//! Source, read 2026-11-29: help.tallysolutions.com/gst-reverse-charge-mechanism/. "Applicable for
//! Reverse Charge" set on a service ledger marks a purchase through it; on the purchase, F12
//! "Modify GST & HSN/SAC related details" lets the user set the applicability for that purchase.
//! The supply date is asked only on a marked purchase: under reverse charge the time of supply
//! follows CGST Act s.12(3)/13(3), which the voucher date does not give (a deliberate addition,
//! design/PARITY-GAPS.md).
//!
//! Every expected value is derived by hand and the derivation is written next to it.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::RawInput;
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::{Field, GstStatus, InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, CompanyId, Decimal, FinancialYear, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Rate,
    SignedAmount, StateCode, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, GstClassification,
    GstRegistration, Ledger, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup,
    TaxDetails, TaxLedgerKind, Taxability,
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
        name: "Godavari Test".to_owned(),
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

fn freight(name: &str, reverse_charge: bool) -> Ledger {
    Ledger {
        gst: Some(GstClassification {
            hsn: Some(Hsn::parse("996791").unwrap()),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(5))),
            nature: None,
            reverse_charge,
        }),
        ..ledger(name, ReservedGroup::PurchaseAccounts)
    }
}

/// The company with Deccan Roadways (unregistered, Maharashtra), "GTA freight" (SAC 996791 at 5%,
/// Applicable for Reverse Charge), "Courier freight" (the same SAC, not marked) and CGST, SGST
/// ledgers.
fn setup(name: &str) -> (Api, Books) {
    let path = path(name);
    let _removed = std::fs::remove_file(&path);
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let transporter = Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Unregistered,
            gstin: None,
            pan: None,
            state: Some(state(27)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..ledger("Deccan Roadways", ReservedGroup::SundryCreditors)
    };
    let tax = |name: &str, kind| Ledger {
        tax: Some(TaxDetails {
            kind,
            rate_percent: None,
        }),
        ..ledger(name, ReservedGroup::DutiesAndTaxes)
    };
    for l in [
        transporter,
        freight("GTA freight", true),
        freight("Courier freight", false),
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

fn open(books: &Books, base: BaseVoucherKind) -> ItemInvoiceScreen {
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    match ItemInvoiceScreen::open_in(
        books,
        type_id,
        fy,
        date!(2026 - 11 - 21),
        InvoiceMode::Accounting,
    )
    .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

/// Deccan Roadways' bill DR/0457 of 18-11-2026, place 27, `ledger` for 10,000.00; ends with Enter
/// on the blank second particular.
fn fill(s: &mut ItemInvoiceScreen, books: &Books, ledger: &str) {
    let m = &books.masters;
    assert_eq!(s.focus(), Field::Reference);
    "DR/0457".clone_into(&mut s.draft_mut().reference_text);
    s.submit(m);
    "18-11-2026".clone_into(&mut s.draft_mut().reference_date_text);
    s.submit(m);
    s.set_party_text("deccan");
    s.submit(m);
    "27".clone_into(&mut s.draft_mut().place_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Ledger(0), "{:?}", s.error_text());
    s.set_particular_text(0, ledger);
    s.submit(m);
    "10000".clone_into(&mut s.draft_mut().particulars.get_mut(0).unwrap().amount_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    s.submit(m);
}

#[test]
fn a_purchase_through_a_reverse_charge_ledger_is_marked_and_then_asks_the_supply_date() {
    // provenance: the RCM page (the ledger's "Applicable for Reverse Charge" marks the purchase).
    // Derived: after the lines Enter goes to the supply date, not the narration; the voucher handed
    // to the engine is marked and carries the supply date typed, 21-11-2026.
    let (_api, books) = setup("s23_rcm_marked.ledgerly");
    let m = &books.masters;
    let mut s = open(&books, BaseVoucherKind::Purchase);
    fill(&mut s, &books, "gta");
    assert_eq!(s.focus(), Field::SupplyDate);
    let v = s.take_compute_request(m).unwrap();
    assert!(v.reverse_charge);
    assert_eq!(v.rare.supply_date, None);
    "21-11-2026".clone_into(&mut s.draft_mut().supply_date_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Narration, "{:?}", s.error_text());
    let v = s.take_compute_request(m).unwrap();
    assert_eq!(v.rare.supply_date, Some(date!(2026 - 11 - 21)));
}

#[test]
fn a_purchase_through_a_ledger_not_marked_is_not_marked_and_asks_no_supply_date() {
    // provenance: derived. Courier freight does not carry the flag: Enter goes from the lines to
    // the narration and the voucher is not marked.
    let (_api, books) = setup("s23_rcm_unmarked.ledgerly");
    let mut s = open(&books, BaseVoucherKind::Purchase);
    fill(&mut s, &books, "courier");
    assert_eq!(s.focus(), Field::Narration);
    let v = s.take_compute_request(&books.masters).unwrap();
    assert!(!v.reverse_charge);
    assert_eq!(v.rare.supply_date, None);
}

#[test]
fn f12_sets_reverse_charge_for_this_purchase_both_ways() {
    // provenance: the RCM page (F12 on the purchase sets the applicability for that voucher).
    // Derived: F12 on a marked purchase clears the mark, F12 again sets it; on a purchase through a
    // ledger not marked, F12 sets it.
    let (_api, books) = setup("s23_rcm_f12.ledgerly");
    let m = &books.masters;
    let mut s = open(&books, BaseVoucherKind::Purchase);
    fill(&mut s, &books, "gta");
    s.toggle_reverse_charge(m);
    assert!(!s.take_compute_request(m).unwrap().reverse_charge);
    s.toggle_reverse_charge(m);
    assert!(s.take_compute_request(m).unwrap().reverse_charge);
    let mut s = open(&books, BaseVoucherKind::Purchase);
    fill(&mut s, &books, "courier");
    s.toggle_reverse_charge(m);
    assert!(s.take_compute_request(m).unwrap().reverse_charge);
}

#[test]
fn a_sale_through_a_reverse_charge_ledger_is_not_marked() {
    // provenance: derived. Only the recipient pays under reverse charge: a sale is never marked,
    // whatever its ledger says, and F12 does not mark it.
    let (_api, books) = setup("s23_rcm_sale.ledgerly");
    let m = &books.masters;
    let mut s = open(&books, BaseVoucherKind::Sales);
    s.set_party_text("deccan");
    s.submit(m);
    "27".clone_into(&mut s.draft_mut().place_text);
    s.submit(m);
    s.submit(m);
    s.set_particular_text(0, "gta");
    s.submit(m);
    "10000".clone_into(&mut s.draft_mut().particulars.get_mut(0).unwrap().amount_text);
    s.submit(m);
    s.toggle_reverse_charge(m);
    assert!(!s.take_compute_request(m).unwrap().reverse_charge);
}

#[test]
fn with_the_worker_the_marked_purchase_shows_the_tax_owed_and_saves_without_tax_lines() {
    // provenance: derived. GTA 10,000.00 at 5%, supplier and place of supply both Maharashtra:
    // CGST 2.5% = 250.00 and SGST 2.5% = 250.00 owed by the company; the supplier charges none, so
    // the invoice total is 10,000.00 and the posted voucher has the party and GTA freight lines
    // only, marked, with the supply date 21 Nov 2026.
    let (api, books) = setup("s23_rcm_save.ledgerly");
    let m = &books.masters;
    let mut s = open(&books, BaseVoucherKind::Purchase);
    fill(&mut s, &books, "gta");
    "21-11-2026".clone_into(&mut s.draft_mut().supply_date_text);
    s.submit(m);
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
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
    };
    let ctx = egui::Context::default();
    let frame = |s: &mut ItemInvoiceScreen, app: &mut AppCtx| {
        let out = ctx.run_ui(RawInput::default(), |ui| {
            let _stay = s.ui(ui, app);
        });
        out.drop_without_applying_deltas();
    };
    for _ in 0..2000 {
        frame(&mut s, &mut app);
        if !matches!(s.gst_status(m), GstStatus::NotComputedYet) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let GstStatus::Computed(block) = s.gst_status(m) else {
        panic!("not computed: {:?}", s.gst_status(m));
    };
    assert_eq!(block.invoice_total, Paise::new(1_000_000));
    let owed = block.reverse_charge.as_ref().expect("the tax owed");
    assert_eq!(owed.totals.cgst, Paise::new(25_000));
    assert_eq!(owed.totals.sgst, Paise::new(25_000));
    s.save(m);
    for _ in 0..2000 {
        frame(&mut s, &mut app);
        if s.info_text() == Some("Saved.") || s.error_text().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(s.info_text(), Some("Saved."), "{:?}", s.error_text());
    drop(app);
    let reopened = Api::open(&path("s23_rcm_save.ledgerly")).unwrap();
    let Ok(Outcome::Value(books)) = reopened.books() else {
        panic!("the books did not load");
    };
    let posted = books.vouchers.values().next().expect("one voucher posted");
    assert!(posted.reverse_charge);
    assert_eq!(posted.rare.supply_date, Some(date!(2026 - 11 - 21)));
    let ledgers: Vec<LedgerId> = posted.ledger_lines.iter().map(|l| l.ledger).collect();
    let id = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == name)
            .unwrap()
            .id
    };
    assert_eq!(ledgers, vec![id("Deccan Roadways"), id("GTA freight")]);
    assert_eq!(
        posted.ledger_lines[0].amount,
        SignedAmount::cr(Paise::new(1_000_000))
    );
}

#[test]
fn with_the_worker_a_marked_purchase_without_a_supply_date_shows_the_engines_refusal() {
    // provenance: derived (deliberate, design/PARITY-GAPS.md). Under reverse charge the time of
    // supply follows CGST Act s.12(3)/13(3) and cannot be taken from the voucher date, so with no
    // supply date the screen shows the engine's refusal, which names the supply date, and Save is
    // off.
    let (api, books) = setup("s23_rcm_no_date.ledgerly");
    let m = &books.masters;
    let mut s = open(&books, BaseVoucherKind::Purchase);
    fill(&mut s, &books, "gta");
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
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
    };
    let ctx = egui::Context::default();
    for _ in 0..2000 {
        let out = ctx.run_ui(RawInput::default(), |ui| {
            let _stay = s.ui(ui, &mut app);
        });
        out.drop_without_applying_deltas();
        if !matches!(s.gst_status(m), GstStatus::NotComputedYet) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let GstStatus::Unsupported(u) = s.gst_status(m) else {
        panic!("not refused: {:?}", s.gst_status(m));
    };
    assert!(u.reason.contains("supply date"), "{}", u.reason);
    assert!(!s.save_enabled(m));
}

#[test]
fn pressing_f12_on_the_purchase_screen_flips_the_mark_and_the_key_bar_says_so() {
    // provenance: the RCM page (F12 on the purchase) and the mock's purchase key bar
    // (design/mock-v2/index.html, SCREENS.purchase keys: "F12" Reverse charge).
    let (_api, books) = setup("s23_rcm_f12_key.ledgerly");
    let m = &books.masters;
    let mut s = open(&books, BaseVoucherKind::Purchase);
    fill(&mut s, &books, "gta");
    let tr = ledgerly_app::i18n::Tr::default();
    assert!(
        s.keys(&tr)
            .iter()
            .any(|k| k.keys == "F12" && k.label == "Reverse charge")
    );
    let mut app = AppCtx {
        tr,
        books: Some(books.clone()),
        api: None,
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
    };
    let ctx = egui::Context::default();
    let input = RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::F12,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        let _stay = s.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    assert!(!s.is_reverse_charge(m));
}
