//! S110: the GSTINs of the company (mock `SCREENS['gst-registrations']`): another one is added in
//! the app, and the vouchers entered before are counted and recorded as one GSTIN's.
//!
//! Provenance: derived. CGST Act s.25(4): each registration is a distinct person
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21), so a voucher is
//! recorded only when the user says whose it is. The counts are read from the books before the
//! change, and checked again after it. The second GSTIN is of the sample company's PAN in another
//! State, with the check character worked out by the GSTIN rule.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::RawInput;
use ledgerly_api::Command;
use ledgerly_app::screens::setup::details::CompanyDetailsScreen;
use ledgerly_app::screens::setup::registrations::GstRegistrationsScreen;
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Gstin, Outcome, gstin_check_character};
use time::OffsetDateTime;

fn draw(s: &mut dyn Screen, app: &mut AppCtx) {
    let ctx = egui::Context::default();
    ctx.run_ui(RawInput::default(), |ui| {
        let _stay: ScreenAction = s.ui(ui, app);
    })
    .drop_without_applying_deltas();
}

/// Draws frames until `done`, at most 30 seconds.
fn until(
    s: &mut GstRegistrationsScreen,
    app: &mut AppCtx,
    done: impl Fn(&GstRegistrationsScreen) -> bool,
) {
    let start = Instant::now();
    draw(s, app);
    while !done(s) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}",
            s.notice()
        );
        std::thread::sleep(Duration::from_millis(5));
        draw(s, app);
    }
}

/// Reads the books again, as the shell does after a change.
fn reload(app: &mut AppCtx) {
    let worker = app.api.as_ref().unwrap();
    let mut ticket = worker.run(|api| api.books().unwrap().value().unwrap());
    let start = Instant::now();
    loop {
        match ticket.poll() {
            Poll::Ready(books) => {
                app.books = Some(books);
                return;
            }
            Poll::Pending => {
                assert!(start.elapsed() < Duration::from_secs(30), "no books");
                std::thread::sleep(Duration::from_millis(5));
            }
            Poll::Taken | Poll::Lost => {
                panic!("the worker stopped")
            }
        }
    }
}

/// How many vouchers record `gstin`.
fn recorded(app: &AppCtx, gstin: &Gstin) -> usize {
    let vouchers = &app.books.as_ref().unwrap().vouchers;
    let of = |v: &&ledgerly_model::Voucher| v.rare.gst_registration.as_ref() == Some(gstin);
    vouchers.values().filter(of).count()
}

/// Moves the lock back to the day the books begin, before the first voucher.
fn unlock(app: &mut AppCtx) {
    let begin = app.books.as_ref().unwrap().company.books_begin;
    let worker = app.api.as_ref().unwrap();
    let mut ticket = worker.run(move |api| {
        let moved = api.execute(Command::LockPeriod(begin)).unwrap();
        assert!(matches!(moved, Outcome::Value(_)), "{moved:?}");
    });
    let start = Instant::now();
    while !matches!(ticket.poll(), Poll::Ready(())) {
        assert!(start.elapsed() < Duration::from_secs(30), "not unlocked");
        std::thread::sleep(Duration::from_millis(5));
    }
    reload(app);
}

/// Takes the GSTIN `other` off after the question, and adds it again. `left` vouchers record none.
fn removed_and_added_again(
    s: &mut GstRegistrationsScreen,
    app: &mut AppCtx,
    other: &str,
    left: usize,
) {
    // Removing asks first: No leaves it, Yes takes it off. It is then added again for the rest.
    let added = Gstin::parse(other).unwrap();
    s.ask_removal(&added);
    assert_eq!(s.removing(), Some(&added));
    draw(s, app);
    s.answer_removal(app, false);
    assert_eq!(s.removing(), None);
    reload(app);
    let held = |app: &AppCtx| app.books.as_ref().unwrap().company.registrations.len();
    assert_eq!(held(app), 2);
    s.ask_removal(&added);
    s.answer_removal(app, true);
    until(s, app, |s| s.left() == Some(0));
    reload(app);
    assert_eq!(held(app), 1, "{:?}", s.notice());
    other.clone_into(&mut s.new_mut().gstin);
    "1 Apr 2026".clone_into(&mut s.new_mut().from);
    s.add(app);
    until(s, app, |s| s.left() == Some(left));
    reload(app);
    assert_eq!(held(app), 2);
}

