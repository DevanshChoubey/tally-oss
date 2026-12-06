//! S27: the TDS screen's Challans tab (mock `tds.challans` and `tds.challan-reconcile`) and the
//! ledger role form of the Company and ledgers tab (mock `tds.role`, `tds.details`),
//! design/mock-v2/index.html `SCREENS.tds`.
//!
//! Challan Reconciliation (help.tallysolutions.com/tds-outstanding-challan/, read 2026-11-30):
//! the pending challans are listed, "Press F8 (Show All) to show all or pending challan", the BSR
//! Code, Challan No., Challan Date, Cheque/DD No. and Cheque/DD Date are entered for a payment and
//! Alt+R reconciles. Ledger roles (help.tallysolutions.com/create-tds-masters/, read 2026-11-30):
//! a party is a deductee of a deductee type, an expense ledger has a nature of payment.
//!
//! Provenance: `derived`, as in `s25_tds_screen`: the September deduction is JV/0002's 12,000.00
//! (20% of 60,000.00, no PAN), paid on 21 Nov 2026 by PY/0002; PY/0001 already carries challan
//! 00042 in the TDS sample (crates/ledgerly-sample/src/tds.rs).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::Api;
use ledgerly_app::screens::tds::{TdsScreen, TdsTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Outcome};
use time::OffsetDateTime;
use time::macros::date;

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

fn file(name: &str, enabled: bool) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    if enabled {
        ledgerly_sample::tds::create_tds(&path, clock).unwrap()
    } else {
        ledgerly_sample::tds::create_tds_not_enabled(&path, clock).unwrap()
    }
}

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
                egui::vec2(1280.0, 900.0),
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

/// The sample with September's deduction paid on 21 Nov 2026 by PY/0002, its challan left
/// blank; the screen is on the Challans tab.
fn paid_without_challan(name: &str) -> (AppCtx, TdsScreen, Vec<String>) {
    let mut app = app(file(name, true));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num2, Modifiers::NONE)]);
    // Round s32: the payment from the bank names its transaction type.
    "NEFT".clone_into(&mut s.form_mut().mode);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Stat payment PY/0002 posted: 12,000.00."));
    let painted = settle(&mut s, &mut app, &[key(Key::Num5, Modifiers::NONE)]);
    assert_eq!(s.tab(), TdsTab::Challans);
    (app, s, painted)
}

#[test]
fn the_challans_tab_lists_pending_payments_and_f8_shows_all() {
    let (mut app, mut s, painted) = paid_without_challan("s27_tds_challans.ledgerly");
    for text in ["PY/0002", "21 Nov 2026", "12,000.00", "Pending challans."] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    // PY/0001 has its challan, so it is not pending.
    assert!(!has(&painted, "PY/0001"), "{painted:?}");
    let all = settle(&mut s, &mut app, &[key(Key::F8, Modifiers::NONE)]);
    for text in ["PY/0001", "00042", "0510308", "PY/0002"] {
        assert!(has(&all, text), "no \"{text}\" in {all:?}");
    }
}

#[test]
fn enter_and_alt_r_reconcile_the_challan_of_a_payment() {
    let (mut app, mut s, _) = paid_without_challan("s27_tds_reconcile.ledgerly");
    let painted = settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::NONE)]);
    assert!(has(&painted, "Challan of PY/0002"), "{painted:?}");
    let form = s.challan_form_mut().unwrap();
    "0510308".clone_into(&mut form.bsr);
    "00061".clone_into(&mut form.number);
    "21-11-2026".clone_into(&mut form.date);
    "000012".clone_into(&mut form.cheque);
    "20-11-2026".clone_into(&mut form.cheque_date);
    let painted = settle(&mut s, &mut app, &[key(Key::R, Modifiers::ALT)]);
    assert_eq!(s.notice(), Some("Challan of PY/0002 reconciled."));
    assert!(s.challan_form_mut().is_none());
    assert!(!has(&painted, "PY/0002"), "{painted:?}");
    let all = settle(&mut s, &mut app, &[key(Key::F8, Modifiers::NONE)]);
    assert!(has(&all, "00061"), "{all:?}");
    // The table has no cheque column (mock `tds.challans`); the form opened again on PY/0002,
    // the second of every payment, shows the cheque entered.
    settle(
        &mut s,
        &mut app,
        &[
            key(Key::ArrowDown, Modifiers::NONE),
            key(Key::Enter, Modifiers::NONE),
        ],
    );
    let form = s.challan_form_mut().unwrap();
    assert_eq!(form.label, "PY/0002");
    assert_eq!(
        (form.cheque.as_str(), form.cheque_date.as_str()),
        ("000012", "20-11-2026")
    );
}

