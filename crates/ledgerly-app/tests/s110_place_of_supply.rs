//! Round s110: a place of supply is the party's it was entered for, and Alt+U types no "u".
//!
//! Expected values are derived. IGST Act s.7(1) and s.8(1): a supply of goods is inter-state, and
//! bears IGST, when the supplier's state and the place of supply differ, and intra-state, with
//! CGST and SGST in equal halves (CGST Act s.9, the state Act), when they are the same. A sale
//! takes its place from the customer ("Place of Supply (for Outwards)" of the party ledger,
//! <https://help.tallysolutions.com/india-gst-creating-party-ledgers-for-gst-tally/>); on a
//! purchase it is "The location where the goods got delivered"
//! (<https://help.tallysolutions.com/gst-purchases-tally/>), both read 2026-12-21.
//!
//! The sample company is in Maharashtra (27). Of its customers Shree Ganesh Traders and Patil
//! Hardware Stores are in Maharashtra (27) and Mehta Agro Industries in Gujarat (24).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, TaxLedgerCandidate, TaxLedgerQuestion};
use ledgerly_app::screens::item_invoice::{Field, InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Date, Decimal, FinancialYear, Outcome, Paise};
use ledgerly_model::{BaseVoucherKind, Books, TaxLedgerKind};
use time::OffsetDateTime;
use time::macros::date;

const TODAY: Date = date!(2026 - 11 - 21);

fn sample(name: &str) -> (Api, Books) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn open(books: &Books, base: BaseVoucherKind, mode: InvoiceMode) -> ItemInvoiceScreen {
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base)
        .unwrap()
        .id;
    match ItemInvoiceScreen::open_in(books, id, fy(), TODAY, mode).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn app(books: &Books) -> AppCtx {
    AppCtx {
        books: Some(books.clone()),
        ..AppCtx::default()
    }
}

/// Goes to the party box, types `name` and presses Enter. A purchase starts on the bill number,
/// before the party; every other form is at the party or past it.
fn choose_party(s: &mut ItemInvoiceScreen, books: &Books, name: &str) {
    for _ in 0..10 {
        if s.focus() == Field::Party {
            break;
        }
        s.step_back();
    }
    for _ in 0..10 {
        if s.focus() == Field::Party {
            break;
        }
        s.submit(&books.masters);
    }
    assert_eq!(s.focus(), Field::Party);
    s.set_party_text(name);
    s.submit(&books.masters);
    let party = s.draft().party.unwrap();
    assert_eq!(books.masters.ledgers[&party].name, name);
}

/// Alt+U as a keyboard sends it: the key, then its letter as text, and in the next frame its
/// release. Without the release the next press would be the key held down, which acts only once.
fn alt_u(ctx: &egui::Context, s: &mut ItemInvoiceScreen, app: &mut AppCtx) {
    let press = vec![
        Event::Key {
            key: Key::U,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::ALT,
        },
        Event::Text("u".to_owned()),
    ];
    let release = vec![Event::Key {
        key: Key::U,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::ALT,
    }];
    for events in [press, release] {
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = s.ui(ui, app);
        });
        out.drop_without_applying_deltas();
    }
}

