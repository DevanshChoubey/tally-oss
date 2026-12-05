//! S30, UX review F-23: text typed into the command palette never reaches the screen under it.
//!
//! A voucher screen holds the keys typed right after Enter until its next field has the keyboard
//! (`ui::form::TypeAhead`). Text left over from the palette would be held too, and typed into that
//! field when the palette closes: a figure nobody entered there.
//!
//! Provenance: `derived` from the shell's own rule (`Shell::palette_frame`): the screen never sees
//! a key meant for the palette.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::cell::RefCell;
use std::rc::Rc;

use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_app::i18n::Tr;
use ledgerly_app::shell::Shell;
use ledgerly_app::ui::form::TypeAhead;
use ledgerly_app::{AppCtx, Screen, ScreenAction};

/// A screen that waits for its next field, as a voucher does after Enter, and keeps the text it is
/// given.
struct Waiting {
    type_ahead: TypeAhead,
    settled: Rc<RefCell<bool>>,
    got: Rc<RefCell<String>>,
}

impl Screen for Waiting {
    fn title(&self, _tr: &Tr) -> String {
        "Waiting".to_owned()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _ctx: &mut AppCtx) -> ScreenAction {
        self.type_ahead.begin(ui.ctx(), *self.settled.borrow());
        ui.input(|i| {
            for event in &i.events {
                if let Event::Text(text) = event {
                    self.got.borrow_mut().push_str(text);
                }
            }
        });
        ScreenAction::Stay
    }
}

fn frame(ctx: &egui::Context, shell: &mut Shell, events: Vec<Event>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    out.drop_without_applying_deltas();
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn text_typed_into_the_palette_is_not_typed_into_the_voucher_under_it() {
    let ctx = egui::Context::default();
    let settled = Rc::new(RefCell::new(true));
    let got = Rc::new(RefCell::new(String::new()));
    let mut shell = Shell::new(Box::new(Waiting {
        type_ahead: TypeAhead::default(),
        settled: Rc::clone(&settled),
        got: Rc::clone(&got),
    }));
    frame(&ctx, &mut shell, Vec::new());
    frame(&ctx, &mut shell, vec![key(Key::Enter, Modifiers::NONE)]);
    *settled.borrow_mut() = false;
    frame(&ctx, &mut shell, vec![key(Key::K, Modifiers::COMMAND)]);
    assert!(
        shell.palette().is_open(),
        "Ctrl+K straight after Enter opens the palette"
    );
    frame(&ctx, &mut shell, vec![Event::Text("7".to_owned())]);
    assert_eq!(
        shell.palette().query(),
        "7",
        "the palette takes what is typed"
    );
    frame(&ctx, &mut shell, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!shell.palette().is_open());
    *settled.borrow_mut() = true;
    for _ in 0..3 {
        frame(&ctx, &mut shell, Vec::new());
    }
    assert_eq!(
        *got.borrow(),
        "",
        "nothing typed into the palette reaches the voucher"
    );
}
