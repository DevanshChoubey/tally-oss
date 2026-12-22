//! Round s30, UX review F-25: F11 and Alt+K open the open company's details, and Save changes them.
//!
//! Provenance: `derived` from the product's keys (Alt+K Company, F11 Features;
//! <https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-05) and the
//! sample company, which holds stock items.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_app::screens::setup::details::CompanyDetailsScreen;
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::Clock;
use time::OffsetDateTime;

const CLOCK: Clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);

fn file(stem: &str) -> PathBuf {
    let path =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s30_details_{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    path
}

#[test]
fn f11_and_alt_k_open_the_details() {
    for (stem, key, modifiers) in [
        ("f11", Key::F11, Modifiers::NONE),
        ("altk", Key::K, Modifiers::ALT),
    ] {
        let path = file(stem);
        drop(ledgerly_sample::create(&path, CLOCK).unwrap());
        let mut welcome = WelcomeScreen::with_clock(CLOCK);
        welcome.set_open_path(path.to_string_lossy());
        welcome.start_open();
        let ctx = egui::Context::default();
        let mut shell = Shell::new(Box::new(welcome));
        let frame = |shell: &mut Shell, events| {
            let input = RawInput {
                events,
                ..RawInput::default()
            };
            ctx.run_ui(input, |ui| shell.show(ui))
                .drop_without_applying_deltas();
        };
        let start = Instant::now();
        while shell.app_ctx_mut().books.is_none() {
            frame(&mut shell, Vec::new());
            assert!(start.elapsed() < Duration::from_secs(30), "never opened");
            std::thread::sleep(Duration::from_millis(5));
        }
        frame(&mut shell, Vec::new());
        let press = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        frame(&mut shell, vec![press]);
        frame(&mut shell, Vec::new());
        assert_eq!(shell.selected_sidebar(), Some("Company details"), "{key:?}");
    }
}

#[test]
fn save_changes_the_company_or_says_why_not() {
    let api = ledgerly_sample::create(&file("save"), CLOCK).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let mut s = CompanyDetailsScreen::default();
    let frame = |s: &mut CompanyDetailsScreen, app: &mut AppCtx| {
        ctx.run_ui(RawInput::default(), |ui| {
            let _stay: ScreenAction = s.ui(ui, app);
        })
        .drop_without_applying_deltas();
    };
    let said = |s: &mut CompanyDetailsScreen, app: &mut AppCtx, want: &str| {
        let start = Instant::now();
        while !s.notice().is_some_and(|n| n.contains(want)) {
            frame(s, app);
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "{:?}",
                s.notice()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    frame(&mut s, &mut app);
    "Godavari Pumps".clone_into(s.name_mut().unwrap());
    s.save(&app);
    said(&mut s, &mut app, "saved");
    s.features_mut().unwrap().inventory = false;
    s.save(&app);
    said(&mut s, &mut app, "stock items");
}

/// Round s110: a feature changed on the screen is saved. Provenance: `derived`: a save is checked
/// against the record the fields were filled from; the switch changed that record too, so every
/// change of a feature was refused as another user's.
#[test]
fn a_feature_changed_is_saved() {
    let path = file("feature");
    let api = ledgerly_sample::create(&path, CLOCK).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    assert!(!books.company.features.cost_centres);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let mut s = CompanyDetailsScreen::default();
    let start = Instant::now();
    let mut asked = false;
    while !s.notice().is_some_and(|n| n.contains("saved")) {
        ctx.run_ui(RawInput::default(), |ui| {
            let _stay: ScreenAction = s.ui(ui, &mut app);
        })
        .drop_without_applying_deltas();
        if !asked {
            s.features_mut().unwrap().cost_centres = true;
            s.save(&app);
            asked = true;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}",
            s.notice()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(app);
    let again = ledgerly_api::Api::open(&path).unwrap();
    let company = again.books().unwrap().value().unwrap().company;
    assert!(company.features.cost_centres);
}

/// Round s110: what a voucher that takes stock below zero does is chosen here. The sample never
/// chose, so it asks (<https://help.tallysolutions.com/f12-configurations-in-txns/>, read
/// 2026-12-21: the warning, after which the user may proceed).
#[test]
fn the_choice_about_stock_below_zero_is_saved_with_the_details() {
    use ledgerly_model::NegativeStockPolicy;
    let path = file("stock_policy");
    let api = ledgerly_sample::create(&path, CLOCK).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let mut s = CompanyDetailsScreen::default();
    let start = Instant::now();
    let until = |s: &mut CompanyDetailsScreen,
                 app: &mut AppCtx,
                 done: fn(&CompanyDetailsScreen) -> bool| {
        while !done(s) {
            ctx.run_ui(RawInput::default(), |ui| {
                let _stay: ScreenAction = s.ui(ui, app);
            })
            .drop_without_applying_deltas();
            assert!(start.elapsed() < Duration::from_secs(30), "no answer");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    until(&mut s, &mut app, |s| s.stock_policy().is_some());
    assert_eq!(s.stock_policy(), Some(NegativeStockPolicy::Warn));
    s.choose_stock_policy(NegativeStockPolicy::Block);
    s.save(&app);
    until(&mut s, &mut app, |s| {
        s.notice().is_some_and(|n| n.contains("saved"))
    });
    drop(app);
    let again = ledgerly_api::Api::open(&path).unwrap();
    assert_eq!(again.stock_policy().unwrap(), NegativeStockPolicy::Block);
}
