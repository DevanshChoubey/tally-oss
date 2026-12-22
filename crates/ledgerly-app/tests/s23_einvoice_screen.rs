//! S23: the e-Invoice report screen: the period's sales invoices, credit notes and debit notes by section,
//! Enter opens the voucher, Ctrl+O records the IRP's bulk result, Ctrl+Enter alters the
//! e-invoicing date and the UPI address (Ctrl+A saves, Esc closes).
//!
//! provenance: derived. The sections and their titles are the accounting product's e-Invoice
//! report (<https://help.tallysolutions.com/how-to-view-e-invoice-report/>, read 2026-11-27); the
//! layout, the words and the keys are the mock's `einvoice.default`, `einvoice.not-set`,
//! `einvoice.bulk-imported` and `einvoice.settings` (design/mock-v2/index.html,
//! `SCREENS.einvoice`). The fixture's SI/0001 is a sale of 5 Oct 2026 to a registered buyer, so
//! it is in scope; with no IRN it is pending. A bulk result row is matched by its Document No.
//! and the header is row 1, so the first data row is row 2 (the API's `BulkOutcome::row`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_api::{Api, EInvoiceSection};
use ledgerly_app::screens::einvoice::{EInvoiceScreen, EInvoiceState};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Period, VoucherId};
use ledgerly_model::BaseVoucherKind;
use s23_fixture::{
    COMPANY, IRN, KA_BUYER, KA_BUYER_GSTIN, company_file, gstin_of, note_of, ok, qr, save_note,
};
use time::macros::date;

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn press(key: Key, modifiers: Modifiers) -> egui::RawInput {
    egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..egui::RawInput::default()
    }
}

/// SI/0001 in a company the worker holds, after `prepare` ran on the API, and the screen for
/// October once it has read the report.
fn opened_with(
    prepare: impl FnOnce(&mut Api, VoucherId),
) -> (tempfile::TempDir, EInvoiceScreen, AppCtx, egui::Context) {
    let (dir, mut api) = company_file();
    let id = save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    prepare(&mut api, id);
    let worker = ApiWorker::spawn(api).unwrap();
    let mut app = AppCtx {
        books: None,
        api: Some(worker),
        ..AppCtx::default()
    };
    let mut screen = EInvoiceScreen::new(october());
    let ctx = egui::Context::default();
    frames_until(&mut screen, &mut app, &ctx, None, "report read", |s| {
        !matches!(s.state(), EInvoiceState::Loading) && !s.is_busy()
    });
    (dir, screen, app, ctx)
}

fn opened() -> (tempfile::TempDir, EInvoiceScreen, AppCtx, egui::Context) {
    opened_with(|api, _| {
        ok(api.set_einvoice_applicable_from(Some(date!(2026 - 04 - 01))));
    })
}

/// Runs frames, the first with `input`, until `done`; returns the first frame's action.
fn frames_until(
    screen: &mut EInvoiceScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    mut input: Option<egui::RawInput>,
    what: &str,
    done: impl Fn(&EInvoiceScreen) -> bool,
) -> ScreenAction {
    let start = Instant::now();
    let mut first = None;
    loop {
        let mut action = ScreenAction::Stay;
        let o = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            action = screen.ui(ui, app);
        });
        o.drop_without_applying_deltas();
        if first.is_none() {
            first = Some(action);
        }
        if done(screen) {
            return first.unwrap_or(ScreenAction::Stay);
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}; state {:?}, note {:?}, form {:?}, error {:?}",
            screen.state(),
            screen.note(),
            screen.form(),
            screen.form_error()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn settled(screen: &EInvoiceScreen) -> bool {
    !screen.is_busy()
}

