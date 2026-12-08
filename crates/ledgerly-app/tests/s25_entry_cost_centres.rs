//! S25: cost-centre allocation on the voucher entry screen.
//!
//! The accounting product opens the Cost Allocations screen when the amount of a ledger with
//! cost centres applicable is accepted; each centre takes a part of the line, and the voucher
//! saves the parts under the line (read 2026-11-29:
//! `help.tallysolutions.com/tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/`). The mock is
//! `design/mock-v2/index.html` state `payment.cost-centres`.
//!
//! Provenance: `derived`. A payment of 6,500.00 for Freight inward split Pune 4,000.00 and
//! Nashik 2,500.00 (4,000 + 2,500 = 6,500) saves those two allocations in Primary Cost Category.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::voucher_entry::{Field, VoucherEntryScreen};
use ledgerly_core::{Clock, FinancialYear, Outcome, Paise};
use ledgerly_model::{BaseVoucherKind, Books, CostAllocation};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> Api {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s25_entry_cost_centres");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.ledgerly"));
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    ledgerly_sample::cost_centres::create_with_cost_centres(
        &path,
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn payment(b: &Books) -> VoucherEntryScreen {
    let t = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id;
    match VoucherEntryScreen::open(
        b,
        t,
        FinancialYear::april(2026).unwrap(),
        date!(2026 - 11 - 20),
    )
    .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// F5, the bank account, then Freight inward for 6,500.00 and Enter on the amount.
fn freight_line(b: &Books) -> VoucherEntryScreen {
    let mut s = payment(b);
    s.set_ledger_text(0, "Saptagiri Commercial Bank");
    s.submit(&b.masters);
    // Round s32: a bank account's Mode is required, then its Inst No. and Inst date (blank).
    if s.focus() == Field::Mode {
        "NEFT".clone_into(&mut s.draft_mut().mode_text);
        s.submit(&b.masters);
        s.submit(&b.masters);
        s.submit(&b.masters);
    }
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    s.set_ledger_text(1, "Freight inward");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Amount(1), "{:?}", s.error_text());
    s.set_amount_text(1, "6500");
    s.submit(&b.masters);
    s
}

fn centre(b: &Books, name: &str) -> ledgerly_core::CostCentreId {
    b.masters
        .cost_centres
        .values()
        .find(|c| c.name == name)
        .unwrap()
        .id
}

#[test]
fn enter_on_the_amount_of_a_cost_ledger_opens_its_cost_centres() {
    let api = sample("opens");
    let b = books(&api);
    let s = freight_line(&b);
    assert_eq!(s.focus(), Field::CostCentre(0), "{:?}", s.error_text());
    assert_eq!(
        s.cost_category_name(&b.masters).as_deref(),
        Some("Primary Cost Category")
    );
}

#[test]
fn the_parts_typed_are_saved_under_the_line() {
    let mut api = sample("saved");
    let b = books(&api);
    let mut s = freight_line(&b);
    s.set_cost_centre_text(0, "Pune");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::CostAmount(0), "{:?}", s.error_text());
    s.set_cost_amount_text(0, "4000");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::CostCentre(1), "{:?}", s.error_text());
    s.set_cost_centre_text(1, "nashik");
    s.submit(&b.masters);
    s.set_cost_amount_text(1, "2500");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::CostCentre(2));
    // Enter on an empty centre accepts the allocations; the next particulars line follows.
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Ledger(2), "{:?}", s.error_text());
    let v = match s
        .draft()
        .build_voucher(
            &b.masters,
            FinancialYear::april(2026).unwrap(),
            b.company.books_begin,
        )
        .unwrap()
    {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let category = b.masters.cost_categories.values().next().unwrap().id;
    assert_eq!(
        v.ledger_lines[1].cost,
        vec![
            CostAllocation {
                category,
                centre: centre(&b, "Pune"),
                amount: Paise::new(400_000),
            },
            CostAllocation {
                category,
                centre: centre(&b, "Nashik"),
                amount: Paise::new(250_000),
            },
        ]
    );
    let saved = match api.execute(Command::PostVoucher(v)).unwrap() {
        Outcome::Value(r) => r.posted.unwrap(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(saved.ledger_lines[1].cost.len(), 2);
}

#[test]
fn a_centre_not_in_the_category_is_refused_by_name() {
    let api = sample("unknown");
    let b = books(&api);
    let mut s = freight_line(&b);
    s.set_cost_centre_text(0, "Mumbai");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::CostCentre(0));
    assert_eq!(
        s.error_text(),
        Some("No cost centre 'Mumbai' in Primary Cost Category.")
    );
}

#[test]
fn parts_that_do_not_add_up_are_refused_by_the_engine_on_save() {
    let mut api = sample("short");
    let b = books(&api);
    let mut s = freight_line(&b);
    s.set_cost_centre_text(0, "Pune");
    s.submit(&b.masters);
    s.set_cost_amount_text(0, "4000");
    s.submit(&b.masters);
    s.submit(&b.masters);
    let v = match s
        .draft()
        .build_voucher(
            &b.masters,
            FinancialYear::april(2026).unwrap(),
            b.company.books_begin,
        )
        .unwrap()
    {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let err = api.execute(Command::PostVoucher(v)).unwrap_err();
    assert_eq!(
        err.to_string(),
        "line 2 cost centres: the allocations in 'Primary Cost Category' total 4,000.00, the line is 6,500.00; allocate the whole amount"
    );
}

#[test]
fn esc_in_the_cost_centres_goes_back_to_the_amount() {
    let api = sample("esc");
    let b = books(&api);
    let mut s = freight_line(&b);
    s.close_cost();
    assert_eq!(s.focus(), Field::Amount(1));
}

#[test]
fn enter_on_an_empty_first_centre_is_refused_because_the_line_must_be_allocated() {
    // derived: the popup says the parts must add up to the line; with no part nothing is
    // allocated, so the screen keeps the keyboard on the first centre and says why.
    let api = sample("empty");
    let b = books(&api);
    let mut s = freight_line(&b);
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::CostCentre(0));
    assert_eq!(
        s.error_text(),
        Some("Give the line to at least one cost centre; the parts must add up to 6,500.00.")
    );
}

/// A part typed in a foreign currency (round s26) is kept as its value in rupees: the cost
/// allocations of a line are parts of its rupee amount (`CostAllocation::amount` is in paise),
/// and the help's cost-centre page gives no foreign amount for a part. A pinning test of the
/// behaviour the s26 forex parser gave the amount fields: it passed when written, so it was not
/// seen failing.
// provenance: derived: $50 at 80 = 4,000.00 (the currency FAQ: the amount times the rate of
// exchange), and 4,000.00 + 2,500.00 = 6,500.00, the line.
#[test]
fn a_part_typed_in_a_foreign_currency_is_kept_as_its_rupee_value() {
    let api = sample("forex_part");
    let b = books(&api);
    let mut s = freight_line(&b);
    s.set_cost_centre_text(0, "Pune");
    s.submit(&b.masters);
    s.set_cost_amount_text(0, "$50 @ 80");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::CostCentre(1), "{:?}", s.error_text());
    s.set_cost_centre_text(1, "nashik");
    s.submit(&b.masters);
    s.set_cost_amount_text(1, "2500");
    s.submit(&b.masters);
    s.submit(&b.masters);
    let v = match s
        .draft()
        .build_voucher(
            &b.masters,
            FinancialYear::april(2026).unwrap(),
            b.company.books_begin,
        )
        .unwrap()
    {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(v.ledger_lines[1].cost[0].amount, Paise::new(400_000));
    assert!(v.rare.forex.is_empty(), "a part keeps no foreign amount");
}
