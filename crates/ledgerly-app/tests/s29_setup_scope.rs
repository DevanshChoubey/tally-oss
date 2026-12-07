//! UX review F-05 (round s29): setup shows only what release 1.0.0 ships.
//!
//! Release 1.0.0 has no keyboard presets (nothing stores one) and no AI assistant
//! (`ledgerly_app::release::AI_IN_THIS_RELEASE` is `false`, owner decision of 2026-11-26). The
//! review found setup showing a keyboard step whose choice was "not saved yet (PARITY-GAPS)", a
//! whole AI step for a feature that is not in the release, and an e-invoice row reading "The model
//! has no e-invoice switch". It asked for both steps to go (seven steps to five), the counter to
//! follow, and no internal identifiers or disabled switches.
//!
//! Provenance: derived from the review (`ux-review/REPORT.md`, F-05) and the mock after round s29
//! (`design/mock-v2/index.html`, `setupSteps()`: Start, Company, Features, Backup, Done while
//! `AI_IN_RELEASE` is false; the Features table lists Inventory, GST, Bank reconciliation,
//! Bill-wise tracking and Cost centres).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, vec2};
use ledgerly_app::i18n::Tr;
use ledgerly_app::release::set_ai_enabled;
use ledgerly_app::screens::setup::SetupScreen;
use ledgerly_app::screens::setup::form::{Step, feature_rows};
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, OffsetDateTime};

/// Words that belong to the build, never to the person setting up a company (copy guide,
/// review section 3).
const INTERNAL: [&str; 5] = [
    "PARITY-GAPS",
    "model",
    "not saved yet",
    "not built",
    "Not in this release",
];

fn enter() -> Event {
    Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Noop
            | Shape::Circle(_)
            | Shape::Ellipse(_)
            | Shape::LineSegment { .. }
            | Shape::Path(_)
            | Shape::Band(_)
            | Shape::Rect(_)
            | Shape::Mesh(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Callback(_) => {}
        }
    }
    let mut out = Vec::new();
    for ClippedShape { shape, .. } in shapes {
        walk(shape, &mut out);
    }
    out
}

struct Wizard {
    ctx: egui::Context,
    screen: SetupScreen,
    app: AppCtx,
}

impl Wizard {
    fn new() -> Self {
        let ctx = egui::Context::default();
        theme::apply(&ctx, ThemeKind::Light);
        Self {
            ctx,
            screen: SetupScreen::with_clock(Clock::Fixed(OffsetDateTime::UNIX_EPOCH)),
            app: AppCtx::default(),
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<String> {
        let input = RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024.0, 900.0))),
            ..RawInput::default()
        };
        let out = self.ctx.run_ui(input, |ui| {
            let _action = self.screen.ui(ui, &mut self.app);
        });
        let drawn = texts(&out.shapes);
        out.drop_without_applying_deltas();
        drawn
    }

    fn bar_name(&self) -> String {
        self.screen.key_bar_name(&Tr::default())
    }
}

#[test]
fn with_the_release_switch_off_setup_has_six_steps() {
    // Round s42: the Keyboard step is back between Features and Backup (mock `setupSteps()`),
    // now that a company keeps its preset.
    set_ai_enabled(false);
    let keys: Vec<&str> = Step::flow().into_iter().map(Step::key).collect();
    assert_eq!(
        keys,
        [
            "welcome", "company", "features", "keyboard", "backup", "done"
        ]
    );
    // derived: Back and Continue walk the same six, Features to Keyboard to Backup.
    assert_eq!(Step::Features.next(), Some(Step::Keyboard));
    assert_eq!(Step::Keyboard.next(), Some(Step::Backup));
    assert_eq!(Step::Backup.back(), Some(Step::Keyboard));
    assert_eq!(Step::Ai.position(), None, "the AI step is not in the flow");
}

#[test]
fn the_ai_step_comes_back_with_the_release_switch() {
    // release.rs: a later release turns the assistant on by changing one constant; the AI step
    // returns between Features and Backup, as the mock draws it with AI_IN_RELEASE.
    set_ai_enabled(true);
    let keys: Vec<&str> = Step::flow().into_iter().map(Step::key).collect();
    assert_eq!(
        keys,
        [
            "welcome", "company", "features", "keyboard", "ai", "backup", "done"
        ]
    );
}

#[test]
fn every_feature_row_is_a_working_switch_and_the_dead_rows_are_gone() {
    let labels: Vec<String> = feature_rows().into_iter().map(|r| r.label).collect();
    assert_eq!(
        labels,
        [
            "Inventory",
            "GST",
            "Bank reconciliation",
            "Bill-wise tracking",
            "Cost centres"
        ]
    );
}

