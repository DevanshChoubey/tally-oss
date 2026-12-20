//! Round s71: the reverse-charge documents card of a saved reverse-charge purchase's voucher
//! view: Alt+I opens the recipient's invoice form, Ctrl+A issues it and opens the document in the
//! print preview, an issued document opens again with its number, a refusal is shown with the
//! form kept, and a purchase altered after issue is not shown.
//!
//! provenance: derived. The states are the mock's `balance-sheet.voucher-rcm`, `-rcm-issue`,
//! `-rcm-issued`, `-rcm-refused` and `-rcm-altered` (design/mock-v2/index.html, `rcmVoucher`).
//! The numbering rule is Rule 46(b) of the CGST Rules, 2017 (a serial number unique for a
//! financial year, read 2026-12-18 on cbic-gst.gov.in); the purchase, its tax (CGST and SGST
//! 250.00 each on 10,000.00 of GTA freight at 5 per cent) and the dates are those of the API test
//! `s71_rcm_issued.rs`, whose fixture this file shares.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s71_fixture/mod.rs"]
mod s71_fixture;

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_api::Api;
use ledgerly_app::screens::report_view::VoucherViewScreen;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::VoucherStatus;
use s71_fixture::{RECEIPT, TRANSPORTER, books, ok, post_purchase, post_purchase_of};
use time::macros::date;

