//! Round s32: the Ledger Break-up opens in the app (mock state `cost-centres.ledger-breakup`).
//!
//! Provenance (`derived`):
//! - The product's Display > Cost Centres > Ledger Break-up asks for a ledger and shows the cost
//!   centres it was allocated to (help.tallysolutions.com/tally-prime/financial-controlling/
//!   cost-centre-or-profit-centre-tally/, read 2026-11-29, the source of
//!   `ledgerly-reports/src/cost_centres.rs`). The palette is the app's picker: one row per ledger
//!   with cost centres applicable, as it has one bank reconciliation row per bank.
//! - Freight inward's figures, by hand from the mock's `COST_ALLOC` (the cost-centre sample
//!   carries it): Pune Dr 7,500.00 and Nashik Dr 4,500.00, both under Branches, so Branches and
//!   the category are Dr 12,000.00; no credit.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Cell, ReportKind, default_report_params};
use ledgerly_app::palette::PaletteTarget;
use ledgerly_app::shell::navigate::{report_from_key, screen_entries};
use ledgerly_core::{Clock, Outcome, Paise, SignedAmount};
use ledgerly_model::Books;
use time::OffsetDateTime;

fn sample() -> (tempfile::TempDir, ledgerly_api::Api, Books) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::cost_centres::create_with_cost_centres(
        &dir.path().join("cost.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    (dir, api, books)
}

fn breakup_rows(books: &Books) -> Vec<(String, PaletteTarget)> {
    screen_entries(Some(books))
        .into_iter()
        .filter(|e| e.title.starts_with("Ledger Break-up: "))
        .map(|e| (e.title, e.target))
        .collect()
}

#[test]
fn the_palette_has_a_ledger_break_up_row_for_each_ledger_with_cost_centres() {
    let (_dir, _api, books) = sample();
    let id = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == name)
            .unwrap()
            .id
    };
    let row = |name: &str| {
        (
            format!("Ledger Break-up: {name}"),
            PaletteTarget::Report(format!("cost-ledger:{}", id(name).0)),
        )
    };
    // The three ledgers of the cost-centre sample, A to Z; no other ledger takes a row.
    assert_eq!(
        breakup_rows(&books),
        vec![
            row("Discount received"),
            row("Freight inward"),
            row("Staff welfare"),
        ]
    );
    assert_eq!(
        report_from_key(&format!("cost-ledger:{}", id("Freight inward").0)),
        Some(ReportKind::CostLedgerBreakup(id("Freight inward")))
    );
}

#[test]
fn a_company_without_cost_centres_has_no_break_up_row() {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("plain.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    assert_eq!(breakup_rows(&books), Vec::new());
}

#[test]
fn freight_inward_breaks_up_into_the_mock_s_centres() {
    let (_dir, api, books) = sample();
    let freight = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Freight inward")
        .unwrap()
        .id;
    let kind = ReportKind::CostLedgerBreakup(freight);
    let mut params = default_report_params(kind, &books).unwrap();
    let today = ledgerly_sample::today().unwrap();
    params.period = ledgerly_core::Period::new(books.company.fy_start, today).unwrap();
    params.as_of = today;
    let Outcome::Value(report) = api.report(&params).unwrap() else {
        panic!("report unsupported")
    };
    assert_eq!(report.title, "Ledger Break-up: Freight inward");
    let dr = |rupees: i64| Some(SignedAmount::dr(Paise::new(rupees * 100)));
    let got: Vec<(String, u8, Vec<Option<SignedAmount>>)> = report
        .rows
        .iter()
        .map(|r| {
            (
                r.label.clone(),
                r.depth,
                r.cells
                    .iter()
                    .map(|c| match c {
                        Cell::Amount(a) => Some(*a),
                        Cell::Empty => None,
                        other @ (Cell::Signed(_)
                        | Cell::Qty(_)
                        | Cell::Text(_)
                        | Cell::Date(_)
                        | Cell::Provisional { .. }
                        | Cell::Unsupported(_)) => panic!("unexpected cell {other:?}"),
                    })
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (
                "Primary Cost Category".to_owned(),
                0,
                vec![dr(12_000), None, dr(12_000)]
            ),
            ("Branches".to_owned(), 1, vec![dr(12_000), None, dr(12_000)]),
            ("Nashik".to_owned(), 2, vec![dr(4_500), None, dr(4_500)]),
            ("Pune".to_owned(), 2, vec![dr(7_500), None, dr(7_500)]),
        ]
    );
}
