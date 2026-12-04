//! Round s30, UX review F-13: Tab starts in the screen's content, and one key moves between the
//! regions of the window.
//!
//! Provenance: `derived` from the finding: the content comes first, then the sidebar, then the top
//! bar, each left to right. The review proposes Ctrl+F6 for the region key; that is Rejection In
//! in the product (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read
//! 2026-12-05), so it is Ctrl+Shift+F6.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, vec2};
use ledgerly_app::screens::setup::SetupScreen;
use ledgerly_app::shell::Shell;

/// The parts of the window (`shell::TOP_BAR_HEIGHT` is 48, `shell::sidebar::WIDTH` 208).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Region {
    TopBar,
    Sidebar,
    Content,
}

fn frame(ctx: &egui::Context, shell: &mut Shell, keys: &[(Key, Modifiers)]) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
        events: keys
            .iter()
            .map(|&(key, modifiers)| Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            })
            .collect(),
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    out.drop_without_applying_deltas();
}

fn focus(ctx: &egui::Context) -> Option<(Region, Rect)> {
    let id = ctx.memory(egui::Memory::focused)?;
    let rect = ctx.read_response(id)?.rect;
    let at = rect.center();
    let region = if at.y < 48.0 {
        Region::TopBar
    } else if at.x < 208.0 {
        Region::Sidebar
    } else {
        Region::Content
    };
    Some((region, rect))
}

fn region(ctx: &egui::Context) -> Option<Region> {
    focus(ctx).map(|(region, _)| region)
}

fn open() -> (egui::Context, Shell) {
    let ctx = egui::Context::default();
    let mut shell = Shell::new(Box::new(SetupScreen::default()));
    frame(&ctx, &mut shell, &[]);
    frame(&ctx, &mut shell, &[]);
    ctx.memory_mut(egui::Memory::stop_text_input);
    (ctx, shell)
}

const NEXT_REGION: (Key, Modifiers) = (
    Key::F6,
    Modifiers {
        alt: false,
        ctrl: true,
        shift: true,
        mac_cmd: false,
        command: true,
    },
);

#[test]
fn tab_starts_in_the_content() {
    let (ctx, mut shell) = open();
    frame(&ctx, &mut shell, &[(Key::Tab, Modifiers::NONE)]);
    frame(&ctx, &mut shell, &[]);
    assert_eq!(region(&ctx), Some(Region::Content));
}

#[test]
fn the_region_key_goes_to_the_sidebar_the_top_bar_and_back() {
    let (ctx, mut shell) = open();
    frame(&ctx, &mut shell, &[(Key::Tab, Modifiers::NONE)]);
    frame(&ctx, &mut shell, &[]);
    let from = ctx.memory(egui::Memory::focused);
    let mut seen = Vec::new();
    for _ in 0..3 {
        frame(&ctx, &mut shell, &[NEXT_REGION]);
        frame(&ctx, &mut shell, &[]);
        seen.push(region(&ctx));
    }
    assert_eq!(
        seen,
        [
            Some(Region::Sidebar),
            Some(Region::TopBar),
            Some(Region::Content)
        ]
    );
    assert_eq!(
        ctx.memory(egui::Memory::focused),
        from,
        "back on the control it left"
    );
}

#[test]
fn the_top_bar_reads_left_to_right() {
    let (ctx, mut shell) = open();
    for _ in 0..2 {
        frame(&ctx, &mut shell, &[NEXT_REGION]);
        frame(&ctx, &mut shell, &[]);
    }
    let mut lefts = Vec::new();
    while let Some((Region::TopBar, rect)) = focus(&ctx) {
        lefts.push(rect.left());
        assert!(lefts.len() < 20, "Tab never leaves the top bar: {lefts:?}");
        frame(&ctx, &mut shell, &[(Key::Tab, Modifiers::NONE)]);
        frame(&ctx, &mut shell, &[]);
    }
    assert!(lefts.len() >= 4, "{lefts:?}");
    assert!(lefts.is_sorted(), "{lefts:?}");
}
