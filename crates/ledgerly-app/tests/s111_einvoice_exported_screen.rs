//! S111: the e-Invoice screen lists an exported invoice under Exported, and exports it again only
//! when it is marked.
//!
//! provenance: derived. The product's offline page takes the user, after the export, to "the For
//! IRN generation section under Exported"
//! (<https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read 2026-12-25), so
//! an exported invoice is no longer among those Ctrl+E takes with nothing marked. The fixture's
//! SI/0001 and SI/0002 are October sales to a registered buyer with no IRN: both pending.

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
use ledgerly_api::{Api, EInvoiceSection};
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

fn sections(screen: &EInvoiceScreen) -> Vec<(&str, EInvoiceSection)> {
    screen
        .rows()
        .iter()
        .map(|r| (r.number.as_str(), r.section))
        .collect()
}

#[test]
fn an_exported_invoice_moves_to_exported_and_is_taken_again_only_when_marked() {
    let (dir, mut screen, mut app, ctx) = opened();
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    // Space marks SI/0001, the first pending invoice; Ctrl+E and Ctrl+A export it alone.
    key(&mut screen, &mut app, &ctx, Key::Space, Modifiers::NONE);
    key(&mut screen, &mut app, &ctx, Key::E, Modifiers::COMMAND);
    screen.export_form_mut().unwrap().folder = folder.display().to_string();
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "exported",
        |s| s.exported().is_some() && settled(s),
    );
    // The report was read again: Pending first, then Exported.
    assert_eq!(
        sections(&screen),
        vec![
            ("SI/0002", EInvoiceSection::Pending),
            ("SI/0001", EInvoiceSection::Exported),
        ]
    );
    assert!(
        screen.rows()[1]
            .detail
            .ends_with("e-invoices-20261007-101500-1.json"),
        "{:?}",
        screen.rows()[1]
    );

    // With nothing marked, Ctrl+E takes the pending one only.
    key(&mut screen, &mut app, &ctx, Key::E, Modifiers::COMMAND);
    assert_eq!(
        screen.export_form().unwrap().numbers,
        vec!["SI/0002".to_owned()]
    );
    key(&mut screen, &mut app, &ctx, Key::Escape, Modifiers::NONE);

    // Marked, the exported one is taken again.
    key(&mut screen, &mut app, &ctx, Key::J, Modifiers::NONE);
    key(&mut screen, &mut app, &ctx, Key::Space, Modifiers::NONE);
    key(&mut screen, &mut app, &ctx, Key::E, Modifiers::COMMAND);
    let form = screen.export_form().unwrap();
    assert_eq!(form.numbers, vec!["SI/0001".to_owned()]);
    assert_eq!(form.cancels, Vec::new());
}

#[test]
fn the_new_words_are_in_both_languages() {
    let catalog = ledgerly_app::i18n::Catalog::builtin().unwrap();
    let (en, hi) = (catalog.tr("en"), catalog.tr("hi"));
    for key in [
        "einvoice.section.exported",
        "edoc.row.exported",
        "edoc.export_not_recorded",
        "invoice.port_as_typed",
        "lit.port_codes",
    ] {
        let english = en.t(key);
        let hindi = hi.t(key);
        assert_ne!(english, key);
        assert_ne!(hindi, key);
        assert_ne!(english, hindi);
    }
}
