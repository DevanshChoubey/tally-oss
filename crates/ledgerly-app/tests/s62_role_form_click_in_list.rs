//! Round s62: each list of the TDS role form is a group named by its caption for screen readers,
//! so the capture harness can click "Yes" in the 2023-24 specified-person list although the
//! 2024-25, treaty and surcharge lists also have "Yes" (mock `tds.role-specified`,
//! design/mock-v2/index.html `SCREENS.tds`). The click chooses that list's answer and no other.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput};
use ledgerly_api::Api;
use ledgerly_app::screens::tds::{TdsFeed, TdsScreen};
use ledgerly_app::ui::capture::{FindError, NamedRect, collect_named, find_named, find_named_in};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Outcome};
use time::macros::{date, datetime};

/// The TDS sample, made on 21 Nov 2026 at 10:00 IST.
fn app(name: &str) -> AppCtx {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api: Api =
        ledgerly_sample::tds::create_tds(&path, Clock::Fixed(datetime!(2026-11-21 04:30 UTC)))
            .unwrap();
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
}

fn key(k: Key) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn click(pos: Pos2) -> Vec<Event> {
    let mut events = vec![Event::PointerMoved(pos)];
    for pressed in [true, false] {
        events.push(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    events
}

/// One context for every frame, so a click lands on the widgets the frame before drew. `events`
/// go in one frame once the screen is idle; frames then run until it is settled again. Returns
/// the named widgets of the last frame.
fn settle(
    ctx: &egui::Context,
    screen: &mut TdsScreen,
    app: &mut AppCtx,
    events: &[Event],
) -> Vec<NamedRect> {
    let mut named = Vec::new();
    let mut delivered = events.is_empty();
    // Two quiet frames at the end: the first lays out what the last answer changed.
    let mut quiet = 0;
    for _ in 0..2000 {
        let send = !delivered && !screen.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(1280.0, 2400.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = screen.ui(ui, app);
            named = collect_named(ui.ctx());
        });
        out.drop_without_applying_deltas();
        if send {
            delivered = true;
            continue;
        }
        if delivered && !screen.busy() {
            quiet += 1;
            if quiet >= 2 {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    named
}

const LIST_2023_24: &str = "Specified person in 2023-24 (s.206AB)";

#[test]
fn yes_in_the_2023_24_list_is_clicked_by_its_list_and_chooses_only_that_answer() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = app("s62_role_click_in_list.ledgerly");
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&ctx, &mut s, &mut app, &[]);
    settle(&ctx, &mut s, &mut app, &[key(Key::Num4)]);
    let TdsFeed::Ready(data) = s.feed() else {
        panic!("not ready")
    };
    let at = data
        .roles
        .iter()
        .position(|r| r.ledger == "Deccan Civil Contractors")
        .unwrap();
    let mut events = vec![key(Key::ArrowDown); at];
    events.push(key(Key::Enter));
    let named = settle(&ctx, &mut s, &mut app, &events);
    let pick = &s.role_form().unwrap().pick;
    assert_eq!((pick.non_filer, pick.non_filer_2023_24), (None, None));
    // "Yes" alone is several widgets: both specified-person lists, the treaty list and the
    // surcharge list have it.
    assert!(
        matches!(find_named(&named, "Yes"), Err(FindError::Ambiguous { count, .. }) if count >= 2),
        "{:?}",
        find_named(&named, "Yes")
    );
    let yes = find_named_in(&named, LIST_2023_24, "Yes").unwrap();
    settle(&ctx, &mut s, &mut app, &click(yes));
    let pick = &s.role_form().unwrap().pick;
    assert_eq!(pick.non_filer_2023_24, Some(true));
    assert_eq!(pick.non_filer, None);
    assert_eq!(pick.non_resident.treaty_claimed, None);
    assert_eq!(pick.non_resident.within_surcharge_threshold, None);
}
