//! S27: Alt+T on a journal to a party outside India shows the engine's s.195 working (2025 Act
//! s.393(2) Table Sl. 17) as the mock's `journal.tds-abroad` shows it (design/mock-v2/index.html,
//! `tdsJournal`): the kind of income in place of the nature of payment, and income-tax,
//! surcharge and cess.
//!
//! Provenance: `derived` by hand from the Income-tax Act 2025 s.393(2) Table Sl. 17 and the
//! Finance Act 2026 First Schedule Part II item 1(b)(ii)(N), "the whole of the other income"
//! 30%, surcharge nil within one crore rupees for a firm, and s.3(16) cess 4%
//! (incometaxindia.gov.in, read 2026-12-01). The sample's earlier bills to Deccan Civil
//! Contractors are 45,000 + 25,000 + 40,000; this bill of 20,000 makes 1,30,000.00 for the year.
//! 20,000 x 30% = 6,000.00; cess 4% of 6,000.00 = 240.00; tax 6,240.00; Deccan is credited
//! 20,000 - 6,240 = 13,760.00.
//!
//! Seen failing: no "Kind of income" painted while the card showed the nature of payment for a
//! s.195 working.
//! Break-checked: with the cess row not pushed, the "Health and Education Cess" assertion
//! failed.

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
use ledgerly_sample::tds::{CONTRACT_CHARGES, CONTRACTOR};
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
        ledgerly_sample::tds::create_tds_abroad(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH))
            .unwrap();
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
fn alt_t_shows_the_s195_working_of_a_bill_to_a_party_outside_india() {
    let (mut s, mut app) = journal(
        "s27_tds_abroad_card.ledgerly",
        &[
            (CONTRACT_CHARGES, DrCr::Dr, "Contract charges"),
            (CONTRACTOR, DrCr::Cr, "Deccan Civil Contractors"),
        ],
    );
    let saving =
        "Saving posts TDS on contracts Cr 6,240.00 and Deccan Civil Contractors Cr 13,760.00.";
    let painted = alt_t_until(&mut s, &mut app, saving);
    for text in [
        "393(2) Sl. 17",
        "Kind of income",
        "Other income",
        "Firm, outside India: 30%",
        "1,30,000.00",
        "Income-tax",
        "6,000.00",
        "Surcharge",
        "0.00",
        "Health and Education Cess",
        "240.00",
        "6,240.00",
        saving,
    ] {
        assert!(
            painted.iter().any(|p| p == text),
            "no \"{text}\" in {painted:?}"
        );
    }
    for text in ["Nature of payment", "Payments to contractors"] {
        assert!(!painted.iter().any(|p| p == text), "{text} in {painted:?}");
    }
}
