//! Round s29, UX review F-16: the palette's fuzzy ranking.
//!
//! The review typed "trial" and found "Bill of materials" and "Bank Reconciliation: ..." listed
//! under Trial Balance: their letters appear in order ("ma-t-e-r-i-a-l-s"), so the scattered match
//! made them rows. Its recommendation: rank prefix and word-start matches above scattered ones,
//! and match short names ("TB" for Trial Balance).
//!
//! Provenance: behaviour `derived` from that recommendation and the palette's tiers (`palette.rs`:
//! exact, prefix, word prefix, substring, then letters in order). The rule taken: letters in order
//! only make a row when no row matches better, so a scattered row never sits among real matches.
//! The short names are the ones the reports are commonly written as in India: TB, BS, P&L.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_app::keymap::classic;
use ledgerly_app::palette::{Palette, PaletteMode};
use ledgerly_app::shell::navigate::{host_entries, screen_entries};

fn palette(query: &str) -> Vec<String> {
    let mut entries = host_entries(&classic());
    entries.extend(screen_entries(None));
    let mut p = Palette::new();
    p.set_entries(entries);
    p.open(PaletteMode::OnTop);
    p.set_query(query);
    p.results().iter().map(|e| e.title.clone()).collect()
}

#[test]
fn trial_lists_trial_balance_and_no_scattered_rows() {
    // provenance: derived. "trial" is a prefix of "Trial balance" (800). "Bill of materials"
    // holds t, r, i, a, l only in order inside "materials" (a scattered match), so it is no row
    // while a real match exists.
    let rows = palette("trial");
    assert_eq!(
        rows.first().map(String::as_str),
        Some("Trial balance"),
        "{rows:?}"
    );
    assert!(!rows.iter().any(|r| r == "Bill of materials"), "{rows:?}");
}

#[test]
fn letters_in_order_still_find_a_row_when_nothing_matches_better() {
    // provenance: derived. "trbl" is no prefix, word prefix or substring of any title; in "trial
    // balance" its letters come in order (t, r, b, l), so Trial Balance is still found.
    let rows = palette("trbl");
    assert_eq!(
        rows.first().map(String::as_str),
        Some("Trial balance"),
        "{rows:?}"
    );
}

#[test]
fn short_names_find_their_reports() {
    // provenance: derived, the short names written above.
    for (short, title) in [
        ("tb", "Trial balance"),
        ("bs", "Balance sheet"),
        ("p&l", "Profit and loss"),
    ] {
        let rows = palette(short);
        assert_eq!(
            rows.first().map(String::as_str),
            Some(title),
            "{short}: {rows:?}"
        );
    }
}
