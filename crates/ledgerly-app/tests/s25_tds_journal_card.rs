//! S25: Alt+T on a journal shows the engine's TDS working before the voucher is saved, as the
//! mock's `journal.tds` shows it (design/mock-v2/index.html, `tdsJournal`).
//!
//! Provenance: `derived` by hand from the Income-tax Act 2025 s.393(1) Table Sl. 6(i)
//! (incometaxindia.gov.in, read 2026-11-29). In the TDS sample (crates/ledgerly-sample/src/tds.rs),
//! the contract bills to Deccan Civil Contractors (a firm, PAN given) for the year are
//! 45,000 + 25,000 + 40,000. A further bill of 20,000 makes 1,30,000.00 for the year, already over
//! Rs 1,00,000 with every earlier bill taxed, so it suffers 2% = 400.00 credited to "TDS on
//! contracts", and Deccan is credited 20,000 - 400 = 19,600.00. A journal with no line on a
//! nature-of-payment ledger has no TDS.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_app::screens::voucher_entry::{DraftRow, LedgerRef, VoucherEntryScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, DrCr, FinancialYear, LedgerId};
use ledgerly_model::BaseVoucherKind;
use ledgerly_sample::tds::{BANK, CONTRACT_CHARGES, CONTRACTOR};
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

/// A journal of 21 Nov 2026 on the TDS sample with `lines` (ledger, side, name), 20,000 each.
fn journal(name: &str, lines: &[(LedgerId, DrCr, &str)]) -> (VoucherEntryScreen, AppCtx) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api =
        ledgerly_sample::tds::create_tds(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let mut s = VoucherEntryScreen::open(&books, type_id, fy, date!(2026 - 11 - 21))
        .unwrap()
        .value()
        .unwrap();
    "21-11-2026".clone_into(&mut s.draft_mut().date_text);
    s.draft_mut().rows = lines
        .iter()
        .map(|(ledger, side, text)| DraftRow {
            ledger: Some(LedgerRef::Chosen(*ledger)),
            ledger_text: (*text).to_owned(),
            side: *side,
            amount_text: "20000".to_owned(),
            bills: Vec::new(),
            bills_done: false,
            cost: Vec::new(),
            cost_done: false,
            refs: Vec::new(),
            bank: ledgerly_app::screens::voucher_entry::BankText::default(),
            details_of: None,
        })
        .collect();
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (s, app)
}

/// Presses Alt+T, then runs frames until a frame paints `until`; returns that frame's texts.
fn alt_t_until(s: &mut VoucherEntryScreen, app: &mut AppCtx, until: &str) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    for i in 0..2000 {
        let events = if i == 1 {
            vec![Event::Key {
                key: Key::T,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::ALT,
            }]
        } else {
            Vec::new()
        };
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            events,
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay: ScreenAction = s.ui(ui, app);
        });
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if i > 1 && painted.iter().any(|p| p == until) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    painted
}

#[test]
fn alt_t_shows_the_tds_working_of_a_contract_bill() {
    let (mut s, mut app) = journal(
        "s25_tds_journal_card.ledgerly",
        &[
            (CONTRACT_CHARGES, DrCr::Dr, "Contract charges"),
            (CONTRACTOR, DrCr::Cr, "Deccan Civil Contractors"),
        ],
    );
    let saving =
        "Saving posts TDS on contracts Cr 400.00 and Deccan Civil Contractors Cr 19,600.00.";
    let painted = alt_t_until(&mut s, &mut app, saving);
    for text in [
        "393(1) Sl. 6(i)",
        "Payments to contractors",
        "Firm, PAN given: 2%",
        "20,000.00",
        "1,30,000.00",
        "400.00",
        saving,
    ] {
        assert!(
            painted.iter().any(|p| p == text),
            "no \"{text}\" in {painted:?}"
        );
    }
    let keys = s.keys(&app.tr);
    assert!(
        keys.iter()
            .any(|k| k.keys == "Alt+T" && k.label == "Work out TDS"),
        "{keys:?}"
    );
}

#[test]
fn a_journal_with_no_nature_of_payment_has_no_tds() {
    let (mut s, mut app) = journal(
        "s25_tds_journal_card_none.ledgerly",
        &[
            (BANK, DrCr::Dr, "Bhima Co-op Bank A/c"),
            (CONTRACTOR, DrCr::Cr, "Deccan Civil Contractors"),
        ],
    );
    let none = "No TDS on this voucher: no line is on a ledger with a nature of payment.";
    let painted = alt_t_until(&mut s, &mut app, none);
    assert!(painted.iter().any(|p| p == none), "{painted:?}");
    assert!(
        !painted.iter().any(|p| p.starts_with("Saving posts")),
        "{painted:?}"
    );
}
