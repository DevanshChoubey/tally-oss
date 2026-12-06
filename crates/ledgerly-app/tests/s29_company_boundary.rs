//! Round s29, UX review F-01: navigation never crosses a company boundary.
//!
//! The review (`claude-tmp/ux-review/REPORT.md`, F-01) found that after opening or creating a
//! second company, Esc walked back through the first company's screens, so its Day book and Stock
//! summary showed under the second company's name. The shell now stamps every stack entry with
//! the company it was opened under and never draws an entry of another company: opening,
//! creating or switching a company leaves one tab whose root is the new company's Home.
//!
//! Provenance: behaviour, not figures. The expected trails are `derived` from the rule above
//! (the review's recommendation, which the s29 brief makes a shell-level guard). The keys are the
//! classic key map's: `D` opens the Day book from Home, Ctrl+T opens a tab, Esc goes back.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::Api;
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_core::{Clock, CompanyId, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::OffsetDateTime;
use time::macros::date;

fn company(name: &str) -> Company {
    Company {
        ineligible_itc_default: None,
        // Both files carry the same id on purpose: an id inside the file does not tell two
        // company files apart, so the guard must not rely on it.
        id: CompanyId(1),
        name: name.to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn file(name: &str) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s29_company_boundary");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    path
}

/// A company file named `name`, made by this build (so it opens with no upgrade).
fn company_file(stem: &str, name: &str) -> std::path::PathBuf {
    let path = file(stem);
    drop(
        Api::create_company(
            &path,
            &company(name),
            Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
        )
        .unwrap(),
    );
    path
}

fn press(key: Key, modifiers: Modifiers) -> RawInput {
    RawInput {
        events: vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..RawInput::default()
    }
}

fn frame(ctx: &egui::Context, shell: &mut Shell, input: RawInput) {
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    out.drop_without_applying_deltas();
}

fn frames_until(ctx: &egui::Context, shell: &mut Shell, done: impl Fn(&mut Shell) -> bool) {
    let start = Instant::now();
    loop {
        frame(ctx, shell, RawInput::default());
        if done(shell) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the condition did not hold within 10 seconds"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn titles(shell: &Shell) -> Vec<String> {
    shell
        .tabs()
        .active_stack()
        .map_or_default(|s| s.breadcrumbs(&ledgerly_app::i18n::Tr::default()))
}

fn books_named(shell: &mut Shell, name: &str) -> bool {
    shell
        .app_ctx_mut()
        .books
        .as_ref()
        .is_some_and(|b| b.company.name == name)
}

/// A welcome screen that opens `path` as soon as it is drawn.
fn opener(path: &std::path::Path) -> WelcomeScreen {
    let mut welcome = WelcomeScreen::with_clock(Clock::Fixed(OffsetDateTime::UNIX_EPOCH));
    welcome.set_open_path(path.to_string_lossy());
    welcome.start_open();
    welcome
}

/// A shell with the first company open on its Home, the Day book opened over it, and a second
/// tab open on the first company too.
fn first_company_with_history(ctx: &egui::Context, stem: &str) -> Shell {
    let first = company_file(stem, "First Traders");
    let mut shell = Shell::new(Box::new(opener(&first)));
    frames_until(ctx, &mut shell, |s| books_named(s, "First Traders"));
    frame(ctx, &mut shell, RawInput::default());
    frame(ctx, &mut shell, press(Key::D, Modifiers::NONE));
    assert_eq!(titles(&shell).len(), 2, "D opens the Day book over Home");
    frame(ctx, &mut shell, press(Key::T, Modifiers::COMMAND));
    assert_eq!(shell.tabs().len(), 2, "Ctrl+T opens a second tab");
    assert!(shell.tabs_mut().select(0));
    shell
}

#[test]
fn opening_a_second_company_leaves_only_its_home() {
    let ctx = egui::Context::default();
    let mut shell = first_company_with_history(&ctx, "first_a");
    // The switch opens the second company from a screen on top of the first company's stack.
    let second = company_file("second", "Second Traders");
    shell
        .tabs_mut()
        .active_stack_mut()
        .unwrap()
        .push(Box::new(opener(&second)));
    frames_until(&ctx, &mut shell, |s| books_named(s, "Second Traders"));
    frame(&ctx, &mut shell, RawInput::default());

    assert_eq!(
        shell.tabs().len(),
        1,
        "no tab of the first company stays open"
    );
    let trail = titles(&shell);
    assert_eq!(
        trail.len(),
        1,
        "the new company's Home is the root: {trail:?}"
    );

    // Esc on Home does nothing: it never walks back into the first company's Day book.
    for _ in 0..4 {
        frame(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE));
    }
    let trail = titles(&shell);
    assert_eq!(trail.len(), 1, "Esc never crosses the boundary: {trail:?}");
    assert!(books_named(&mut shell, "Second Traders"));
}

#[test]
fn a_screen_stamped_for_the_old_company_is_never_drawn_after_a_switch() {
    let ctx = egui::Context::default();
    let mut shell = first_company_with_history(&ctx, "first_b");
    let second = company_file("second_b", "Second Books");
    shell
        .tabs_mut()
        .active_stack_mut()
        .unwrap()
        .push(Box::new(opener(&second)));
    frames_until(&ctx, &mut shell, |s| books_named(s, "Second Books"));
    frame(&ctx, &mut shell, RawInput::default());
    // After the switch, D opens the new company's Day book on its Home and one Esc returns to
    // that Home, not to the first company's Day book underneath.
    frame(&ctx, &mut shell, press(Key::D, Modifiers::NONE));
    assert_eq!(titles(&shell).len(), 2, "{:?}", titles(&shell));
    frame(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE));
    frame(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE));
    assert_eq!(titles(&shell).len(), 1, "{:?}", titles(&shell));
}
