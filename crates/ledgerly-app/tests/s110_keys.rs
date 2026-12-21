//! Round s110: Tab reaches every field of a form taller than the window, the key bar names only the
//! keys that do something on the screen in front, and the top bar names the group company on show.
//!
//! provenance: derived; each test says what is expected and why.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
#![allow(
    clippy::float_arithmetic,
    reason = "frame times and window positions, never money"
)]

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use egui::epaint::ClippedShape;
use egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect, Shape, vec2};
use ledgerly_api::{Api, GroupCompany, GroupMember};
use ledgerly_app::i18n::Tr;
use ledgerly_app::screens::ca::{SheetImportScreen, SheetKind};
use ledgerly_app::screens::group_company::GroupReportScreen;
use ledgerly_app::shell::{KeyHint, Shell, submit};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, VoucherId};
use time::OffsetDateTime;
use time::macros::date;

const WINDOW: (f32, f32) = (1280.0, 800.0);

fn texts(shapes: &[ClippedShape]) -> Vec<(String, Rect)> {
    fn walk(shape: &Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Text(t) => out.push((t.galley.text().to_owned(), t.visual_bounding_rect())),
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
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// One frame half a second after the last, so a scroll has ended by the next one.
fn frame(ctx: &Context, shell: &mut Shell, events: Vec<Event>) -> Vec<(String, Rect)> {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WINDOW.0, WINDOW.1))),
        time: Some(ctx.input(|i| i.time) + 0.5),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    let shown = texts(&out.shapes);
    out.drop_without_applying_deltas();
    shown
}

