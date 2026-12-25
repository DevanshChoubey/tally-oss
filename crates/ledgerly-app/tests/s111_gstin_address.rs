//! Round s111: the address of a further GSTIN is entered on the GSTINs screen, and a GSTIN added by
//! mistake is removed from the keyboard.
//!
//! provenance: derived. CGST Rules, rule 46(a): an invoice shows the supplier's address
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-25), and
//! each registration is a distinct person (CGST Act s.25(4)). What is typed is what is kept. The
//! further GSTIN is of the sample company's PAN in another State.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Context, Event, Key, Modifiers, RawInput};
use ledgerly_app::screens::setup::details::CompanyDetailsScreen;
use ledgerly_app::screens::setup::registrations::GstRegistrationsScreen;
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, gstin_check_character};
use ledgerly_model::GstRegistration;
use time::OffsetDateTime;

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn frame(ctx: &Context, s: &mut dyn Screen, app: &mut AppCtx, events: Vec<Event>) {
    let input = RawInput {
        events,
        ..RawInput::default()
    };
    ctx.run_ui(input, |ui| {
        let _stay: ScreenAction = s.ui(ui, app);
    })
    .drop_without_applying_deltas();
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
            Poll::Taken | Poll::Lost => panic!("the worker stopped"),
        }
    }
}

/// Draws frames and reads the books again until the company's registrations are as `done` asks.
fn until(
    ctx: &Context,
    s: &mut GstRegistrationsScreen,
    app: &mut AppCtx,
    done: impl Fn(&[GstRegistration]) -> bool,
) {
    let start = Instant::now();
    while !done(&app.books.as_ref().unwrap().company.registrations) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}",
            s.notice()
        );
        std::thread::sleep(Duration::from_millis(5));
        reload(app);
        frame(ctx, s, app, Vec::new());
    }
    // The answers still under way are taken, so that the next action is not held back.
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(5));
        frame(ctx, s, app, Vec::new());
    }
}

/// The lines and PIN code kept with the further GSTIN.
fn kept(all: &[GstRegistration]) -> Option<(Vec<String>, Option<String>)> {
    let address = all.get(1)?.address.as_ref()?;
    Some((address.lines.clone(), address.pincode.clone()))
}

#[test]
fn a_gstin_is_added_with_its_address_which_is_then_changed_and_the_gstin_removed_by_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("address.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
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
    // The details stay open under the screen, filled before the changes.
    let mut details = CompanyDetailsScreen::default();
    frame(&Context::default(), &mut details, &mut app, Vec::new());

    let ctx = Context::default();
    let mut s = GstRegistrationsScreen::default();
    until(&ctx, &mut s, &mut app, |all| all.len() == 1);
    let new = s.new_mut();
    new.gstin.clone_from(&other);
    "1 Apr 2026".clone_into(&mut new.from);
    "5 Dock Road\nHarbour Town\n".clone_into(&mut new.address.lines);
    "400069".clone_into(&mut new.address.pincode);
    s.add(&app);
    let lines = |a: &str| vec![a.to_owned(), "Harbour Town".to_owned()];
    let first = Some((lines("5 Dock Road"), Some("400069".to_owned())));
    until(&ctx, &mut s, &mut app, |all| kept(all) == first);

    // The card holds the only further GSTIN and its address without asking; Alt+S saves a change.
    assert_eq!(s.further_mut().text.pincode, "400069");
    "9 Fort Road\nHarbour Town".clone_into(&mut s.further_mut().text.lines);
    let save = vec![press(Key::S, Modifiers::ALT)];
    frame(&ctx, &mut s, &mut app, save);
    let second = Some((lines("9 Fort Road"), Some("400069".to_owned())));
    until(&ctx, &mut s, &mut app, |all| kept(all) == second);

    // Saving the details filled before keeps the address.
    "Another Name".clone_into(details.name_mut().unwrap());
    frame(&Context::default(), &mut details, &mut app, Vec::new());
    details.save(&app);
    let start = Instant::now();
    while details.notice().is_none() {
        assert!(start.elapsed() < Duration::from_secs(30), "never saved");
        std::thread::sleep(Duration::from_millis(5));
        frame(&Context::default(), &mut details, &mut app, Vec::new());
    }
    reload(&mut app);
    let company = &app.books.as_ref().unwrap().company;
    assert_eq!(company.name, "Another Name", "{:?}", details.notice());
    assert_eq!(kept(&company.registrations), second);

    // Alt+D asks, and Y removes it.
    let remove = vec![press(Key::D, Modifiers::ALT)];
    frame(&ctx, &mut s, &mut app, remove);
    assert_eq!(
        s.removing().map(ledgerly_core::Gstin::as_str),
        Some(&*other)
    );
    frame(&ctx, &mut s, &mut app, vec![press(Key::Y, Modifiers::NONE)]);
    until(&ctx, &mut s, &mut app, |all| all.len() == 1);
}