fn books_of(worker: &ApiWorker) -> ledgerly_model::Books {
    let mut ticket = worker.run(|api: &mut Api| match api.books() {
        Ok(Outcome::Value(b)) => Some(b.clone()),
        Ok(Outcome::Unsupported(_)) | Err(_) => None,
    });
    let start = Instant::now();
    loop {
        if let ledgerly_app::worker::Poll::Ready(books) = ticket.poll() {
            return books.unwrap();
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no books");
        std::thread::sleep(Duration::from_millis(5));
    }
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

/// One frame of `view` with `input`.
fn frame(
    view: &mut VoucherViewScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    input: egui::RawInput,
) {
    let o = ctx.run_ui(input, |ui| {
        view.ui(ui, app);
    });
    o.drop_without_applying_deltas();
}

/// Runs frames until `done`.
fn until(
    view: &mut VoucherViewScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    what: &str,
    done: impl Fn(&VoucherViewScreen) -> bool,
) {
    let start = Instant::now();
    loop {
        frame(view, app, ctx, egui::RawInput::default());
        if done(view) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}; note {:?}, status {:?}",
            view.rcm_note(),
            view.rcm_status()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A company where `prepare` ran on the API, a screen on purchase `id` and the context it draws in.
fn opened(
    id: u64,
    prepare: impl FnOnce(&mut Api),
) -> (tempfile::TempDir, VoucherViewScreen, AppCtx, egui::Context) {
    let (dir, mut api) = books();
    prepare(&mut api);
    let worker = ApiWorker::spawn(api).unwrap();
    let books = books_of(&worker);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(worker),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let mut view = VoucherViewScreen::new(VoucherId(id));
    until(&mut view, &mut app, &ctx, "card read", |v| {
        v.rcm_status().is_some()
    });
    (dir, view, app, ctx)
}

fn purchase(api: &mut Api) {
    let _ = post_purchase(api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
}

/// Types the invoice form: the number and the dates of the mock's form.
fn fill(view: &mut VoucherViewScreen, serial: &str) {
    let form = view.rcm_form_mut().unwrap();
    serial.clone_into(&mut form.serial);
    "20-10-2026".clone_into(&mut form.issued_on);
    "05-10-2026".clone_into(&mut form.receipt);
}

#[test]
fn alt_i_opens_the_form_empty_when_no_number_was_issued() {
    let (_dir, mut view, mut app, ctx) = opened(1, purchase);
    let status = view.rcm_status().unwrap();
    assert_eq!(status.self_invoice.issued, None);
    assert_eq!(status.self_invoice.refusal, None);
    frame(&mut view, &mut app, &ctx, press(Key::I, Modifiers::ALT));
    let form = view.rcm_form().unwrap();
    assert_eq!(form.serial, "", "none issued: nothing is offered");
    assert!(!form.offered);
}

#[test]
fn a_key_before_the_card_is_read_opens_nothing() {
    // The form is opened only on what has been read: a blank form saved over a stored number
    // would be the round s70 mistake.
    let (_dir, mut api) = books();
    purchase(&mut api);
    let worker = ApiWorker::spawn(api).unwrap();
    let books = books_of(&worker);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(worker),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let mut view = VoucherViewScreen::new(VoucherId(1));
    frame(&mut view, &mut app, &ctx, press(Key::I, Modifiers::ALT));
    assert!(view.rcm_form().is_none());
    assert!(view.rcm_status().is_none());
}

#[test]
fn ctrl_a_issues_the_invoice_and_opens_it_in_the_preview() {
    let (_dir, mut view, mut app, ctx) = opened(1, purchase);
    frame(&mut view, &mut app, &ctx, press(Key::I, Modifiers::ALT));
    fill(&mut view, "RC/26-27/0001");
    frame(&mut view, &mut app, &ctx, press(Key::A, Modifiers::COMMAND));
    until(&mut view, &mut app, &ctx, "the document opens", |v| {
        v.print_preview().is_some()
    });
    assert!(view.rcm_form().is_none());
    until(&mut view, &mut app, &ctx, "the card is read again", |v| {
        v.rcm_status()
            .is_some_and(|s| s.self_invoice.issued.is_some())
    });
    let issued = view
        .rcm_status()
        .unwrap()
        .self_invoice
        .issued
        .clone()
        .unwrap();
    assert_eq!(issued.serial, "RC/26-27/0001");
    assert_eq!(issued.issued_on, date!(2026 - 10 - 20));
    assert_eq!(issued.receipt, Some(RECEIPT));
}

#[test]
fn an_issued_invoice_shows_its_number_and_opens_again() {
    let (_dir, mut view, mut app, ctx) = opened(1, |api| {
        purchase(api);
        let done = api
            .issue_rcm_self_invoice(
                VoucherId(1),
                "RC/26-27/0001",
                date!(2026 - 10 - 20),
                RECEIPT,
                &s71_fixture::setup(),
            )
            .unwrap();
        let _ = ok(Ok(done));
    });
    let issued = view
        .rcm_status()
        .unwrap()
        .self_invoice
        .issued
        .clone()
        .unwrap();
    assert_eq!(issued.serial, "RC/26-27/0001");
    // Alt+I on an issued document shows it; it never opens a form that could change it.
    frame(&mut view, &mut app, &ctx, press(Key::I, Modifiers::ALT));
    assert!(view.rcm_form().is_none());
    until(&mut view, &mut app, &ctx, "the document opens", |v| {
        v.print_preview().is_some()
    });
}

#[test]
fn a_number_already_issued_is_refused_and_the_form_stays_open() {
    let (_dir, mut view, mut app, ctx) = opened(2, |api| {
        purchase(api);
        let _ = post_purchase(api, 2, TRANSPORTER, "INV-2", VoucherStatus::Regular);
        let done = api
            .issue_rcm_self_invoice(
                VoucherId(1),
                "RC/26-27/0001",
                date!(2026 - 10 - 20),
                RECEIPT,
                &s71_fixture::setup(),
            )
            .unwrap();
        let _ = ok(Ok(done));
    });
    // Purchase 1 holds the number, so the engine offers the one after it for purchase 2.
    assert_eq!(
        view.rcm_status()
            .unwrap()
            .self_invoice
            .next_serial
            .as_deref(),
        Some("RC/26-27/0002")
    );
    frame(&mut view, &mut app, &ctx, press(Key::I, Modifiers::ALT));
    assert_eq!(view.rcm_form().unwrap().serial, "RC/26-27/0002");
    fill(&mut view, "RC/26-27/0001");
    frame(&mut view, &mut app, &ctx, press(Key::A, Modifiers::COMMAND));
    until(&mut view, &mut app, &ctx, "the refusal", |v| {
        v.rcm_note().is_some()
    });
    let note = view.rcm_note().unwrap().text();
    assert!(note.starts_with("Not issued: "), "{note}");
    assert!(note.contains("already issued"), "{note}");
    assert!(view.rcm_form().is_some(), "the form stays open");
    assert!(view.print_preview().is_none());
}

#[test]
fn a_purchase_altered_after_issue_is_not_shown() {
    let (_dir, mut view, mut app, ctx) = opened(1, |api| {
        purchase(api);
        let done = api
            .issue_rcm_self_invoice(
                VoucherId(1),
                "RC/26-27/0001",
                date!(2026 - 10 - 20),
                RECEIPT,
                &s71_fixture::setup(),
            )
            .unwrap();
        let _ = ok(Ok(done));
        let _ = post_purchase_of(
            api,
            1,
            TRANSPORTER,
            "INV-1",
            VoucherStatus::Regular,
            1_200_000,
            true,
        );
    });
    let altered = view
        .rcm_status()
        .unwrap()
        .self_invoice
        .altered
        .clone()
        .unwrap();
    assert!(altered.contains("altered after"), "{altered}");
    frame(&mut view, &mut app, &ctx, press(Key::I, Modifiers::ALT));
    let note = view.rcm_note().unwrap().text();
    assert!(note.starts_with("Not shown: "), "{note}");
    assert!(view.rcm_form().is_none());
    assert!(view.print_preview().is_none());
}
