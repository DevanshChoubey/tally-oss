//! Round s111: previous employment, and the deductions and rent declared, on the employee form.
//!
//! provenance: derived, by hand. What an employee who joined during the year declares of an
//! earlier employer (Income-tax Act 2025 s.392(4)) is read as typed: "4,50,000.50" is 4,50,000.50
//! rupees, `4_50_000_50` paise. The payroll sample's employees by name are Arjun Rao, Meera Shah,
//! Ravi Patil.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

use std::path::PathBuf;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::rules::masters::PreviousEmployment;
use ledgerly_api::payroll::rules::tax_claims::{RentCity, RentPaid, TaxClaims, TaxDeclaration};
use ledgerly_app::screens::payroll::{
    ClaimsDraft, DeclarationDraft, PayMasterKind, PayrollFeed, PayrollScreen, PreviousDraft,
    RentDraft,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Outcome, Paise};
use ledgerly_sample::payroll::ARJUN;
use time::OffsetDateTime;
use time::macros::date;

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Runs frames until the screen is settled, `events` going in one of them.
fn settle(screen: &mut PayrollScreen, app: &mut AppCtx, events: &[Event]) {
    let ctx = egui::Context::default();
    let mut delivered = events.is_empty();
    for _ in 0..2000 {
        let send = !delivered && !screen.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _action = screen.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if send {
            delivered = true;
            continue;
        }
        if delivered && !screen.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn masters(s: &PayrollScreen) -> PayrollMasters {
    let PayrollFeed::Ready(d) = s.feed() else {
        panic!("{:?}", s.feed())
    };
    d.masters.clone()
}

/// The alter form of Arjun Rao, the first employee by name.
fn altering_arjun(name: &str) -> (PayrollScreen, AppCtx) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api =
        ledgerly_sample::payroll::create_payroll(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH))
            .unwrap();
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num7, Modifiers::NONE)]);
    for _ in 0..12 {
        if s.masters().kind() == PayMasterKind::Employees {
            break;
        }
        settle(&mut s, &mut app, &[key(Key::ArrowRight, Modifiers::ALT)]);
    }
    settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(s.masters().employee().is_some(), "no employee form opened");
    (s, app)
}

fn type_row(s: &mut PayrollScreen, year: &str, salary: &str, tax: &str) {
    s.masters_mut().employee_mut().unwrap().draft.previous = vec![PreviousDraft {
        tax_year: year.to_owned(),
        salary: salary.to_owned(),
        tax_deducted: tax.to_owned(),
    }];
}

#[test]
fn previous_employment_typed_on_the_form_is_stored_and_shown_again() {
    let (mut s, mut app) = altering_arjun("s111_previous_saved.ledgerly");
    type_row(&mut s, "2026-27", "4,50,000.50", "12,300");
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Arjun Rao"));
    let wanted = vec![PreviousEmployment {
        tax_year: 2026,
        salary: Paise::new(4_50_000_50),
        tax_deducted: Paise::new(12_300_00),
    }];
    assert_eq!(masters(&s).employees[&ARJUN].previous_employment, wanted);
    // Opened again and saved untouched, it stays.
    settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    let row = s.masters().employee().unwrap().draft.previous[0].clone();
    assert_eq!(row.tax_year, "2026-27");
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(masters(&s).employees[&ARJUN].previous_employment, wanted);
}

#[test]
fn a_row_that_does_not_read_is_refused_not_dropped() {
    // A year that is not one ("2026-28"), and a tax left empty: nothing is assumed.
    for (file, year, tax) in [
        ("s111_previous_year.ledgerly", "2026-28", "0"),
        ("s111_previous_tax.ledgerly", "2026-27", ""),
    ] {
        let (mut s, mut app) = altering_arjun(file);
        type_row(&mut s, year, "450000", tax);
        settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
        assert!(s.masters().employee().is_some(), "the form closed");
        assert_eq!(
            masters(&s).employees[&ARJUN].previous_employment,
            Vec::new()
        );
    }
}

#[test]
fn the_claims_typed_on_the_form_are_stored() {
    // provenance: derived, by hand: the amounts typed; an empty amount is none declared.
    let (mut s, mut app) = altering_arjun("s111_claims_saved.ledgerly");
    s.masters_mut().employee_mut().unwrap().draft.claims = ClaimsDraft {
        years: vec![DeclarationDraft {
            tax_year: "2026-27".to_owned(),
            investments: "1,20,000".to_owned(),
            health_parents: "40000".to_owned(),
            parents_senior: true,
            ..DeclarationDraft::default()
        }],
        rents: vec![RentDraft {
            from: "01-06-2026".to_owned(),
            monthly: "18,000".to_owned(),
            city: Some(RentCity::Pune),
        }],
    };
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Arjun Rao"));
    let wanted = TaxClaims {
        declarations: vec![TaxDeclaration {
            tax_year: 2026,
            investments: Paise::new(1_20_000_00),
            health_parents: Paise::new(40_000_00),
            parents_senior: true,
            ..TaxDeclaration::default()
        }],
        rents: vec![RentPaid {
            from: date!(2026 - 06 - 01),
            monthly: Paise::new(18_000_00),
            city: RentCity::Pune,
        }],
    };
    assert_eq!(masters(&s).employees[&ARJUN].tax_claims, wanted);
}

#[test]
fn a_rent_without_its_place_is_refused() {
    let (mut s, mut app) = altering_arjun("s111_claims_refused.ledgerly");
    s.masters_mut().employee_mut().unwrap().draft.claims.rents = vec![RentDraft {
        from: "01-06-2026".to_owned(),
        monthly: "18000".to_owned(),
        city: None,
    }];
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert!(s.masters().employee().is_some(), "the form closed");
    assert!(masters(&s).employees[&ARJUN].tax_claims.is_empty());
}
