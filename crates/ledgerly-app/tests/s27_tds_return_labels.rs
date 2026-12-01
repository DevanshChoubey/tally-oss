//! S27: the return tab's deductee table names why a row is not at the provision's rate: "Non-filer
//! (s.206AB)", "No PAN" or "Lower certificate" beside the rate (mock `tds.return`,
//! design/mock-v2/index.html `SCREENS.tds`).
//!
//! Provenance: `derived` from the Income-tax Act 1961 on incometaxindia.gov.in/income-tax-act,
//! as amended by the Finance Act 2024 (No. 2), read 2026-12-01: s.194C 2% for a firm; s.206AB the
//! higher of twice that or 5%: 5% (cited in `ledgerly-tds/tests/s27_non_filer.rs`); s.206AA 20%
//! without a PAN; s.197 a certificate's rate, here 1%. Bills of 1,00,000 in August 2024, quarter
//! 2 of 2024-25, the quarter the tab shows on 21 November 2024.
//!
//! Seen failing: the labels were drawn before these tests, so both passed as written; they were
//! checked by drawing the rate alone (the basis left off every row), and each failed with no
//! "5 Non-filer (s.206AB)" or "1 Lower certificate" painted.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::Api;
use ledgerly_api::tds::masters::{NatureCertificate, TdsLedgerRole};
use ledgerly_api::tds::rules::{DeducteeType, LowerCertificate, PayeeAge, TdsNature};
use ledgerly_app::screens::tds::{TdsScreen, TdsTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Decimal, Outcome, Rate};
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

/// Books from 1 April 2024.
fn books_2024() -> (tempfile::TempDir, Api) {
    let mut company = company();
    company.books_begin = date!(2024 - 04 - 01);
    tds_file_with(&company, &deductor())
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

/// The return tab on 21 November 2024, over the books in `api`.
fn return_tab(api: Api) -> Vec<String> {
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
    let mut s = TdsScreen::new(date!(2024 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let num3 = Event::Key {
        key: Key::Num3,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let painted = settle(&mut s, &mut app, &[num3]);
    assert_eq!(s.tab(), TdsTab::Return);
    painted
}

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p == text)
}

#[test]
fn a_specified_person_and_a_party_without_a_pan_are_named_beside_the_rate() {
    let (_dir, mut api) = books_2024();
    assert_eq!(
        api.set_tds_non_filer(BUILDER, 2024, Some(true)).unwrap(),
        Outcome::Value(())
    );
    let v = applied(
        &api,
        journal(1, date!(2024 - 08 - 01), CONTRACT, BUILDER, 100_000),
    );
    post(&mut api, v);
    let v = applied(
        &api,
        journal(
            2,
            date!(2024 - 08 - 02),
            CONTRACT,
            CONSULTANT_NO_PAN,
            100_000,
        ),
    );
    post(&mut api, v);
    let painted = return_tab(api);
    for text in [
        "5 Non-filer (s.206AB)",
        "5,000.00",
        "20 No PAN",
        "20,000.00",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
}

#[test]
fn a_lower_certificate_is_named_beside_the_rate() {
    let (_dir, mut api) = books_2024();
    let role = TdsLedgerRole::Deductee {
        deductee: DeducteeType::Firm,
        certificates: vec![NatureCertificate {
            nature: TdsNature::Contractor,
            certificate: LowerCertificate {
                number: "LDC0042".to_owned(),
                rate: Rate(Decimal::ONE),
                from: date!(2024 - 04 - 01),
                to: date!(2025 - 03 - 31),
            },
        }],
        age: PayeeAge::NotRecorded,
        // Setup: not a specified person in 2024-25, so the certificate governs.
        non_filer_years: std::collections::BTreeMap::from([(2024, false)]),
        non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
    };
    api.set_tds_ledger_role(BUILDER, Some(&role)).unwrap();
    let v = applied(
        &api,
        journal(1, date!(2024 - 08 - 01), CONTRACT, BUILDER, 100_000),
    );
    post(&mut api, v);
    let painted = return_tab(api);
    for text in ["1 Lower certificate", "1,000.00"] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
}
