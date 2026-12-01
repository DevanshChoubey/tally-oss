//! Round s28 follow-up: the company chip while a company opens, and Reduce motion's polling.
//!
//! While the books of a company that was just opened are read, the chip names the company the
//! opener read from the file (never a name from an older list), or is a skeleton chip when no
//! name is known. It never says "No company open" while one is opening. With Reduce motion on,
//! a wait polls the worker every 250 ms instead of every frame.
//!
//! Provenance. The sample company's name and financial year are derived from its seed
//! (`ledgerly-sample/assets/godavari.toml`: `fy_start = "2026-04-01"`, so `FY 2026-27`, and
//! `ledgerly_sample::NAME`); the chip's form "Name FY 2026-27" and the words "No company open"
//! are the mock's top bar (`design/mock-v2/index.html`, `renderShell`). The skeleton chip's
//! name follows the mock's `aria-label` of the chip in `home.loading-unnamed`. The 250 ms is the
//! owner's choice for Reduce motion (round s28 follow-up). Nothing is copied from this crate's
//! output.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{Context, FullOutput, Pos2, RawInput, Rect, Vec2, ViewportId};
use ledgerly_api::Api;
use ledgerly_app::recent::RecentCompany;
use ledgerly_app::screens::start::StartScreen;
use ledgerly_app::shell::Shell;
use ledgerly_app::shell::topbar::company_chip;
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::ui::skeleton::{self, Motion};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::Clock;
use time::OffsetDateTime;

const SAMPLE_CHIP: &str = "Godavari Drip & Pump Works FY 2026-27";
const LOADING_NAME: &str = "Loading the company name";
const NO_COMPANY: &str = "No company open";

fn context() -> Context {
    let ctx = Context::default();
    ctx.enable_accesskit();
    theme::apply(&ctx, ThemeKind::Light);
    ctx
}

fn input(time: f64) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        time: Some(time),
        ..RawInput::default()
    }
}

fn sample_path(name: &str) -> std::path::PathBuf {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let _api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    path
}

fn sample(name: &str) -> Api {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn texts(out: &FullOutput) -> Vec<String> {
    fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
        // Only text and nested lists hold text.
        if let egui::Shape::Text(t) = shape {
            out.push(t.galley.text().to_owned());
        } else if let egui::Shape::Vec(inner) = shape {
            for s in inner {
                walk(s, out);
            }
        }
    }
    let mut found = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, &mut found);
    }
    found
}

fn progress_names(out: &FullOutput) -> Vec<String> {
    out.platform_output
        .accesskit_update
        .as_ref()
        .map_or_else(Vec::new, |u| {
            u.nodes
                .iter()
                .filter(|(_, n)| n.role() == Role::ProgressIndicator)
                .filter_map(|(_, n)| n.label().map(str::to_owned))
                .collect()
        })
}

fn repaint_delay(out: &FullOutput) -> Duration {
    out.viewport_output
        .get(&ViewportId::ROOT)
        .map_or(Duration::MAX, |v| v.repaint_delay)
}

/// A shell whose company was just handed over with no name known, its worker held so the books
/// never arrive while the hold lasts.
fn opening_shell(file: &str) -> (Shell, ledgerly_app::worker::Hold) {
    let mut shell = Shell::cold_start();
    let app = shell.app_ctx_mut();
    let opened = ledgerly_app::screens::gate::after_open(app, sample(file), None, None).unwrap();
    assert!(opened.is_none(), "the sample has no security control");
    let hold = app.api.as_ref().unwrap().hold();
    app.reset_to_home = true;
    (shell, hold)
}

#[test]
fn opening_from_the_start_list_names_the_company_from_its_file_before_the_books_arrive() {
    let path = sample_path("s28_chip_start.ledgerly");
    let dir = tempfile::tempdir().unwrap();
    // The list's name is older than the file's: the chip must name what the file says.
    let entries = vec![RecentCompany {
        path,
        name: "A name the list kept from before".to_owned(),
        detail: "Partnership firm · Maharashtra".to_owned(),
        financial_year: "2025-26".to_owned(),
        last_opened: "1 Apr 2026".to_owned(),
    }];
    let mut screen = StartScreen::new(dir.path().to_path_buf(), entries);
    let mut app = AppCtx::default();
    screen.open_selected();
    let ctx = context();
    let started = Instant::now();
    let mut time = 0.0;
    while app.api.is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the file never opened"
        );
        ctx.run_ui(input(time), |ui| {
            let _ = screen.ui(ui, &mut app);
        })
        .drop_without_applying_deltas();
        time += 0.05;
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(app.books.is_none(), "the books are read by the shell later");
    assert_eq!(company_chip(&app), SAMPLE_CHIP);
}

