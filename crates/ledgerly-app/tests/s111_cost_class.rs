//! Round s111: cost centre classes: kept in the company file, a line split by one, on the voucher
//! entry screen too.
//!
//! Provenance: `derived`. A class gives each cost centre a percentage of the line
//! (<https://help.tallysolutions.com/cost-centre-class/>, read 2026-12-25); the figures are worked
//! out by hand. The centres are the sample company's Pune and Nashik (`ledgerly_sample::cost_centres`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
#![allow(
    clippy::inconsistent_digit_grouping,
    reason = "amounts are written as rupees_paise and percentages as whole_hundredths"
)]

use ledgerly_api::{Api, Books, CostClass, CostClassPart, split_by_cost_class};
use ledgerly_app::screens::cost_classes::{ClassesState, CostClassesScreen, PartForm};
use ledgerly_app::screens::voucher_entry::{Field, VoucherEntryScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Decimal, FinancialYear, Outcome, Paise, Unsupported};
use ledgerly_model::BaseVoucherKind;
use time::OffsetDateTime;
use time::macros::date;

fn sample() -> (tempfile::TempDir, Api, Books) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let api = ledgerly_sample::cost_centres::create_with_cost_centres(&path, clock).unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    (dir, api, books)
}

/// A class of `parts`, each a centre and its percentage in hundredths.
fn class(books: &Books, name: &str, parts: &[(&str, i64)]) -> CostClass {
    let part = |&(centre, hundredths): &(&str, i64)| {
        let mut centres = books.masters.cost_centres.values();
        CostClassPart {
            centre: centres.find(|c| c.name == centre).unwrap().id,
            name: centre.to_owned(),
            percent: Decimal::new(hundredths, 2),
        }
    };
    CostClass {
        name: name.to_owned(),
        parts: parts.iter().map(part).collect(),
    }
}

fn refused(out: Outcome<()>) -> Unsupported {
    match out {
        Outcome::Unsupported(u) => u,
        Outcome::Value(()) => panic!("it was saved"),
    }
}

fn split(books: &Books, class: &CostClass, paise: i64) -> Option<Vec<i64>> {
    match split_by_cost_class(&books.masters, class, Paise::new(paise)) {
        Outcome::Value(parts) => Some(parts.iter().map(|p| p.amount.get()).collect()),
        Outcome::Unsupported(_) => None,
    }
}

#[test]
fn a_line_is_split_by_the_percentages_and_never_rounded() {
    let (_dir, _api, books) = sample();
    let half = class(&books, "Half", &[("Pune", 50_00), ("Nashik", 50_00)]);
    // 50% of Rs 100.00 is Rs 50.00 each.
    assert_eq!(split(&books, &half, 100_00), Some(vec![50_00, 50_00]));
    // 50% of Rs 100.01 is Rs 50.005: no whole paisa, so nothing is given.
    assert_eq!(split(&books, &half, 100_01), None);
    let other = class(&books, "Other", &[("Pune", 62_50), ("Nashik", 37_50)]);
    // 62.5% of 6,500.00 is 4,062.50, and 37.5% is 2,437.50.
    assert_eq!(
        split(&books, &other, 6_500_00),
        Some(vec![4_062_50, 2_437_50])
    );
}

#[test]
fn the_percentages_of_a_category_must_come_to_100() {
    let (_dir, mut api, books) = sample();
    // 60 + 30 = 90.
    let short = class(&books, "Short", &[("Pune", 60_00), ("Nashik", 30_00)]);
    let why = refused(api.set_cost_class(None, short).unwrap()).reason;
    assert!(why.contains("come to 90, not 100"), "{why}");
    let twice = class(&books, "Twice", &[("Pune", 50_00), ("Pune", 50_00)]);
    refused(api.set_cost_class(None, twice).unwrap());
    let none = class(&books, "None", &[("Pune", 100_00), ("Nashik", 0)]);
    refused(api.set_cost_class(None, none).unwrap());
    assert_eq!(api.cost_classes().unwrap(), []);
}

