//! S110: the MSME suppliers screen: a supplier's dated entries under the MSMED Act, 2006, made,
//! altered and deleted in the app, and found from the palette.
//!
//! Provenance: `derived`. The facts are the ones typed here; Kaveri Packaging Pvt Ltd is a
//! supplier of the sample company (godavari.toml).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_app::i18n::Tr;
use ledgerly_app::screens::msme_suppliers::{EntryForm, MsmeState, MsmeSuppliersScreen};
use ledgerly_app::shell::navigate::{self, MSME_SUPPLIERS_KEY};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, LedgerId, Outcome};
use ledgerly_model::{Books, EnterpriseClass, MsmeFact};
use time::OffsetDateTime;
use time::macros::date;

const KAVERI: &str = "Kaveri Packaging Pvt Ltd";

struct Rig {
    dir: tempfile::TempDir,
    screen: MsmeSuppliersScreen,
    app: AppCtx,
    ctx: egui::Context,
}

impl Rig {
    fn opened() -> (Rig, Books) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.ledgerly");
        let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("no books");
        };
        let mut rig = Rig {
            dir,
            screen: MsmeSuppliersScreen::new(),
            app: AppCtx {
                api: Some(ApiWorker::spawn(api).unwrap()),
                ..AppCtx::default()
            },
            ctx: egui::Context::default(),
        };
        rig.frames(None);
        (rig, books)
    }

    /// Draws with `key` pressed in the first frame, until nothing runs.
    fn frames(&mut self, key: Option<(Key, Modifiers)>) {
        let mut input = key.map(|(key, modifiers)| egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..egui::RawInput::default()
        });
        let start = Instant::now();
        loop {
            let o = self.ctx.run_ui(input.take().unwrap_or_default(), |ui| {
                let _action = self.screen.ui(ui, &mut self.app);
            });
            o.drop_without_applying_deltas();
            if !matches!(self.screen.state(), MsmeState::Loading) && !self.screen.is_busy() {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Types `text` into the field that has the keyboard, which a frame ago may not have had it.
    fn type_text(&mut self, text: &str) {
        self.frames(None);
        let input = egui::RawInput {
            events: vec![egui::Event::Text(text.to_owned())],
            ..egui::RawInput::default()
        };
        let o = self.ctx.run_ui(input, |ui| {
            let _action = self.screen.ui(ui, &mut self.app);
        });
        o.drop_without_applying_deltas();
    }

    /// Types `text` and presses Enter, which picks from a list or goes to the next field.
    fn enter(&mut self, text: &str) {
        self.type_text(text);
        self.frames(Some((Key::Enter, Modifiers::NONE)));
    }

    fn save(&mut self) {
        self.frames(Some((Key::A, Modifiers::COMMAND)));
    }

    /// Opens a new entry and puts `form` in it.
    fn create(&mut self, form: EntryForm) {
        self.frames(Some((Key::C, Modifiers::ALT)));
        *self.screen.form_mut().unwrap() = form;
        self.save();
    }

    fn facts(&self) -> Vec<MsmeFact> {
        self.screen
            .entries()
            .iter()
            .map(|e| e.fact.clone())
            .collect()
    }
}

fn kaveri(books: &Books) -> LedgerId {
    let mut named = books.masters.ledgers.values().filter(|l| l.name == KAVERI);
    named.next().unwrap().id
}

fn typed(books: &Books) -> EntryForm {
    EntryForm {
        altering: None,
        supplier: Some(kaveri(books)),
        from: "1-4-2026".to_owned(),
        class: Some(EnterpriseClass::Micro),
        udyam: "udyam-kr-00-0000001".to_owned(),
        trader: Some(false),
        agreed_days: "30".to_owned(),
    }
}

fn kept() -> MsmeFact {
    MsmeFact {
        from: date!(2026 - 04 - 01),
        class: EnterpriseClass::Micro,
        udyam: Some("UDYAM-KR-00-0000001".to_owned()),
        trader: Some(false),
        agreed_days: Some(30),
    }
}

/// The whole path from the keyboard: Alt+C, part of the supplier's name, Enter from field to
/// field, a class and an answer picked from their lists, and Enter on the last field.
#[test]
fn an_entry_is_made_from_the_keyboard() {
    let (mut rig, books) = Rig::opened();
    rig.frames(Some((Key::C, Modifiers::ALT)));
    rig.enter("Kaveri");
    assert_eq!(rig.screen.form().unwrap().supplier, Some(kaveri(&books)));
    rig.enter("1-4-2026");
    rig.enter("mic");
    rig.enter("udyam-kr-00-0000001");
    rig.enter("No");
    let form = rig.screen.form().unwrap();
    assert_eq!(
        (form.class, form.trader),
        (Some(EnterpriseClass::Micro), Some(false))
    );
    rig.enter("30");
    assert_eq!(rig.screen.form(), None, "{:?}", rig.screen.form_error());
    assert_eq!(rig.facts(), [kept()]);
}

/// The first Esc closes the open list and keeps the form; the next one closes the form.
#[test]
fn esc_closes_the_list_before_the_form() {
    let (mut rig, _books) = Rig::opened();
    rig.frames(Some((Key::C, Modifiers::ALT)));
    rig.type_text("Kav");
    rig.frames(Some((Key::Escape, Modifiers::NONE)));
    assert!(rig.screen.form().is_some());
    rig.frames(None);
    rig.frames(Some((Key::Escape, Modifiers::NONE)));
    assert_eq!(rig.screen.form(), None);
}

/// Suppliers are the ledgers under Sundry Creditors and Sundry Debtors; an expense is not one.
#[test]
fn only_parties_are_listed() {
    let (rig, _books) = Rig::opened();
    let MsmeState::Ready(read) = rig.screen.state() else {
        panic!("{:?}", rig.screen.state());
    };
    let listed = |name: &str| read.parties.iter().any(|p| p.name == name);
    assert!(listed(KAVERI));
    assert!(!listed("Rent"));
}

#[test]
fn an_entry_is_altered_and_deleted_and_keeps_its_supplier() {
    let (mut rig, books) = Rig::opened();
    rig.create(typed(&books));
    assert_eq!(rig.facts(), [kept()]);

    // Enter opens it with what it holds and the keyboard on its date, the supplier being fixed;
    // Tab goes on to the class.
    rig.frames(Some((Key::Enter, Modifiers::NONE)));
    let form = rig.screen.form_mut().unwrap();
    assert_eq!(form.altering, Some((kaveri(&books), date!(2026 - 04 - 01))));
    assert_eq!(
        (form.class, form.trader, form.agreed_days.as_str()),
        (Some(EnterpriseClass::Micro), Some(false), "30")
    );
    form.from = "1-5-2026".to_owned();
    form.agreed_days = String::new();
    rig.frames(None);
    rig.frames(Some((Key::Tab, Modifiers::NONE)));
    rig.enter("small");
    rig.save();
    assert_eq!(rig.screen.form(), None, "{:?}", rig.screen.form_error());
    let altered = MsmeFact {
        from: date!(2026 - 05 - 01),
        class: EnterpriseClass::Small,
        agreed_days: None,
        ..kept()
    };
    assert_eq!(rig.facts(), [altered]);

    rig.frames(Some((Key::Enter, Modifiers::NONE)));
    rig.frames(Some((Key::D, Modifiers::ALT)));
    assert_eq!(rig.screen.form(), None, "{:?}", rig.screen.form_error());
    assert_eq!(rig.screen.entries().len(), 0);
}

#[test]
fn what_cannot_be_kept_stays_in_the_form_with_the_reason() {
    let (mut rig, books) = Rig::opened();
    let typed = || typed(&books);
    let wrong = [
        EntryForm {
            supplier: None,
            ..typed()
        },
        EntryForm {
            class: None,
            ..typed()
        },
        EntryForm {
            agreed_days: "-3".to_owned(),
            ..typed()
        },
        // An enterprise that is not registered has no Udyam number.
        EntryForm {
            class: Some(EnterpriseClass::None),
            ..typed()
        },
    ];
    for form in wrong {
        rig.create(form.clone());
        assert_eq!(rig.screen.form(), Some(&form));
        assert!(rig.screen.form_error().is_some(), "{form:?}");
        assert_eq!(rig.screen.entries().len(), 0);
        // The first Esc closes the list the keyboard may be on.
        for _ in 0..2 {
            rig.frames(Some((Key::Escape, Modifiers::NONE)));
            rig.frames(None);
        }
        assert_eq!(rig.screen.form(), None);
    }
    // A second entry of the same day would leave two answers for one date.
    rig.create(typed());
    rig.create(typed());
    assert!(rig.screen.form_error().is_some());
    assert_eq!(rig.facts(), [kept()]);
}

#[test]
fn the_palette_opens_the_screen() {
    let (_rig, books) = Rig::opened();
    let entries = navigate::screen_entries(Some(&books));
    assert!(entries.iter().any(|e| e.title == "MSME suppliers"));
    let app = AppCtx {
        books: Some(books),
        ..AppCtx::default()
    };
    let screen = navigate::screen_for_key(MSME_SUPPLIERS_KEY, &app)
        .unwrap()
        .unwrap();
    assert_eq!(screen.title(&Tr::default()), "MSME suppliers");
}

/// Another program changes the agreed days of an entry from 30 to 45 while the form holds it; the
/// form is saved with the class changed only. The entry is saved whole, so the 45 days would be 30
/// again: it is refused, and they stay.
#[test]
fn an_entry_another_user_altered_meanwhile_is_not_put_back() {
    let (mut rig, books) = Rig::opened();
    rig.create(typed(&books));
    rig.frames(Some((Key::Enter, Modifiers::NONE)));
    rig.screen.form_mut().unwrap().class = Some(EnterpriseClass::Small);

    let mut other = ledgerly_api::Api::open(&rig.dir.path().join("sample.ledgerly")).unwrap();
    let hers = MsmeFact {
        agreed_days: Some(45),
        ..kept()
    };
    let history = ledgerly_model::MsmeHistory::new(vec![hers.clone()]).unwrap();
    let set = other.set_msme_supplier(kaveri(&books), &history).unwrap();
    assert_eq!(set, Outcome::Value(()));

    rig.save();
    let why = rig.screen.form_error().unwrap();
    assert!(why.contains("changed after it was opened here"), "{why}");
    other.catch_up().unwrap();
    let stored = other.msme_suppliers().unwrap();
    assert_eq!(stored[&kaveri(&books)].facts(), [hers]);
}