#[test]
fn an_open_with_no_name_known_draws_a_skeleton_chip_not_no_company() {
    let (mut shell, hold) = opening_shell("s28_chip_unnamed.ledgerly");
    assert_eq!(company_chip(shell.app_ctx_mut()), LOADING_NAME);
    let ctx = context();
    skeleton::set_motion(&ctx, Motion::Fixed(skeleton::SETTLED_PHASE));
    let mut last = None;
    for step in 0..4 {
        let out = ctx.run_ui(input(f64::from(step) * 0.1), |ui| shell.show(ui));
        last = Some((texts(&out), progress_names(&out)));
        out.drop_without_applying_deltas();
    }
    let (words, progress) = last.unwrap();
    assert!(
        !words.iter().any(|w| w == NO_COMPANY),
        "the chip said {NO_COMPANY:?} while a company was opening: {words:?}"
    );
    assert!(
        progress.iter().any(|p| p == LOADING_NAME),
        "no skeleton chip named {LOADING_NAME:?}: {progress:?}"
    );
    drop(hold);
}

#[test]
fn when_the_books_arrive_the_chip_names_them_and_nothing_of_the_open_is_kept() {
    let (mut shell, hold) = opening_shell("s28_chip_arrive.ledgerly");
    drop(hold);
    let ctx = context();
    let started = Instant::now();
    let mut time = 0.0;
    while shell.app_ctx_mut().books.is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the books never came"
        );
        ctx.run_ui(input(time), |ui| shell.show(ui))
            .drop_without_applying_deltas();
        time += 0.05;
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(shell.app_ctx_mut().opening, None);
    assert_eq!(company_chip(shell.app_ctx_mut()), SAMPLE_CHIP);
}

#[test]
fn with_reduce_motion_a_wait_polls_every_250_ms_and_without_it_every_frame() {
    let quarter = Duration::from_millis(250);
    for (motion, polls_each_frame) in [(Motion::Still, false), (Motion::Animated, true)] {
        let (mut shell, hold) = opening_shell("s28_chip_poll.ledgerly");
        let ctx = context();
        skeleton::set_motion(&ctx, motion);
        let mut delay = Duration::MAX;
        // The first frames settle fonts and layout, which ask for frames of their own.
        for step in 0..6 {
            let out = ctx.run_ui(input(f64::from(step) * 0.3), |ui| shell.show(ui));
            delay = repaint_delay(&out);
            out.drop_without_applying_deltas();
        }
        if polls_each_frame {
            assert_eq!(delay, Duration::ZERO, "{motion:?}");
        } else {
            assert!(
                delay > Duration::ZERO && delay <= quarter,
                "{motion:?}: the next frame was asked for after {delay:?}"
            );
        }
        drop(hold);
    }
}

// ---- the AI chip during a switch -------------------------------------------------------------
//
// provenance: the mock's AI chip words (index.html `TIER`: "AI cloud, your key") and the rule
// that a chip shows only what is known (shell::topbar module doc); the skeleton chip's name
// follows the mock's `aria-label` in `ai.home.loading-unnamed`.

const OLD_TIER_WORDS: &str = "AI cloud, your key";
const AI_LOADING_NAME: &str = "Loading the AI setting";

#[test]
fn a_switch_never_shows_the_old_companys_ai_tier_until_the_new_one_is_read() {
    ledgerly_app::release::set_ai_enabled(true);
    let mut shell = Shell::cold_start();
    // The company open before the switch keeps its AI with the user's cloud key.
    shell.app_ctx_mut().ai_tier = Some(ledgerly_app::AiTier::Cloud);
    let app = shell.app_ctx_mut();
    let opened =
        ledgerly_app::screens::gate::after_open(app, sample("s28_ai_switch.ledgerly"), None, None)
            .unwrap();
    assert!(opened.is_none(), "the sample has no security control");
    let hold = app.api.as_ref().unwrap().hold();
    app.reset_to_home = true;
    let ctx = context();
    skeleton::set_motion(&ctx, Motion::Fixed(skeleton::SETTLED_PHASE));
    let mut time = 0.0;
    for _ in 0..4 {
        let out = ctx.run_ui(input(time), |ui| shell.show(ui));
        let (words, progress) = (texts(&out), progress_names(&out));
        out.drop_without_applying_deltas();
        assert!(
            !words.iter().any(|w| w == OLD_TIER_WORDS),
            "the old company's tier was shown after the switch: {words:?}"
        );
        assert!(
            progress.iter().any(|p| p == AI_LOADING_NAME),
            "no skeleton AI chip named {AI_LOADING_NAME:?}: {progress:?}"
        );
        time += 0.1;
    }
    // Once the new company's tier is read, the skeleton goes.
    drop(hold);
    let started = Instant::now();
    loop {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the tier never came"
        );
        let out = ctx.run_ui(input(time), |ui| shell.show(ui));
        let progress = progress_names(&out);
        out.drop_without_applying_deltas();
        if shell.app_ctx_mut().books.is_some() && !progress.iter().any(|p| p == AI_LOADING_NAME) {
            break;
        }
        time += 0.05;
        std::thread::sleep(Duration::from_millis(20));
    }
}

