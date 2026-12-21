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
use ledgerly_core::{Clock, Outcome};
use ledgerly_model::{Books, EnterpriseClass, MsmeFact};
use time::OffsetDateTime;
use time::macros::date;

const KAVERI: &str = "Kaveri Packaging Pvt Ltd";

struct Rig {
    _dir: tempfile::TempDir,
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
            _dir: dir,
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

    fn save(&mut self) {
        self.frames(Some((Key::A, Modifiers::COMMAND)));
    }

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

fn typed() -> EntryForm {
    EntryForm {
        altering: None,
        supplier: KAVERI.to_owned(),
        from: "1-4-2026".to_owned(),
        class: "Micro".to_owned(),
        udyam: "udyam-kr-00-0000001".to_owned(),
        trader: "No".to_owned(),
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

#[test]
fn an_entry_is_made_altered_and_deleted() {
    let (mut rig, _books) = Rig::opened();
    assert_eq!(rig.screen.entries().len(), 0);
    rig.create(typed());
    assert_eq!(rig.screen.form(), None, "{:?}", rig.screen.form_error());
    assert_eq!(rig.facts(), [kept()]);

    // Enter opens it with what it holds; saving with a new date and class replaces it.
    rig.frames(Some((Key::Enter, Modifiers::NONE)));
    let form = rig.screen.form_mut().unwrap();
    assert!(form.altering.is_some());
    assert_eq!(
        (
            form.class.as_str(),
            form.trader.as_str(),
            form.agreed_days.as_str()
        ),
        ("micro", "No", "30")
    );
    form.from = "1-5-2026".to_owned();
    form.class = "small".to_owned();
    form.agreed_days = String::new();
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
    let (mut rig, _books) = Rig::opened();
    let wrong = [
        EntryForm {
            class: String::new(),
            ..typed()
        },
        EntryForm {
            trader: "maybe".to_owned(),
            ..typed()
        },
        EntryForm {
            agreed_days: "-3".to_owned(),
            ..typed()
        },
        EntryForm {
            supplier: "Nobody".to_owned(),
            ..typed()
        },
        // An expense ledger is not a party.
        EntryForm {
            supplier: "Rent".to_owned(),
            ..typed()
        },
    ];
    for form in wrong {
        rig.create(form.clone());
        assert_eq!(rig.screen.form(), Some(&form));
        assert!(rig.screen.form_error().is_some(), "{form:?}");
        assert_eq!(rig.screen.entries().len(), 0);
        rig.frames(Some((Key::Escape, Modifiers::NONE)));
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
