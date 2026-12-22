//! S50: the e-Invoice screen also exports IRNs for the IRP's bulk cancellation: Space marks an
//! IRN Generated invoice, Ctrl+E lines it up for cancellation beside the marked invoices pending
//! generation, the card asks the reason (1 Duplicate or 2 Data Entry Mistake) and a remark, and
//! Ctrl+A writes the generation file and the bulk cancel file.
//!
//! Round s50 sources: the product's Send for e-Invoicing lists the transactions "pending for
//! generation and cancellation" and Offline Export counts both
//! (<https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read 2026-12-07);
//! the bulk cancel file's reason codes are 1 and 2 only (`EINVOICE_CANCEL_SCHEMA.xlsx`, sheet
//! "Master Codes", einvoice1.gst.gov.in/Documents/, read 2026-12-07 as data). Which rows Space
//! marks for cancellation (IRN Generated, or Mismatch) is Ledgerly's own; the words are the
//! mock's `einvoice.export-cancel` and `einvoice.exported-cancel`.
//!
//! The fixture below: SI/0001 has an IRN acknowledged 5 Oct 2026 15:18 IST, SI/0002 is pending,
//! and the clock is 6 Oct 2026 10:00:00 IST (within 24 hours).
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
use ledgerly_api::{Api, IrnCancelReason};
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

const IRN: &str = "11f8ef701fe294d4a14aad0b12457e62775d0fdc41a0acf05b74fbb2ddc47acb";

fn opened() -> (tempfile::TempDir, EInvoiceScreen, AppCtx, egui::Context) {
    opened_with(|api, id| {
        ok(api.set_einvoice_applicable_from(Some(date!(2026 - 04 - 01))));
        ok(api.record_irn_manual(
            id,
            IRN,
            112_610_000_002_315,
            time::macros::datetime!(2026-10-05 15:18:00 +05:30),
        ));
        api.set_clock(ledgerly_core::Clock::Fixed(time::macros::datetime!(
            2026-10-06 10:00:00 +05:30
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
fn an_irn_marked_with_a_pending_invoice_goes_into_the_bulk_cancel_file() {
    let (dir, mut screen, mut app, ctx) = opened();
    // derived: the report lists Pending (SI/0002) before IRN Generated (SI/0001).
    assert_eq!(screen.rows()[0].number, "SI/0002");
    assert_eq!(screen.rows()[1].number, "SI/0001");
    key(&mut screen, &mut app, &ctx, Key::Space, Modifiers::NONE);
    key(&mut screen, &mut app, &ctx, Key::J, Modifiers::NONE);
    key(&mut screen, &mut app, &ctx, Key::Space, Modifiers::NONE);
    assert_eq!(screen.marked().len(), 2);
    key(&mut screen, &mut app, &ctx, Key::E, Modifiers::COMMAND);
    let form = screen.export_form().expect("the export form is open");
    assert_eq!(form.numbers, vec!["SI/0002".to_owned()]);
    assert_eq!(form.cancel_numbers, vec!["SI/0001".to_owned()]);
    assert_eq!(form.reason, IrnCancelReason::Duplicate);
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    let form = screen.export_form_mut().unwrap();
    form.folder = folder.display().to_string();
    form.reason = IrnCancelReason::DataEntryMistake;
    form.remark = "Wrong rate".to_owned();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "exported",
        |s| s.exported().is_some() && settled(s),
    );
    let view = screen.exported().unwrap();
    assert_eq!(
        view.rows,
        vec![
            (
                "SI/0002".to_owned(),
                "e-invoices-20261006-100000-1.json".to_owned()
            ),
            (
                "SI/0001".to_owned(),
                "irn-cancel-20261006-100000-1.json".to_owned()
            ),
        ]
    );
    assert!(view.head.contains("1 IRN cancellation"), "{}", view.head);
    // derived: the Schema sheet's layout with code 2 (Data Entry Mistake) and the remark.
    let cancel: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(folder.join("irn-cancel-20261006-100000-1.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        cancel,
        serde_json::json!({
            "Version": "1.01",
            "Canceldtls": [{"Irn": IRN, "CnlRsn": "2", "CnlRem": "Wrong rate"}]
        })
    );
}

#[test]
fn with_nothing_marked_ctrl_e_never_lines_up_a_cancellation() {
    let (_dir, mut screen, mut app, ctx) = opened();
    key(&mut screen, &mut app, &ctx, Key::E, Modifiers::COMMAND);
    let form = screen.export_form().expect("the export form is open");
    // derived: "all pending when none is marked" means pending generation only; cancelling an
    // IRN is asked for only by marking it.
    assert_eq!(form.numbers, vec!["SI/0002".to_owned()]);
    assert_eq!(form.cancel_numbers, Vec::<String>::new());
}

#[test]
fn only_an_irn_marked_opens_the_card_for_the_cancellation_alone() {
    let (_dir, mut screen, mut app, ctx) = opened();
    key(&mut screen, &mut app, &ctx, Key::J, Modifiers::NONE);
    key(&mut screen, &mut app, &ctx, Key::Space, Modifiers::NONE);
    key(&mut screen, &mut app, &ctx, Key::E, Modifiers::COMMAND);
    let form = screen.export_form().expect("the export form is open");
    // derived: a mark was made, so only the marked rows are taken: no generation.
    assert_eq!(form.numbers, Vec::<String>::new());
    assert_eq!(form.cancel_numbers, vec!["SI/0001".to_owned()]);
}
