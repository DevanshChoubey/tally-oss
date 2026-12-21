//! S24: reverse charge on an item invoice, and F12's "set for this purchase".
//!
//! Source, read 2026-11-29: help.tallysolutions.com/gst-reverse-charge-mechanism/. "Applicable for
//! Reverse Charge" set on a stock item or a ledger marks a purchase through it; F12 on the purchase
//! ("Modify GST & HSN/SAC related details") sets the applicability for that purchase alone.
//!
//! The bundled rule pack holds the service classes of Notification No. 13/2017-CT(R) and, since
//! s25, the goods classes of Notification No. 4/2017-CT(R) as amended up to 04/2026
//! (crates/ledgerly-gst/packs/rcm.toml). The item here, HDPE pipe of HSN 3917, is in none of them
//! (only 3915, plastic scrap, is), so a purchase of it marked reverse charge is refused by the
//! engine: the mark and the pack disagree, and no tax is guessed (rcm.rs, `not_applicable`).
//!
//! The company is the sample company (crate `ledgerly-sample`), with fictional masters added in
//! the test. Every expected value is derived by hand and the derivation is written next to it.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::RawInput;
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::{
    Field, GstStatus, InvoiceMode, ItemInvoiceScreen, reverse_charge_rows,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, Decimal, FinancialYear, Hsn, LedgerId, Outcome, Paise, Rate, SignedAmount, StateCode,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, GstClassification, Ledger, PartyDetails, RegistrationType,
    ReservedGroup, Taxability,
};
use time::macros::date;

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn ledger(name: &str, which: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(0),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: reserved_groups()
            .into_iter()
            .find(|g| g.reserved == Some(which))
            .map(|g| g.id),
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

/// The sample company with "HDPE pipe coil 32 mm" (HSN 3917, 18%) set "Applicable for Reverse
/// Charge", and Deccan Roadways (unregistered, Maharashtra) with two freight ledgers, SAC 996791 at
/// 5%: "GTA freight" set for reverse charge and "Transport charges" not set.
fn setup(name: &str) -> (Api, Books) {
    let base = dir(name);
    let (mut api, _path) =
        ledgerly_sample::create_under(&base, Clock::Fixed(time::OffsetDateTime::UNIX_EPOCH))
            .unwrap();
    let Ok(Outcome::Value(books)) = api.books() else {
        panic!("the books did not load");
    };
    let mut hdpe = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "HDPE pipe coil 32 mm")
        .cloned()
        .unwrap();
    hdpe.reverse_charge = true;
    let made = api.execute(Command::AlterStockItem(hdpe));
    assert!(matches!(made, Ok(Outcome::Value(_))), "{made:?}");
    let transporter = Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Unregistered,
            gstin: None,
            pan: None,
            state: Some(StateCode::new(27).unwrap()),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..ledger("Deccan Roadways", ReservedGroup::SundryCreditors)
    };
    for l in [
        transporter,
        freight("GTA freight", true),
        freight("Transport charges", false),
    ] {
        let made = api.execute(Command::CreateLedger(l));
        assert!(matches!(made, Ok(Outcome::Value(_))), "{made:?}");
    }
    let Ok(Outcome::Value(books)) = api.books() else {
        panic!("the books did not load");
    };
    (api, books)
}

fn open(books: &Books, mode: InvoiceMode) -> ItemInvoiceScreen {
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Purchase)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    match ItemInvoiceScreen::open_in(books, type_id, fy, date!(2026 - 11 - 21), mode).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

/// Nilgiri Steel Traders' bill NST/1150 of 21-11-2026 through Purchases, place 27, in item mode:
/// 10 HDPE pipe coils at 2,050.00, then Enter on the blank second item row.
fn fill_item_bill(s: &mut ItemInvoiceScreen, books: &Books) {
    let m = &books.masters;
    assert_eq!(s.focus(), Field::Reference);
    "NST/1150".clone_into(&mut s.draft_mut().reference_text);
    s.submit(m);
    "21-11-2026".clone_into(&mut s.draft_mut().reference_date_text);
    s.submit(m);
    s.set_party_text("nilgiri");
    s.submit(m);
    s.set_account_text("purchases");
    s.submit(m);
    "27".clone_into(&mut s.draft_mut().place_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(0), "{:?}", s.error_text());
    s.set_item_text(0, "hdpe");
    s.submit(m);
    "10".clone_into(&mut s.draft_mut().rows[0].qty_text);
    s.submit(m);
    "2050".clone_into(&mut s.draft_mut().rows[0].rate_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(1), "{:?}", s.error_text());
    s.submit(m);
}

