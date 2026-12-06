//! Round s34: a sale saved on the invoice screen with TCS is altered there, opened as it was
//! typed and its TCS worked out again on saving (mock state `sales-invoice.alter-tcs`).
//!
//! Provenance (`derived`):
//! - The product opens a saved voucher in alteration mode ("Open such master or voucher in
//!   alteration mode", <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read
//!   2026-12-06) and works TCS out when a sale is saved
//!   (<https://help.tallysolutions.com/tcs-transactions-tally/>, read 2026-11-29). So the altered
//!   sale opens without the TCS line saving added, and the tax is worked out again on saving.
//! - The sale is the one of `s27_tcs_sale_card.rs`: in the TCS variant of the TDS sample
//!   (`create_tds_with_tcs`) Mula Scrap Traders, a company with a PAN in Maharashtra as the
//!   company is, buys scrap on 21-11-2026 as an accounting invoice: Scrap sales 50,000.00 at GST
//!   18%, intra-State, so CGST 9% = 4,500.00 and SGST 9% = 4,500.00 (CGST Act s.9), 59,000.00
//!   payable. TCS is on the amount payable, GST included (2025 s.394(1)(c)); scrap is 2% under
//!   the Income-tax Act 2025 s.394(1) Table Sl. 4 (as cited in ledgerly-tds `pack.rs`):
//!   2% x 59,000.00 = 1,180.00, the buyer debited 60,180.00.
//! - Typed down to 40,000.00: CGST and SGST 9% = 3,600.00 each, 47,200.00 payable;
//!   2% x 47,200.00 = 944.00 credited to TCS payable; the buyer debited 47,200.00 + 944.00 =
//!   48,144.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::{Field, InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::screens::report_view::VoucherViewScreen;
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, Voucher};
use ledgerly_sample::tds::{SCRAP_BUYER, TCS_PAYABLE};
use time::OffsetDateTime;
use time::macros::date;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn amount_on(v: &Voucher, ledger: ledgerly_core::LedgerId) -> Option<SignedAmount> {
    v.ledger_lines
        .iter()
        .find(|l| l.ledger == ledger)
        .map(|l| l.amount)
}

