//! S27: Alt+T names the section behind a specified person's higher rate before 1-4-2025: s.206AB
//! on a TDS journal and s.206CCA on a TCS receipt, with the engine's rate.
//!
//! Provenance: `derived` from s.206AB and s.206CCA of the Income-tax Act 1961 as amended by the
//! Finance Act 2024 (No. 2), incometaxindia.gov.in/income-tax-act, read 2026-12-01 (cited in
//! `ledgerly-tds/tests/s27_non_filer.rs`). Shah Builders, a firm, is a specified person in
//! 2024-25: a contract bill of 1,00,000 on 1 August 2024 is at the higher of twice 2% or 5%: 5%,
//! 5,000.00. Metal Recyclers, a company, is a specified person in 2024-25 and pays 60,00,000 on
//! 1 July 2024: s.206C(1H) at the higher of twice 0.1% or 5%: 5% of the 10,00,000 above Rs 50
//! lakh, 50,000.00.
//!
//! Seen failing: `alt_t_names_s206ab_on_a_specified_deductee` failed with the TDS card drawing the
//! s.206CCA text for every non-filer basis. `alt_t_names_s206cca_on_a_specified_buyer` passed
//! against that and was checked by drawing the s.206AB text on the TCS card too (it failed).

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
use ledgerly_api::Api;
use ledgerly_api::tds::masters::ReceiptCollection;
use ledgerly_app::screens::voucher_entry::{DraftRow, LedgerRef, VoucherEntryScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{DrCr, FinancialYear, LedgerId, Outcome};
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

/// A `kind` voucher on `on` with `rows` (ledger, side, name), each of `rupees`, in `api`.
fn screen(
    api: Api,
    kind: BaseVoucherKind,
    on: time::Date,
    text: &str,
    rows: &[(LedgerId, DrCr, &str)],
    rupees: &str,
) -> (VoucherEntryScreen, AppCtx) {
    let books = api.books().unwrap().value().unwrap().clone();
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == kind)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2024).unwrap();
    let mut s = VoucherEntryScreen::open(&books, type_id, fy, on)
        .unwrap()
        .value()
        .unwrap();
    text.clone_into(&mut s.draft_mut().date_text);
    s.draft_mut().rows = rows
        .iter()
        .map(|(ledger, side, name)| DraftRow {
            ledger: Some(LedgerRef::Chosen(*ledger)),
            ledger_text: (*name).to_owned(),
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
    (s, app)
}

fn books_2024() -> (tempfile::TempDir, Api) {
    let mut company = company();
    company.books_begin = date!(2024 - 04 - 01);
    let mut details = deductor();
    details.seller_years.insert(2024, true);
    tds_file_with(&company, &details)
}

#[test]
fn alt_t_names_s206ab_on_a_specified_deductee() {
    let (_dir, mut api) = books_2024();
    assert_eq!(
        api.set_tds_non_filer(BUILDER, 2024, Some(true)).unwrap(),
        Outcome::Value(())
    );
    let (mut s, mut app) = screen(
        api,
        BaseVoucherKind::Journal,
        date!(2024 - 08 - 01),
        "01-08-2024",
        &[
            (CONTRACT, DrCr::Dr, "Contract Charges"),
            (BUILDER, DrCr::Cr, "Shah Builders"),
        ],
        "100000",
    );
    let want = "Firm, non-filer, s.206AB: 5%";
    let painted = alt_t_until(&mut s, &mut app, want);
    assert!(painted.iter().any(|p| p == want), "{painted:?}");
    assert!(painted.iter().any(|p| p == "5,000.00"), "{painted:?}");
}

#[test]
fn alt_t_names_s206cca_on_a_specified_buyer() {
    let (_dir, mut api) = books_2024();
    assert_eq!(
        api.set_tcs_receipt_collection(SCRAP_BUYER, ReceiptCollection::Collect)
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.set_tcs_non_filer(SCRAP_BUYER, 2024, Some(true))
            .unwrap(),
        Outcome::Value(())
    );
    let (mut s, mut app) = screen(
        api,
        BaseVoucherKind::Receipt,
        date!(2024 - 07 - 01),
        "01-07-2024",
        &[
            (BANK, DrCr::Dr, "State Bank"),
            (SCRAP_BUYER, DrCr::Cr, "Metal Recyclers"),
        ],
        "6000000",
    );
    let want = "Company, non-filer, s.206CCA: 5%";
    let painted = alt_t_until(&mut s, &mut app, want);
    assert!(painted.iter().any(|p| p == want), "{painted:?}");
    assert!(painted.iter().any(|p| p == "50,000.00"), "{painted:?}");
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
