//! S110: the Invoice printing screen (mock `SCREENS['invoice-printing']`) reads what the company
//! prints, saves it, and shows why the engine refuses it.
//!
//! provenance: derived: the sample company set nothing, so the fields open blank.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::RawInput;
use ledgerly_api::{InvoiceSettings, MAX_TERMS_CHARS};
use ledgerly_app::screens::setup::printing::InvoicePrintingScreen;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::Clock;
use time::OffsetDateTime;

fn frame(ctx: &egui::Context, s: &mut InvoicePrintingScreen, app: &mut AppCtx) {
    ctx.run_ui(RawInput::default(), |ui| {
        let _stay: ScreenAction = s.ui(ui, app);
    })
    .drop_without_applying_deltas();
}

/// Draws frames until `done`, at most 30 seconds.
fn until(
    s: &mut InvoicePrintingScreen,
    app: &mut AppCtx,
    mut done: impl FnMut(&mut InvoicePrintingScreen) -> bool,
) {
    let ctx = egui::Context::default();
    let start = Instant::now();
    frame(&ctx, s, app);
    while !done(s) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}",
            s.notice()
        );
        std::thread::sleep(Duration::from_millis(5));
        frame(&ctx, s, app);
    }
}

#[test]
fn the_screen_opens_blank_saves_the_terms_and_says_why_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("printing.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let mut app = AppCtx {
        books: Some(api.books().unwrap().value().unwrap().clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = InvoicePrintingScreen::default();
    until(&mut s, &mut app, |s| s.draft_mut().is_some());
    assert_eq!(*s.draft_mut().unwrap(), InvoiceSettings::default());
    s.draft_mut().unwrap().terms = "Payment is due in 15 days.\n".to_owned();
    s.save(&app);
    until(&mut s, &mut app, |s| {
        s.notice().is_some_and(|n| n.contains("saved"))
    });
    // The field shows what was stored: the blank line at the end is gone.
    assert_eq!(s.draft_mut().unwrap().terms, "Payment is due in 15 days.");
    s.draft_mut().unwrap().terms = "x".repeat(MAX_TERMS_CHARS + 1);
    s.save(&app);
    until(&mut s, &mut app, |s| {
        s.notice()
            .is_some_and(|n| n.contains("The most that print"))
            || s.notice()
                .is_some_and(|n| n.contains("the most that print"))
    });
}
