//! Round s29, the table and number presentation system (UX review F-36, F-37, F-38, F-40).
//!
//! The review found zero balances written "0.00 Dr" (F-36), "none" in numeric and code columns
//! (F-37), a quantity "1060" with no grouping (F-38) and three date formats in the reports
//! (F-40). These tests pin the one rule each: an em dash for an empty value or a zero balance,
//! Indian grouping for quantities, and "1 Dec 2026" for a shown date.
//!
//! Provenance.
//! * Zero balance. The product's help documents no display for a zero balance: the Balance Sheet
//!   page (<https://help.tallysolutions.com/balance-sheet-tally/>, read 2026-12-01) only offers
//!   to hide accounts with a zero closing balance, and the Trial Balance F12 page
//!   (<https://help.tallysolutions.com/article/te9rel64/Reports/Display_Financial_Statements/F12_Config_in_Trial_Balance.htm>,
//!   listed 2026-12-01) is about which columns show. With no documented display, the look is
//!   ours, and follows the review: a zero has no Dr or Cr side and is shown as an em dash.
//! * Grouping: derived, Indian grouping puts the last three digits in one group and pairs to the
//!   left (thousand, lakh, crore), as amounts already are (`ledgerly_core::format`).
//! * Date: derived from the mock's one display format (`fmtDate`, "21 Nov 2026").

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_app::screens::report_view::generic::column_cell_text;
use ledgerly_app::screens::report_view::{ViewCell, amount_text, cell_text, date_text};
use ledgerly_app::ui::format::{self, EMPTY};
use ledgerly_core::{Decimal, Paise, Qty, SignedAmount};
use time::macros::date;

fn qty(n: i64) -> Qty {
    Qty(Decimal::new(n, 0))
}

#[test]
fn the_empty_glyph_is_an_em_dash() {
    assert_eq!(EMPTY, "\u{2014}");
}

#[test]
fn a_zero_balance_is_an_em_dash_and_has_no_side() {
    // F-36: Rupa Polymers closes at zero (shots/62-bs-group.png); its row read "0.00 Dr".
    assert_eq!(amount_text(SignedAmount::dr(Paise::ZERO)), EMPTY);
    assert_eq!(amount_text(SignedAmount::cr(Paise::ZERO)), EMPTY);
    assert_eq!(format::balance(SignedAmount::dr(Paise::ZERO)), EMPTY);
    assert_eq!(
        cell_text(&ViewCell::Amount(SignedAmount::dr(Paise::ZERO))),
        EMPTY
    );
    // An opening of zero in the Opening column of a group drill.
    assert_eq!(
        column_cell_text("Opening", &ViewCell::Amount(SignedAmount::dr(Paise::ZERO))),
        EMPTY
    );
    // A zero in a one-sided column (Debit) also has nothing to show.
    assert_eq!(
        column_cell_text("Debit", &ViewCell::Amount(SignedAmount::dr(Paise::ZERO))),
        EMPTY
    );
    // derived: a figure that is not zero keeps its side: 2,39,820.00 Cr (shots/62-bs-group.png).
    assert_eq!(
        amount_text(SignedAmount::cr(Paise::new(23_982_000))),
        "2,39,820.00 Cr"
    );
    assert_eq!(
        format::balance(SignedAmount::cr(Paise::new(23_982_000))),
        "2,39,820.00 Cr"
    );
}

#[test]
fn an_empty_cell_is_an_em_dash() {
    // F-37: an empty value is one glyph everywhere.
    assert_eq!(format::or_empty(""), EMPTY);
    assert_eq!(format::or_empty("  "), EMPTY);
    assert_eq!(format::or_empty("8413"), "8413");
}

#[test]
fn quantities_are_grouped_the_indian_way() {
    // F-38: shots/73-stock.png showed "1060".
    assert_eq!(format::quantity(qty(1060)), "1,060");
    assert_eq!(format::quantity(qty(125_000)), "1,25,000");
    assert_eq!(format::quantity(qty(12_345_678)), "1,23,45,678");
    assert_eq!(format::quantity(qty(70)), "70");
    assert_eq!(format::quantity(qty(-1060)), "-1,060");
    // derived: the decimals are the quantity's own, 1060.5 stays 1,060.5.
    assert_eq!(format::quantity(Qty(Decimal::new(10_605, 1))), "1,060.5");
    assert_eq!(cell_text(&ViewCell::Qty(qty(1060))), "1,060");
}

#[test]
fn a_shown_date_reads_1_dec_2026() {
    // F-40: one display format; the reports wrote 01-Dec-2026 and 2026-12-01.
    assert_eq!(date_text(date!(2026 - 12 - 01)), "1 Dec 2026");
    assert_eq!(
        cell_text(&ViewCell::Date(date!(2026 - 04 - 01))),
        "1 Apr 2026"
    );
    // An engine note that writes ISO dates is shown with the same format.
    assert_eq!(
        format::dates_in_text(
            "Opening is the balance at 2026-04-01; Debit and Credit are posted from then to 2026-12-01."
        ),
        "Opening is the balance at 1 Apr 2026; Debit and Credit are posted from then to 1 Dec 2026."
    );
    // Text that only looks like a date is left alone.
    assert_eq!(
        format::dates_in_text("GSTIN 2026-13-45x"),
        "GSTIN 2026-13-45x"
    );
}
