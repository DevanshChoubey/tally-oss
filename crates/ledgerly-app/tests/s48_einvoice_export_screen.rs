//! S48: the e-Invoice screen exports invoices pending generation for the IRP's bulk upload:
//! Space marks a pending invoice, Ctrl+E asks to export the marked ones (all pending when none
//! is marked) to a folder, Ctrl+A writes one JSON file each, Esc closes without writing.
//!
//! provenance: derived. The flow is the accounting product's offline export (select the
//! transactions pending generation, Offline Export shows how many, the files go to a chosen
//! folder; <https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read
//! 2026-12-07); the words and keys are the mock's `einvoice.export` and `einvoice.exported`
//! (design/mock-v2/index.html). The fixture's SI/0001 and SI/0002 are October sales to a
//! registered buyer with no IRN: both pending. Round s50: the invoices go into one JSON array file
//! named by the export's time (`ledgerly-api` `einvoice_export.rs`, the NIC's bulk layout), so the
//! clock is fixed at 7 Oct 2026 10:15:00 IST.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_api::Api;
use ledgerly_app::screens::einvoice::{EInvoiceScreen, EInvoiceState};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Period, VoucherId};
use ledgerly_model::BaseVoucherKind;
use s23_fixture::{KA_BUYER, company_file, note_of, ok, save_note};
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
    let mut second = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 4, 400_000);
    second.id = VoucherId(id.0 + 1);
    save_note(&mut api, "SI/0002", second);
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
        api.set_clock(ledgerly_core::Clock::Fixed(time::macros::datetime!(
            2026-10-07 10:15:00 +05:30
        )));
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
            // egui may run the frame twice: what the first run asked for stands.
            let said = screen.ui(ui, app);
            if matches!(action, ScreenAction::Stay) {
                action = said;
            }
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

fn key(screen: &mut EInvoiceScreen, app: &mut AppCtx, ctx: &egui::Context, k: Key, m: Modifiers) {
    frames_until(screen, app, ctx, Some(press(k, m)), "key", settled);
}

#[test]
fn ctrl_e_with_nothing_marked_exports_every_pending_invoice() {
    let (dir, mut screen, mut app, ctx) = opened();
    key(&mut screen, &mut app, &ctx, Key::E, Modifiers::COMMAND);
    let form = screen.export_form().expect("the export form is open");
    assert_eq!(
        form.numbers,
        vec!["SI/0001".to_owned(), "SI/0002".to_owned()]
    );
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    screen.export_form_mut().unwrap().folder = folder.display().to_string();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "exported",
        |s| s.exported().is_some() && settled(s),
    );
    assert!(screen.export_form().is_none());
    let view = screen.exported().unwrap();
    // Round s50 changed these assertions (they were `SI_0001.json` and `SI_0002.json`, a file
    // each): both invoices are in the export's one bulk file (module docs).
    let name = "e-invoices-20261007-101500-1.json";
    assert_eq!(
        view.rows,
        vec![
            ("SI/0001".to_owned(), name.to_owned()),
            ("SI/0002".to_owned(), name.to_owned()),
        ]
    );
    assert!(folder.join(name).is_file());
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn space_marks_the_invoice_on_the_cursor_and_ctrl_e_takes_only_the_marked() {
    let (_dir, mut screen, mut app, ctx) = opened();
    key(&mut screen, &mut app, &ctx, Key::J, Modifiers::NONE);
    key(&mut screen, &mut app, &ctx, Key::Space, Modifiers::NONE);
    assert_eq!(screen.marked(), vec![screen.rows()[1].voucher]);
    key(&mut screen, &mut app, &ctx, Key::E, Modifiers::COMMAND);
    assert_eq!(
        screen.export_form().unwrap().numbers,
        vec!["SI/0002".to_owned()]
    );
    // Esc closes the form; nothing is written and the mark stays.
    key(&mut screen, &mut app, &ctx, Key::Escape, Modifiers::NONE);
    assert!(screen.export_form().is_none());
    assert!(screen.exported().is_none());
    assert_eq!(screen.marked().len(), 1);
    // Space again unmarks it.
    key(&mut screen, &mut app, &ctx, Key::Space, Modifiers::NONE);
    assert_eq!(screen.marked(), Vec::new());
}

#[test]
fn a_folder_that_does_not_exist_keeps_the_form_open_with_the_reason() {
    let (dir, mut screen, mut app, ctx) = opened();
    key(&mut screen, &mut app, &ctx, Key::E, Modifiers::COMMAND);
    screen.export_form_mut().unwrap().folder = dir.path().join("nowhere").display().to_string();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "refused",
        |s| s.export_error().is_some() && settled(s),
    );
    assert!(screen.export_form().is_some());
    assert!(
        screen.export_error().unwrap().contains("does not exist"),
        "{:?}",
        screen.export_error()
    );
    assert!(screen.exported().is_none());
}
