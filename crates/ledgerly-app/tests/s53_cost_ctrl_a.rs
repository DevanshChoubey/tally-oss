//! Round s53: Ctrl+A inside the cost centre allocations popup of the voucher entry screen.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::Api;
use ledgerly_app::screens::voucher_entry::{Field, VoucherEntryScreen};
use ledgerly_core::{Clock, FinancialYear, Outcome, Paise};
use ledgerly_model::{BaseVoucherKind, Books, CostAllocation};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> Api {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s53_cost_ctrl_a");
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

/// Round s53: Ctrl+A in the cost centre allocations saves that screen, not the voucher; a second
/// Ctrl+A saves the voucher. The product's payment page: "Press Ctrl+A to save the Cost Centre
/// Allocations screen", then "Press Ctrl+A to save the Payment voucher"
/// (help.tallysolutions.com/allocate-payments-to-cost-centre/, read 2026-12-08). Found beside the
/// round s53 capture `payment.alter-cost-categories`: Ctrl+A in the popup asked for the whole
/// voucher and was refused because the parts were not accepted.
#[test]
fn ctrl_a_in_the_cost_centres_accepts_them_and_a_second_saves_the_voucher() {
    let api = sample("accept");
    let b = books(&api);
    let mut s = freight_line(&b);
    s.set_cost_centre_text(0, "Pune");
    s.submit(&b.masters);
    s.set_cost_amount_text(0, "4000");
    s.submit(&b.masters);
    s.set_cost_centre_text(1, "Nashik");
    s.submit(&b.masters);
    s.set_cost_amount_text(1, "2500");
    // Ctrl+A on Nashik's amount.
    s.save(&b.masters);
    assert!(
        s.take_save_request().is_none(),
        "the voucher was saved with the popup open"
    );
    assert!(
        !matches!(
            s.focus(),
            Field::CostCentre(_) | Field::CostAmount(_) | Field::CostCategory
        ),
        "the popup is still open: {:?} {:?}",
        s.focus(),
        s.error_text()
    );
    s.save(&b.masters);
    let v = s
        .take_save_request()
        .expect("the second Ctrl+A saves the voucher");
    // provenance: derived. The freight line of 6,500.00 split as typed: 4,000.00 and 2,500.00.
    let parts: Vec<(ledgerly_core::CostCentreId, Paise)> = v.ledger_lines[1]
        .cost
        .iter()
        .map(|c: &CostAllocation| (c.centre, c.amount))
        .collect();
    assert_eq!(
        parts,
        [
            (centre(&b, "Pune"), Paise::new(400_000)),
            (centre(&b, "Nashik"), Paise::new(250_000))
        ]
    );
}
