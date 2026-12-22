//! S27: the statement file from the TDS screen (mock `tds.statement`, `tds.statement-refused`,
//! `tds.statement-written`) and the contact details of the TDS details form (mock
//! `tds.details`), design/mock-v2/index.html `SCREENS.tds`.
//!
//! Provenance: `derived`, as in `s27_tds_screen`. The TDS sample (crates/ledgerly-sample/src/
//! tds.rs) deducts 900.00 from Deccan Civil Contractors (a firm, PAN ZZZZZ0011Z) on 12 Aug 2026,
//! paid by PY/0001 with challan 00042, and 12,000.00 from Sahil Joshi & Associates (no PAN) on
//! 18 Sep 2026, not paid. July to September 2026 is quarter 2 of tax year 2026-27, under the
//! 2025 Act, so the statement is Form 140. Record layout from Protean's `Form Number 140 - 26Q -
//! Q1 to Q4_22072026.xlsx` (version 1.1, <https://tinpan.proteantech.in/downloads/e-tds/>, read
//! 2026-11-30): FH field 5 the file creation date ddmmyyyy, field 8 the TAN; CD after BH, one per
//! challan, each followed by its DD rows; DD field 8 the PAN (PANNOTAVBL when none), field 15 the
//! section code, 1024 for a contractor other than an individual or HUF.
//!
//! Seen failing: written before the screen had the contact fields or Ctrl+E, so they did not
//! compile (no `DetailsForm::branch`, no `statement_form_mut`). With `save_details` put back to
//! `Box::default()`, `saving_the_details_keeps_the_contact` failed with every contact field read
//! back empty; with the save of the engine's file stubbed out, the written-file test failed with
//! no notice.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::tds::{TdsScreen, TdsTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, LedgerId, Outcome};
use time::macros::{date, datetime};

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Noop
            | Shape::Circle(_)
            | Shape::Ellipse(_)
            | Shape::LineSegment { .. }
            | Shape::Path(_)
            | Shape::Rect(_)
            | Shape::Mesh(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Band(_)
            | Shape::Callback(_) => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// The TDS sample, made on 21 Nov 2026 at 10:00 IST, the date the screen reports on.
fn file(name: &str) -> Api {
    let path = path(name);
    let _removed = std::fs::remove_file(&path);
    let mut api =
        ledgerly_sample::tds::create_tds(&path, Clock::Fixed(datetime!(2026-11-21 04:30 UTC)))
            .unwrap();
    // The sample has no ledger for interest: an expense like the professional fees.
    let books = api.books().unwrap().value().unwrap();
    let fees = &books.masters.ledgers[&ledgerly_sample::tds::PROFESSIONAL_FEES];
    let mut interest = fees.clone();
    interest.id = LedgerId(900);
    INTEREST_LEDGER.clone_into(&mut interest.name);
    let made = api.execute(Command::CreateLedger(interest)).unwrap();
    assert!(matches!(made, Outcome::Value(_)), "{made:?}");
    api
}

/// The ledger the tests debit with interest on late tax.
const INTEREST_LEDGER: &str = "Interest on late TDS";

fn app(api: Api) -> AppCtx {
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
}

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Runs frames until the screen has its figures; `events` go in one frame, then frames run until
/// the screen is settled again. Returns what the last frame painted.
fn settle(screen: &mut TdsScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    for _ in 0..2000 {
        let send = !delivered && !screen.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 2000.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = screen.ui(ui, app);
        });
        painted = texts(&out.shapes);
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
    painted
}

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p == text)
}

fn ctrl(k: Key) -> Event {
    key(k, Modifiers::COMMAND)
}

