//! Round s111: what is typed while a form is being saved waits for the answer, and then goes to
//! the form as the save left it. One screen of each kind, drawn by the shell: a form that stays
//! open and is filled from the books after a save, a form that closes and may be followed by
//! another, a save kept in a ticket of its own, and a form emptied after a save.
//!
//! Provenance: derived. What is checked is which of the texts typed here are kept, not a worked
//! out amount. The worker is held while the save is asked for, so the typing falls in between.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s111_saves;

use egui::{Key, Modifiers};
use ledgerly_api::Command;
use ledgerly_app::screens::scenarios::ScenariosScreen;
use ledgerly_app::screens::setup::details::CompanyDetailsScreen;
use ledgerly_app::screens::setup::printing::InvoicePrintingScreen;
use ledgerly_app::screens::tds::{TdsScreen, TdsTab};
use ledgerly_core::Outcome;
use s111_saves::{CLOCK, Rig, rig};
use time::macros::date;

fn sample(path: &std::path::Path) -> ledgerly_api::Api {
    ledgerly_sample::create(path, CLOCK).unwrap()
}

#[test]
fn a_form_that_stays_open_keeps_what_is_typed_while_it_is_saved() {
    let mut r = rig(sample, InvoicePrintingScreen::default());
    for _ in 0..400 {
        r.frame(Vec::new());
        if r.screen().draft_mut().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // The first field that takes the text; the bank's list, before it, does not.
    let empty = r.screen().draft_mut().unwrap().clone();
    let mut first = empty.clone();
    for _ in 0..10 {
        r.first_text_field();
        r.text("One");
        first = r.screen().draft_mut().unwrap().clone();
        if first != empty {
            break;
        }
        r.press(Key::Tab, Modifiers::NONE);
    }
    assert!(first != empty, "nothing took the text");
    r.save_during(|r| r.text(" two"));
    assert_eq!(r.stored(|api| api.invoice_settings().unwrap()), first);
    let now = r.screen().draft_mut().unwrap().clone();
    assert!(now != first, "the later typing was replaced");
    // It is not saved yet, and the next save stores it.
    r.save_during(|_| ());
    assert_eq!(r.stored(|api| api.invoice_settings().unwrap()), now);
}

#[test]
fn a_form_opened_while_another_is_saved_is_open_afterwards_with_its_text() {
    let mut r = rig(sample, ScenariosScreen::new());
    r.until("the scenarios", |s| !s.is_busy());
    let books = r.stored(|api| api.books().unwrap().value().unwrap());
    let kind = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == ledgerly_model::BaseVoucherKind::Memorandum)
        .unwrap()
        .id;
    r.press(Key::C, Modifiers::ALT);
    {
        let mut screen = r.screen();
        let form = screen.form_mut().unwrap();
        "First".clone_into(&mut form.name);
        form.types.push(kind);
    }
    r.save_during(|r| {
        r.press(Key::C, Modifiers::ALT);
        r.text("Second");
    });
    let names: Vec<String> = r.stored(|api| {
        let all = api.scenarios().unwrap();
        all.into_iter().map(|s| s.name).collect()
    });
    assert_eq!(names, ["First"]);
    let mut screen = r.screen();
    let form = screen.form_mut().expect("the second form was closed");
    assert_eq!(form.name, "Second");
}

#[test]
fn the_companys_details_keep_what_is_typed_while_they_are_saved() {
    let mut r = rig(sample, CompanyDetailsScreen::default());
    let company = |r: &mut Rig<CompanyDetailsScreen>| {
        r.stored(|api| api.books().unwrap().value().unwrap().company.name)
    };
    let before = company(&mut r);
    r.frame(Vec::new());
    r.first_text_field();
    r.text("A");
    r.save_during(|r| r.text("B"));
    let first = company(&mut r);
    assert_eq!(first.len(), before.len() + 1, "{first}");
    r.save_during(|_| ());
    let second = company(&mut r);
    assert_eq!(second.len(), before.len() + 2, "{second}");
}

/// The Payment tab with its challan typed.
fn payment() -> Rig<TdsScreen> {
    let company = |path: &std::path::Path| ledgerly_sample::tds::create_tds(path, CLOCK).unwrap();
    let mut r = rig(company, TdsScreen::new(date!(2026 - 11 - 21)));
    r.until("read", |s| !s.busy());
    r.press(Key::Num2, Modifiers::NONE);
    r.until("read", |s| !s.busy());
    assert_eq!(r.screen().tab(), TdsTab::Payment);
    "NEFT".clone_into(&mut r.screen().form_mut().mode);
    for _ in 0..3 {
        r.frame(Vec::new());
        r.until("the draft", |s| !s.busy());
    }
    let mut screen = r.screen();
    let form = screen.form_mut();
    "0510308".clone_into(&mut form.bsr);
    "00057".clone_into(&mut form.number);
    "21-11-2026".clone_into(&mut form.challan_date);
    drop(screen);
    r
}

fn challan(r: &Rig<TdsScreen>) -> [String; 3] {
    let screen = r.screen();
    let form = screen.form();
    [&form.bsr, &form.number, &form.challan_date].map(Clone::clone)
}

#[test]
fn a_refused_stat_payment_keeps_its_challan_and_a_posted_one_empties_it() {
    let typed = ["0510308", "00057", "21-11-2026"];
    let mut r = payment();
    // Another program locks the period meanwhile, so the payment is refused.
    let locked = r.other.execute(Command::LockPeriod(date!(2026 - 11 - 30)));
    assert!(matches!(locked, Ok(Outcome::Value(_))), "{locked:?}");
    r.save_during(|_| ());
    r.until("the refusal", |s| !s.busy());
    assert_eq!(challan(&r), typed, "{:?}", r.screen().notice());

    let mut r = payment();
    r.save_during(|_| ());
    r.until("the payment", |s| !s.busy());
    let notice = r.screen().notice().unwrap_or_default().to_owned();
    assert!(notice.contains("posted"), "{notice}");
    assert_eq!(challan(&r), ["", "", ""]);
}
