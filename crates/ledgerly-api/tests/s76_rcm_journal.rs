//! Round s76: the reverse-charge tax in the books: the liability journal (Stat Adjustment) and its
//! payment.
//!
//! Provenance: `derived`.
//! * Tax: GTA freight, SAC 996791 at 5 per cent, Karnataka supplier and place of supply, intra-State:
//!   CGST 2.5% and SGST 2.5% of the taxable value (the same derivation as `s68_rcm_documents.rs`,
//!   13/2017-CT(R) sl.1). 10,000.00 gives 250.00 each, 12,000.00 gives 300.00 each, 2,000.00 gives
//!   50.00 each. Two purchases: 250.00 + 300.00 = 550.00 = 55,000 paise of CGST and the same of SGST.
//! * The journal debits and credits the same tax ledgers ("Under By (Debit), select the tax ledgers"
//!   and "Under To (Credit), select the tax ledgers", help.tallysolutions.com/india-gst-inward-supply-rcm-tally/,
//!   read 2026-12-20), so every ledger's balance is unchanged by it and the sides are equal.
//! * The payment debits the tax ledgers and credits the bank (the page's Payment voucher of type
//!   "Recipient Liability"). Reverse-charge tax is paid in cash: CGST Act s.49(4).
//! * GSTR-3B reads the purchases, not journal lines, so the journal leaves it as it was.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command, RCM_ADJUSTMENT_KEY, RCM_PAYMENT_KEY};
use ledgerly_core::{DrCr, LedgerId, Month, Paise, Period};
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_model::{Ledger, ReservedGroup, TaxDetails, TaxLedgerKind, VoucherStatus};
use time::macros::date;

mod s71_fixture;
use s71_fixture::*;

const CGST: LedgerId = LedgerId(60);
const SGST: LedgerId = LedgerId(61);

fn with_tax_ledgers(api: &mut Api) {
    for (id, name, kind) in [
        (CGST, "CGST", TaxLedgerKind::Cgst),
        (SGST, "SGST", TaxLedgerKind::Sgst),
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
}

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn sides(v: &ledgerly_model::Voucher) -> Vec<(LedgerId, DrCr, i64)> {
    v.ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount.side, l.amount.amount.get()))
        .collect()
}

fn two_purchases() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = books();
    with_tax_ledgers(&mut api);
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

fn gstin() -> ledgerly_core::Gstin {
    gstin_of(COMPANY)
}

#[test]
fn the_draft_for_two_marked_purchases_credits_and_debits_the_same_tax_ledgers() {
    let (_dir, api) = two_purchases();
    let j = ok(api.rcm_journal(&gstin(), 2026, Month::October));
    assert_eq!(j.liability.central, Paise::new(55_000));
    assert_eq!(j.liability.state_ut, Paise::new(55_000));
    assert_eq!(j.liability.integrated, Paise::ZERO);
    assert_eq!(j.raised, Gstr3bTaxAmounts::default());
    assert_eq!(j.to_raise, j.liability);
    let draft = j.draft.unwrap();
    assert_eq!(draft.date, date!(2026 - 10 - 31));
    assert_eq!(
        sides(&draft),
        vec![
            (CGST, DrCr::Dr, 55_000),
            (SGST, DrCr::Dr, 55_000),
            (CGST, DrCr::Cr, 55_000),
            (SGST, DrCr::Cr, 55_000),
        ]
    );
    assert_eq!(
        draft
            .rare
            .extra
            .as_map()
            .get(RCM_ADJUSTMENT_KEY)
            .map(String::as_str),
        Some("2026-10")
    );
}

#[test]
fn the_posted_journal_leaves_gstr_3b_as_it_was_and_a_second_raise_offers_nothing() {
    let (_dir, mut api) = two_purchases();
    let before = format!("{:?}", ok(api.gstr3b(&gstin(), october())));
    let draft = ok(api.rcm_journal(&gstin(), 2026, Month::October))
        .draft
        .unwrap();
    let _ = ok(api.execute(Command::PostVoucher(draft)));
    let after = format!("{:?}", ok(api.gstr3b(&gstin(), october())));
    assert_eq!(before, after);
    let again = ok(api.rcm_journal(&gstin(), 2026, Month::October));
    assert_eq!(again.raised, again.liability);
    assert_eq!(again.to_raise, Gstr3bTaxAmounts::default());
    assert_eq!(again.draft, None);
}

#[test]
fn a_later_purchase_of_the_month_raises_only_the_difference() {
    // 2,000.00 more: CGST 50.00 = 5,000 paise and SGST 5,000.
    let (_dir, mut api) = two_purchases();
    let draft = ok(api.rcm_journal(&gstin(), 2026, Month::October))
        .draft
        .unwrap();
    let _ = ok(api.execute(Command::PostVoucher(draft)));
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
    let j = ok(api.rcm_journal(&gstin(), 2026, Month::October));
    assert_eq!(j.liability.central, Paise::new(60_000));
    assert_eq!(j.raised.central, Paise::new(55_000));
    assert_eq!(j.to_raise.central, Paise::new(5_000));
    assert_eq!(
        sides(&j.draft.unwrap()),
        vec![
            (CGST, DrCr::Dr, 5_000),
            (SGST, DrCr::Dr, 5_000),
            (CGST, DrCr::Cr, 5_000),
            (SGST, DrCr::Cr, 5_000),
        ]
    );
}