// ---- the top bar and key bar while a company file opens (UX review F-28) ---------------------
//
// provenance: UX review finding F-28 (round s29): while a company opens, nothing of the previous
// screen or company stays in the top bar or key bar, and the key bar shows only the keys that
// work while opening. The key bar's name follows the mock's `start.opening` key bar
// (`design/mock-v2/index.html`, `SCREENS.start.keys`); the lock chip's words "Locked to" and the
// skeleton chips' names are the mock's (`renderShell`, `home.loading-unnamed`,
// `ai.home.loading-unnamed`).

const OPENING_KEY_BAR: &str = "Opening the company";
const OLD_COMPANY_NAME: &str = "Godavari Drip & Pump Works";

/// A screen that is opening a company file and would offer a key of its own if asked.
struct OpeningStub;

impl Screen for OpeningStub {
    fn title(&self, _tr: &ledgerly_app::i18n::Tr) -> String {
        "Start".to_owned()
    }
    fn keys(&self, _tr: &ledgerly_app::i18n::Tr) -> Vec<ledgerly_app::KeyHint> {
        vec![
            ledgerly_app::KeyHint::new("", "Start"),
            ledgerly_app::KeyHint::new("Ctrl+N", "Create"),
        ]
    }
    fn opening_company(&self) -> bool {
        true
    }
    fn ui(&mut self, _ui: &mut egui::Ui, _ctx: &mut AppCtx) -> ledgerly_app::ScreenAction {
        ledgerly_app::ScreenAction::Stay
    }
}

#[test]
fn the_start_list_says_it_is_opening_from_the_moment_an_open_starts() {
    let path = sample_path("s28_f28_start.ledgerly");
    let dir = tempfile::tempdir().unwrap();
    let entries = vec![RecentCompany {
        path,
        name: "Godavari".to_owned(),
        detail: String::new(),
        financial_year: "2026-27".to_owned(),
        last_opened: String::new(),
    }];
    let mut screen = StartScreen::new(dir.path().to_path_buf(), entries);
    assert!(!screen.opening_company());
    screen.open_selected();
    assert!(
        screen.opening_company(),
        "the open started but the screen did not say so"
    );
}

#[test]
fn while_a_company_file_opens_nothing_of_the_previous_company_or_screen_is_shown() {
    ledgerly_app::release::set_ai_enabled(true);
    // A company is open, with its books, a lock date and an AI tier.
    let (mut shell, hold) = opening_shell("s28_f28_old.ledgerly");
    drop(hold);
    let ctx = context();
    skeleton::set_motion(&ctx, Motion::Fixed(skeleton::SETTLED_PHASE));
    let started = Instant::now();
    let mut time = 0.0;
    while shell.app_ctx_mut().books.is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the books never came"
        );
        ctx.run_ui(input(time), |ui| shell.show(ui))
            .drop_without_applying_deltas();
        time += 0.05;
        std::thread::sleep(Duration::from_millis(20));
    }
    let app = shell.app_ctx_mut();
    app.lock_date =
        Some(ledgerly_core::Date::from_calendar_date(2026, time::Month::October, 31).unwrap());
    app.ai_tier = Some(ledgerly_app::AiTier::Cloud);
    // Another company file starts opening from a screen on top.
    shell
        .tabs_mut()
        .active_stack_mut()
        .unwrap()
        .push(Box::new(OpeningStub));
    for _ in 0..4 {
        let out = ctx.run_ui(input(time), |ui| shell.show(ui));
        let (words, progress) = (texts(&out), progress_names(&out));
        out.drop_without_applying_deltas();
        for old in [OLD_COMPANY_NAME, OLD_TIER_WORDS, "Create"] {
            assert!(
                !words.iter().any(|w| w.contains(old)),
                "{old:?} was shown while another company opened: {words:?}"
            );
        }
        assert!(
            !words.iter().any(|w| w.starts_with("Locked to")),
            "the old lock date was shown: {words:?}"
        );
        assert!(
            words.iter().any(|w| w == OPENING_KEY_BAR),
            "the key bar did not say {OPENING_KEY_BAR:?}: {words:?}"
        );
        for name in [LOADING_NAME, AI_LOADING_NAME] {
            assert!(
                progress.iter().any(|p| p == name),
                "no skeleton chip named {name:?}: {progress:?}"
            );
        }
        time += 0.1;
    }
}
