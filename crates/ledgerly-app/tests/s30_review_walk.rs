//! Round s30: what the walk of the UX review in the running app corrected.
//!
//! Provenance: behaviour `derived` from the mock (design/mock-v2/index.html) unless a test says
//! otherwise.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::accesskit::{Toggled, TreeUpdate};
use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_app::i18n::Tr;
use ledgerly_app::screens::start::StartScreen;
use ledgerly_app::screens::tds::TdsScreen;
use ledgerly_app::screens::voucher_entry::is_foreign_amount;
use ledgerly_app::shell::{GatewayScreen, ScreenStack, Shell, WelcomeScreen, sidebar};
use ledgerly_app::{Screen, ScreenAction};
use ledgerly_core::Clock;
use time::OffsetDateTime;
use time::macros::date;

fn frame(ctx: &egui::Context, shell: &mut Shell, events: Vec<Event>) -> TreeUpdate {
    frame_at(ctx, shell, 800.0, events)
}

fn frame_at(ctx: &egui::Context, shell: &mut Shell, height: f32, events: Vec<Event>) -> TreeUpdate {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, height))),
        events,
        ..RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui| shell.show(ui));
    let tree = out.platform_output.accesskit_update.take().unwrap();
    out.drop_without_applying_deltas();
    tree
}

fn press(ctx: &egui::Context, shell: &mut Shell, key: Key, modifiers: Modifiers) {
    frame(
        ctx,
        shell,
        vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
    );
    frame(ctx, shell, Vec::new());
    frame(ctx, shell, Vec::new());
}

#[test]
fn esc_on_the_setup_opened_from_the_switch_goes_back_to_the_switch() {
    let dir = tempfile::tempdir().unwrap();
    let switch = StartScreen::new(dir.path().to_path_buf(), Vec::new()).for_switch(None);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut shell = Shell::new(Box::new(switch));
    let tr = Tr::default();
    frame(&ctx, &mut shell, Vec::new());
    let before = shell.tabs().titles(&tr);
    press(&ctx, &mut shell, Key::N, Modifiers::COMMAND);
    assert_ne!(shell.tabs().titles(&tr), before, "setup is open");
    press(&ctx, &mut shell, Key::Escape, Modifiers::NONE);
    assert_eq!(shell.tabs().titles(&tr), before);
}

#[test]
fn tds_is_marked_in_the_sidebar_while_it_is_open() {
    let tr = Tr::default();
    let screen = TdsScreen::new(date!(2026 - 11 - 21));
    assert_eq!(
        sidebar::selected_label(&screen.sidebar_title(&tr), &tr),
        Some("TDS")
    );
}

#[test]
fn a_word_is_not_an_amount_in_a_foreign_currency() {
    // The product writes one as a symbol and a figure, or with a rate after `@`.
    assert!(is_foreign_amount("$500"));
    assert!(is_foreign_amount("$500 @ 82"));
    assert!(!is_foreign_amount("abc"));
    assert!(!is_foreign_amount("500"));
}

#[test]
fn the_sidebar_scrolls_to_the_row_of_the_screen_that_is_open() {
    // A short window: the rows of the last group are under its edge until the list scrolls.
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut shell = Shell::new(Box::new(TdsScreen::new(date!(2026 - 11 - 21))));
    let mut tree = frame_at(&ctx, &mut shell, 420.0, Vec::new());
    // The list moves over a few frames.
    for _ in 0..60 {
        tree = frame_at(&ctx, &mut shell, 420.0, Vec::new());
    }
    let row = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("TDS") && n.toggled() == Some(Toggled::True))
        .and_then(|(_, n)| n.bounds());
    assert!(
        row.is_some_and(|r| r.y0 > 0.0 && r.y1 < 420.0),
        "the row is at {row:?}"
    );
}

/// A shell with the sample company open on its Home.
fn sample() -> (tempfile::TempDir, egui::Context, Shell) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    drop(ledgerly_sample::create(&path, clock).unwrap());
    let mut welcome = WelcomeScreen::with_clock(clock);
    welcome.set_open_path(path.to_string_lossy());
    welcome.start_open();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut shell = Shell::new(Box::new(welcome));
    until(&ctx, &mut shell, "the company opens", |s, _| {
        s.app_ctx_mut().books.is_some()
    });
    (dir, ctx, shell)
}

fn until(
    ctx: &egui::Context,
    shell: &mut Shell,
    what: &str,
    done: impl Fn(&mut Shell, &TreeUpdate) -> bool,
) {
    let start = Instant::now();
    loop {
        let tree = frame(ctx, shell, Vec::new());
        if done(shell, &tree) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "not in 20 s: {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Whether a label or value on screen holds `text`.
fn says(tree: &TreeUpdate, text: &str) -> bool {
    tree.nodes.iter().any(|(_, n)| {
        n.label().is_some_and(|l| l.contains(text)) || n.value().is_some_and(|v| v.contains(text))
    })
}

#[test]
fn a_blank_journal_says_nothing_of_debit_and_credit() {
    // Two empty sides are equal, but nothing has been entered that could agree.
    let (_dir, ctx, mut shell) = sample();
    press(&ctx, &mut shell, Key::F7, Modifiers::NONE);
    let tree = frame(&ctx, &mut shell, Vec::new());
    assert!(says(&tree, "Narration"), "the journal is open");
    assert!(!says(&tree, "Debit and credit agree."));
}

#[test]
fn home_opened_from_a_screen_on_top_of_home_is_not_a_second_home() {
    // The setup wizard opened from the company switch ends on the new company's Home.
    let mut stack = ScreenStack::new(Box::new(GatewayScreen::new()));
    stack.push(Box::new(TdsScreen::new(date!(2026 - 11 - 21))));
    stack.apply(ScreenAction::Replace(Box::new(GatewayScreen::new())));
    assert_eq!(stack.depth(), 1);
}

#[test]
fn an_open_day_book_shows_a_voucher_as_it_is_after_it_is_cancelled() {
    // "never a wrong number": the purchase keeps its number and has no amount once cancelled, but
    // the open day book went on showing 1,18,000.00.
    let (_dir, ctx, mut shell) = sample();
    press(&ctx, &mut shell, Key::D, Modifiers::NONE);
    until(&ctx, &mut shell, "the day book", |_, tree| {
        says(tree, "1,18,000.00")
    });
    press(&ctx, &mut shell, Key::J, Modifiers::NONE);
    press(&ctx, &mut shell, Key::X, Modifiers::ALT);
    until(&ctx, &mut shell, "the question", |_, tree| {
        says(tree, "Cancel the voucher")
    });
    press(&ctx, &mut shell, Key::Enter, Modifiers::NONE);
    until(&ctx, &mut shell, "the cancelled row", |_, tree| {
        says(tree, "PB/0144") && says(tree, "Typed, Cancelled") && !says(tree, "1,18,000.00, Rohan")
    });
}