#[test]
fn a_gstin_is_added_and_the_old_vouchers_are_counted_then_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gstins.ledgerly");
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    // The sample's books are locked to 31-10-2026; the lock is moved back so its vouchers can be
    // altered (a locked period refuses that).
    api.execute(ledgerly_api::Command::LockPeriod(time::macros::date!(
        2026 - 04 - 01
    )))
    .unwrap();
    let books = api.books().unwrap().value().unwrap();
    let own = books.company.registrations[0].gstin.clone();
    let state = if own.as_str().starts_with("29") {
        "27"
    } else {
        "29"
    };
    let first14 = format!("{state}{}", &own.as_str()[2..14]);
    let other = format!("{first14}{}", gstin_check_character(&first14).unwrap());
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };

    // The details stay open under this screen, filled before the GSTIN is added.
    let mut details = CompanyDetailsScreen::default();
    draw(&mut details, &mut app);

    let mut s = GstRegistrationsScreen::default();
    // One GSTIN: every voucher is its own, so nothing is left to record.
    until(&mut s, &mut app, |s| s.left() == Some(0));
    s.new_mut().gstin = other[..14].to_owned();
    s.new_mut().from = "1 Apr 2026".to_owned();
    s.add(&app);
    assert!(s.notice().is_some(), "a GSTIN of 14 characters is not one");
    s.new_mut().gstin.clone_from(&other);
    s.add(&app);
    until(&mut s, &mut app, |s| s.left().is_some_and(|left| left > 0));
    let left = s.left().unwrap();
    reload(&mut app);
    let company = &app.books.as_ref().unwrap().company;
    assert_eq!(company.registrations.len(), 2);
    assert_eq!(company.registrations[1].gstin.as_str(), other);

    removed_and_added_again(&mut s, &mut app, &other, left);

    // Nothing is recorded that was not counted for the dates typed.
    s.old_mut().from = "2017-07-01".to_owned();
    s.old_mut().to = "2099-12-31".to_owned();
    s.old_mut().gstin = Some(0);
    s.record(&app);
    assert_eq!(s.counted(), None);
    s.count(&app);
    until(&mut s, &mut app, |s| s.counted().is_some());
    assert_eq!(s.counted(), Some(left));
    s.old_mut().to = "2099-12-30".to_owned();
    assert_eq!(s.counted(), None, "the dates changed after the count");
    s.old_mut().to = "2099-12-31".to_owned();
    // The sample's books are locked up to 31 Oct 2026: nothing is recorded there until the lock
    // is moved, here back to the day the books begin.
    s.record(&app);
    until(&mut s, &mut app, |s| {
        s.notice()
            .is_some_and(|n| n.contains("locked up to 2026-10-31"))
    });
    reload(&mut app);
    assert_eq!(recorded(&app, &own), 0, "refused whole");
    unlock(&mut app);
    if s.counted().is_none() {
        s.count(&app);
        until(&mut s, &mut app, |s| s.counted().is_some());
        assert_eq!(s.counted(), Some(left));
    }
    s.record(&app);
    until(&mut s, &mut app, |s| s.left() == Some(0));
    reload(&mut app);
    assert_eq!(recorded(&app, &own), left);
    assert_eq!(recorded(&app, &Gstin::parse(&other).unwrap()), 0);

    // Saving the details filled before does not take the new GSTIN off.
    "Another Name".clone_into(details.name_mut().unwrap());
    draw(&mut details, &mut app);
    details.save(&app);
    let start = Instant::now();
    while details.notice().is_none() {
        assert!(start.elapsed() < Duration::from_secs(30), "never saved");
        std::thread::sleep(Duration::from_millis(5));
        draw(&mut details, &mut app);
    }
    reload(&mut app);
    let company = &app.books.as_ref().unwrap().company;
    assert_eq!(company.name, "Another Name", "{:?}", details.notice());
    assert_eq!(company.registrations.len(), 2);
}
