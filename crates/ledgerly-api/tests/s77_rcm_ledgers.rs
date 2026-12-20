//! Round s77: the reverse-charge journal and its payment when a head has an input and an output
//! ledger.
//!
//! Provenance: `derived`.
//! * Tax: as `s76_rcm_journal.rs`: two GTA freight purchases, 10,000.00 and 12,000.00, SAC 996791
//!   at 5 per cent, intra-State: CGST 2.5% and SGST 2.5%, so 250.00 + 300.00 = 550.00 = 55,000
//!   paise of each head (13/2017-CT(R) sl.1).
//! * The page says "Under By (Debit), select the tax ledgers" and "Under To (Credit), select the
//!   tax ledgers" (help.tallysolutions.com/india-gst-inward-supply-rcm-tally/, read 2026-12-20):
//!   the user selects the ledger of each side. The debit side is the input credit, the credit
//!   side the liability; the payment debits the liability ledgers (CGST Act s.49(4): paid in
//!   cash).
//! * "Already raised" is the credit side of the marked journals added over a head's ledgers, and
//!   "paid" the debit side of the marked payments, so with the input ledgers debited and the
//!   output ledgers credited the month still shows 55,000 raised for each head.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command, HeadLedgers, RcmLedgers, RcmSide};
use ledgerly_core::{DrCr, LedgerId, Month, Paise};
use ledgerly_model::{Ledger, ReservedGroup, TaxDetails, TaxLedgerKind, VoucherStatus};
use time::macros::date;

mod s71_fixture;
use s71_fixture::*;

const IN_CGST: LedgerId = LedgerId(60);
const IN_SGST: LedgerId = LedgerId(61);
const OUT_CGST: LedgerId = LedgerId(62);
const OUT_SGST: LedgerId = LedgerId(63);

fn two_purchases_with_input_and_output_ledgers() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = books();
    for (id, name, kind) in [
        (IN_CGST, "Input CGST", TaxLedgerKind::Cgst),
        (IN_SGST, "Input SGST", TaxLedgerKind::Sgst),
        (OUT_CGST, "Output CGST", TaxLedgerKind::Cgst),
        (OUT_SGST, "Output SGST", TaxLedgerKind::Sgst),
    ] {
        let ledger = Ledger {
            tax: Some(TaxDetails {
                kind,
                rate_percent: None,
            }),
            ..plain(id, name, ReservedGroup::DutiesAndTaxes)
        };
        let _ = ok(api.execute(Command::CreateLedger(ledger)));
    }
    post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = post_purchase_of(
        &mut api,
        2,
        TRANSPORTER,
        "INV-2",
        VoucherStatus::Regular,
        1_200_000,
        false,
    );
    (dir, api)
}

fn chosen() -> RcmLedgers {
    RcmLedgers {
        debit: HeadLedgers {
            central: Some(IN_CGST),
            state_ut: Some(IN_SGST),
            ..HeadLedgers::default()
        },
        credit: HeadLedgers {
            central: Some(OUT_CGST),
            state_ut: Some(OUT_SGST),
            ..HeadLedgers::default()
        },
    }
}

fn sides(v: &ledgerly_model::Voucher) -> Vec<(LedgerId, DrCr, i64)> {
    v.ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount.side, l.amount.amount.get()))
        .collect()
}

fn gstin() -> ledgerly_core::Gstin {
    gstin_of(COMPANY)
}

#[test]
fn several_ledgers_a_head_ask_for_each_side_instead_of_refusing() {
    let (_dir, api) = two_purchases_with_input_and_output_ledgers();
    let j = ok(api.rcm_journal(&gstin(), 2026, Month::October));
    assert_eq!(j.draft, None);
    // CGST and SGST, each for the debit and the credit side, in the order the page lists them.
    let asked: Vec<_> = j
        .ask
        .iter()
        .map(|q| (q.head.as_str(), q.side, q.candidates.len()))
        .collect();
    assert_eq!(
        asked,
        vec![
            ("CGST", RcmSide::Debit, 2),
            ("CGST", RcmSide::Credit, 2),
            ("SGST or UTGST", RcmSide::Debit, 2),
            ("SGST or UTGST", RcmSide::Credit, 2),
        ]
    );
    assert_eq!(j.ask[0].candidates[0].id, IN_CGST);
    assert_eq!(j.ask[0].candidates[1].name, "Output CGST");
}

