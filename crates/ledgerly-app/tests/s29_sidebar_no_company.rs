//! Round s29, UX review F-35: before a company is open, the sidebar does not offer what needs one.
//!
//! The review found the full sidebar live with no company open: Day book and the reports could be
//! clicked, and the footer said "Saved on this computer" with nothing saved. The rule taken (the
//! mock's no-company and setup states, `design/mock-v2/index.html`, `bare`): rows that need a
//! company are drawn disabled with the hover text "Open a company first", the keyboard map, AI and
//! privacy and setup stay live, and the footer leaves out the saved line.
//!
//! Provenance: behaviour, `derived` from that rule.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Event, Pos2, RawInput, Rect, Vec2};
use ledgerly_app::screens::setup::SetupScreen;
use ledgerly_app::shell::Shell;
use ledgerly_core::Clock;
use time::OffsetDateTime;

fn texts(shape: &egui::Shape, out: &mut Vec<(String, Rect, egui::Color32)>) {
    match shape {
        egui::Shape::Text(t) => out.push((
            t.galley.text().to_owned(),
            Rect::from_min_size(t.pos, t.galley.size()),
            t.fallback_color,
        )),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        egui::Shape::Rect(_)
        | egui::Shape::Noop
        | egui::Shape::Circle(_)
        | egui::Shape::Ellipse(_)
        | egui::Shape::LineSegment { .. }
        | egui::Shape::Path(_)
        | egui::Shape::Band(_)
        | egui::Shape::Mesh(_)
        | egui::Shape::QuadraticBezier(_)
        | egui::Shape::CubicBezier(_)
        | egui::Shape::Callback(_) => {}
    }
}

fn frame(
    ctx: &egui::Context,
    shell: &mut Shell,
    events: Vec<Event>,
) -> Vec<(String, Rect, egui::Color32)> {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    let mut found = Vec::new();
    for c in &out.shapes {
        texts(&c.shape, &mut found);
    }
    out.drop_without_applying_deltas();
    found
}

fn click(at: Pos2) -> Vec<Event> {
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    vec![Event::PointerMoved(at), button(true), button(false)]
}

fn titles(shell: &Shell) -> Vec<String> {
    shell
        .tabs()
        .active_stack()
        .map_or_default(|s| s.breadcrumbs(&ledgerly_app::i18n::Tr::default()))
}

fn setup_shell(ctx: &egui::Context) -> (Shell, Vec<(String, Rect, egui::Color32)>) {
    let mut shell = Shell::new(Box::new(SetupScreen::with_clock(Clock::Fixed(
        OffsetDateTime::UNIX_EPOCH,
    ))));
    frame(ctx, &mut shell, Vec::new());
    let shown = frame(ctx, &mut shell, Vec::new());
    (shell, shown)
}

#[test]
fn with_no_company_the_footer_says_nothing_is_saved() {
    let ctx = egui::Context::default();
    let (_, shown) = setup_shell(&ctx);
    assert!(
        shown.iter().any(|(t, _, _)| t.starts_with("Ledgerly ")),
        "the footer was drawn: {shown:?}"
    );
    assert!(
        !shown.iter().any(|(t, _, _)| t == "Saved on this computer"),
        "{shown:?}"
    );
}

#[test]
fn with_no_company_a_day_book_click_opens_nothing() {
    let ctx = egui::Context::default();
    let (mut shell, shown) = setup_shell(&ctx);
    let before = titles(&shell);
    let (_, row, _) = shown
        .iter()
        .find(|(t, r, _)| t == "Day book" && r.left() < 208.0)
        .expect("the sidebar lists Day book");
    frame(&ctx, &mut shell, click(row.center()));
    frame(&ctx, &mut shell, Vec::new());
    assert_eq!(titles(&shell), before);
}

#[test]
fn with_no_company_day_book_is_drawn_disabled_and_ai_and_privacy_is_not() {
    // The disabled ink is `text-3` at 0.6 (the mock's `nav.side button:disabled{color:var(--text-3);
    // opacity:.6}`);
    // a live row keeps the row ink (`nav.side button{color:var(--text-2)}`). Light theme.
    let ctx = egui::Context::default();
    ledgerly_app::theme::apply(&ctx, ledgerly_app::theme::ThemeKind::Light);
    let (_, shown) = setup_shell(&ctx);
    let ink = |label: &str| {
        shown
            .iter()
            .find(|(t, r, _)| t == label && r.left() < 208.0)
            .map_or_else(|| panic!("the sidebar draws {label}"), |(_, _, c)| *c)
    };
    let t = ledgerly_app::theme::tokens(ledgerly_app::theme::ThemeKind::Light);
    let quiet = t.text_3.gamma_multiply(0.6);
    assert_eq!(ink("Day book"), quiet);
    assert_eq!(ink("Balance sheet"), quiet);
    assert_eq!(ink("AI and privacy"), t.text_2);
    assert_eq!(ink("Keyboard map"), t.text_2);
}
