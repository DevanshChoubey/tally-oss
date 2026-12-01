//! Round s29, UX review F-02: Tab never falls out of the screen into the chrome.
//!
//! The review found Tab going from a voucher's field to the top bar, where Enter then opened the
//! Keyboard map mid-entry. The shell's rule (the review's recommendation): Tab and Shift+Tab move
//! between the screen's fields only; the top bar, sidebar and key bar are reached with the mouse
//! or their own keys.
//!
//! Provenance: behaviour, `derived` from that rule. The chrome's place is the shell's layout:
//! the top bar is 48 points tall (`shell::TOP_BAR_HEIGHT`) and the sidebar 208 points wide
//! (`shell::sidebar::WIDTH`), so a field of the screen lies right of x = 208 and below y = 48.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_app::screens::setup::SetupScreen;
use ledgerly_app::shell::Shell;
use ledgerly_core::Clock;
use time::OffsetDateTime;

fn frame(ctx: &egui::Context, shell: &mut Shell, events: Vec<Event>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    out.drop_without_applying_deltas();
}

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Where the widget with the keyboard is, if one has it.
fn focused_rect(ctx: &egui::Context) -> Option<Rect> {
    let id = ctx.memory(egui::Memory::focused)?;
    ctx.read_response(id).map(|r| r.rect)
}

fn in_chrome(r: Rect) -> bool {
    r.top() < 48.0 || r.left() < 208.0
}

#[test]
fn tab_and_shift_tab_never_reach_the_top_bar_or_the_sidebar() {
    let ctx = egui::Context::default();
    let mut shell = Shell::new(Box::new(SetupScreen::with_clock(Clock::Fixed(
        OffsetDateTime::UNIX_EPOCH,
    ))));
    frame(&ctx, &mut shell, Vec::new());
    // Enter on the welcome step opens the company step, whose Company name takes the keyboard.
    frame(&ctx, &mut shell, vec![key(Key::Enter, Modifiers::NONE)]);
    for _ in 0..3 {
        frame(&ctx, &mut shell, Vec::new());
    }
    let start = focused_rect(&ctx).expect("Company name has the keyboard");
    assert!(!in_chrome(start), "{start:?}");
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        for n in 0..30 {
            frame(&ctx, &mut shell, vec![key(Key::Tab, modifiers)]);
            frame(&ctx, &mut shell, Vec::new());
            if let Some(r) = focused_rect(&ctx) {
                assert!(
                    !in_chrome(r),
                    "Tab {n} ({modifiers:?}) reached the chrome at {r:?}"
                );
            }
        }
    }
}