/// Runs `job` on the worker and waits for its answer.
fn on_worker<T: Send + 'static>(
    app: &AppCtx,
    job: impl FnOnce(&mut Api) -> T + Send + 'static,
) -> T {
    let mut ticket = app.api.as_ref().unwrap().run(job);
    let start = Instant::now();
    loop {
        if let Poll::Ready(t) = ticket.poll() {
            return t;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    }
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

/// Runs frames until the engine has answered for the invoice on screen, then asks to save: the
/// voucher the screen queues, or why it would not save.
fn save_now(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) -> Result<Voucher, String> {
    let start = Instant::now();
    loop {
        frame(screen, app);
        let masters = app.books.as_ref().unwrap().masters.clone();
        if let Some(why) = screen.alteration_refused() {
            return Err(format!("refused: {why}"));
        }
        if screen.save_enabled(&masters) {
            screen.save(&masters);
            if let Some(v) = screen.take_save_request() {
                return Ok(v);
            }
        }
        if start.elapsed() > Duration::from_secs(20) {
            return Err(format!(
                "never saveable: status {:?}, error {:?}",
                screen.gst_status(&masters),
                screen.error_text()
            ));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The TCS company with the scrap sale of 50,000.00 entered on the invoice screen and saved with
/// its TCS worked out, as a save does: the app over it and the sale's id.
fn tcs_sale() -> (tempfile::TempDir, AppCtx, VoucherId) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::tds::create_tds_with_tcs(
        &dir.path().join("tcs.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let books = books_of(&api);
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let Outcome::Value(mut s) = ItemInvoiceScreen::open_in(
        &books,
        type_id,
        fy(),
        date!(2026 - 11 - 21),
        InvoiceMode::Accounting,
    )
    .unwrap() else {
        panic!("the sale opens")
    };
    let m = books.masters.clone();
    s.set_party_text("Mula Scrap Traders");
    s.submit(&m);
    for _ in 0..4 {
        if s.focus() == Field::Ledger(0) {
            break;
        }
        if s.focus() == Field::Place {
            "27".clone_into(&mut s.draft_mut().place_text);
        }
        s.submit(&m);
    }
    assert_eq!(s.focus(), Field::Ledger(0), "{:?}", s.error_text());
    s.set_particular_text(0, "Scrap sales");
    s.submit(&m);
    "50000".clone_into(&mut s.draft_mut().particulars[0].amount_text);
    s.submit(&m);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let sale = save_now(&mut s, &mut app).unwrap();
    let id = on_worker(&app, move |api| {
        let Outcome::Value(v) = api.apply_tax_at_source(sale).unwrap() else {
            panic!("the sale's TCS is worked out")
        };
        match api.execute(Command::PostVoucher(v)).unwrap() {
            Outcome::Value(r) => r.posted.unwrap().id,
            Outcome::Unsupported(u) => panic!("{}", u.reason),
        }
    });
    app.books = Some(on_worker(&app, |api| books_of(api)));
    (dir, app, id)
}

fn stored(app: &AppCtx, id: VoucherId) -> Voucher {
    app.books
        .as_ref()
        .unwrap()
        .vouchers
        .get(&id)
        .unwrap()
        .clone()
}

/// The sale opened on the invoice screen as typed, as the hand-over opens it.
fn opened(app: &AppCtx, id: VoucherId) -> ItemInvoiceScreen {
    let typed = on_worker(app, move |api| {
        match api.tax_at_source_alteration(id).unwrap() {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => panic!("{}", u.reason),
        }
    });
    match ItemInvoiceScreen::alter_as_typed(app.books.as_ref().unwrap(), id, fy(), &typed) {
        Ok(Outcome::Value(s)) => s,
        Ok(Outcome::Unsupported(u)) => panic!("refused: {}", u.reason),
        Err(e) => panic!("{e}"),
    }
}

/// What the alteration job sends after the screen's voucher: its TCS worked out again.
fn with_tax(app: &AppCtx, v: Voucher) -> Voucher {
    on_worker(app, move |api| {
        match api.apply_tax_at_source_altered(v).unwrap() {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => panic!("{}", u.reason),
        }
    })
}

#[test]
fn enter_on_a_sale_with_tcs_hands_it_to_the_invoice_screen_s_alteration() {
    let (_dir, mut app, id) = tcs_sale();
    let number = stored(&app, id).number.unwrap();
    let mut view = VoucherViewScreen::new(id).for_alteration();
    let start = Instant::now();
    loop {
        match frame(&mut view, &mut app) {
            ScreenAction::Replace(screen) => {
                assert_eq!(
                    screen.title(&ledgerly_app::i18n::Tr::default()),
                    format!("Sales alteration {number}")
                );
                return;
            }
            ScreenAction::Stay => {
                assert_eq!(view.display_only(), None);
            }
            ScreenAction::Push(_) | ScreenAction::Pop => panic!("the view hands over"),
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn the_sale_opens_without_the_tcs_line_and_saves_back_unchanged() {
    let (_dir, mut app, id) = tcs_sale();
    let v = stored(&app, id);
    assert_eq!(
        amount_on(&v, TCS_PAYABLE),
        Some(SignedAmount::cr(rs(1_180)))
    );
    assert_eq!(
        amount_on(&v, SCRAP_BUYER),
        Some(SignedAmount::dr(rs(60_180)))
    );
    let mut screen = opened(&app, id);
    assert!(
        screen.tax_card_open(),
        "the TCS card opens on the tax worked out again"
    );
    assert!(
        screen
            .draft()
            .particulars
            .iter()
            .all(|p| p.ledger != Some(TCS_PAYABLE)),
        "{:?}",
        screen.draft().particulars
    );
    let sent = save_now(&mut screen, &mut app).unwrap();
    assert_eq!(with_tax(&app, sent), stored(&app, id));
}

#[test]
fn the_sale_typed_down_collects_tcs_on_the_new_amount_under_the_same_number() {
    let (_dir, mut app, id) = tcs_sale();
    let before = stored(&app, id);
    let mut screen = opened(&app, id);
    "40000".clone_into(&mut screen.draft_mut().particulars[0].amount_text);
    let sent = save_now(&mut screen, &mut app).unwrap();
    let v = with_tax(&app, sent);
    assert_eq!(v.id, id);
    assert_eq!(v.number, before.number);
    assert_eq!(amount_on(&v, TCS_PAYABLE), Some(SignedAmount::cr(rs(944))));
    assert_eq!(
        amount_on(&v, SCRAP_BUYER),
        Some(SignedAmount::dr(rs(48_144)))
    );
    let out = on_worker(&app, move |api| {
        api.execute(Command::AlterVoucher(v)).unwrap()
    });
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}