fn press(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Opens the sample company in `shell`.
fn open_sample(ctx: &Context, shell: &mut Shell, path: &std::path::Path) {
    let api = ledgerly_sample::create(path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    shell.app_ctx_mut().api = Some(ApiWorker::spawn(api).unwrap());
    submit::note_changed();
    let start = Instant::now();
    while shell.app_ctx_mut().books.is_none() {
        let _shown = frame(ctx, shell, Vec::new());
        assert!(start.elapsed() < Duration::from_secs(30), "books arrive");
        std::thread::sleep(Duration::from_millis(5));
    }
}

// ---- Tab ------------------------------------------------------------------------------------------

#[test]
fn tab_reaches_every_field_of_the_spreadsheet_import_and_keeps_it_in_view() {
    // derived: the form has the template, the file, the worksheet and the heading row, then one
    // field for each column it maps; Tab goes through all of them, also the ones that start under
    // the bottom edge, and the field it reaches is scrolled into the window.
    let mut screen = SheetImportScreen::default();
    screen.fill(SheetKind::StockItems, "", "", &[]);
    let wanted = screen.field_labels().len() + 4;
    let ctx = Context::default();
    let mut shell = Shell::new(Box::new(screen));
    for _ in 0..3 {
        let _shown = frame(&ctx, &mut shell, Vec::new());
    }
    let mut fields = BTreeSet::new();
    for n in 0..wanted + 16 {
        let _shown = frame(&ctx, &mut shell, vec![press(Key::Tab)]);
        for _ in 0..4 {
            let _shown = frame(&ctx, &mut shell, Vec::new());
        }
        let Some(id) = ctx.memory(egui::Memory::focused) else {
            continue;
        };
        if ctx.text_edit_focused() {
            fields.insert(id.value());
        }
        let at = ctx.read_response(id).unwrap().rect;
        assert!(
            at.min.y >= 0.0 && at.max.y <= WINDOW.1,
            "Tab {n} went to {at:?}, out of the window"
        );
    }
    assert_eq!(fields.len(), wanted, "every field was reached");
}

// ---- the held keys --------------------------------------------------------------------------------

/// A screen with two keys of its own and, when `on_voucher`, the cursor on a voucher.
struct Listed {
    on_voucher: bool,
}

impl Screen for Listed {
    fn title(&self, _tr: &Tr) -> String {
        "Listed".to_owned()
    }
    fn keys(&self, _tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("Alt+P", "Preview"),
            KeyHint::new("Ctrl+S", "Save template"),
        ]
    }
    fn voucher_under_cursor(&self) -> Option<VoucherId> {
        self.on_voucher.then_some(VoucherId(1))
    }
    fn ui(&mut self, _ui: &mut egui::Ui, _ctx: &mut AppCtx) -> ScreenAction {
        ScreenAction::Stay
    }
}

/// The words of the key bar, the last 32 points of the window, while `held` is down.
fn held_bar(ctx: &Context, shell: &mut Shell, held: Modifiers) -> Vec<String> {
    let _shown = frame(ctx, shell, vec![Event::ModifiersChanged(held)]);
    frame(ctx, shell, vec![Event::ModifiersChanged(held)])
        .into_iter()
        .filter(|(_, rect)| rect.min.y >= WINDOW.1 - 32.0)
        .map(|(text, _)| text)
        .collect()
}

#[test]
fn the_held_keys_are_the_ones_that_work_on_the_screen_in_front() {
    // derived: the screen says it handles Alt+P and Ctrl+S; the shell handles Alt+D, Alt+X, Alt+2,
    // Alt+I and Alt+A on a voucher only (the classic keymap), and Ctrl+K everywhere.
    let dir = tempfile::tempdir().unwrap();
    let voucher_keys = ["Alt+D", "Alt+X", "Alt+2", "Alt+I", "Alt+A"];
    for on_voucher in [false, true] {
        let ctx = Context::default();
        let mut shell = Shell::new(Box::new(Listed { on_voucher }));
        let path = dir.path().join(format!("{on_voucher}.ledgerly"));
        open_sample(&ctx, &mut shell, &path);
        // Opening a company puts its Home at the bottom of the stack.
        let stack = shell.tabs_mut().active_stack_mut().unwrap();
        stack.push(Box::new(Listed { on_voucher }));
        let alt = held_bar(&ctx, &mut shell, Modifiers::ALT);
        assert!(alt.iter().any(|t| t == "Alt+P"), "{alt:?}");
        for key in voucher_keys {
            assert_eq!(alt.iter().any(|t| t == key), on_voucher, "{key}: {alt:?}");
        }
        assert!(!alt.iter().any(|t| t == "Ctrl+S"), "{alt:?}");
        let ctrl = held_bar(&ctx, &mut shell, Modifiers::CTRL);
        assert!(ctrl.iter().any(|t| t == "Ctrl+S"), "{ctrl:?}");
        assert!(ctrl.iter().any(|t| t == "Palette"), "{ctrl:?}");
        assert!(!ctrl.iter().any(|t| t == "Ctrl+P"), "{ctrl:?}");
    }
}

// ---- the company chip ---------------------------------------------------------------------------

#[test]
fn the_top_bar_names_the_group_on_show_not_the_company_opened_before() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("first.ledgerly");
    let ctx = Context::default();
    let mut shell = Shell::new(Box::new(Listed { on_voucher: false }));
    open_sample(&ctx, &mut shell, &path);
    let own = ledgerly_api::peek_company(&path).unwrap();
    let name = own.name.clone();
    let second = dir.path().join("second.ledgerly");
    let other = ledgerly_model::Company {
        name: "Second Test Traders".to_owned(),
        ..own
    };
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    drop(Api::create_company(&second, &other, clock).unwrap());
    let group = GroupCompany {
        name: "Test Group".to_owned(),
        members: vec![
            GroupMember {
                name: name.clone(),
                path,
            },
            GroupMember {
                name: other.name.clone(),
                path: second,
            },
        ],
        from: date!(2026 - 04 - 01),
    };
    let file = dir
        .path()
        .join(format!("Test Group.{}", ledgerly_api::GROUP_FILE_EXTENSION));
    group.save(&file).unwrap();
    let top_bar = |shell: &mut Shell| -> Vec<String> {
        let _shown = frame(&ctx, shell, Vec::new());
        frame(&ctx, shell, Vec::new())
            .into_iter()
            .filter(|(_, rect)| rect.max.y <= 48.0)
            .map(|(text, _)| text)
            .collect()
    };
    let before = top_bar(&mut shell);
    assert!(before.contains(&name), "{before:?}");
    let screen = GroupReportScreen::new(file, dir.path().to_path_buf(), None);
    let stack = shell.tabs_mut().active_stack_mut().unwrap();
    stack.push(Box::new(screen));
    let on_group = top_bar(&mut shell);
    assert!(on_group.iter().any(|t| t == "Test Group"), "{on_group:?}");
    assert!(!on_group.contains(&name), "{on_group:?}");
}
