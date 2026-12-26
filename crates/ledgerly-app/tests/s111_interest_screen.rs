//! Round s111: the Interest calculation screen: a ledger's settings are made, altered and removed
//! in the app, and the screen and its report are found from the palette.
//!
//! Provenance: `derived`. The settings are the ones typed here; Kaveri Packaging Pvt Ltd is a
//! supplier of the sample company (godavari.toml).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, index and panic"
)]

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_api::{AnalysisKind, ReportKind};
use ledgerly_app::i18n::Tr;
use ledgerly_app::screens::interest::{InterestForm, InterestScreen, RateLine};
use ledgerly_app::shell::navigate::{self, INTEREST_KEY, INTEREST_REPORT_KEY};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Decimal, LedgerId, Outcome, Paise, Rate};
use ledgerly_model::{
    Books, InterestBalances, InterestBasis, InterestRate, InterestRounding, InterestRoundingMethod,
    InterestStyle, InterestTerms, RateStart,
};
use time::OffsetDateTime;
use time::macros::date;

const KAVERI: &str = "Kaveri Packaging Pvt Ltd";

struct Rig {
    _dir: tempfile::TempDir,
    screen: InterestScreen,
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
            screen: InterestScreen::new(),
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
            if !self.screen.is_busy() {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn save(&mut self) {
        self.frames(Some((Key::A, Modifiers::COMMAND)));
    }

    fn create(&mut self, form: InterestForm) {
        self.frames(Some((Key::C, Modifiers::ALT)));
        *self.screen.form_mut().unwrap() = form;
        self.save();
    }

    fn kept(&self) -> Vec<(String, InterestTerms)> {
        self.screen
            .listed()
            .into_iter()
            .map(|(ledger, terms)| (ledger.name.clone(), terms.clone()))
            .collect()
    }
}

fn kaveri(books: &Books) -> LedgerId {
    let mut named = books.masters.ledgers.values().filter(|l| l.name == KAVERI);
    named.next().unwrap().id
}

fn rate_line(percent: &str, start: &str) -> RateLine {
    RateLine {
        percent: percent.to_owned(),
        style: Some(InterestStyle::Year365),
        start: start.to_owned(),
    }
}

/// 18% from the start and 24% from 1 January 2027, on each bill, to the rupee.
fn typed(books: &Books) -> InterestForm {
    InterestForm {
        ledger: Some(kaveri(books)),
        basis: Some(InterestBasis::Bills),
        balances: Some(InterestBalances::Credit),
        after_due: false,
        rates: vec![
            rate_line("18", ""),
            rate_line("24", "1-1-2027"),
            RateLine::default(),
        ],
        count_day_added: true,
        count_day_deducted: false,
        rounding: Some(Some(InterestRoundingMethod::Normal)),
        round_to: "1".to_owned(),
        free_bills: vec!["INT/1".to_owned(), "INT/2".to_owned()],
    }
}

fn rate(start: RateStart, percent: i64) -> InterestRate {
    InterestRate {
        start,
        percent: Rate(Decimal::from(percent)),
        style: InterestStyle::Year365,
    }
}

fn terms() -> InterestTerms {
    InterestTerms {
        basis: InterestBasis::Bills,
        count_day_added: true,
        count_day_deducted: false,
        balances: InterestBalances::Credit,
        rates: vec![
            rate(RateStart::Always, 18),
            rate(RateStart::On(date!(2027 - 01 - 01)), 24),
        ],
        rounding: Some(InterestRounding {
            method: InterestRoundingMethod::Normal,
            limit: Paise::new(100),
        }),
        free_bills: vec!["INT/1".to_owned(), "INT/2".to_owned()],
    }
}

#[test]
fn settings_are_made_altered_and_removed() {
    let (mut rig, books) = Rig::opened();
    assert_eq!(rig.kept().len(), 0);
    rig.create(typed(&books));
    assert_eq!(rig.screen.form(), None, "{:?}", rig.screen.form_error());
    assert_eq!(rig.kept(), [(KAVERI.to_owned(), terms())]);

    // Enter opens them with what they hold; days past the due date take the place of the dates.
    rig.frames(Some((Key::Enter, Modifiers::NONE)));
    let form = rig.screen.form_mut().unwrap();
    assert_eq!(form.rates[1], rate_line("24", "01-01-2027"));
    assert_eq!(form.free_bills, ["INT/1", "INT/2"]);
    form.after_due = true;
    form.rates = vec![rate_line("18", "1"), rate_line("24", "60")];
    form.rounding = Some(None);
    rig.save();
    assert_eq!(rig.screen.form(), None, "{:?}", rig.screen.form_error());
    let altered = InterestTerms {
        rates: vec![
            rate(RateStart::PastDue(1), 18),
            rate(RateStart::PastDue(60), 24),
        ],
        rounding: None,
        ..terms()
    };
    assert_eq!(rig.kept(), [(KAVERI.to_owned(), altered)]);

    rig.frames(Some((Key::Enter, Modifiers::NONE)));
    rig.frames(Some((Key::D, Modifiers::ALT)));
    assert_eq!(rig.screen.form(), None, "{:?}", rig.screen.form_error());
    assert_eq!(rig.kept().len(), 0);
}

/// A bill's name is whatever the user gave it, so it can have a comma in it: "INT/1, April" is one
/// bill. Settings opened and saved with nothing typed are stored as they were.
///
/// Seen failing before the fix: the names stored were "INT/1", "April" and "INT/2".
#[test]
fn a_bill_named_with_a_comma_stays_one_bill_when_the_settings_are_saved() {
    let (mut rig, books) = Rig::opened();
    let stored = InterestTerms {
        free_bills: vec!["INT/1, April".to_owned(), "INT/2".to_owned()],
        ..terms()
    };
    rig.create(typed(&books));
    let (ledger, set) = (kaveri(&books), stored.clone());
    // As `ledgerly interest set` does.
    let mut done = rig.app.api.as_ref().unwrap().run(move |api| {
        let done = api.set_interest_terms(ledger, Some(&set)).unwrap();
        assert!(matches!(done, Outcome::Value(())), "{done:?}");
        ledgerly_app::shell::submit::note_changed();
    });
    while done.poll() == Poll::Pending {
        std::thread::sleep(Duration::from_millis(5));
    }
    rig.frames(None);
    assert_eq!(rig.kept(), [(KAVERI.to_owned(), stored.clone())]);

    rig.frames(Some((Key::Enter, Modifiers::NONE)));
    rig.save();
    assert_eq!(rig.screen.form(), None, "{:?}", rig.screen.form_error());
    assert_eq!(rig.kept(), [(KAVERI.to_owned(), stored.clone())]);

    // The next name has a field of its own, and its comma is part of it.
    rig.frames(Some((Key::Enter, Modifiers::NONE)));
    let names = &mut rig.screen.form_mut().unwrap().free_bills;
    names.push("INT/3, May".to_owned());
    rig.save();
    assert_eq!(rig.screen.form(), None, "{:?}", rig.screen.form_error());
    let mut more = stored;
    more.free_bills.push("INT/3, May".to_owned());
    assert_eq!(rig.kept(), [(KAVERI.to_owned(), more)]);
}

#[test]
fn a_choice_left_open_is_asked_for_and_nothing_is_saved() {
    let (mut rig, books) = Rig::opened();
    let typed = || typed(&books);
    let wrong = [
        InterestForm {
            ledger: None,
            ..typed()
        },
        InterestForm {
            balances: None,
            ..typed()
        },
        InterestForm {
            rounding: None,
            ..typed()
        },
        InterestForm {
            rates: vec![RateLine {
                style: None,
                ..rate_line("18", "")
            }],
            ..typed()
        },
        InterestForm {
            rates: Vec::new(),
            ..typed()
        },
    ];
    for form in wrong {
        rig.create(form.clone());
        assert_eq!(rig.screen.form(), Some(&form));
        assert!(rig.screen.form_error().is_some(), "{form:?}");
        // The first Esc closes the list the keyboard may be on.
        for _ in 0..2 {
            rig.frames(Some((Key::Escape, Modifiers::NONE)));
            rig.frames(None);
        }
        assert_eq!(rig.screen.form(), None);
        assert_eq!(rig.kept().len(), 0);
    }
}

#[test]
fn the_palette_opens_the_screen_and_the_report() {
    let (_rig, books) = Rig::opened();
    let entries = navigate::screen_entries(Some(&books));
    for title in ["Interest calculation", "Interest receivable and payable"] {
        assert!(entries.iter().any(|e| e.title == title), "{title}");
    }
    let app = AppCtx {
        books: Some(books),
        ..AppCtx::default()
    };
    let screen = navigate::screen_for_key(INTEREST_KEY, &app)
        .unwrap()
        .unwrap();
    assert_eq!(screen.title(&Tr::default()), "Interest calculation");
    let report = ReportKind::Analysis(AnalysisKind::Interest);
    assert_eq!(
        navigate::report_key(&report).as_deref(),
        Some(INTEREST_REPORT_KEY)
    );
}
