//! S24: the keyboard map lists F12, reverse charge on a purchase.
//!
//! Provenance: design/mock-v2/index.html, `KEYMAP`, "Inside a voucher": `['F12','F12','Reverse
//! charge on a purchase']` (the same key in the classic and standard columns). F12 on the purchase
//! sets "Applicable for Reverse Charge" for that purchase
//! (help.tallysolutions.com/gst-reverse-charge-mechanism/, read 2026-11-29), and the purchase key
//! bar lists it (`s23_rcm_purchase_screen.rs`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_app::screens::keymap_map::{ScreenKeyRow, layout};

#[test]
fn the_key_map_lists_f12_reverse_charge_inside_a_voucher() {
    // provenance: derived from the mock row quoted in the module doc.
    let groups = layout();
    let inside = groups
        .iter()
        .find(|g| g.title == "Inside a voucher")
        .expect("the Inside a voucher card");
    assert!(
        inside.screen_keys.contains(&ScreenKeyRow {
            keys: "F12",
            label: "Reverse charge on a purchase",
        }),
        "{:?}",
        inside.screen_keys
    );
    // Shown once on the whole map.
    let count = groups
        .iter()
        .flat_map(|g| g.screen_keys.iter())
        .filter(|r| r.keys == "F12")
        .count();
    assert_eq!(count, 1);
}