fn read_settings(app: &AppCtx) -> (Option<time::Date>, Option<String>) {
    let mut ticket = app.api.as_ref().unwrap().run(|api: &mut Api| {
        (
            api.einvoice_applicable_from().unwrap(),
            api.upi_address().unwrap(),
        )
    });
    let start = Instant::now();
    loop {
        if let ledgerly_app::worker::Poll::Ready(v) = ticket.poll() {
            return v;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no settings");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn with_no_e_invoicing_date_no_section_is_shown() {
    let (_dir, screen, _app, _ctx) = opened_with(|_, _| {});
    match screen.state() {
        EInvoiceState::Ready {
            applicable_from, ..
        } => assert_eq!(*applicable_from, None),
        other @ (EInvoiceState::Loading | EInvoiceState::Failed(_)) => {
            panic!("expected the report read, got {other:?}")
        }
    }
    assert_eq!(screen.rows().len(), 0);
    let tr = ledgerly_app::i18n::Tr::default();
    assert_eq!(
        screen.subtitle(&tr).unwrap(),
        "Sales invoices, credit notes and debit notes · 1 Oct 2026 to 31 Oct 2026"
    );
}

#[test]
fn a_sale_without_an_irn_is_pending_and_the_cursor_starts_on_it() {
    let (_dir, screen, app, _ctx) = opened();
    assert_eq!(screen.rows().len(), 1);
    assert_eq!(screen.rows()[0].number, "SI/0001");
    assert_eq!(screen.rows()[0].section, EInvoiceSection::Pending);
    assert_eq!(screen.cursor_label(&app).as_deref(), Some("SI/0001"));
    let tr = ledgerly_app::i18n::Tr::default();
    assert_eq!(
        screen.subtitle(&tr).unwrap(),
        "Sales invoices, credit notes and debit notes from 1 Oct 2026 to 31 Oct 2026 · e-invoicing from 1 Apr 2026"
    );
}

#[test]
fn enter_opens_the_voucher_on_the_cursor() {
    let (_dir, mut screen, mut app, ctx) = opened();
    let id = screen.rows()[0].voucher;
    let action = frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Enter, Modifiers::NONE)),
        "enter",
        |_| true,
    );
    match action {
        ScreenAction::Push(next) => {
            // The voucher view's title before it has read the voucher names its id.
            assert_eq!(
                next.title(&ledgerly_app::i18n::Tr::default()),
                format!("Voucher #{}", id.0)
            );
        }
        ScreenAction::Stay | ScreenAction::Replace(_) | ScreenAction::Pop => {
            panic!("Enter did not open the voucher")
        }
    }
}

#[test]
fn ctrl_enter_opens_the_settings_with_the_dates_in_force() {
    let (_dir, mut screen, mut app, ctx) = opened();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Enter, Modifiers::COMMAND)),
        "form",
        |s| s.form().is_some(),
    );
    let form = screen.form().unwrap();
    assert_eq!(form.applicable_from, "01-04-2026");
    assert_eq!(form.upi, "");
    let tr = ledgerly_app::i18n::Tr::default();
    let keys: Vec<String> = screen.keys(&tr).into_iter().map(|k| k.keys).collect();
    assert_eq!(keys, ["Ctrl+A", "Tab", "Esc"]);
    assert_eq!(screen.key_bar_name(&tr), "e-Invoicing settings");
}

#[test]
fn ctrl_a_saves_both_settings_and_the_report_is_read_again() {
    let (_dir, mut screen, mut app, ctx) = opened();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Enter, Modifiers::COMMAND)),
        "form",
        |s| s.form().is_some(),
    );
    let form = screen.form_mut().unwrap();
    form.applicable_from = "06-10-2026".to_owned();
    form.upi = "shop@okaxis".to_owned();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "saved",
        |s| s.form().is_none() && settled(s),
    );
    assert_eq!(screen.note(), Some("Saved the e-invoicing settings."));
    assert_eq!(
        read_settings(&app),
        (Some(date!(2026 - 10 - 06)), Some("shop@okaxis".to_owned()))
    );
    // SI/0001 of 5 Oct is now before the e-invoicing date, so the report no longer lists it.
    assert!(screen.rows().is_empty(), "{:?}", screen.rows());
}

#[test]
fn a_date_that_cannot_be_read_keeps_the_form_open_and_saves_nothing() {
    let (_dir, mut screen, mut app, ctx) = opened();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Enter, Modifiers::COMMAND)),
        "form",
        |s| s.form().is_some(),
    );
    screen.form_mut().unwrap().applicable_from = "31-02-2026".to_owned();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "refused",
        |s| s.form_error().is_some(),
    );
    assert_eq!(
        screen.form_error(),
        Some("e-Invoicing applicable from is not a date as dd-mm-yyyy")
    );
    assert!(screen.form().is_some());
    assert_eq!(read_settings(&app), (Some(date!(2026 - 04 - 01)), None));
}

