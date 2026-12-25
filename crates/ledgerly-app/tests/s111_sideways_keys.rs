//! Round s111: a table wider than the window scrolls sideways by keyboard.
//!
//! provenance: derived. The table is 4 columns of 600 points, 2,400 in all, in a window of 1,024
//! points, so its last heading starts out of sight, at least 1,800 points from the table's left.
//! The keys are Ledgerly's own: neither preset had bound them, and egui's text field uses neither.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
#![allow(clippy::float_arithmetic, reason = "window positions, never money")]

use egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect, Shape, vec2};
use ledgerly_app::i18n::{Catalog, Tr};
use ledgerly_app::keymap::{Action, Chord, PRESET_NAMES, preset};
use ledgerly_app::screens::keymap_map::layout;
use ledgerly_app::shell::Shell;
use ledgerly_app::ui::mock_table::{Width, table, text};
use ledgerly_app::{AppCtx, Screen, ScreenAction};

/// A screen with one wide table and a text field.
struct Wide {
    typed: String,
}

impl Screen for Wide {
    fn title(&self, _tr: &Tr) -> String {
        "Wide".to_owned()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _ctx: &mut AppCtx) -> ScreenAction {
        let field = ui.text_edit_singleline(&mut self.typed);
        if ui.input(|i| i.key_pressed(Key::F20)) {
            field.request_focus();
        }
        let widths = [Width::Fixed(600.0); 4];
        let head = ["First", "Second", "Third", "Last"];
        table(
            ui,
            &widths,
            Some(&head),
            vec![vec![text("a"), text("b"), text("c"), text("d")]],
        );
        ScreenAction::Stay
    }
}

/// One frame with `keys` pressed; where each text of the frame starts.
fn frame(ctx: &Context, shell: &mut Shell, events: Vec<Event>) -> Vec<(String, f32)> {
    fn walk(shape: &Shape, out: &mut Vec<(String, f32)>) {
        if let Shape::Vec(items) = shape {
            for s in items {
                walk(s, out);
            }
        } else if let Shape::Text(t) = shape {
            out.push((t.galley.text().to_owned(), t.visual_bounding_rect().min.x));
        }
    }
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024.0, 700.0))),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    let mut texts = Vec::new();
    for clipped in &out.shapes {
        walk(&clipped.shape, &mut texts);
    }
    out.drop_without_applying_deltas();
    texts
}

fn press(key: Key, modifiers: Modifiers) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]
}

fn left_of(texts: &[(String, f32)], wanted: &str) -> f32 {
    texts
        .iter()
        .find(|(text, _)| text == wanted)
        .unwrap_or_else(|| panic!("{wanted} is drawn"))
        .1
}

fn open() -> (Context, Shell) {
    let ctx = Context::default();
    let mut shell = Shell::new(Box::new(Wide {
        typed: String::new(),
    }));
    for _ in 0..3 {
        let _texts = frame(&ctx, &mut shell, Vec::new());
    }
    (ctx, shell)
}

#[test]
fn alt_page_down_shows_the_last_column_and_alt_page_up_goes_back() {
    let (ctx, mut shell) = open();
    let start = frame(&ctx, &mut shell, Vec::new());
    assert!(left_of(&start, "Last") > 1024.0);
    let first = left_of(&start, "First");
    // derived: each press moves three quarters of what shows, so within five the table is at its
    // end: 5 x 0.75 is more than 2,400 / 700.
    for _ in 0..5 {
        let _texts = frame(&ctx, &mut shell, press(Key::PageDown, Modifiers::ALT));
    }
    let end = frame(&ctx, &mut shell, Vec::new());
    let last = left_of(&end, "Last");
    assert!(
        last > 208.0 && last < 1024.0,
        "the last column shows: {last}"
    );
    // One more press stays at the edge.
    let _texts = frame(&ctx, &mut shell, press(Key::PageDown, Modifiers::ALT));
    let still = frame(&ctx, &mut shell, Vec::new());
    assert!((left_of(&still, "Last") - last).abs() < 0.5);
    for _ in 0..5 {
        let _texts = frame(&ctx, &mut shell, press(Key::PageUp, Modifiers::ALT));
    }
    let back = frame(&ctx, &mut shell, Vec::new());
    assert!((left_of(&back, "First") - first).abs() < 0.5);
}

#[test]
fn the_keys_work_while_a_field_is_typed_in_and_leave_its_text() {
    let (ctx, mut shell) = open();
    let _texts = frame(&ctx, &mut shell, press(Key::F20, Modifiers::NONE));
    let _texts = frame(&ctx, &mut shell, Vec::new());
    let _texts = frame(&ctx, &mut shell, vec![Event::Text("abc".to_owned())]);
    let before = frame(&ctx, &mut shell, Vec::new());
    let _texts = frame(&ctx, &mut shell, press(Key::PageDown, Modifiers::ALT));
    let _texts = frame(&ctx, &mut shell, Vec::new());
    let after = frame(&ctx, &mut shell, Vec::new());
    assert!(left_of(&after, "Last") < left_of(&before, "Last"));
    let _texts = frame(&ctx, &mut shell, vec![Event::Text("d".to_owned())]);
    let typed = frame(&ctx, &mut shell, Vec::new());
    assert!(typed.iter().any(|(text, _)| text == "abcd"));
}

#[test]
fn both_presets_bind_the_keys_and_the_keyboard_map_lists_them_in_hindi_too() {
    for name in PRESET_NAMES {
        let keys = preset(name).unwrap();
        for (action, chord) in [
            (Action::ScrollLeft, "Alt+PgUp"),
            (Action::ScrollRight, "Alt+PgDn"),
        ] {
            assert_eq!(keys.shortcut_label(action).as_deref(), Some(chord));
            // Written as on the key, and read back; the long name is read too.
            let long = chord.replace("PgUp", "PageUp").replace("PgDn", "PageDown");
            assert_eq!(chord.parse::<Chord>().unwrap(), long.parse().unwrap());
        }
    }
    let rows: Vec<&str> = layout()
        .iter()
        .flat_map(|g| g.rows.iter().map(|r| r.label))
        .collect();
    let hindi = Catalog::builtin().unwrap().tr("hi");
    for label in [
        "Wide table: columns on the left",
        "Wide table: columns on the right",
    ] {
        assert!(rows.contains(&label), "{label}");
        assert_ne!(hindi.lit(label), label);
    }
}