/// The tax heads of the sale on the sheet, with 2 hand sprayers at Rs 500.00 on it.
fn heads(api: &Api, books: &Books, s: &mut ItemInvoiceScreen) -> Vec<(String, Paise)> {
    let m = &books.masters;
    let sprayer = m
        .stock_items
        .values()
        .find(|i| i.name == "Hand sprayer 16 L")
        .unwrap()
        .id;
    let sales = m.ledgers.values().find(|l| l.name == "Sales").unwrap().id;
    let d = s.draft_mut();
    d.account = Some(sales);
    d.rows[0].item = Some(sprayer);
    "2".clone_into(&mut d.rows[0].qty_text);
    "500".clone_into(&mut d.rows[0].rate_text);
    let voucher = s.draft().build_voucher(m, fy()).unwrap();
    match api.invoice_gst(&voucher).unwrap() {
        Outcome::Value(gst) => gst
            .rate_rows
            .iter()
            .map(|r| (r.head.clone(), r.amount))
            .collect(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn head(name: &str, paise: i64) -> (String, Paise) {
    (name.to_owned(), Paise::new(paise))
}

#[test]
fn another_customer_brings_its_own_place_of_supply_and_tax() {
    let (api, books) = sample("s110_place_sale.ledgerly");
    let mut s = open(&books, BaseVoucherKind::Sales, InvoiceMode::Item);
    choose_party(&mut s, &books, "Shree Ganesh Traders");
    assert_eq!(s.draft().place_text, "27 Maharashtra");
    // Typed over for this customer: delivered in Karnataka. Enter on the same party keeps it.
    "29".clone_into(&mut s.draft_mut().place_text);
    choose_party(&mut s, &books, "Shree Ganesh Traders");
    assert_eq!(s.draft().place_text, "29");
    // The sprayer bears 5% from 1 April 2026: 2 x 500.00 = 1,000.00, IGST 50.00.
    assert_eq!(heads(&api, &books, &mut s), [head("IGST", 5_000)]);
    // Another customer, in Maharashtra: 1,000.00 x 2.5% = 25.00 of each half, no IGST.
    choose_party(&mut s, &books, "Patil Hardware Stores");
    assert_eq!(s.draft().place_text, "27 Maharashtra");
    assert_eq!(
        heads(&api, &books, &mut s),
        [head("CGST", 2_500), head("SGST", 2_500)]
    );
}

#[test]
fn the_next_invoice_does_not_take_a_place_typed_for_the_last_customer() {
    let (api, books) = sample("s110_place_next_sale.ledgerly");
    let mut s = open(&books, BaseVoucherKind::Sales, InvoiceMode::Item);
    choose_party(&mut s, &books, "Shree Ganesh Traders");
    "29".clone_into(&mut s.draft_mut().place_text);
    s.confirm_saved();
    // A run of invoices to one buyer keeps the place (the mock's saved state).
    assert_eq!(s.draft().place_text, "29");
    choose_party(&mut s, &books, "Patil Hardware Stores");
    assert_eq!(s.draft().place_text, "27 Maharashtra");
    assert_eq!(
        heads(&api, &books, &mut s),
        [head("CGST", 2_500), head("SGST", 2_500)]
    );
}

#[test]
fn a_debit_note_on_a_customer_follows_the_customer() {
    let (_api, books) = sample("s110_place_debit.ledgerly");
    let mut app = app(&books);
    let ctx = egui::Context::default();
    let mut s = open(&books, BaseVoucherKind::DebitNote, InvoiceMode::Accounting);
    choose_party(&mut s, &books, "Shree Ganesh Traders");
    // Not yet stated to be on a customer: the place is asked, as on a purchase.
    assert_eq!(s.draft().place_text, "");
    alt_u(&ctx, &mut s, &mut app);
    assert!(s.customer_debit_note());
    assert_eq!(s.draft().place_text, "27 Maharashtra");
    // A place typed for this customer does not stay for the next one, in Gujarat.
    "29".clone_into(&mut s.draft_mut().place_text);
    choose_party(&mut s, &books, "Mehta Agro Industries");
    assert_eq!(s.draft().place_text, "24 Gujarat");
    // Taken back, the note is a return: the customer's state is not where goods were delivered.
    alt_u(&ctx, &mut s, &mut app);
    assert!(!s.customer_debit_note());
    assert_eq!(s.draft().place_text, "");
}

#[test]
fn after_a_note_on_a_customer_the_next_note_asks_the_place() {
    let (_api, books) = sample("s110_place_debit_next.ledgerly");
    let mut app = app(&books);
    let mut s = open(&books, BaseVoucherKind::DebitNote, InvoiceMode::Accounting);
    choose_party(&mut s, &books, "Mehta Agro Industries");
    alt_u(&egui::Context::default(), &mut s, &mut app);
    assert_eq!(s.draft().place_text, "24 Gujarat");
    s.confirm_saved();
    assert!(!s.customer_debit_note());
    assert_eq!(s.draft().place_text, "");
}

#[test]
fn a_purchase_keeps_the_place_its_goods_were_delivered_at() {
    let (_api, books) = sample("s110_place_purchase.ledgerly");
    let mut s = open(&books, BaseVoucherKind::Purchase, InvoiceMode::Item);
    choose_party(&mut s, &books, "Kaveri Packaging Pvt Ltd");
    "27".clone_into(&mut s.draft_mut().place_text);
    choose_party(&mut s, &books, "Rupa Polymers");
    assert_eq!(s.draft().place_text, "27");
}

// derived: a ledger chosen for the tax of a purchase return was not chosen for a note on a
// customer, so stating the other fact asks again.
#[test]
fn stating_the_other_kind_of_note_forgets_the_tax_ledgers_chosen() {
    let (_api, books) = sample("s110_place_picks.ledgerly");
    let mut app = app(&books);
    let mut s = open(&books, BaseVoucherKind::DebitNote, InvoiceMode::Accounting);
    choose_party(&mut s, &books, "Kaveri Packaging Pvt Ltd");
    let igst = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "IGST")
        .unwrap();
    let question = TaxLedgerQuestion {
        kind: TaxLedgerKind::Igst,
        head: "IGST".to_owned(),
        rates: vec![Decimal::from(18)],
        candidates: vec![TaxLedgerCandidate {
            id: igst.id,
            name: igst.name.clone(),
            rate_percent: None,
        }],
        chosen: None,
    };
    s.choose_tax_ledger(&question, Some(igst.id));
    assert!(!s.tax_picks().is_empty());
    alt_u(&egui::Context::default(), &mut s, &mut app);
    assert!(s.tax_picks().is_empty());
}

// derived: Alt+U is a key of the screen, so it turns the choice and nothing is typed.
#[test]
fn alt_u_in_a_field_types_nothing() {
    let (_api, books) = sample("s110_alt_u_text.ledgerly");
    let mut app = app(&books);
    let ctx = egui::Context::default();
    let mut s = open(&books, BaseVoucherKind::DebitNote, InvoiceMode::Accounting);
    // The keyboard reaches the party box a frame or two after the screen opens.
    for events in [
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![Event::Text("Sh".to_owned())],
    ] {
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = s.ui(ui, &mut app);
        });
        out.drop_without_applying_deltas();
    }
    assert_eq!(s.draft().party_text, "Sh");
    alt_u(&ctx, &mut s, &mut app);
    assert!(s.customer_debit_note());
    assert_eq!(s.draft().party_text, "Sh");
}

