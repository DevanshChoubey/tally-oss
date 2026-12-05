//! Round s30: a company open on two computers, as the screens show it.
//!
//! Provenance: `derived` from the mock (`SCREENS.lan`, `home.host-lost`, `journal.number-taken`,
//! `home.host-sign-in`) and from <https://help.tallysolutions.com/use-voucher-numbering-methods/>
//! (read 2026-12-05).
//! A remote user signs in before the company opens ("Enter your Tally.NET ID and Password to login
//! for remote access", <https://help.tallysolutions.com/tally-prime/connected-services/remote-access-tally/>,
//! read 2026-12-05); mock states `lan.join-sign-in` and `lan.join-sign-in-wrong`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::float_arithmetic,
    reason = "test code: rule B2 lets tests unwrap and panic; the frames have a clock"
)]

use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_api::password::Password;
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::lan::{JoinScreen, Shared, share_on};
use ledgerly_app::screens::voucher_entry::UNASSIGNED_VOUCHER_ID;
use ledgerly_app::shell::Shell;
use ledgerly_app::shell::submit::{CommandReply, send_shown_voucher, settle};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Outcome};
use ledgerly_model::{BaseVoucherKind, Voucher};
use time::OffsetDateTime;

/// The sample company, open on the computer that keeps it and shared on this one's loopback.
fn kept(dir: &tempfile::TempDir) -> (ApiWorker, Shared) {
    kept_with(dir, |_| {})
}