#[test]
fn a_refused_upi_address_says_the_date_was_saved_and_keeps_the_form_open() {
    let (_dir, mut screen, mut app, ctx) = opened();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Enter, Modifiers::COMMAND)),
        "form",
        |s| s.form().is_some(),
    );
    let form = screen.form_mut().unwrap();
    form.applicable_from = "01-05-2026".to_owned();
    form.upi = "not an address".to_owned();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "refused",
        |s| s.form_error().is_some() && settled(s),
    );
    let error = screen.form_error().unwrap();
    assert!(
        error.starts_with("Saved the e-invoicing date; the UPI address was not saved"),
        "{error}"
    );
    assert!(screen.form().is_some());
    assert_eq!(read_settings(&app), (Some(date!(2026 - 05 - 01)), None));
}

#[test]
fn esc_closes_the_settings_form_and_does_not_leave_the_screen() {
    let (_dir, mut screen, mut app, ctx) = opened();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Enter, Modifiers::COMMAND)),
        "form",
        |s| s.form().is_some(),
    );
    let action = frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Escape, Modifiers::NONE)),
        "closed",
        |s| s.form().is_none(),
    );
    assert!(matches!(action, ScreenAction::Stay));
    // The Esc was the screen's: nothing is left for the shell to go back with.
    let tr = ledgerly_app::i18n::Tr::default();
    let keys: Vec<String> = screen.keys(&tr).into_iter().map(|k| k.keys).collect();
    // Round s48: the mock's key bar gained Space (mark) and Ctrl+E (export for upload).
    assert_eq!(
        keys,
        ["J / K", "Enter", "Space", "Ctrl+E", "Ctrl+O", "Ctrl+Enter"]
    );
}

#[test]
fn ctrl_o_records_the_bulk_result_and_says_what_became_of_each_row() {
    let (dir, mut screen, mut app, ctx) = opened();
    let csv = format!(
        "Seller GSTIN,Buyer GSTIN,Document Type,Document No.,Document Date,Ack No.,Ack Date,IRN,Status,Signed QR Code\n\
         {},{},INV,SI/0001,05/10/2026,112610000002315,2026-10-05 15:18:00,{IRN},ACT,{}\n\
         {},{},INV,SI/0099,05/10/2026,112610000002316,2026-10-05 15:19:00,{IRN},ACT,x.y.z\n",
        gstin_of(COMPANY).as_str(),
        gstin_of(KA_BUYER_GSTIN).as_str(),
        qr("SI/0001", "11800"),
        gstin_of(COMPANY).as_str(),
        gstin_of(KA_BUYER_GSTIN).as_str(),
    );
    let path: PathBuf = dir.path().join("bulk-irn-result.csv");
    std::fs::write(&path, csv).unwrap();
    let mut given = Some(path);
    screen.set_picker(Box::new(move || given.take()));
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::O, Modifiers::COMMAND)),
        "imported",
        |s| s.bulk().is_some() && settled(s),
    );
    let bulk = screen.bulk().unwrap();
    assert!(
        bulk.head.ends_with(": 1 recorded, 1 not recorded."),
        "{}",
        bulk.head
    );
    assert_eq!(
        bulk.rows[0],
        ("2".to_owned(), "SI/0001".to_owned(), "Recorded".to_owned())
    );
    assert_eq!(bulk.rows[1].0, "3");
    assert_eq!(bulk.rows[1].1, "SI/0099");
    assert!(
        bulk.rows[1].2.starts_with("Not recorded: no sales invoice"),
        "{}",
        bulk.rows[1].2
    );
    assert_eq!(screen.rows()[0].section, EInvoiceSection::IrnGenerated);
    assert_eq!(screen.rows()[0].detail, IRN);
}

#[test]
fn the_palette_opens_the_e_invoice_screen() {
    use ledgerly_app::shell::navigate::{self, EINVOICE_KEY};
    let (_dir, api) = company_file();
    let books = ok(api.books()).clone();
    let entries = navigate::screen_entries(Some(&books));
    assert!(
        entries.iter().any(|e| e.title == "e-Invoice"),
        "no e-Invoice row in the palette"
    );
    let app = AppCtx {
        books: Some(books),
        ..AppCtx::default()
    };
    let screen = navigate::screen_for_key(EINVOICE_KEY, &app)
        .unwrap()
        .unwrap();
    assert_eq!(
        screen.title(&ledgerly_app::i18n::Tr::default()),
        "e-Invoice"
    );
}
