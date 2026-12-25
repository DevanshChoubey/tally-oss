//! Round s111: the Schedule III heads screen, and the two statements opened from the palette.
//!
//! Provenance: `derived`. The heads are the ones chosen here; the groups and the bank are the
//! sample company's (godavari.toml).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_api::schedule3_form::{Head, Target};
use ledgerly_app::screens::schedule3_heads::{
    HeadForm, HeadsState, Row, RowKind, Schedule3HeadsScreen,
};
use ledgerly_app::shell::navigate::{
    self, SCHEDULE3_HEADS_KEY, SCHEDULE3_PROFIT_KEY, SCHEDULE3_SHEET_KEY,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, GroupId, Outcome};
use ledgerly_model::{Books, ReservedGroup};
use time::OffsetDateTime;

struct Rig {
    _dir: tempfile::TempDir,
    screen: Schedule3HeadsScreen,
    app: AppCtx,
    ctx: egui::Context,
    books: Books,
}

impl Rig {
    fn opened() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.ledgerly");
        let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("no books");
        };
        let mut rig = Rig {
            _dir: dir,
            screen: Schedule3HeadsScreen::new(),
            app: AppCtx {
                api: Some(ApiWorker::spawn(api).unwrap()),
                ..AppCtx::default()
            },
            ctx: egui::Context::default(),
            books,
        };
        rig.frames(None);
        rig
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
            if !matches!(self.screen.state(), HeadsState::Loading) && !self.screen.is_busy() {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn group(&self, kind: ReservedGroup) -> GroupId {
        let mut groups = self.books.masters.groups.values();
        groups.find(|g| g.reserved == Some(kind)).unwrap().id
    }

    fn head_of(&self, target: Target) -> Option<(Option<Head>, bool)> {
        self.screen.rows().iter().find_map(|r: &Row| match &r.kind {
            RowKind::Choice {
                target: t,
                head,
                own,
            } if *t == target => Some((*head, *own)),
            RowKind::Choice { .. } | RowKind::Part { .. } => None,
        })
    }

    /// Alt+C, the form filled in, Ctrl+A.
    fn choose(&mut self, target: Target, head: Head) {
        self.frames(Some((Key::C, Modifiers::ALT)));
        *self.screen.form_mut().unwrap() = HeadForm {
            target: Some(target),
            head: Some(head),
            ..HeadForm::default()
        };
        self.frames(Some((Key::A, Modifiers::COMMAND)));
    }
}

/// Nothing is chosen at first; a head chosen for a group is saved, and holds for the groups
/// under it until one has its own.
#[test]
fn a_head_is_chosen_and_the_groups_below_take_it() {
    let mut rig = Rig::opened();
    let debtors = Target::Group(rig.group(ReservedGroup::SundryDebtors));
    let assets = Target::Group(rig.group(ReservedGroup::CurrentAssets));
    assert_eq!(rig.head_of(debtors), Some((None, false)));

    rig.choose(assets, Head::OtherCurrentAssets);
    assert_eq!(rig.screen.form_error(), None);
    assert_eq!(
        rig.head_of(debtors),
        Some((Some(Head::OtherCurrentAssets), false))
    );
    rig.choose(debtors, Head::TradeReceivables);
    assert_eq!(
        rig.head_of(debtors),
        Some((Some(Head::TradeReceivables), true))
    );
}

/// A head of the other statement is refused with the reason and the form stays open.
#[test]
fn a_head_of_the_other_statement_is_refused_on_the_screen() {
    let mut rig = Rig::opened();
    let debtors = Target::Group(rig.group(ReservedGroup::SundryDebtors));
    rig.choose(debtors, Head::OtherIncome);
    assert!(rig.screen.form_error().is_some());
    assert_eq!(rig.head_of(debtors), Some((None, false)));
}

#[test]
fn the_statements_and_the_heads_are_in_the_palette() {
    let rig = Rig::opened();
    let entries = navigate::screen_entries(Some(&rig.books));
    for title in [
        "Schedule III balance sheet",
        "Schedule III statement of profit and loss",
        "Schedule III heads",
    ] {
        assert!(entries.iter().any(|e| e.title == title), "{title}");
    }
    for key in [SCHEDULE3_SHEET_KEY, SCHEDULE3_PROFIT_KEY] {
        let kind = navigate::report_from_key(key).unwrap();
        assert_eq!(navigate::report_key(&kind).as_deref(), Some(key));
    }
    assert!(navigate::report_from_key(SCHEDULE3_HEADS_KEY).is_none());
}

/// Every head has its words in the translation files, so none is shown in English in Hindi.
#[test]
fn every_head_is_a_known_phrase() {
    for head in Head::ALL {
        let label = head.label();
        assert!(ledgerly_app::i18n::phrase_key(label).is_some(), "{label}");
        assert_eq!(Head::from_code(head.code()), Some(head));
    }
}
