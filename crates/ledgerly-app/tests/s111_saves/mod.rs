//! What the round s111 tests of typing during a save share: a screen in the shell over a company the
//! worker holds, another program on the same file, and a save that waits until it is let go.

#![allow(dead_code, reason = "each test file uses the part it needs")]

use std::cell::{RefCell, RefMut};
use std::rc::Rc;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::Api;
use ledgerly_app::i18n::Tr;
use ledgerly_app::shell::Shell;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::Clock;
use time::OffsetDateTime;

pub(crate) const CLOCK: Clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);

/// The screen the shell draws, which the test reads too.
struct Shown<S>(Rc<RefCell<S>>);

impl<S: Screen> Screen for Shown<S> {
    fn title(&self, tr: &Tr) -> String {
        self.0.borrow().title(tr)
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.0.borrow_mut().ui(ui, ctx)
    }
}

pub(crate) struct Rig<S> {
    _dir: tempfile::TempDir,
    ctx: egui::Context,
    shell: Shell,
    /// Another program on the same file: what it reads is what was saved.
    pub(crate) other: Api,
    screen: Rc<RefCell<S>>,
}

/// `screen` over the company `make` writes.
pub(crate) fn rig<S: Screen + 'static>(
    make: impl FnOnce(&std::path::Path) -> Api,
    screen: S,
) -> Rig<S> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let api = make(&path);
    let books = api.books().unwrap().value().unwrap();
    let other = Api::open(&path).unwrap();
    let screen = Rc::new(RefCell::new(screen));
    let mut shell = Shell::new(Box::new(Shown(Rc::clone(&screen))));
    let app = shell.app_ctx_mut();
    app.books = Some(books);
    app.api = Some(ApiWorker::spawn(api).unwrap());
    Rig {
        _dir: dir,
        ctx: egui::Context::default(),
        shell,
        other,
        screen,
    }
}

impl<S: Screen + 'static> Rig<S> {
    pub(crate) fn screen(&self) -> RefMut<'_, S> {
        self.screen.borrow_mut()
    }

    /// One frame with `events`.
    pub(crate) fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 1000.0),
            )),
            events,
            ..RawInput::default()
        };
        let shell = &mut self.shell;
        self.ctx
            .run_ui(input, |ui| shell.show(ui))
            .drop_without_applying_deltas();
    }

    /// Presses a key, and a quiet frame.
    pub(crate) fn press(&mut self, key: Key, modifiers: Modifiers) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
        self.frame(Vec::new());
    }

    /// Types `text` into whatever has the keyboard, and a quiet frame.
    pub(crate) fn text(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.to_owned())]);
        self.frame(Vec::new());
    }

    /// Draws until `done`.
    pub(crate) fn until(&mut self, what: &str, done: impl Fn(&S) -> bool) {
        let start = Instant::now();
        loop {
            self.frame(Vec::new());
            if done(&self.screen()) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "timed out: {what}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Ctrl+A, with `later` typed before the save has run; then frames until the answer has been
    /// shown and what waited has gone in.
    pub(crate) fn save_during(&mut self, later: impl FnOnce(&mut Self)) {
        let held = self.shell.app_ctx_mut().api.as_ref().unwrap().hold();
        self.press(Key::A, Modifiers::COMMAND);
        later(self);
        drop(held);
        // Every job queued so far has run once this one has.
        let api = self.shell.app_ctx_mut().api.as_ref().unwrap();
        assert_eq!(api.door().run(|_| ()), Some(()));
        for _ in 0..20 {
            self.frame(Vec::new());
        }
    }

    /// Tab until a field that takes text has the keyboard.
    pub(crate) fn first_text_field(&mut self) {
        for _ in 0..60 {
            if self.ctx.text_edit_focused() {
                return;
            }
            self.press(Key::Tab, Modifiers::NONE);
        }
        assert!(self.ctx.text_edit_focused(), "no field takes text");
    }

    /// What the file holds, read by the other program.
    pub(crate) fn stored<T>(&mut self, read: impl FnOnce(&Api) -> T) -> T {
        self.other.catch_up().unwrap();
        read(&self.other)
    }
}
