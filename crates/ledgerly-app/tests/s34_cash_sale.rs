//! Round s34: the ledger a cash sale is received in is a field (mock states
//! `sales-invoice.alter-cash`, `sales-invoice.alter-cash-credit` and `sales-invoice.cash-buyer`).
//!
//! Provenance (`derived`):
//! - The product takes Cash or a bank as the Party A/c name of a cash sale, with the buyer in
//!   Party Details, and the party name for a credit sale ("Select Cash or Bank for cash sales and
//!   the party name for credit sales",
//!   <https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>, read
//!   2026-12-06), and alters a saved voucher in alteration mode
//!   (<https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06).
//! - SI/0415 of the sample (assets/godavari.toml): 4 hand sprayers (5%) at 1,450.00 and 6 steel
//!   pickaxes (5%) at 640.00, received in Cash, the buyer in Maharashtra as the company is:
//!   taxable 5,800.00 + 3,840.00 = 9,640.00; CGST 2.5% = 241.00 and SGST 2.5% = 241.00 (CGST Act
//!   s.9); 10,122.00. Made a credit sale to Shree Ganesh Traders (also state 27) the tax is the
//!   same and the party is debited 10,122.00; received in the bank instead, the bank is.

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
use ledgerly_core::{Clock, FinancialYear, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, Voucher};
use time::OffsetDateTime;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn sample() -> (tempfile::TempDir, AppCtx) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (dir, app)
}

fn books(app: &AppCtx) -> &Books {
    app.books.as_ref().unwrap()
}

fn ledger(app: &AppCtx, name: &str) -> LedgerId {
    books(app)
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id
}

fn si_0415(app: &AppCtx) -> VoucherId {
    books(app)
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("SI/0415"))
        .unwrap()
        .id
}

fn frame(screen: &mut dyn Screen, app: &mut AppCtx) -> ScreenAction {
    let ctx = egui::Context::default();
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        action = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
    action
}

