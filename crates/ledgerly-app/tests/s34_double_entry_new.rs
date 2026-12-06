//! Round s34: Ctrl+H on a new payment or receipt changes the default single entry mode to double
//! entry mode and back (mock state `payment.double-entry`).
//!
//! Provenance (`derived`): the payment page says Ctrl+H changes the default single entry mode to
//! double entry mode, where each ledger is its own Dr or Cr line
//! (<https://help.tallysolutions.com/record-payment-transactions/>, read 2026-12-06). Rent of
//! 50,000.00 paid 45,000.00 from the bank and 5,000.00 in cash: debit 50,000.00, credits
//! 45,000.00 + 5,000.00 = 50,000.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_app::screens::voucher_entry::{DraftRow, LedgerRef, VoucherEntryScreen};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, DrCr, FinancialYear, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

fn books() -> (tempfile::TempDir, Books) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(b) = api.books().unwrap() else {
        panic!("books")
    };
    (dir, b)
}

fn ledger(b: &Books, name: &str) -> LedgerId {
    b.masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

/// A new payment of Rent 50,000.00 from the bank, typed in single entry mode.
fn rent_payment(b: &Books) -> VoucherEntryScreen {
    let t = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id;
    let Outcome::Value(mut s) =
        VoucherEntryScreen::open(b, t, fy(), date!(2026 - 11 - 21)).unwrap()
    else {
        panic!("the payment opens")
    };
    let row = |name: &str, side: DrCr, amount: &str| DraftRow {
        ledger: Some(LedgerRef::Chosen(ledger(b, name))),
        ledger_text: name.to_owned(),
        amount_text: amount.to_owned(),
        ..DraftRow::empty(side)
    };
    s.draft_mut().rows = vec![
        row("Saptagiri Commercial Bank A/c", DrCr::Cr, ""),
        row("Rent", DrCr::Dr, "50000"),
    ];
    // A bank account names its transaction type; in single entry mode it is typed in the head.
    "NEFT".clone_into(&mut s.draft_mut().mode_text);
    assert!(s.draft().is_single_entry());
    s
}

fn ctrl_h(s: &mut VoucherEntryScreen, b: &Books) {
    let mut app = AppCtx {
        books: Some(b.clone()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let input = RawInput {
        events: vec![Event::Key {
            key: Key::H,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        let _stay = s.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
}

#[test]
fn ctrl_h_on_a_new_payment_switches_it_to_double_entry_with_the_account_s_amount_typed() {
    let (_dir, b) = books();
    let mut s = rent_payment(&b);
    ctrl_h(&mut s, &b);
    assert!(s.draft().double_entry);
    assert!(!s.draft().is_single_entry());
    assert_eq!(s.draft().rows[0].amount_text, "50000.00");
    // Paid part from the bank and part in cash, each its own credit line.
    "45000".clone_into(&mut s.draft_mut().rows[0].amount_text);
    s.draft_mut().rows.push(DraftRow {
        ledger: Some(LedgerRef::Chosen(ledger(&b, "Cash"))),
        ledger_text: "Cash".to_owned(),
        amount_text: "5000".to_owned(),
        ..DraftRow::empty(DrCr::Cr)
    });
    let Outcome::Value(v) = s
        .draft()
        .build_voucher(&b.masters, fy(), date!(2026 - 04 - 01))
        .unwrap()
    else {
        panic!("built")
    };
    let on = |name: &str| {
        v.ledger_lines
            .iter()
            .find(|l| l.ledger == ledger(&b, name))
            .map(|l| l.amount)
    };
    assert_eq!(on("Rent"), Some(SignedAmount::dr(Paise::new(5_000_000))));
    assert_eq!(
        on("Saptagiri Commercial Bank A/c"),
        Some(SignedAmount::cr(Paise::new(4_500_000)))
    );
    assert_eq!(on("Cash"), Some(SignedAmount::cr(Paise::new(500_000))));
}

#[test]
fn ctrl_h_again_goes_back_to_single_entry_when_one_account_line_pays_the_rest() {
    let (_dir, b) = books();
    let mut s = rent_payment(&b);
    ctrl_h(&mut s, &b);
    ctrl_h(&mut s, &b);
    assert!(s.draft().is_single_entry());
    assert_eq!(s.draft().rows[0].amount_text, "");
}

#[test]
fn ctrl_h_does_not_go_back_to_single_entry_with_two_lines_paying() {
    let (_dir, b) = books();
    let mut s = rent_payment(&b);
    ctrl_h(&mut s, &b);
    s.draft_mut().rows.push(DraftRow {
        ledger: Some(LedgerRef::Chosen(ledger(&b, "Cash"))),
        ledger_text: "Cash".to_owned(),
        amount_text: "5000".to_owned(),
        ..DraftRow::empty(DrCr::Cr)
    });
    ctrl_h(&mut s, &b);
    assert!(s.draft().double_entry);
    assert!(s.error_text().is_some());
}

/// Ctrl+H back to single entry when the account's typed amount is not the other lines' total
/// would drop a figure the user typed: it is refused, saying why.
#[test]
fn ctrl_h_does_not_go_back_when_the_account_amount_is_not_the_total() {
    let (_dir, b) = books();
    let mut s = rent_payment(&b);
    ctrl_h(&mut s, &b);
    "45000".clone_into(&mut s.draft_mut().rows[0].amount_text);
    ctrl_h(&mut s, &b);
    assert!(s.draft().double_entry);
    assert_eq!(s.draft().rows[0].amount_text, "45000");
    assert!(s.error_text().is_some());
}

/// The bank details a single-entry payment takes in its head (Mode, Inst No., Inst date) go with
/// the account line into double entry mode, where each bank line asks them in its own popup, and
/// back again.
#[test]
fn ctrl_h_carries_the_account_s_mode_between_the_head_and_its_line() {
    let (_dir, b) = books();
    let mut s = rent_payment(&b);
    "UTR-4471".clone_into(&mut s.draft_mut().inst_no_text);
    ctrl_h(&mut s, &b);
    assert_eq!(s.draft().rows[0].bank.mode, "NEFT");
    assert_eq!(s.draft().rows[0].bank.inst_no, "UTR-4471");
    let built = s
        .draft()
        .build_voucher(&b.masters, fy(), date!(2026 - 04 - 01))
        .unwrap();
    assert!(matches!(built, Outcome::Value(_)), "{built:?}");
    ctrl_h(&mut s, &b);
    assert!(s.draft().is_single_entry());
    assert_eq!(s.draft().mode_text, "NEFT");
    assert_eq!(s.draft().inst_no_text, "UTR-4471");
}