/// Deccan Roadways' bill DR/0457 of 18-11-2026, place 27, `ledger` for 10,000.00, in accounting
/// mode; ends with Enter on the blank second particular.
fn fill_freight_bill(s: &mut ItemInvoiceScreen, books: &Books, ledger: &str) {
    let m = &books.masters;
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
    "10000".clone_into(&mut s.draft_mut().particulars[0].amount_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    s.submit(m);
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

/// Draws frames until the engine has answered for the invoice as it stands.
fn compute(s: &mut ItemInvoiceScreen, app: &mut AppCtx, books: &Books) {
    let ctx = egui::Context::default();
    for _ in 0..2000 {
        let out = ctx.run_ui(RawInput::default(), |ui| {
            let _stay = s.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if !matches!(s.gst_status(&books.masters), GstStatus::NotComputedYet) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_owned(), b.to_owned())
}

#[test]
fn an_item_set_for_reverse_charge_marks_the_purchase_and_enter_on_the_blank_item_row_asks_the_supply_date()
 {
    // provenance: the RCM page (an item's "Applicable for Reverse Charge" marks the purchase).
    // Derived: the readout names the item the mark comes from; Enter on the blank item row goes to
    // the supply date, not the narration; the voucher handed to the engine is marked.
    let (_api, books) = setup("s24_rcm_item_marked");
    let m = &books.masters;
    let mut s = open(&books, InvoiceMode::Item);
    fill_item_bill(&mut s, &books);
    assert_eq!(s.focus(), Field::SupplyDate, "{:?}", s.error_text());
    assert_eq!(
        s.reverse_charge_readout(m),
        Some(pair("Yes", "· from HDPE pipe coil 32 mm"))
    );
    let v = s.take_compute_request(m).unwrap();
    assert!(v.reverse_charge);
    "21-11-2026".clone_into(&mut s.draft_mut().supply_date_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Narration, "{:?}", s.error_text());
}

#[test]
fn on_an_item_invoice_the_reverse_charge_fields_sit_on_a_head_row_of_their_own() {
    // provenance: the mock (index.html, purchase.reverse-charge-item): the item purchase's head
    // keeps its six boxes, and the reverse-charge readout and the supply date follow on a row
    // below them. Derived: both are drawn below every other box of the head.
    let (_api, books) = setup("s24_rcm_item_row");
    let mut s = open(&books, InvoiceMode::Item);
    fill_item_bill(&mut s, &books);
    let mut app = app(&books, None);
    let ctx = egui::Context::default();
    let out = ctx.run_ui(RawInput::default(), |ui| {
        let _stay = s.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    let rc = s.field_rect("Applicable for Reverse Charge").unwrap();
    let supply = s.field_rect("Supply date").unwrap();
    assert!((rc.min.y - supply.min.y).abs() < 1.0, "{rc:?} {supply:?}");
    for name in [
        "Supplier",
        "Supplier bill no.",
        "Bill date",
        "Purchase ledger",
        "Place of supply",
        "Date",
    ] {
        let other = s
            .field_rect(name)
            .unwrap_or_else(|| panic!("no box {name}"));
        assert!(
            rc.min.y >= other.max.y,
            "{name} {other:?} is not above {rc:?}"
        );
    }
}

#[test]
fn with_the_worker_a_goods_purchase_marked_from_its_item_is_refused_and_ctrl_a_saves_nothing() {
    // provenance: derived. HSN 3917 matches no class of the bundled pack (services of
    // 13/2017-CT(R); goods of 4/2017-CT(R) as amended up to 04/2026, where plastics appear only as
    // 3915 scrap, sl.3B), so the pack says the purchase
    // is not under reverse charge while the item marks it: rcm.rs refuses ("the voucher is marked
    // reverse charge but the rule pack says it is not"), and Ctrl+A saves nothing and says why.
    let (api, books) = setup("s24_rcm_item_refused");
    let m = &books.masters;
    let mut s = open(&books, InvoiceMode::Item);
    fill_item_bill(&mut s, &books);
    "21-11-2026".clone_into(&mut s.draft_mut().supply_date_text);
    s.submit(m);
    let mut app = app(&books, Some(api));
    compute(&mut s, &mut app, &books);
    let GstStatus::Unsupported(u) = s.gst_status(m) else {
        panic!("not refused: {:?}", s.gst_status(m));
    };
    assert!(
        u.reason
            .contains("marked reverse charge but the rule pack says it is not"),
        "{}",
        u.reason
    );
    // The reason says why in words, not by the engine's name for it.
    assert!(
        u.reason
            .contains("no notified class of the rule pack matches the HSN/SAC of its lines"),
        "{}",
        u.reason
    );
    assert!(!u.reason.contains("NotNotified"), "{}", u.reason);
    s.save(m);
    assert!(s.take_save_request().is_none());
    assert!(
        s.error_text().unwrap().starts_with("Not supported yet"),
        "{:?}",
        s.error_text()
    );
}

#[test]
fn f12_says_set_for_this_purchase_with_yes_or_no() {
    // provenance: the RCM page (F12 sets the applicability for this purchase). Derived: on the GTA
    // freight bill the readout first names the ledger; F12 clears the mark and the readout says
    // No, set for this purchase; F12 again says Yes, set for this purchase. Through Freight
    // inward, not set, the readout is not shown until F12 sets the mark.
    let (_api, books) = setup("s24_rcm_f12_readout");
    let m = &books.masters;
    let mut s = open(&books, InvoiceMode::Accounting);
    fill_freight_bill(&mut s, &books, "gta");
    assert_eq!(
        s.reverse_charge_readout(m),
        Some(pair("Yes", "· from GTA freight"))
    );
    s.toggle_reverse_charge(m);
    assert_eq!(
        s.reverse_charge_readout(m),
        Some(pair("No", "· set for this purchase"))
    );
    s.toggle_reverse_charge(m);
    assert_eq!(
        s.reverse_charge_readout(m),
        Some(pair("Yes", "· set for this purchase"))
    );
    let mut s = open(&books, InvoiceMode::Accounting);
    fill_freight_bill(&mut s, &books, "transport charges");
    assert_eq!(s.reverse_charge_readout(m), None);
    s.toggle_reverse_charge(m);
    assert_eq!(
        s.reverse_charge_readout(m),
        Some(pair("Yes", "· set for this purchase"))
    );
}

#[test]
fn with_the_worker_f12_yes_through_a_ledger_not_set_shows_the_tax_owed_in_its_own_box() {
    // provenance: derived. Transport charges is SAC 996791 at 5% (13/2017-CT(R) sl.1, goods
    // transport agency), Deccan Roadways and the place of supply are both Maharashtra (27), so
    // the tax is CGST 2.5% and SGST 2.5% of 10,000.00 = 250.00 each, owed by the company; the
    // supplier charges none, so the invoice total is 10,000.00. The box reads its title, then
    // CGST 250.00 and SGST 250.00; UTGST and IGST are nothing and not shown.
    let (api, books) = setup("s24_rcm_f12_yes");
    let m = &books.masters;
    let mut s = open(&books, InvoiceMode::Accounting);
    fill_freight_bill(&mut s, &books, "transport charges");
    assert_eq!(s.focus(), Field::Narration);
    s.toggle_reverse_charge(m);
    s.step_back();
    assert_eq!(s.focus(), Field::SupplyDate, "{:?}", s.error_text());
    "21-11-2026".clone_into(&mut s.draft_mut().supply_date_text);
    s.submit(m);
    let mut app = app(&books, Some(api));
    compute(&mut s, &mut app, &books);
    let GstStatus::Computed(block) = s.gst_status(m) else {
        panic!("not computed: {:?}", s.gst_status(m));
    };
    assert_eq!(block.invoice_total, Paise::new(1_000_000));
    let tr = ledgerly_app::i18n::Tr::default();
    assert_eq!(
        reverse_charge_rows(block, &tr),
        vec![
            pair("You pay under reverse charge", ""),
            pair("CGST", "250.00"),
            pair("SGST", "250.00"),
        ]
    );
    assert!(s.save_enabled(m));
}

#[test]
fn with_the_worker_f12_no_on_the_gta_bill_asks_no_supply_date_and_the_engine_says_why() {
    // provenance: derived. F12 clears the mark, so no supply date is asked. GTA freight is SAC
    // 996791, a notified class (13/2017-CT(R) sl.1), and the bill charges no tax: unmarked and
    // untaxed, the books cannot tell a reverse-charge supply from a forward one (rcm.rs, module
    // doc: "not marked and no tax charged: Unsupported"), so the invoice's tax is refused, not
    // taken as nil, and the box of tax owed is not drawn.
    let (api, books) = setup("s24_rcm_f12_no");
    let m = &books.masters;
    let mut s = open(&books, InvoiceMode::Accounting);
    fill_freight_bill(&mut s, &books, "gta");
    s.toggle_reverse_charge(m);
    assert_eq!(
        s.reverse_charge_readout(m),
        Some(pair("No", "· set for this purchase"))
    );
    assert!(!s.is_reverse_charge(m));
    assert_eq!(s.focus(), Field::Narration);
    let mut app = app(&books, Some(api));
    compute(&mut s, &mut app, &books);
    let GstStatus::Unsupported(u) = s.gst_status(m) else {
        panic!("not refused: {:?}", s.gst_status(m));
    };
    assert!(u.reason.contains("reverse charge"), "{}", u.reason);
    s.save(m);
    assert!(s.take_save_request().is_none());
}