#[test]
fn a_month_before_the_registration_is_refused_with_the_workings_reason() {
    // The registration starts on 1 April 2026, so March 2026 is not worked out at all.
    let (_dir, api) = two_purchases();
    let reason = refusal(api.rcm_journal(&gstin(), 2026, Month::March));
    assert_ne!(reason, "");
}

#[test]
fn a_company_without_the_tax_ledgers_is_told_which_one_is_missing() {
    let (_dir, mut api) = books();
    post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let reason = refusal(api.rcm_journal(&gstin(), 2026, Month::October));
    assert!(reason.contains("no CGST tax ledger"), "{reason}");
}

#[test]
fn the_payment_clears_the_raised_liability() {
    let (_dir, mut api) = two_purchases();
    let draft = ok(api.rcm_journal(&gstin(), 2026, Month::October))
        .draft
        .unwrap();
    let _ = ok(api.execute(Command::PostVoucher(draft)));
    let pay = ok(api.rcm_payment_draft(2026, Month::October, BANK, date!(2026 - 11 - 15))).unwrap();
    assert_eq!(
        sides(&pay),
        vec![
            (CGST, DrCr::Dr, 55_000),
            (SGST, DrCr::Dr, 55_000),
            (BANK, DrCr::Cr, 110_000),
        ]
    );
    assert_eq!(
        pay.rare
            .extra
            .as_map()
            .get(RCM_PAYMENT_KEY)
            .map(String::as_str),
        Some("2026-10")
    );
    let _ = ok(api.execute(Command::PostVoucher(pay)));
    assert_eq!(
        ok(api.rcm_payment_draft(2026, Month::October, BANK, date!(2026 - 11 - 16))),
        None
    );
    let j = ok(api.rcm_journal(&gstin(), 2026, Month::October));
    assert_eq!(j.paid, j.raised);
}

#[test]
fn nothing_raised_means_nothing_to_pay() {
    let (_dir, api) = two_purchases();
    assert_eq!(
        ok(api.rcm_payment_draft(2026, Month::October, BANK, date!(2026 - 11 - 15))),
        None
    );
}

#[test]
fn an_unmarked_journal_on_the_tax_ledgers_raises_nothing() {
    // A journal of an old file carries no mark: it is not counted as the month's adjustment.
    let (_dir, mut api) = two_purchases();
    let mut plain_journal = ok(api.rcm_journal(&gstin(), 2026, Month::October))
        .draft
        .unwrap();
    plain_journal.rare.extra.remove(RCM_ADJUSTMENT_KEY);
    assert_eq!(plain_journal.rare.extra.as_map().len(), 0);
    let _ = ok(api.execute(Command::PostVoucher(plain_journal)));
    let j = ok(api.rcm_journal(&gstin(), 2026, Month::October));
    assert_eq!(j.raised, Gstr3bTaxAmounts::default());
    assert_eq!(j.to_raise, j.liability);
}

#[test]
fn a_month_with_blocked_credit_is_refused_with_its_reason_and_offers_no_draft() {
    // GTA freight 10,000.00 owes CGST and SGST 250.00 each; with the freight ledger marked
    // ineligible (s.17(5)) the 4(A)(3) credit is not claimable, so 4(A)(3) and 3.1(d) differ and
    // the adjustment, whose debit side is input credit, is not drafted. The pages say nothing of
    // blocked credit (help.tallysolutions.com/india-gst-inward-supply-rcm-tally/, read 2026-12-20).
    let (_dir, mut api) = two_purchases();
    let mut gta = ok(api.books()).masters.ledgers.get(&GTA).unwrap().clone();
    gta.ineligible_itc = Some(true);
    let _ = ok(api.execute(Command::AlterLedger(gta)));
    let reason = refusal(api.rcm_journal(&gstin(), 2026, Month::October));
    assert!(reason.contains("blocked or not claimable"), "{reason}");
}

#[test]
fn the_position_is_there_without_the_working_and_follows_the_payments() {
    // Raised 550.00 each (see the top), nothing paid: due 550.00 each; after the payment, none.
    let (_dir, mut api) = two_purchases();
    let draft = ok(api.rcm_journal(&gstin(), 2026, Month::October))
        .draft
        .unwrap();
    let _ = ok(api.execute(Command::PostVoucher(draft)));
    let p = ok(api.rcm_position(2026, Month::October));
    assert_eq!(p.raised.central, Paise::new(55_000));
    assert_eq!(p.paid, Gstr3bTaxAmounts::default());
    assert_eq!(p.due, p.raised);
    let pay = ok(api.rcm_payment_draft(2026, Month::October, BANK, date!(2026 - 11 - 15))).unwrap();
    let _ = ok(api.execute(Command::PostVoucher(pay)));
    let p = ok(api.rcm_position(2026, Month::October));
    assert_eq!(p.due, Gstr3bTaxAmounts::default());
    // A month with nothing marked is all zero, whatever its working says.
    let none = ok(api.rcm_position(2026, Month::March));
    assert_eq!(none.raised, Gstr3bTaxAmounts::default());
}
