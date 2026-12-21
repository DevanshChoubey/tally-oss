//! Round s110: the tax of a head at each of its rates adds up to the head's tax on the voucher.
//!
//! Provenance: `derived`, by hand from the rule in `rounded_shares`: half up on its own when that
//! adds up; else cut to the paisa, and the paise left to the largest fractions, the first first.

#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Decimal, Paise};
use ledgerly_gst::compute::rounded_shares;

fn shares(exact: &[&str], total: i64) -> Vec<i64> {
    let exact: Vec<Decimal> = exact.iter().map(|t| t.parse().unwrap()).collect();
    rounded_shares(&exact, Paise::new(total))
        .unwrap()
        .into_iter()
        .map(Paise::get)
        .collect()
}

#[test]
fn parts_that_add_up_are_rounded_on_their_own() {
    // 2.505 -> 2.51, 9.00 -> 9.00; the head 11.505 -> 11.51.
    assert_eq!(shares(&["2.505", "9"], 1_151), vec![251, 900]);
    assert_eq!(shares(&[], 0), Vec::<i64>::new());
}

#[test]
fn a_paisa_missing_goes_to_the_largest_fraction() {
    // 2.503 + 9.004 = 11.507 -> 11.51, and 2.50 + 9.00 = 11.50: the paisa goes to 9.004.
    assert_eq!(shares(&["2.503", "9.004"], 1_151), vec![250, 901]);
    // Equal fractions: the first.
    assert_eq!(shares(&["2.504", "9.004"], 1_151), vec![251, 900]);
}

#[test]
fn a_paisa_too_many_comes_off_the_smallest_fraction() {
    // 1.005 + 2.006 + 3.005 = 6.016 -> 6.02; on their own 1.01 + 2.01 + 3.01 = 6.03. Cut: 1.00 +
    // 2.00 + 3.00 = 6.00, two paise left: to 2.006, then to 1.005, the first of the equal ones.
    assert_eq!(
        shares(&["1.005", "2.006", "3.005"], 602),
        vec![101, 201, 300]
    );
}