#[test]
fn a_class_is_kept_altered_and_removed() {
    let (_dir, mut api, books) = sample();
    let half = class(&books, "Half", &[("Pune", 50_00), ("Nashik", 50_00)]);
    let all = class(&books, "All Pune", &[("Pune", 100_00)]);
    for c in [&half, &all] {
        let saved = api.set_cost_class(None, c.clone()).unwrap();
        assert_eq!(saved, Outcome::Value(()));
    }
    assert_eq!(api.cost_classes().unwrap(), [all.clone(), half.clone()]);
    // A second class of the same name, whatever its capitals, is refused.
    let again = class(&books, "HALF", &[("Pune", 100_00)]);
    refused(api.set_cost_class(None, again.clone()).unwrap());
    // It can take the place of the first one.
    assert_eq!(
        api.set_cost_class(Some("Half"), again.clone()).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(api.cost_classes().unwrap(), [all.clone(), again]);
    assert_eq!(api.remove_cost_class("HALF").unwrap(), Outcome::Value(()));
    refused(api.remove_cost_class("HALF").unwrap());
    assert_eq!(api.cost_classes().unwrap(), [all]);
}

/// The id of a deleted centre can go to a new one, so a centre by another name is not taken for
/// the one the class was saved with.
#[test]
fn a_centre_by_another_name_is_not_used() {
    let (_dir, _api, mut books) = sample();
    let all = class(&books, "All Pune", &[("Pune", 100_00)]);
    let id = all.parts.first().unwrap().centre;
    assert_eq!(split(&books, &all, 100), Some(vec![100]));
    "Mumbai".clone_into(&mut books.masters.cost_centres.get_mut(&id).unwrap().name);
    assert_eq!(split(&books, &all, 100), None);
}

/// A payment of 6,500.00 for Freight inward, its cost centres open.
fn freight(books: &Books) -> VoucherEntryScreen {
    let mut types = books.masters.voucher_types.values();
    let payment = types.find(|t| t.base == BaseVoucherKind::Payment).unwrap();
    let fy = FinancialYear::april(2026).unwrap();
    let today = date!(2026 - 11 - 20);
    let Outcome::Value(mut s) = VoucherEntryScreen::open(books, payment.id, fy, today).unwrap()
    else {
        panic!("no payment screen");
    };
    let m = &books.masters;
    s.set_ledger_text(0, "Saptagiri Commercial Bank");
    s.submit(m);
    // The account's Mode is required, then its Inst No. and Inst date, left blank.
    "NEFT".clone_into(&mut s.draft_mut().mode_text);
    for _ in 0..3 {
        s.submit(m);
    }
    s.set_ledger_text(1, "Freight inward");
    s.submit(m);
    s.set_amount_text(1, "6500");
    s.submit(m);
    assert_eq!(s.focus(), Field::CostCentre(0), "{:?}", s.error_text());
    s
}

#[test]
fn a_class_fills_in_the_parts_of_a_line_and_enter_accepts_them() {
    let (_dir, _api, books) = sample();
    let mut s = freight(&books);
    let class = class(&books, "Branches", &[("Pune", 60_00), ("Nashik", 40_00)]);
    s.split_line_by(&books.masters, &class);
    // Past the two parts: 60% and 40% of 6,500.00 are 3,900.00 and 2,600.00.
    assert_eq!(s.focus(), Field::CostCentre(2), "{:?}", s.error_text());
    s.submit(&books.masters);
    assert_eq!(s.focus(), Field::Ledger(2), "{:?}", s.error_text());
    let fy = FinancialYear::april(2026).unwrap();
    let begin = books.company.books_begin;
    let Outcome::Value(v) = s.draft().build_voucher(&books.masters, fy, begin).unwrap() else {
        panic!("no voucher");
    };
    let line = v.ledger_lines.get(1).unwrap();
    let given: Vec<i64> = line.cost.iter().map(|c| c.amount.get()).collect();
    assert_eq!(given, [3_900_00, 2_600_00]);
}

#[test]
fn a_class_that_does_not_come_to_whole_paise_is_refused_on_the_line() {
    let (_dir, _api, books) = sample();
    let mut s = freight(&books);
    // 33.3333% of 6,500.00 is 2,166.6645.
    let part = |name, n| (name, n);
    let mut thirds = class(&books, "Thirds", &[part("Pune", 1), part("Nashik", 1)]);
    for (p, percent) in thirds.parts.iter_mut().zip([333_333, 666_667]) {
        p.percent = Decimal::new(percent, 4);
    }
    s.split_line_by(&books.masters, &thirds);
    assert!(
        s.error_text()
            .is_some_and(|e| e.contains("whole number of paise"))
    );
    assert_eq!(s.focus(), Field::CostCentre(0));
}

/// The screen: Alt+C, a name and two centres, Ctrl+A.
#[test]
fn a_class_is_made_on_the_screen() {
    let (_dir, api, books) = sample();
    let mut app = AppCtx {
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let mut screen = CostClassesScreen::new();
    let mut frames = |screen: &mut CostClassesScreen, key: Option<(egui::Key, egui::Modifiers)>| {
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
        let start = std::time::Instant::now();
        loop {
            let o = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
                let _action = screen.ui(ui, &mut app);
            });
            o.drop_without_applying_deltas();
            if !matches!(screen.state(), ClassesState::Loading) && !screen.is_busy() {
                return;
            }
            assert!(start.elapsed().as_secs() < 20, "timed out");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    frames(&mut screen, None);
    frames(&mut screen, Some((egui::Key::C, egui::Modifiers::ALT)));
    let wanted = class(&books, "Half", &[("Pune", 50_00), ("Nashik", 50_00)]);
    let form = screen.form_mut().unwrap();
    "Half".clone_into(&mut form.name);
    form.parts = wanted
        .parts
        .iter()
        .map(|p| PartForm {
            centre: Some(p.centre),
            percent: "50".to_owned(),
        })
        .collect();
    frames(&mut screen, Some((egui::Key::A, egui::Modifiers::COMMAND)));
    assert_eq!(screen.form_error(), None);
    assert_eq!(screen.classes(), [wanted]);
}