#[test]
fn the_journal_debits_the_input_ledgers_and_credits_the_output_ones_then_the_payment_debits_the_liability()
 {
    let (_dir, mut api) = two_purchases_with_input_and_output_ledgers();
    let j = ok(api.rcm_journal_with(&gstin(), 2026, Month::October, &chosen()));
    let draft = j.draft.unwrap();
    assert_eq!(
        sides(&draft),
        vec![
            (IN_CGST, DrCr::Dr, 55_000),
            (IN_SGST, DrCr::Dr, 55_000),
            (OUT_CGST, DrCr::Cr, 55_000),
            (OUT_SGST, DrCr::Cr, 55_000),
        ]
    );
    let _ = ok(api.execute(Command::PostVoucher(draft)));

    // Already raised is the credit side only: 55,000 of each head, not 110,000.
    let again = ok(api.rcm_journal_with(&gstin(), 2026, Month::October, &chosen()));
    assert_eq!(again.raised.central, Paise::new(55_000));
    assert_eq!(again.raised.state_ut, Paise::new(55_000));
    assert_eq!(again.draft, None);
    assert_eq!(again.ask, Vec::<ledgerly_api::RcmLedgerQuestion>::new());

    // The payment debits the ledgers the journal credited, without being told.
    let pay = ok(api.rcm_payment_draft(2026, Month::October, BANK, date!(2026 - 11 - 15))).unwrap();
    assert_eq!(
        sides(&pay),
        vec![
            (OUT_CGST, DrCr::Dr, 55_000),
            (OUT_SGST, DrCr::Dr, 55_000),
            (BANK, DrCr::Cr, 110_000),
        ]
    );
    let _ = ok(api.execute(Command::PostVoucher(pay)));
    let p = ok(api.rcm_position(2026, Month::October));
    assert_eq!(p.raised.central, Paise::new(55_000));
    assert_eq!(p.paid.central, Paise::new(55_000));
    assert_eq!(p.due.central, Paise::ZERO);
    assert_eq!(p.due.state_ut, Paise::ZERO);
}

#[test]
fn a_ledger_of_another_head_is_refused_for_a_side() {
    let (_dir, api) = two_purchases_with_input_and_output_ledgers();
    let mut wrong = chosen();
    wrong.debit.central = Some(IN_SGST);
    let reason = refusal(api.rcm_journal_with(&gstin(), 2026, Month::October, &wrong));
    assert!(
        reason.contains("'Input SGST' is not a CGST tax ledger"),
        "{reason}"
    );
}

#[test]
fn a_payment_after_journals_that_credited_two_ledgers_asks_which_to_debit() {
    // One journal credits the output ledgers, a later one (a purchase added after) credits the
    // input ledgers: the payment cannot tell which to debit and says so; given one, it debits it.
    let (_dir, mut api) = two_purchases_with_input_and_output_ledgers();
    let first = ok(api.rcm_journal_with(&gstin(), 2026, Month::October, &chosen()))
        .draft
        .unwrap();
    let _ = ok(api.execute(Command::PostVoucher(first)));
    // The journal took the next voucher id, 3.
    let _ = post_purchase_of(
        &mut api,
        4,
        TRANSPORTER,
        "INV-3",
        VoucherStatus::Regular,
        200_000,
        false,
    );
    // 2,000.00 more: 50.00 = 5,000 paise of each head, credited to the input ledgers this time.
    let mut other = chosen();
    other.credit.central = Some(IN_CGST);
    other.credit.state_ut = Some(IN_SGST);
    let second = ok(api.rcm_journal_with(&gstin(), 2026, Month::October, &other))
        .draft
        .unwrap();
    let _ = ok(api.execute(Command::PostVoucher(second)));
    let reason = refusal(api.rcm_payment_draft(2026, Month::October, BANK, date!(2026 - 11 - 15)));
    assert!(reason.contains("credit several CGST ledgers"), "{reason}");
    let liability = HeadLedgers {
        central: Some(OUT_CGST),
        state_ut: Some(OUT_SGST),
        ..HeadLedgers::default()
    };
    let pay = ok(api.rcm_payment_draft_with(
        2026,
        Month::October,
        BANK,
        date!(2026 - 11 - 15),
        &liability,
    ))
    .unwrap();
    // Raised 55,000 + 5,000 = 60,000 of each head, so 120,000 to the bank.
    assert_eq!(
        sides(&pay),
        vec![
            (OUT_CGST, DrCr::Dr, 60_000),
            (OUT_SGST, DrCr::Dr, 60_000),
            (BANK, DrCr::Cr, 120_000),
        ]
    );
}
