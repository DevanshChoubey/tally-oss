//! S27: Alt+T on a receipt shows the engine's TCS at receipt on the sale of goods (1961
//! s.206C(1H)): the receipt, its part above Rs 50 lakh in the year and the tax, or why nothing is
//! collected. The same card as a sale's (`s27_tcs_sale_card`, mock `sales-invoice.tcs`).
//!
//! Provenance: `derived` from s.206C(1H) as cited in `ledgerly-tds/src/pack.rs`
//! (incometaxindia.gov.in/income-tax-act, read 2026-11-30). Metal Recyclers paid 40,00,000 on
//! 3 June 2024; a receipt of 25,00,000 on 1 July takes the year to 65,00,000: 15,00,000 above the
//! limit x 0.1% = 1,500.00. A receipt of 5,00,000 on 1 July in a year with no other receipt is
//! within the limit.
//!
//! Seen failing: written after the card's receipt rows, so checked by breaking them (the card
//! drawing "This sale" for a receipt, and `BelowThreshold` drawn as the buyer-deducted text): each
//! test failed, and passes with the code restored.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::ReceiptCollection;
use ledgerly_app::screens::voucher_entry::{DraftRow, LedgerRef, VoucherEntryScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{DrCr, FinancialYear, LedgerId, Outcome, SignedAmount};
use ledgerly_model::BaseVoucherKind;
use s25_tds_fixture::*;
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
/// A receipt of `rupees` from Metal Recyclers into State Bank on 1 July 2024, in a company that
/// is a seller in 2024-25 and collects from Metal Recyclers at receipt (not a specified person
/// under s.206CCA); `earlier` rupees were received on 3 June.
fn receipt_screen(earlier: i64, rupees: &str) -> (tempfile::TempDir, VoucherEntryScreen, AppCtx) {
    let mut company = company();
    company.books_begin = date!(2024 - 04 - 01);
    let mut details = deductor();
    details.seller_years.insert(2024, true);
    let (dir, mut api) = tds_file_with(&company, &details);
    assert_eq!(
        api.set_tcs_receipt_collection(SCRAP_BUYER, ReceiptCollection::Collect)
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.set_tcs_non_filer(SCRAP_BUYER, 2024, Some(false))
            .unwrap(),
        Outcome::Value(())
    );
    assert!(api.deductor_details(TaxKind::Tcs).unwrap().is_some());
    if earlier > 0 {
        let v = voucher(
            1,
            BaseVoucherKind::Receipt,
            date!(2024 - 06 - 03),
            vec![
                line(BANK, SignedAmount::dr(rs(earlier))),
                line(SCRAP_BUYER, SignedAmount::cr(rs(earlier))),
            ],
        );
        let Outcome::Value(v) = api.apply_tcs(v).unwrap() else {
            panic!()
        };
        post(&mut api, v);
    }
    let books = api.books().unwrap().value().unwrap().clone();
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Receipt)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2024).unwrap();
    let mut s = VoucherEntryScreen::open(&books, type_id, fy, date!(2024 - 07 - 01))
        .unwrap()
        .value()
        .unwrap();
    "01-07-2024".clone_into(&mut s.draft_mut().date_text);
    let rows: [(LedgerId, DrCr, &str); 2] = [
        (BANK, DrCr::Dr, "State Bank"),
        (SCRAP_BUYER, DrCr::Cr, "Metal Recyclers"),
    ];
    s.draft_mut().rows = rows
        .iter()
        .map(|(ledger, side, text)| DraftRow {
            ledger: Some(LedgerRef::Chosen(*ledger)),
            ledger_text: (*text).to_owned(),
            side: *side,
            amount_text: rupees.to_owned(),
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
    (dir, s, app)
}

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p == text)
}

#[test]
fn alt_t_shows_the_tcs_on_a_receipt_crossing_rs_50_lakh() {
    let (_dir, mut s, mut app) = receipt_screen(4_000_000, "2500000");
    let painted = alt_t_until(&mut s, &mut app, "Above ₹50 lakh in the year");
    for text in [
        "206C(1H)",
        "Sale of goods (at receipt)",
        "This receipt",
        "25,00,000.00",
        "Above ₹50 lakh in the year",
        "15,00,000.00",
        "1,500.00",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    assert!(!has(&painted, "This sale"), "{painted:?}");
    assert!(
        painted.iter().any(|p| p.starts_with("Saving posts")),
        "{painted:?}"
    );
}

#[test]
fn a_receipt_within_rs_50_lakh_says_why_nothing_is_collected() {
    let (_dir, mut s, mut app) = receipt_screen(0, "500000");
    let below = "No TCS: the year's receipts from this buyer are within ₹50 lakh.";
    let painted = alt_t_until(&mut s, &mut app, below);
    assert!(has(&painted, below), "{painted:?}");
    assert!(has(&painted, "5,00,000.00"), "{painted:?}");
}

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
