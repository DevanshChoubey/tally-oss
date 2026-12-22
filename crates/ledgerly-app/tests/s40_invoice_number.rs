//! Round s40: Automatic (Manual Override) and Multi-user Auto on the item invoice (mock states
//! `sales-invoice.manual-override` and `sales-invoice.multi-user`).
//!
//! Provenance (`derived`): help.tallysolutions.com/use-voucher-numbering-methods/, read
//! 2026-12-07. Automatic (Manual Override) lets you "automate the number for vouchers, and
//! manually override the automated number, if required"; after 10, a typed 21 makes "The next
//! voucher number that appears prefilled ... 22". Multi-user Auto: the number "appears as
//! 1<Auto>" until the voucher is saved. Here a sales type numbered from 10 with no prefix.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::{Field, ItemInvoiceScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear, Outcome, VoucherTypeId};
use ledgerly_model::{
    BaseVoucherKind, Books, NumberingMethod, Renumbering, RestartPeriod, Voucher, VoucherType,
};
use time::OffsetDateTime;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

/// The sample company with a sales type "Counter Sales" numbered by `method` from 10.
fn sample(method: NumberingMethod) -> (tempfile::TempDir, AppCtx, VoucherTypeId) {
    let dir = tempfile::tempdir().unwrap();
    let mut api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let sales = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .clone();
    let mut new = VoucherType {
        id: VoucherTypeId(0),
        name: "Counter Sales".to_owned(),
        tally: None,
        renumber: Renumbering::Retain,
        ..sales
    };
    new.numbering.method = method;
    new.numbering.prefix.clear();
    new.numbering.suffix.clear();
    new.numbering.width = 0;
    new.numbering.start = 10;
    new.numbering.restart = RestartPeriod::Never;
    let _created = api
        .execute(Command::CreateVoucherType(new))
        .unwrap()
        .value()
        .unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == "Counter Sales")
        .unwrap()
        .id;
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (dir, app, id)
}

fn books(app: &AppCtx) -> &Books {
    app.books.as_ref().unwrap()
}

fn open(app: &AppCtx, id: VoucherTypeId) -> ItemInvoiceScreen {
    let Outcome::Value(s) =
        ItemInvoiceScreen::open(books(app), id, fy(), time::macros::date!(2026 - 11 - 21)).unwrap()
    else {
        panic!("the sale opens")
    };
    s
}

fn frame(screen: &mut dyn Screen, app: &mut AppCtx) -> ScreenAction {
    let ctx = egui::Context::default();
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        // egui may run the frame twice: what the first run asked for stands.
        let said = screen.ui(ui, app);
        if matches!(action, ScreenAction::Stay) {
            action = said;
        }
    });
    out.drop_without_applying_deltas();
    action
}

/// Frames until `done` holds or 20 seconds pass.
fn settle(s: &mut ItemInvoiceScreen, app: &mut AppCtx, done: impl Fn(&ItemInvoiceScreen) -> bool) {
    let start = Instant::now();
    while !done(s) && start.elapsed() < Duration::from_secs(20) {
        frame(s, app);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Two hand sprayers at 1,450.00 on Cash to the unregistered buyer, as `s34_cash_sale.rs`.
fn fill(s: &mut ItemInvoiceScreen, app: &AppCtx) {
    let m = books(app).masters.clone();
    s.set_party_text("Cash");
    s.submit(&m);
    s.set_party_text("Cash sale (unregistered)");
    s.submit(&m);
    for _ in 0..8 {
        if s.focus() == Field::Item(0) {
            break;
        }
        s.submit(&m);
    }
    assert_eq!(s.focus(), Field::Item(0), "{:?}", s.error_text());
    s.set_item_text(0, "Hand sprayer 16 L");
    s.submit(&m);
    "2".clone_into(&mut s.draft_mut().rows[0].qty_text);
    s.submit(&m);
    "1450".clone_into(&mut s.draft_mut().rows[0].rate_text);
    s.submit(&m);
}

fn save_now(s: &mut ItemInvoiceScreen, app: &mut AppCtx) -> Voucher {
    let start = Instant::now();
    loop {
        frame(s, app);
        let masters = books(app).masters.clone();
        if s.save_enabled(&masters) {
            s.save(&masters);
            if let Some(v) = s.take_save_request() {
                return v;
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "never saveable: {:?}",
            s.error_text()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn post(app: &AppCtx, v: Voucher) -> Voucher {
    let mut t = app.api.as_ref().unwrap().run(move |api: &mut Api| {
        api.execute(Command::PostVoucher(v))
            .unwrap()
            .value()
            .unwrap()
            .posted
            .unwrap()
    });
    let start = Instant::now();
    loop {
        if let Poll::Ready(v) = t.poll() {
            return v;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn manual_override_prefills_the_box_and_an_untouched_box_leaves_the_number_to_the_engine() {
    let (_dir, mut app, id) = sample(NumberingMethod::AutomaticManualOverride);
    let mut s = open(&app, id);
    assert!(s.shows_number_box());
    settle(&mut s, &mut app, |s| s.draft().number_text == "10");
    assert_eq!(s.draft().number_text, "10");
    assert_eq!(s.number_heading().as_deref(), Some("10"));
    fill(&mut s, &app);
    let v = save_now(&mut s, &mut app);
    assert_eq!(
        v.number, None,
        "the prefilled number is the engine's to give"
    );
    assert_eq!(post(&app, v).number.as_deref(), Some("10"));
}

#[test]
fn manual_override_saves_a_typed_number_and_the_next_is_prefilled_after_it() {
    let (_dir, mut app, id) = sample(NumberingMethod::AutomaticManualOverride);
    let mut s = open(&app, id);
    settle(&mut s, &mut app, |s| s.draft().number_text == "10");
    fill(&mut s, &app);
    "21".clone_into(&mut s.draft_mut().number_text);
    let v = save_now(&mut s, &mut app);
    assert_eq!(v.number.as_deref(), Some("21"));
    let _posted = post(&app, v);
    let mut next = open(&app, id);
    settle(&mut next, &mut app, |s| s.draft().number_text == "22");
    assert_eq!(next.draft().number_text, "22");
}

#[test]
fn manual_override_says_what_was_prefilled_under_the_box() {
    let (_dir, mut app, id) = sample(NumberingMethod::AutomaticManualOverride);
    let mut s = open(&app, id);
    settle(&mut s, &mut app, |s| s.number_hint().is_some());
    assert_eq!(
        s.number_hint().as_deref(),
        Some(
            "Prefilled 10. A typed number is kept if no other Counter Sales has it; the next one is prefilled after the highest used."
        )
    );
}

#[test]
fn a_prefilled_box_alone_leaves_the_invoice_blank() {
    let (_dir, mut app, id) = sample(NumberingMethod::AutomaticManualOverride);
    let mut s = open(&app, id);
    settle(&mut s, &mut app, |s| s.draft().number_text == "10");
    assert!(s.draft().is_blank());
}

#[test]
fn multi_user_auto_heads_the_invoice_with_its_auto_number_and_has_no_box() {
    let (_dir, mut app, id) = sample(NumberingMethod::MultiUserAuto);
    let mut s = open(&app, id);
    assert!(!s.shows_number_box());
    settle(&mut s, &mut app, |s| s.number_heading().is_some());
    assert_eq!(s.number_heading().as_deref(), Some("10<Auto>"));
}