fn save_now(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) -> Voucher {
    let start = Instant::now();
    loop {
        frame(screen, app);
        assert_eq!(screen.alteration_refused(), None);
        let masters = books(app).masters.clone();
        if screen.save_enabled(&masters) {
            screen.save(&masters);
            if let Some(v) = screen.take_save_request() {
                return v;
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "never saveable: {:?} {:?}",
            screen.gst_status(&masters),
            screen.error_text()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn altered(app: &AppCtx) -> ItemInvoiceScreen {
    match ItemInvoiceScreen::alter(books(app), si_0415(app), fy()).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("refused: {}", u.reason),
    }
}

fn amount_on(v: &Voucher, l: LedgerId) -> Option<Paise> {
    v.ledger_lines
        .iter()
        .find(|line| line.ledger == l)
        .map(|line| line.amount.amount)
}

fn alter_on_worker(app: &AppCtx, v: Voucher) {
    let mut t = app
        .api
        .as_ref()
        .unwrap()
        .run(move |api: &mut Api| api.execute(Command::AlterVoucher(v)).unwrap());
    let start = Instant::now();
    let out = loop {
        if let Poll::Ready(o) = t.poll() {
            break o;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn received_in_emptied_makes_the_cash_sale_a_credit_sale_to_the_party_typed() {
    let (_dir, mut app) = sample();
    let mut s = altered(&app);
    let m = books(&app).masters.clone();
    s.step_back();
    assert_eq!(s.focus(), Field::ReceivedIn);
    s.set_received_text("");
    s.submit(&m);
    assert_eq!(s.draft().received_in, None);
    assert_eq!(s.focus(), Field::Party);
    s.set_party_text("Shree Ganesh Traders");
    s.submit(&m);
    let v = save_now(&mut s, &mut app);
    let sgt = ledger(&app, "Shree Ganesh Traders");
    assert_eq!(v.party, Some(sgt));
    assert_eq!(amount_on(&v, sgt), Some(Paise::new(1_012_200)));
    assert_eq!(amount_on(&v, ledger(&app, "Cash")), None);
    alter_on_worker(&app, v);
}

#[test]
fn received_in_changed_to_the_bank_keeps_the_sale_on_the_bank() {
    let (_dir, mut app) = sample();
    let mut s = altered(&app);
    let m = books(&app).masters.clone();
    s.step_back();
    s.set_received_text("saptagiri commercial bank a/c");
    s.submit(&m);
    let bank = ledger(&app, "Saptagiri Commercial Bank A/c");
    assert_eq!(s.draft().received_in, Some(bank));
    let v = save_now(&mut s, &mut app);
    assert_eq!(amount_on(&v, bank), Some(Paise::new(1_012_200)));
    assert_eq!(amount_on(&v, ledger(&app, "Cash")), None);
    alter_on_worker(&app, v);
}

#[test]
fn received_in_takes_only_a_cash_or_bank_ledger() {
    let (_dir, app) = sample();
    let mut s = altered(&app);
    let m = books(&app).masters.clone();
    s.step_back();
    s.set_received_text("Sales");
    s.submit(&m);
    assert_eq!(s.focus(), Field::ReceivedIn);
    assert!(s.error_text().is_some());
    assert_eq!(s.draft().received_in, Some(ledger(&app, "Cash")));
}

fn new_sale(app: &AppCtx) -> ItemInvoiceScreen {
    let type_id = books(app)
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let Outcome::Value(s) = ItemInvoiceScreen::open(
        books(app),
        type_id,
        fy(),
        time::macros::date!(2026 - 11 - 21),
    )
    .unwrap() else {
        panic!("the sale opens")
    };
    s
}

#[test]
fn cash_typed_as_the_party_moves_to_received_in_and_the_box_takes_the_buyer() {
    let (_dir, app) = sample();
    let m = books(&app).masters.clone();
    let mut s = new_sale(&app);
    assert_eq!(s.focus(), Field::Party);
    s.set_party_text("Cash");
    s.submit(&m);
    assert_eq!(s.draft().received_in, Some(ledger(&app, "Cash")));
    assert_eq!(s.focus(), Field::Party);
    s.set_party_text("Cash sale (unregistered)");
    s.submit(&m);
    assert_eq!(
        s.draft().party,
        Some(ledger(&app, "Cash sale (unregistered)"))
    );
    assert_eq!(s.draft().received_in, Some(ledger(&app, "Cash")));
    assert_ne!(s.focus(), Field::Party);
}

#[test]
fn enter_on_the_buyer_box_left_as_cash_makes_cash_the_party() {
    let (_dir, app) = sample();
    let m = books(&app).masters.clone();
    let mut s = new_sale(&app);
    s.set_party_text("Cash");
    s.submit(&m);
    s.submit(&m);
    assert_eq!(s.draft().received_in, None);
    assert_eq!(s.draft().party, Some(ledger(&app, "Cash")));
    assert_ne!(s.focus(), Field::Party);
}

/// Typed into the Received in box without Enter, the box no longer names the ledger the value
/// would go to: saving says so instead of posting to the ledger the box no longer shows.
#[test]
fn received_in_typed_without_enter_is_not_saved_to_the_old_ledger() {
    let (_dir, mut app) = sample();
    let mut s = altered(&app);
    s.set_received_text("saptagiri commercial bank a/c");
    let start = Instant::now();
    loop {
        frame(&mut s, &mut app);
        let masters = books(&app).masters.clone();
        s.save(&masters);
        assert_eq!(s.take_save_request(), None, "saved with the box unread");
        if s.error_text().is_some_and(|e| e.contains("Received in")) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{:?}",
            s.error_text()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The new cash sale of the mock `sales-invoice.cash-buyer`, posted: two hand sprayers (5%) at
/// 1,450.00 = 2,900.00; CGST 2.5% = 72.50 and SGST 2.5% = 72.50 (both in Maharashtra); 3,045.00
/// on Cash, the buyer as the party, no bills.
#[test]
fn a_new_cash_sale_with_a_buyer_posts_its_value_on_cash() {
    let (_dir, mut app) = sample();
    let m = books(&app).masters.clone();
    let mut s = new_sale(&app);
    s.set_party_text("Cash");
    s.submit(&m);
    s.set_party_text("Cash sale (unregistered)");
    s.submit(&m);
    for _ in 0..6 {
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
    let v = save_now(&mut s, &mut app);
    let cash = ledger(&app, "Cash");
    let buyer = ledger(&app, "Cash sale (unregistered)");
    assert_eq!(v.party, Some(buyer));
    assert_eq!(amount_on(&v, cash), Some(Paise::new(304_500)));
    assert_eq!(amount_on(&v, buyer), None);
    assert!(v.ledger_lines.iter().all(|l| l.bills.is_empty()));
    let mut t = app
        .api
        .as_ref()
        .unwrap()
        .run(move |api: &mut Api| api.execute(Command::PostVoucher(v)).unwrap());
    let start = Instant::now();
    let out = loop {
        if let Poll::Ready(o) = t.poll() {
            break o;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}