fn tab() -> Event {
    Event::Key {
        key: Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// The capture harness's company script (`setup_shot` in `examples/ui_snapshots.rs`, also
/// `tests/s5_setup_look.rs`): Enter to Company, the name, the type, the city, a Tab to
/// the GSTIN (whose first two digits fill the state), then Tabs to the last field, the file.
fn company_script() -> Vec<Event> {
    let tab = tab();
    let mut events = vec![
        enter(),
        Event::Text("Godavari Drip & Pump Works".to_owned()),
    ];
    // Type starts empty; Enter chooses it and moves to City.
    events.push(tab.clone());
    events.push(Event::Text("Partnership".to_owned()));
    events.push(enter());
    events.push(Event::Text("Pune".to_owned()));
    events.push(tab.clone());
    events.push(Event::Text("27ZZZZZ0000Z1ZQ".to_owned()));
    // State, Registration type, GST filing, Books begin, then the Company file, the step's last
    // field: Enter there continues (round s29, UX review F-04; Tab wraps inside the form).
    events.extend(std::iter::repeat_n(tab, 5));
    events
}

#[test]
fn the_key_bar_counts_six_steps_and_no_step_shows_internal_words() {
    set_ai_enabled(false);
    let mut w = Wizard::new();
    let mut seen = w.frame(vec![]);
    seen.extend(w.frame(vec![]));
    assert_eq!(w.bar_name(), "Setup, step 1 of 6");
    for e in company_script() {
        seen.extend(w.frame(vec![e]));
    }
    seen.extend(w.frame(vec![]));
    assert_eq!(w.bar_name(), "Setup, step 2 of 6");
    w.frame(vec![enter()]);
    w.frame(vec![]);
    let features = w.frame(vec![]);
    assert_eq!(w.bar_name(), "Setup, step 3 of 6");
    let features_text = features.join("\n");
    assert!(
        !features_text.contains("e-Invoice JSON"),
        "the e-invoice row is still drawn"
    );
    assert!(
        !features_text.contains("Multiple currencies"),
        "the currencies row is still drawn"
    );
    // The rail names six steps: the Keyboard step (round s42) and no AI step.
    assert!(
        features_text.contains("Keyboard"),
        "the rail has no Keyboard step"
    );
    assert!(
        !features_text.contains("AI and privacy"),
        "the rail still has an AI step"
    );
    seen.extend(features);
    // Enter on Features goes to Keyboard, then to Backup.
    w.frame(vec![enter()]);
    w.frame(vec![]);
    seen.extend(w.frame(vec![]));
    assert_eq!(w.bar_name(), "Setup, step 4 of 6");
    w.frame(vec![enter()]);
    w.frame(vec![]);
    seen.extend(w.frame(vec![]));
    assert_eq!(w.bar_name(), "Setup, step 5 of 6");
    let all = seen.join("\n");
    for word in INTERNAL {
        assert!(!all.contains(word), "setup shows {word:?}:\n{all}");
    }
}

/// UX review F-32: a company type nobody chose is never stored. Seen failing (2026-12-05) with the
/// type starting as Partnership firm.
#[test]
fn the_company_step_waits_for_a_type() {
    let mut w = Wizard::new();
    w.frame(vec![]);
    // As the capture script, with Tab past the type.
    for e in company_script() {
        let enter = matches!(
            &e,
            Event::Key {
                key: Key::Enter,
                ..
            }
        );
        let events = if matches!(&e, Event::Text(t) if t == "Partnership") {
            vec![]
        } else if enter && w.bar_name() == "Setup, step 2 of 6" {
            vec![tab()]
        } else {
            vec![e]
        };
        w.frame(events);
    }
    w.frame(vec![enter()]);
    let shown = w.frame(vec![]).join("\n");
    assert_eq!(w.bar_name(), "Setup, step 2 of 6");
    assert!(shown.contains("Choose\u{2026}"), "Type is empty: {shown}");
}

/// Round s32: the Features step says F11 changes the features later, as the mock's step does
/// ("Turn on only what you use. Each one adds fields and screens. F11 changes this later.",
/// `index.html` setup `features`). F11 opens the open company's details with its Features card
/// (round s30, `tests/s30_company_details.rs`; the product's F11 Features,
/// <https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-05).
#[test]
fn the_features_step_says_f11_changes_them_later() {
    set_ai_enabled(false);
    let mut w = Wizard::new();
    w.frame(vec![]);
    w.frame(vec![]);
    for e in company_script() {
        w.frame(vec![e]);
    }
    w.frame(vec![]);
    w.frame(vec![enter()]);
    w.frame(vec![]);
    let features = w.frame(vec![]);
    assert_eq!(w.bar_name(), "Setup, step 3 of 6");
    assert!(features.iter().any(|t| t == "F11"), "{features:?}");
    assert!(
        features.iter().any(|t| t.contains("changes this later.")),
        "{features:?}"
    );
}