#[test]
fn a_challan_number_with_letters_is_refused_and_the_form_stays() {
    let (mut app, mut s, _) = paid_without_challan("s27_tds_reconcile_bad.ledgerly");
    settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::NONE)]);
    let form = s.challan_form_mut().unwrap();
    "05A0308".clone_into(&mut form.bsr);
    "00061".clone_into(&mut form.number);
    "21-11-2026".clone_into(&mut form.date);
    settle(&mut s, &mut app, &[key(Key::R, Modifiers::ALT)]);
    assert!(
        s.notice().is_some_and(|n| n.starts_with("BSR code:")),
        "{:?}",
        s.notice()
    );
    assert!(s.challan_form_mut().is_some());
}

#[test]
fn every_ledger_is_listed_and_its_role_is_altered_from_lists() {
    let mut app = app(file("s27_tds_role.ledgerly", true));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    // Ledgers without a role are listed too, and the deductor type is a list of every type.
    for text in [
        "Bhima Co-op Bank A/c",
        "Cash",
        "Individual/HUF, turnover within the limit",
        "Government",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    // By name: Bhima, Cash, Contract charges, Deccan Civil Contractors.
    let down = key(Key::ArrowDown, Modifiers::NONE);
    let painted = settle(
        &mut s,
        &mut app,
        &[
            down.clone(),
            down.clone(),
            down,
            key(Key::Enter, Modifiers::NONE),
        ],
    );
    for text in [
        "TDS role: Deccan Civil Contractors",
        "Not applicable",
        "Deductee type",
        "Other (AOP, BOI, trust and others)",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    // Tab to the deductee types, up from Firm to Company, and save.
    settle(
        &mut s,
        &mut app,
        &[
            key(Key::Tab, Modifiers::NONE),
            key(Key::ArrowUp, Modifiers::NONE),
        ],
    );
    let painted = settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(
        s.notice(),
        Some("TDS role of Deccan Civil Contractors saved.")
    );
    assert!(has(&painted, "Company"), "{painted:?}");
    assert!(
        !has(&painted, "TDS role: Deccan Civil Contractors"),
        "{painted:?}"
    );
}

#[test]
fn esc_closes_the_role_form_without_saving() {
    let mut app = app(file("s27_tds_role_esc.ledgerly", true));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    let open = settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::NONE)]);
    assert!(has(&open, "TDS role: Bhima Co-op Bank A/c"), "{open:?}");
    let painted = settle(&mut s, &mut app, &[key(Key::Escape, Modifiers::NONE)]);
    assert_eq!(s.tab(), TdsTab::Details);
    assert!(
        !has(&painted, "TDS role: Bhima Co-op Bank A/c"),
        "{painted:?}"
    );
    assert_eq!(s.notice(), None);
}

#[test]
fn the_stat_payment_lists_every_bank_to_pay_from() {
    // provenance: derived. With a second bank ledger the payment tab's "Paid from" is a list of
    // both banks, the first chosen (mock `tds.payment`), not one box that steps through them.
    let api = file("s27_tds_banks.ledgerly", true);
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let mut second = books
        .masters
        .ledgers
        .get(&ledgerly_sample::tds::BANK)
        .unwrap()
        .clone();
    second.id = ledgerly_core::LedgerId(0);
    "Saraswat Bank A/c".clone_into(&mut second.name);
    second.aliases.clear();
    let mut api = api;
    assert!(matches!(
        api.execute(ledgerly_api::Command::CreateLedger(second)),
        Ok(Outcome::Value(_))
    ));
    let mut app = app(api);
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num2, Modifiers::NONE)]);
    assert!(has(&painted, "Paid from"), "{painted:?}");
    assert!(has(&painted, "Bhima Co-op Bank A/c"), "{painted:?}");
    assert!(has(&painted, "Saraswat Bank A/c"), "{painted:?}");
}
