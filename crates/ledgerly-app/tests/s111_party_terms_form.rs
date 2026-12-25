//! Round s111: the credit limit and the MSME details on a party's own ledger form, on create and on
//! alter, and the MSME bank rates screen.
//!
//! The company is the sample company, opened by the app's worker and by a second program on the
//! same file. provenance: derived: what is checked is that the facts typed here are the ones kept.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::RawInput;
use ledgerly_api::{Api, Books, PartyTerms, ReportKind};
use ledgerly_app::screens::masters::party_terms::Stored;
use ledgerly_app::screens::masters::{LedgerDraft, MasterDraft, MastersScreen};
use ledgerly_app::screens::msme_bank_rates::{MsmeBankRatesScreen, rates_of};
use ledgerly_app::screens::msme_suppliers::EntryForm;
use ledgerly_app::shell::navigate::{self, MSME_BANK_RATES_KEY};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Decimal, FinancialYear, LedgerId, Outcome, Paise};
use ledgerly_model::{BankRate, EnterpriseClass, MsmeFact, MsmeHistory, ReservedGroup};
use time::OffsetDateTime;
use time::macros::date;

const SUPPLIER: &str = "Kaveri Packaging Pvt Ltd";

struct Rig {
    _dir: tempfile::TempDir,
    ctx: egui::Context,
    app: AppCtx,
    other: Api,
}

fn books_of(api: &Api) -> Books {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books")
    };
    books
}