#[test]
fn the_details_form_shows_the_stored_contact() {
    let mut app = app(file("s27_stmt_details_shown.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    for text in [
        "For the statement file",
        "Branch or division",
        "Responsible person's PAN",
        "Maharashtra",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    let d = s.details();
    assert_eq!(
        (
            d.branch.as_str(),
            d.responsible_state.as_str(),
            d.responsible_address.as_str()
        ),
        ("Chakan works", "27", "Chakan, Pune")
    );
}

#[test]
fn saving_the_details_keeps_the_contact() {
    let mut app = app(file("s27_stmt_details_saved.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    "Pune works".clone_into(&mut s.details_mut().branch);
    "Plot 4\nBhosari".clone_into(&mut s.details_mut().responsible_address);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Details saved."));
    // A new screen reads the details back from the books.
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut again, &mut app, &[]);
    settle(&mut again, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    let d = again.details();
    assert_eq!(
        (
            d.branch.as_str(),
            d.email.as_str(),
            d.responsible_address.as_str(),
            d.responsible_mobile.as_str()
        ),
        (
            "Pune works",
            "accounts@indrayani.example",
            "Plot 4\nBhosari",
            "9800000001"
        )
    );
}

#[test]
fn a_state_code_that_is_not_a_gst_state_is_refused() {
    let mut app = app(file("s27_stmt_details_state.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    "Maharashtra".clone_into(&mut s.details_mut().responsible_state);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(
        s.notice(),
        Some("The state code is the two-digit GST state code, such as 27 for Maharashtra.")
    );
}

#[test]
fn ctrl_e_asks_the_questions_and_nothing_is_chosen_until_answered() {
    let mut app = app(file("s27_stmt_questions.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num3, Modifiers::NONE)]);
    let painted = settle(&mut s, &mut app, &[ctrl(Key::E)]);
    for text in [
        "Statement file, Form 140, July to September 2026",
        "File sequence No.",
        "Regular statement filed for an earlier quarter",
        "Token No. of that statement",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    // Form 140 does not ask about changed addresses; Forms 26Q and 27EQ do.
    assert!(
        !has(&painted, "Deductor's address changed since the last return"),
        "{painted:?}"
    );
    let f = s.statement_form_mut().unwrap();
    assert_eq!((f.sequence.as_str(), f.earlier_regular), ("1", None));
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Answer each question first."));
    // The arrow keys answer the question: down is Yes, up is No.
    settle(&mut s, &mut app, &[key(Key::ArrowDown, Modifiers::NONE)]);
    assert_eq!(s.statement_form_mut().unwrap().earlier_regular, Some(true));
    settle(&mut s, &mut app, &[key(Key::ArrowUp, Modifiers::NONE)]);
    assert_eq!(s.statement_form_mut().unwrap().earlier_regular, Some(false));
    let painted = settle(&mut s, &mut app, &[key(Key::Escape, Modifiers::NONE)]);
    assert!(s.statement_form_mut().is_none());
    assert_eq!(s.tab(), TdsTab::Return);
    assert!(
        has(
            &painted,
            "Ctrl+E writes the statement file for the file validation utility."
        ),
        "{painted:?}"
    );
}

/// The one test of this file that answers save dialogs, so no other test takes its answer.
#[test]
fn the_file_is_refused_while_a_deduction_is_unpaid_and_written_once_it_is_paid() {
    let mut app = app(file("s27_stmt_written.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num3, Modifiers::NONE)]);
    settle(&mut s, &mut app, &[ctrl(Key::E)]);
    s.statement_form_mut().unwrap().earlier_regular = Some(false);
    let target = path("s27_stmt_written_Q2.txt");
    let _removed = std::fs::remove_file(&target);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(
        s.notice(),
        Some(
            "Statement file not written: correct these first: Voucher JV/0002: TDS deducted but \
             not paid."
        )
    );
    assert!(s.statement_form_mut().is_some(), "the form stays open");

    // September's 12,000.00 paid on 21 Nov 2026 with its challan.
    settle(&mut s, &mut app, &[key(Key::Num2, Modifiers::NONE)]);
    let form = s.form_mut();
    // Round s32: the payment from the bank names its transaction type.
    "NEFT".clone_into(&mut form.mode);
    "0510308".clone_into(&mut form.bsr);
    "00061".clone_into(&mut form.number);
    "21-11-2026".clone_into(&mut form.challan_date);
    // Round s110: a late payment's statement asks about its interest. derived, Income-tax Act 2025
    // s.398(3)(a)(ii): 1.5% "for every month or part of a month" from the date the tax was
    // deducted to the date it is paid. 18 Sep to 17 Oct is one month, to 17 Nov two, and 18 to 21
    // Nov a part of the third: 12,000.00 x 1.5% x 3 = 540.00. The calendar months touched
    // (September, October, November) are three as well. The bank pays 12,000 + 540 = 12,540.00.
    INTEREST_LEDGER.clone_into(&mut form.deposit.ledger);
    "540".clone_into(&mut form.deposit.interest);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Stat payment PY/0002 posted: 12,540.00."));

    settle(&mut s, &mut app, &[key(Key::Num3, Modifiers::NONE)]);
    settle(&mut s, &mut app, &[ctrl(Key::E)]);
    s.statement_form_mut().unwrap().earlier_regular = Some(false);
    ledgerly_app::ui::dialogs::script_save_file(target.clone());
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    let shown = ledgerly_app::ui::shown_path::shown_path(&target);
    assert_eq!(
        s.notice(),
        Some(
            format!(
                "Statement file written to {shown}. Check it with the file validation utility \
                 before filing."
            )
            .as_str()
        )
    );
    assert!(s.statement_form_mut().is_none(), "the form closes");
    let text = std::fs::read_to_string(&target).unwrap();
    let lines: Vec<&str> = text.split("\r\n").collect();
    assert_eq!(
        lines.len(),
        7,
        "FH, BH, two challans with a row each, then CR LF"
    );
    let fh: Vec<&str> = lines[0].split('^').collect();
    assert_eq!((fh[1], fh[4], fh[7]), ("FH", "21112026", "PNEI04521K"));
    let kinds: Vec<&str> = lines[1..6]
        .iter()
        .map(|l| l.split('^').nth(1).unwrap())
        .collect();
    assert_eq!(kinds, ["BH", "CD", "DD", "CD", "DD"]);
    let first: Vec<&str> = lines[3].split('^').collect();
    let second: Vec<&str> = lines[5].split('^').collect();
    assert_eq!((first[7], first[14]), ("ZZZZZ0011Z", "1024"));
    assert_eq!(second[7], "PANNOTAVBL");
    // The challan of 21 Nov, Form 140 CD fields 8 (tax), 9 (interest), 10 (fee), 12 (total), 17
    // (its number) and 19 (its date): 12,000 + 540 + 0 = 12,540.
    let cd: Vec<&str> = lines[4].split('^').collect();
    assert_eq!(
        (cd[7], cd[8], cd[9], cd[11], cd[16], cd[18]),
        (
            "12000.00", "540.00", "0.00", "12540.00", "00061", "21112026"
        )
    );
}
