//! Round s30, UX review F-23 and F-07: a chord typed straight after text waits for that text.
//!
//! The release-build check (2026-12-05) sent "Rent", Enter and Ctrl+K with no gap. The shell takes
//! its chords before the screen sees the frame's keys, so the palette opened first and the rest of
//! the typing was lost.
//!
//! Provenance: `derived` from DESIGN.md section 4: no keystroke is dropped, and keys act in the
//! order they were pressed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::accesskit::{Node, TreeUpdate};
use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_core::Clock;
use time::OffsetDateTime;

fn press(key: Key, modifiers: Modifiers) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]
}

fn frame(ctx: &egui::Context, shell: &mut Shell, events: Vec<Event>) -> TreeUpdate {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events,
        ..RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui| shell.show(ui));
    let tree = out.platform_output.accesskit_update.take().unwrap();
    out.drop_without_applying_deltas();
    tree
}

/// `events` in one frame, then three quiet ones; the last frame's tree.
fn step(ctx: &egui::Context, shell: &mut Shell, events: Vec<Event>) -> TreeUpdate {
    frame(ctx, shell, events);
    frame(ctx, shell, Vec::new());
    frame(ctx, shell, Vec::new());
    frame(ctx, shell, Vec::new())
}

/// The field with the keyboard: its name and what it holds.
fn focused(tree: &TreeUpdate) -> (String, String) {
    tree.nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .map_or_default(|(_, n): &(_, Node)| {
            (
                n.label().unwrap_or_default().to_owned(),
                n.value().unwrap_or_default().to_owned(),
            )
        })
}

/// Whether the tree shows `text`, as a label or a value.
fn shows(tree: &TreeUpdate, text: &str) -> bool {
    tree.nodes
        .iter()
        .any(|(_, n)| n.label() == Some(text) || n.value() == Some(text))
}

fn until(
    ctx: &egui::Context,
    shell: &mut Shell,
    what: &str,
    done: impl Fn(&mut Shell, &TreeUpdate) -> bool,
) -> TreeUpdate {
    let start = Instant::now();
    loop {
        let tree = frame(ctx, shell, Vec::new());
        if done(shell, &tree) {
            return tree;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "did not happen within 20 seconds: {what}; keyboard on {:?}, notice {:?}",
            focused(&tree),
            shell.notice()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A shell with the sample company open on its Home.
fn open(stem: &str) -> (egui::Context, Shell) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s30_typed_ahead");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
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
    (ctx, shell)
}

/// Every key of one burst, in a single frame.
fn burst(parts: &[&[Event]]) -> Vec<Event> {
    parts.concat()
}

#[test]
fn a_ledger_typed_just_before_ctrl_k_is_picked_and_the_palette_gets_only_its_own_text() {
    let (ctx, mut shell) = open("burst");
    step(&ctx, &mut shell, press(Key::F7, Modifiers::NONE));
    let keys = burst(&[
        &[Event::Text("Ren".to_owned()), Event::Text("t".to_owned())],
        &press(Key::Enter, Modifiers::NONE),
        &press(Key::K, Modifiers::COMMAND),
        &[Event::Text("trial".to_owned())],
    ]);
    frame(&ctx, &mut shell, keys);
    for _ in 0..4 {
        frame(&ctx, &mut shell, Vec::new());
    }
    assert!(shell.palette().is_open());
    assert_eq!(shell.palette().query(), "trial");
    let tree = step(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE));
    assert_eq!(
        focused(&tree),
        ("Amount".to_owned(), String::new()),
        "Enter picked the ledger and moved on"
    );
    assert!(shows(&tree, "Rent"));
}

#[test]
fn the_palette_covers_an_open_list_of_ledgers() {
    // F-07: the list was drawn over the palette's dimmed background, and could be clicked there.
    let (ctx, mut shell) = open("list");
    step(&ctx, &mut shell, press(Key::F7, Modifiers::NONE));
    step(&ctx, &mut shell, vec![Event::Text("Sh".to_owned())]);
    let list = ctx.memory(|m| m.layer_ids().last()).unwrap();
    assert_eq!(list.order, egui::Order::Foreground, "the list is open");
    step(&ctx, &mut shell, press(Key::K, Modifiers::COMMAND));
    let order: Vec<_> = ctx.memory(|m| m.layer_ids().map(|l| l.id).collect());
    let at = |id: egui::Id| order.iter().position(|x| *x == id).unwrap();
    let scrim = at(egui::Id::unique("ledgerly-palette-scrim"));
    assert!(
        at(list.id) < scrim,
        "the list is under the dimmed background"
    );
    assert!(scrim < at(egui::Id::unique("ledgerly-palette")));
}

#[test]
fn text_and_enter_in_one_frame_stay_in_the_order_they_were_typed() {
    // Found in the release build on 2026-12-05: "Pune" and Enter in the setup's City field left
    // "Pu" there and put "ne" in the GSTIN field.
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut shell = Shell::cold_start_with_recent(None);
    step(&ctx, &mut shell, Vec::new());
    let tree = step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    assert_eq!(focused(&tree).0, "Company name");
    let keys = burst(&[
        &[Event::Text("Kave".to_owned()), Event::Text("ri".to_owned())],
        &press(Key::Enter, Modifiers::NONE),
        &[Event::Text("Part".to_owned())],
        &press(Key::Enter, Modifiers::NONE),
        &[Event::Text("Pune".to_owned())],
        &press(Key::Enter, Modifiers::NONE),
        &[Event::Text("27".to_owned())],
    ]);
    frame(&ctx, &mut shell, keys);
    let mut tree = frame(&ctx, &mut shell, Vec::new());
    for _ in 0..12 {
        tree = frame(&ctx, &mut shell, Vec::new());
    }
    let held = |label: &str| {
        tree.nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label) && n.value().is_some())
            .map(|(_, n)| n.value().unwrap_or_default().to_owned())
    };
    assert_eq!(held("Company name").as_deref(), Some("Kaveri"));
    assert_eq!(held("City").as_deref(), Some("Pune"));
    assert_eq!(held("GSTIN").as_deref(), Some("27"));
}