// derived: Shree Ganesh Traders moves its registration from Maharashtra (27) to Gujarat (24) from
// 25 November 2026. The sale opens on 21 November, before that day; dated 25 November it is a
// supply to Gujarat, so the place that was filled in follows. One typed by the user does not.
#[test]
fn a_date_across_a_change_of_state_brings_the_new_place() {
    let (_api, mut books) = sample("s110_place_dated.ledgerly");
    let party = books
        .masters
        .ledgers
        .values_mut()
        .find(|l| l.name == "Shree Ganesh Traders")
        .and_then(|l| l.party.as_mut())
        .unwrap();
    party.registration_changes = vec![ledgerly_model::party_registration::PartyRegistration {
        from: date!(2026 - 11 - 25),
        registration: ledgerly_model::RegistrationType::Unregistered,
        gstin: None,
        uin: None,
        state: ledgerly_core::StateCode::new(24).ok(),
        address: None,
    }];
    let redate = |s: &mut ItemInvoiceScreen, text: &str| {
        for _ in 0..10 {
            if s.focus() == Field::Date {
                break;
            }
            s.step_back();
        }
        assert_eq!(s.focus(), Field::Date);
        text.clone_into(&mut s.draft_mut().date_text);
        s.submit(&books.masters);
    };
    let mut s = open(&books, BaseVoucherKind::Sales, InvoiceMode::Item);
    choose_party(&mut s, &books, "Shree Ganesh Traders");
    assert_eq!(s.draft().place_text, "27 Maharashtra");
    redate(&mut s, "25-11-2026");
    assert_eq!(s.draft().place_text, "24 Gujarat");
    redate(&mut s, "24-11-2026");
    assert_eq!(s.draft().place_text, "27 Maharashtra");
    "29".clone_into(&mut s.draft_mut().place_text);
    redate(&mut s, "25-11-2026");
    assert_eq!(s.draft().place_text, "29");
}