/// As [`kept`], with `then` done on the company before it is shared.
fn kept_with(dir: &tempfile::TempDir, then: impl FnOnce(&mut Api)) -> (ApiWorker, Shared) {
    let path = dir.path().join("kept.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    drop(ledgerly_sample::create(&path, clock).unwrap());
    let mut api = Api::open(&path).unwrap();
    then(&mut api);
    let worker = ApiWorker::spawn(api).unwrap();
    let own = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let listener = TcpListener::bind((own, 0)).unwrap();
    let shared = share_on(&worker, listener, own).unwrap();
    (worker, shared)
}

fn frame(ctx: &egui::Context, shell: &mut Shell, time: f64, key: Option<Key>) {
    let events = key.map(|key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        time: Some(time),
        events: events.into_iter().collect(),
        ..RawInput::default()
    };
    ctx.run_ui(input, |ui| shell.show(ui))
        .drop_without_applying_deltas();
}

/// Draws until `done`, a second of the screen's time each frame.
fn until(ctx: &egui::Context, shell: &mut Shell, what: &str, done: impl Fn(&mut Shell) -> bool) {
    let start = Instant::now();
    let mut time = ctx.input(|i| i.time);
    while !done(shell) {
        time += 1.0;
        frame(ctx, shell, time, None);
        assert!(start.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A shell on another computer, with the shared company open.
fn joined(shared: &Shared) -> (egui::Context, Shell) {
    let ctx = egui::Context::default();
    let mut shell = Shell::new(Box::new(JoinScreen::typed(
        &shared.address,
        &shared.code,
        None,
    )));
    frame(&ctx, &mut shell, 0.0, None);
    frame(&ctx, &mut shell, 0.1, Some(Key::Enter));
    until(&ctx, &mut shell, "the shared company opens", |s| {
        s.app_ctx_mut().books.is_some()
    });
    (ctx, shell)
}

/// A new voucher like the newest journal.
fn journal(api: &Api) -> Voucher {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("the books are read");
    };
    let mut v = books
        .vouchers
        .values()
        .rfind(|v| books.masters.voucher_types[&v.type_id].base == BaseVoucherKind::Journal)
        .unwrap()
        .clone();
    v.id = UNASSIGNED_VOUCHER_ID;
    v.number = None;
    v
}

fn save(worker: &ApiWorker, v: Voucher, shown: Option<String>) -> CommandReply {
    let mut ticket = send_shown_voucher(worker, Vec::<Command>::new(), v, shown);
    let start = Instant::now();
    loop {
        if let Some(reply) = settle(&mut ticket) {
            return reply;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no answer");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn another_computer_sees_what_is_saved_and_says_when_the_keeper_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let (keeper, shared) = kept(&dir);
    let (ctx, mut shell) = joined(&shared);
    let address = shared.address.clone();
    let app = shell.app_ctx_mut();
    assert_eq!(app.joined.as_ref().unwrap().address, address);
    assert_eq!(app.company_file, None);

    let voucher = keeper.door().run(|api| journal(api)).unwrap();
    let CommandReply::Booked(saved) = save(&keeper, voucher, None) else {
        panic!("saved");
    };
    let id = saved.posted.unwrap().id;
    until(&ctx, &mut shell, "the saved voucher shows", |s| {
        let books = s.app_ctx_mut().books.as_ref();
        books.is_some_and(|b| b.vouchers.contains_key(&id))
    });

    drop(shared);
    until(&ctx, &mut shell, "the lost keeper is said", |s| {
        s.app_ctx_mut().joined.as_ref().unwrap().lost.is_some()
    });
}

/// Security control switched on where the company is kept: nothing more comes over until a user
/// signs in, and every screen says so (mock `home.host-sign-in`) instead of counting it as an
/// answer.
#[test]
fn another_computer_is_told_to_sign_in_when_the_keeper_switches_security_on() {
    let dir = tempfile::tempdir().unwrap();
    let (keeper, shared) = kept(&dir);
    let (ctx, mut shell) = joined(&shared);
    let right = Password::new("godavari-1");
    keeper
        .door()
        .run(move |api| api.enable_security("Ravi", &right))
        .unwrap()
        .unwrap();
    until(&ctx, &mut shell, "the sign-in is asked for", |s| {
        let joined = s.app_ctx_mut().joined.as_ref().unwrap();
        joined.sign_in.is_some() && joined.lost.is_none()
    });
}

#[test]
fn the_second_to_save_a_number_is_told_the_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let (keeper, shared) = kept(&dir);
    let (_ctx, mut shell) = joined(&shared);
    let (voucher, shown) = keeper
        .door()
        .run(|api| {
            let v = journal(api);
            let next = api.next_voucher_number(v.type_id, v.date).unwrap();
            let Outcome::Value(Some(next)) = next else {
                panic!("journals are numbered by themselves");
            };
            (v, next)
        })
        .unwrap();
    let mine = save(&keeper, voucher.clone(), Some(shown.clone()));
    assert!(matches!(mine, CommandReply::Booked(_)), "{mine:?}");

    let copy = shell.app_ctx_mut().api.as_ref().unwrap();
    let CommandReply::Failed(why) = save(copy, voucher.clone(), Some(shown.clone())) else {
        panic!("the number was taken");
    };
    let given: u32 = shown
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .parse()
        .unwrap();
    assert!(why.contains(&shown), "{why}");
    assert!(why.contains(&(given + 1).to_string()), "{why}");
    // With the new number on screen it saves.
    let reply = save(copy, voucher, None);
    assert!(matches!(reply, CommandReply::Booked(_)), "{reply:?}");
}

/// Draws `screen` alone, with `events`, and gives the keys its bar shows.
fn draw(
    ctx: &egui::Context,
    screen: &mut JoinScreen,
    app: &mut AppCtx,
    time: f64,
    events: Vec<Event>,
) -> Vec<String> {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        time: Some(time),
        focused: true,
        events,
        ..RawInput::default()
    };
    ctx.run_ui(input, |ui| {
        let _stays = screen.ui(ui, app);
    })
    .drop_without_applying_deltas();
    let tr = ledgerly_app::i18n::current();
    screen.keys(&tr).into_iter().map(|k| k.label).collect()
}

fn enter() -> Event {
    Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Draws until the key bar offers `label`, or the company is open when `label` is empty.
fn until_offers(
    ctx: &egui::Context,
    screen: &mut JoinScreen,
    app: &mut AppCtx,
    time: &mut f64,
    label: &str,
) {
    let start = Instant::now();
    loop {
        *time += 1.0;
        let keys = draw(ctx, screen, app, *time, Vec::new());
        let done = if label.is_empty() {
            app.api.is_some()
        } else {
            keys.iter().any(|k| k == label)
        };
        if done {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "never: {label} ({keys:?})"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_secured_company_asks_for_a_sign_in_before_it_opens() {
    let dir = tempfile::tempdir().unwrap();
    let right = Password::new("godavari-1");
    let (_keeper, shared) = kept_with(&dir, |api| {
        api.enable_security("Ravi", &right).unwrap();
    });
    let ctx = egui::Context::default();
    let mut app = AppCtx::default();
    let mut screen = JoinScreen::typed(&shared.address, &shared.code, None);
    let mut time = 0.0;
    draw(&ctx, &mut screen, &mut app, time, Vec::new());
    time += 0.1;
    let keys = draw(&ctx, &mut screen, &mut app, time, vec![enter()]);
    assert!(keys.iter().any(|k| k == "Open"), "{keys:?}");
    until_offers(&ctx, &mut screen, &mut app, &mut time, "Sign in");
    assert!(app.api.is_none(), "nothing is open before the sign-in");

    // A wrong password: still asked, and nothing opens.
    time += 0.1;
    draw(
        &ctx,
        &mut screen,
        &mut app,
        time,
        vec![Event::Text("Ravi".to_owned())],
    );
    time += 0.1;
    draw(&ctx, &mut screen, &mut app, time, vec![enter()]);
    time += 0.1;
    draw(
        &ctx,
        &mut screen,
        &mut app,
        time,
        vec![Event::Text("wrong".to_owned())],
    );
    time += 0.1;
    draw(&ctx, &mut screen, &mut app, time, vec![enter()]);
    for _ in 0..200 {
        time += 1.0;
        draw(&ctx, &mut screen, &mut app, time, Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.api.is_none(), "a wrong password opens nothing");
    let keys = draw(&ctx, &mut screen, &mut app, time, Vec::new());
    assert!(keys.iter().any(|k| k == "Sign in"), "{keys:?}");

    // The password is asked again; the right one opens the company signed in.
    time += 0.1;
    draw(
        &ctx,
        &mut screen,
        &mut app,
        time,
        vec![Event::Text("godavari-1".to_owned())],
    );
    time += 0.1;
    draw(&ctx, &mut screen, &mut app, time, vec![enter()]);
    until_offers(&ctx, &mut screen, &mut app, &mut time, "");
    let user = app
        .api
        .as_ref()
        .unwrap()
        .door()
        .run(|api| api.signed_in())
        .unwrap();
    assert_eq!(user.map(|u| u.name), Some("Ravi".to_owned()));
}
