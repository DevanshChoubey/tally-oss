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
    assert!(s.logo().is_none());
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
        // derived: MAX_TERMS_CHARS is 2,000 and one more was typed.
        s.notice() == Some("The terms may have at most 2000 characters, not 2001.")
    });
}

#[test]
fn choosing_a_logo_keeps_what_is_typed_and_not_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("logo.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let picture = dir.path().join("logo.png");
    let pixels = image::RgbaImage::from_pixel(4, 2, image::Rgba([200, 30, 30, 255]));
    pixels.save(&picture).unwrap();
    let mut app = AppCtx {
        books: Some(api.books().unwrap().value().unwrap().clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = InvoicePrintingScreen::default();
    until(&mut s, &mut app, |s| s.draft_mut().is_some());
    s.draft_mut().unwrap().signatory = "Partner".to_owned();
    s.set_logo(&app, Some(picture));
    until(&mut s, &mut app, |s| s.logo().is_some());
    let logo = s.logo().unwrap();
    assert_eq!((logo.width(), logo.height()), (4, 2));
    assert_eq!(s.draft_mut().unwrap().signatory, "Partner");
    s.set_logo(&app, None);
    until(&mut s, &mut app, |s| s.logo().is_none());
}

/// One frame with `event`; whether Esc is still there for the shell, which would leave the screen.
fn esc_left(
    ctx: &egui::Context,
    s: &mut InvoicePrintingScreen,
    app: &mut AppCtx,
    event: egui::Event,
) -> bool {
    let input = RawInput {
        events: vec![event],
        ..RawInput::default()
    };
    let mut left = false;
    ctx.run_ui(input, |ui| {
        let action = s.ui(ui, app);
        let kept = ui.input(|i| i.key_pressed(egui::Key::Escape));
        left |= kept || matches!(action, ScreenAction::Pop);
    })
    .drop_without_applying_deltas();
    left
}

/// The label of the field that has the keyboard, from the tree a screen reader is given.
fn focused_label(
    ctx: &egui::Context,
    s: &mut InvoicePrintingScreen,
    app: &mut AppCtx,
) -> Option<String> {
    ctx.enable_accesskit();
    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        let _stay: ScreenAction = s.ui(ui, app);
    });
    let tree = out.platform_output.accesskit_update.take();
    out.drop_without_applying_deltas();
    let tree = tree?;
    let node = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
    node.and_then(|(_, node)| node.label().map(str::to_owned))
}

fn press(key: egui::Key) -> egui::Event {
    self::key(key, true)
}

/// `key` going down or up; without the release a second press counts as held.
fn key(key: egui::Key, pressed: bool) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn one_paste_is_not_lost_to_one_esc() {
    // provenance: derived. The rule of `ledgerly_app::ui::leave`: typed text is left by the second
    // Esc. The paste is the form's first and only edit.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("esc.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let mut app = AppCtx {
        books: Some(api.books().unwrap().value().unwrap().clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = InvoicePrintingScreen::default();
    until(&mut s, &mut app, |s| s.draft_mut().is_some());
    let ctx = egui::Context::default();
    frame(&ctx, &mut s, &mut app);
    // The keyboard goes to the signatory line. The bank list before it is a text field too, whose
    // typed text only searches the list.
    for _ in 0..40 {
        if focused_label(&ctx, &mut s, &mut app).as_deref() == Some("Signatory line") {
            break;
        }
        for pressed in [true, false] {
            let _moved = esc_left(&ctx, &mut s, &mut app, key(egui::Key::Tab, pressed));
        }
    }
    let on = focused_label(&ctx, &mut s, &mut app);
    assert_eq!(on.as_deref(), Some("Signatory line"));
    let word = egui::Event::Paste("Partner".to_owned());
    let _pasted = esc_left(&ctx, &mut s, &mut app, word);
    assert_eq!(s.draft_mut().unwrap().signatory, "Partner");
    assert!(!esc_left(&ctx, &mut s, &mut app, press(egui::Key::Escape)));
    let _up = esc_left(&ctx, &mut s, &mut app, key(egui::Key::Escape, false));
    assert!(esc_left(&ctx, &mut s, &mut app, press(egui::Key::Escape)));
}
