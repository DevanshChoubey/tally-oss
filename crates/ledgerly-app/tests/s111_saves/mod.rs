//! What the round s111 tests of typing during a save share: a screen over a company the worker
//! holds, another program on the same file, and a save that waits until it is let go.

use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::Api;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, LedgerId, Outcome};
use time::OffsetDateTime;

pub const CLOCK: Clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);

pub struct Rig<S> {
    pub dir: tempfile::TempDir,
    pub ctx: egui::Context,
    pub app: AppCtx,
    /// Another program on the same file: what it reads is what was saved.
    pub other: Api,
    pub screen: S,
}

pub fn key(key: Key, modifiers: Modifiers) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]
}

/// The sample company.
pub fn sample<S: Screen>(screen: S) -> Rig<S> {
    rig(|path| ledgerly_sample::create(path, CLOCK).unwrap(), screen)
}

pub fn rig<S: Screen>(company: impl FnOnce(&std::path::Path) -> Api, screen: S) -> Rig<S> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let api = company(&path);
    let books = api.books().unwrap().value().unwrap();
    let other = Api::open(&path).unwrap();
    Rig {
        dir,
        ctx: egui::Context::default(),
        app: AppCtx {
            books: Some(books),
            api: Some(ApiWorker::spawn(api).unwrap()),
            ..AppCtx::default()
        },
        other,
        screen,
    }
}

impl<S: Screen> Rig<S> {
    /// One frame with `events`.
    pub fn frame(&mut self, events: Vec<Event>) -> ScreenAction {
        let mut action = ScreenAction::Stay;
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 1000.0),
            )),
            events,
            ..RawInput::default()
        };
        let (screen, app) = (&mut self.screen, &mut self.app);
        self.ctx
            .run_ui(input, |ui| action = screen.ui(ui, app))
            .drop_without_applying_deltas();
        action
    }

    pub fn press(&mut self, pressed: Key, modifiers: Modifiers) {
        self.frame(key(pressed, modifiers));
    }

    /// Types `text` into the field that has the keyboard.
    pub fn text(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.to_owned())]);
    }

    /// Draws until `done`.
    pub fn until(&mut self, what: &str, done: impl Fn(&S) -> bool) {
        let start = Instant::now();
        loop {
            self.frame(Vec::new());
            if done(&self.screen) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "timed out: {what}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// `save`, then `later` before the save has run, then frames until the screen is not `busy`.
    pub fn during(
        &mut self,
        save: impl FnOnce(&mut Self),
        busy: impl Fn(&S) -> bool,
        later: impl FnOnce(&mut Self),
    ) {
        let held = self.app.api.as_ref().unwrap().hold();
        save(self);
        self.frame(Vec::new());
        assert!(busy(&self.screen), "no save is running");
        later(self);
        drop(held);
        self.until("the save", |s| !busy(s));
    }

    /// Ctrl+A, with `later` done before the save has run.
    pub fn save_during(&mut self, busy: impl Fn(&S) -> bool, later: impl FnOnce(&mut Self)) {
        self.during(|r| r.press(Key::A, Modifiers::COMMAND), busy, later);
    }

    /// Ctrl+A, and frames until the screen is not `busy`.
    pub fn save(&mut self, busy: impl Fn(&S) -> bool) {
        self.press(Key::A, Modifiers::COMMAND);
        self.until("a save", |s| !busy(s));
    }

    /// Esc until a form is left: the first closes the list the keyboard may be on.
    pub fn leave(&mut self, open: impl Fn(&S) -> bool) {
        for _ in 0..3 {
            if open(&self.screen) {
                self.press(Key::Escape, Modifiers::NONE);
                self.frame(Vec::new());
            }
        }
        assert!(!open(&self.screen), "the form was not left");
    }

    /// Whether Tab reaches a field that takes text.
    pub fn takes_typing(&mut self) -> bool {
        (0..30).any(|_| {
            self.press(Key::Tab, Modifiers::NONE);
            self.frame(Vec::new());
            self.ctx.text_edit_focused()
        })
    }

    /// What the file holds, read by the other program.
    pub fn stored<T>(&mut self, read: impl FnOnce(&Api) -> T) -> T {
        self.other.catch_up().unwrap();
        read(&self.other)
    }

    pub fn ledger(&self, name: &str) -> LedgerId {
        let books = self.app.books.as_ref().unwrap();
        let found = books.masters.ledgers.values().find(|l| l.name == name);
        found.unwrap().id
    }
}

pub fn done(answer: Outcome<()>) {
    assert_eq!(answer, Outcome::Value(()));
}
