//! Round s111: what is typed on the Credit limits and the MSME suppliers screens while a save runs
//! stays on the screen when the save comes back.
//!
//! The company is the sample company. The worker is held while the save is asked for, so the typing
//! falls between the two. provenance: derived. What is checked is which of the typed texts are on
//! the screen and in the file, not a worked out amount: 1,00,000 and 2,50,000 are the limits typed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Key, Modifiers, RawInput};
use ledgerly_api::{Api, CreditPolicy};
use ledgerly_app::screens::credit_limits::CreditLimitsScreen;
use ledgerly_app::screens::msme_suppliers::{EntryForm, MsmeSuppliersScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, LedgerId, Outcome};
use ledgerly_model::EnterpriseClass;
use time::OffsetDateTime;

const PARTY: &str = "Shree Ganesh Traders";
const SUPPLIER: &str = "Kaveri Packaging Pvt Ltd";

fn sample() -> (tempfile::TempDir, egui::Context, AppCtx, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let other = Api::open(&path).unwrap();
    let app = AppCtx {
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (dir, egui::Context::default(), app, other)
}

fn draw(ctx: &egui::Context, screen: &mut dyn Screen, app: &mut AppCtx, input: RawInput) {
    ctx.run_ui(input, |ui| {
        let _action = screen.ui(ui, app);
    })
    .drop_without_applying_deltas();
}

/// Draws until `done` says so.
fn until<S: Screen>(
    ctx: &egui::Context,
    screen: &mut S,
    app: &mut AppCtx,
    done: impl Fn(&S) -> bool,
) {
    let start = Instant::now();
    loop {
        draw(ctx, screen, app, RawInput::default());
        if done(screen) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn press(key: Key, modifiers: Modifiers) -> RawInput {
    RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..RawInput::default()
    }
}

fn row(name: &str, limit: &str, check: bool) -> (String, String, bool) {
    (name.to_owned(), limit.to_owned(), check)
}

#[test]
fn a_limit_typed_while_a_save_runs_is_kept_and_saved_next() {
    let (_dir, ctx, mut app, mut other) = sample();
    let mut screen = CreditLimitsScreen::new();
    until(&ctx, &mut screen, &mut app, |s| !s.listed().is_empty());

    let held = app.api.as_ref().unwrap().hold();
    screen.set(PARTY, "1,00,000", false);
    screen.save();
    until(&ctx, &mut screen, &mut app, CreditLimitsScreen::is_busy);
    // The save holds 1,00,000 and the choice to ask first.
    screen.set(PARTY, "2,50,000", false);
    screen.choose(CreditPolicy::Refuse);
    drop(held);
    until(&ctx, &mut screen, &mut app, |s| !s.is_busy());

    assert_eq!(screen.notice(), Some("Credit limits saved."));
    assert!(screen.listed().contains(&row(PARTY, "2,50,000", false)));
    assert!(screen.is_changed(), "the later typing is still to be saved");
    let stored = |api: &mut Api| {
        api.catch_up().unwrap();
        let Outcome::Value(rows) = api.credit_terms().unwrap() else {
            panic!("the terms are read")
        };
        let row = rows.iter().find(|r| r.party == PARTY).unwrap();
        (
            row.terms.limit.map(ledgerly_core::Paise::get),
            api.credit_policy().unwrap(),
        )
    };
    assert_eq!(stored(&mut other), (Some(10_000_000), CreditPolicy::Warn));

    screen.save();
    until(&ctx, &mut screen, &mut app, |s| !s.is_changed());
    until(&ctx, &mut screen, &mut app, |s| !s.is_busy());
    assert_eq!(stored(&mut other), (Some(25_000_000), CreditPolicy::Refuse));
}

/// The MSME suppliers screen with the first entry of the supplier typed and its save running;
/// `later` is done before the save comes back.
fn saving(later: impl FnOnce(&egui::Context, &mut MsmeSuppliersScreen, &mut AppCtx)) -> Saved {
    let (dir, ctx, mut app, other) = sample();
    let Outcome::Value(books) = other.books().unwrap() else {
        panic!("no books")
    };
    let supplier = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == SUPPLIER)
        .unwrap()
        .id;
    let mut screen = MsmeSuppliersScreen::new();
    until(&ctx, &mut screen, &mut app, |s| !s.is_busy());
    draw(&ctx, &mut screen, &mut app, press(Key::C, Modifiers::ALT));
    *screen.form_mut().unwrap() = EntryForm {
        supplier: Some(supplier),
        from: "1-4-2026".to_owned(),
        class: Some(EnterpriseClass::Micro),
        agreed_days: "30".to_owned(),
        ..EntryForm::default()
    };
    let held = app.api.as_ref().unwrap().hold();
    draw(
        &ctx,
        &mut screen,
        &mut app,
        press(Key::A, Modifiers::COMMAND),
    );
    assert!(screen.is_busy());
    later(&ctx, &mut screen, &mut app);
    drop(held);
    until(&ctx, &mut screen, &mut app, |s| !s.is_busy());
    Saved {
        _dir: dir,
        ctx,
        app,
        other,
        screen,
        supplier,
    }
}

struct Saved {
    _dir: tempfile::TempDir,
    ctx: egui::Context,
    app: AppCtx,
    other: Api,
    screen: MsmeSuppliersScreen,
    supplier: LedgerId,
}

impl Saved {
    fn stored_days(&mut self) -> Vec<Option<u32>> {
        self.other.catch_up().unwrap();
        let stored = self.other.msme_suppliers().unwrap();
        stored
            .get(&self.supplier)
            .unwrap()
            .facts()
            .iter()
            .map(|f| f.agreed_days)
            .collect()
    }
}

#[test]
fn an_msme_entry_typed_in_while_it_is_saved_stays_open_and_alters_that_entry() {
    let mut s = saving(|_, screen, _| {
        "45".clone_into(&mut screen.form_mut().unwrap().agreed_days);
    });
    assert_eq!(s.stored_days(), [Some(30)]);
    let form = s.screen.form().unwrap();
    assert_eq!(form.agreed_days, "45");

    draw(
        &s.ctx,
        &mut s.screen,
        &mut s.app,
        press(Key::A, Modifiers::COMMAND),
    );
    until(&s.ctx, &mut s.screen, &mut s.app, |s| !s.is_busy());
    assert_eq!(s.screen.form(), None, "{:?}", s.screen.form_error());
    // The same entry, altered: not a second one of the same day.
    assert_eq!(s.stored_days(), [Some(45)]);
}

#[test]
fn a_form_opened_while_another_entry_is_saved_is_not_closed_by_it() {
    let mut s = saving(|ctx, screen, app| {
        // The first Esc closes the list the keyboard may be on.
        for _ in 0..2 {
            draw(ctx, screen, app, press(Key::Escape, Modifiers::NONE));
            draw(ctx, screen, app, RawInput::default());
        }
        assert_eq!(screen.form(), None);
        draw(ctx, screen, app, press(Key::C, Modifiers::ALT));
        "90".clone_into(&mut screen.form_mut().unwrap().agreed_days);
    });
    assert_eq!(s.stored_days(), [Some(30)]);
    assert_eq!(s.screen.form().unwrap().agreed_days, "90");
}