impl Rig {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.ledgerly");
        let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
        let api = ledgerly_sample::create(&path, clock).unwrap();
        let other = Api::open(&path).unwrap();
        let app = AppCtx {
            books: Some(books_of(&api)),
            api: Some(ApiWorker::spawn(api).unwrap()),
            ..AppCtx::default()
        };
        Self {
            _dir: dir,
            ctx: egui::Context::default(),
            app,
            other,
        }
    }

    fn until<S: Screen>(&mut self, screen: &mut S, done: impl Fn(&S) -> bool) {
        let start = Instant::now();
        loop {
            self.ctx
                .run_ui(RawInput::default(), |ui| {
                    let _action = screen.ui(ui, &mut self.app);
                })
                .drop_without_applying_deltas();
            if done(screen) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Saves the open form and draws until the engine has answered.
    fn save(&mut self, screen: &mut MastersScreen) {
        screen.save(self.app.books.as_ref().unwrap()).unwrap();
        self.until(screen, |s| {
            s.error_text().is_some() || s.note_text() == Some("Saved.")
        });
    }

    fn stored(&mut self, name: &str) -> Option<(LedgerId, PartyTerms)> {
        self.other.catch_up().unwrap();
        let books = books_of(&self.other);
        let id = books.masters.ledgers.values().find(|l| l.name == name)?.id;
        let Outcome::Value(terms) = self.other.party_terms(id).unwrap() else {
            panic!("the terms are read")
        };
        Some((id, terms))
    }

    /// The supplier's alter form, once its stored facts are in it.
    fn altering(&mut self, id: LedgerId) -> MastersScreen {
        let mut screen = MastersScreen::altering_ledger(id);
        self.until(&mut screen, |s| {
            matches!(s.draft(), Some(MasterDraft::Ledger(d)) if matches!(d.terms.stored, Stored::Read(_)))
        });
        screen
    }
}

fn draft(screen: &mut MastersScreen) -> &mut LedgerDraft {
    let Some(MasterDraft::Ledger(d)) = screen.draft_mut() else {
        panic!("a ledger form is open")
    };
    d
}

fn typed_msme() -> EntryForm {
    EntryForm {
        from: "1-4-2026".to_owned(),
        class: Some(EnterpriseClass::Small),
        udyam: "udyam-kr-00-0000001".to_owned(),
        trader: Some(false),
        agreed_days: "30".to_owned(),
        ..EntryForm::default()
    }
}

fn fact(from: time::Date, class: EnterpriseClass) -> MsmeFact {
    MsmeFact {
        from,
        class,
        udyam: Some("UDYAM-KR-00-0000001".to_owned()),
        trader: Some(false),
        agreed_days: Some(30),
    }
}

#[test]
fn a_new_party_takes_its_limit_and_msme_details_from_the_form() {
    let mut rig = Rig::new();
    let mut screen = MastersScreen::new();
    let books = rig.app.books.clone().unwrap();
    screen.begin_create(&books).unwrap();
    let creditors = books
        .masters
        .groups
        .values()
        .find(|g| g.reserved == Some(ReservedGroup::SundryCreditors))
        .unwrap()
        .id;
    let d = draft(&mut screen);
    "Asha Papers".clone_into(&mut d.name);
    d.group = Some(creditors);
    "2,50,000".clone_into(&mut d.terms.limit);
    d.terms.count_post_dated = true;
    d.terms.msme = typed_msme();
    rig.save(&mut screen);
    assert_eq!(screen.error_text(), None);
    let small = fact(date!(2026 - 04 - 01), EnterpriseClass::Small);
    let (_, terms) = rig.stored("Asha Papers").unwrap();
    assert_eq!(
        terms,
        PartyTerms {
            // 2,50,000 rupees in paise.
            limit: Some(Paise::new(25_000_000)),
            check_overdue: false,
            count_post_dated: true,
            msme: MsmeHistory::new(vec![small]).unwrap(),
        }
    );
}

#[test]
fn an_altered_party_shows_what_is_stored_and_another_date_adds_an_entry() {
    let mut rig = Rig::new();
    let (id, _) = rig.stored(SUPPLIER).unwrap();
    let small = fact(date!(2026 - 04 - 01), EnterpriseClass::Small);
    let one = MsmeHistory::new(vec![small.clone()]).unwrap();
    assert_eq!(
        rig.other.set_msme_supplier(id, &one).unwrap(),
        Outcome::Value(())
    );

    let mut screen = rig.altering(id);
    let d = draft(&mut screen);
    assert_eq!(d.terms.msme.class, Some(EnterpriseClass::Small));
    assert_eq!(d.terms.limit, "");
    "1-10-2026".clone_into(&mut d.terms.msme.from);
    d.terms.msme.class = Some(EnterpriseClass::Medium);
    "75,000".clone_into(&mut d.terms.limit);
    rig.save(&mut screen);
    assert_eq!(screen.error_text(), None);
    let medium = fact(date!(2026 - 10 - 01), EnterpriseClass::Medium);
    let (_, terms) = rig.stored(SUPPLIER).unwrap();
    assert_eq!(terms.limit, Some(Paise::new(7_500_000)));
    assert_eq!(terms.msme.facts(), [small, medium]);
}

#[test]
fn a_limit_changed_by_another_user_meanwhile_is_not_undone_and_nothing_is_half_saved() {
    let mut rig = Rig::new();
    let (id, _) = rig.stored(SUPPLIER).unwrap();
    let mut screen = rig.altering(id);
    let d = draft(&mut screen);
    "Kaveri Renamed".clone_into(&mut d.name);
    "75,000".clone_into(&mut d.terms.limit);

    let hers = MsmeHistory::new(vec![fact(date!(2026 - 04 - 01), EnterpriseClass::Micro)]).unwrap();
    assert_eq!(
        rig.other.set_msme_supplier(id, &hers).unwrap(),
        Outcome::Value(())
    );
    rig.save(&mut screen);
    let why = screen.error_text().unwrap();
    assert!(why.contains("changed after it was opened here"), "{why}");
    assert_eq!(draft(&mut screen).terms.limit, "75,000", "still typed");
    assert!(rig.stored("Kaveri Renamed").is_none());
    let (_, terms) = rig.stored(SUPPLIER).unwrap();
    assert_eq!((terms.limit, terms.msme), (None, hers));
}

#[test]
fn msme_details_cleared_on_the_form_are_refused_with_the_place_to_delete_them() {
    let mut rig = Rig::new();
    let (id, _) = rig.stored(SUPPLIER).unwrap();
    let one = MsmeHistory::new(vec![fact(date!(2026 - 04 - 01), EnterpriseClass::Small)]).unwrap();
    assert_eq!(
        rig.other.set_msme_supplier(id, &one).unwrap(),
        Outcome::Value(())
    );
    let mut screen = rig.altering(id);
    draft(&mut screen).terms.msme = EntryForm::default();
    let books = rig.app.books.clone().unwrap();
    let refused = screen.save(&books).unwrap_err().text();
    assert!(refused.contains("MSME suppliers screen"), "{refused}");
    assert!(screen.is_form_open());
}

#[test]
fn bank_rates_are_typed_one_a_line_and_kept() {
    let mut rig = Rig::new();
    let mut screen = MsmeBankRatesScreen::new();
    rig.until(&mut screen, MsmeBankRatesScreen::is_read);
    screen.set_text("1-4-2025, 6.25\n9-2-2024, 6.75%");
    screen.save();
    // Typed while the save runs: it stays.
    let held = rig.app.api.as_ref().unwrap().hold();
    screen.set_text("1-4-2025, 6.25\n9-2-2024, 6.75%\n1-1-2026, 5.5");
    drop(held);
    rig.until(&mut screen, |s| !s.is_busy());
    assert_eq!(screen.notice(), Some("Bank rates saved."));
    assert!(screen.is_changed());
    assert!(screen.text().ends_with("5.5"));
    rig.other.catch_up().unwrap();
    let rate = |from, hundredths| BankRate {
        from,
        percent: Decimal::new(hundredths, 2),
    };
    assert_eq!(
        rig.other.msme_bank_rates().unwrap().rates(),
        [
            rate(date!(2024 - 02 - 09), 675),
            rate(date!(2025 - 04 - 01), 625)
        ]
    );
}

#[test]
fn a_line_that_is_no_rate_is_refused_by_name() {
    let fy = FinancialYear::containing(date!(2026 - 04 - 01)).unwrap();
    for bad in ["1-4, 6.25", "6.25", "1-4-2025 6.25", "1-4-2025, six"] {
        let why = rates_of(bad, fy).unwrap_err();
        assert!(why.contains(bad), "{why}");
    }
    assert!(rates_of("1-4-2025, 0", fy).is_err());
    assert!(rates_of("1-4-2025, 6\n1-4-2025, 7", fy).is_err());
    assert_eq!(rates_of("\n", fy).unwrap().rates(), []);
}

#[test]
fn the_palette_opens_the_rates_and_the_two_reports() {
    let rig = Rig::new();
    let entries = navigate::screen_entries(rig.app.books.as_ref());
    for title in [
        "MSME bank rates",
        "MSME interest on late payment",
        "MSME deductions on payment",
    ] {
        assert!(entries.iter().any(|e| e.title == title), "{title}");
    }
    assert!(navigate::screen_for_key(MSME_BANK_RATES_KEY, &rig.app).is_some());
    for (key, kind) in [
        ("msme-interest", ledgerly_api::AnalysisKind::MsmeInterest),
        ("msme-paid-later", ledgerly_api::AnalysisKind::MsmePaidLater),
    ] {
        let kind = ReportKind::Analysis(kind);
        assert_eq!(navigate::report_from_key(key), Some(kind.clone()));
        assert!(navigate::open_report(kind, &rig.app).is_ok());
    }
}
