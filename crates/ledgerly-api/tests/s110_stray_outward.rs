//! Round s110: a voucher that posts a sale's figures but is of a kind no return table reads is
//! named by GSTR-1, by its JSON and by GSTR-3B, never left out in silence (engineering rule A1).
//!
//! Provenance: `derived`. The figures by hand: a taxable value of 1,000.00 at 18 per cent, IGST
//! 180.00, so the customer is debited 1,180.00. CGST Act s.34(3) and (4)
//! (<https://cbic-gst.gov.in/hindi/CGST-bill-e.html>, read 2026-12-20): a debit note on a customer's
//! invoice is declared in the return of the month it is issued, so a return without it is wrong.
//! A return of goods to a supplier is the supplier's credit note and no outward supply.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Bucket, Command};
use ledgerly_core::{LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, LedgerLine, ReservedGroup, VoucherMode, VoucherStatus};
use s23_fixture::{
    COMPANY, IGST, KA_BUYER, MH_BUYER, PURCHASE, SALES, SUPPLIER, company_file, gstin_of, invoice,
    ok, plain,
};
use time::macros::date;

const BANK: LedgerId = LedgerId(50);
const COMMISSION: LedgerId = LedgerId(51);
const ROUND_OFF: LedgerId = LedgerId(52);

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn dr(ledger: LedgerId, paise: i64) -> LedgerLine {
    line(ledger, SignedAmount::dr(Paise::new(paise)))
}

fn cr(ledger: LedgerId, paise: i64) -> LedgerLine {
    line(ledger, SignedAmount::cr(Paise::new(paise)))
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// The books with one voucher of `base` numbered `X/0001`, dated 5 October 2026.
fn books_with(
    base: BaseVoucherKind,
    party: Option<LedgerId>,
    status: VoucherStatus,
    lines: Vec<LedgerLine>,
) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    for l in [
        plain(BANK, "Bank", ReservedGroup::BankAccounts),
        plain(
            COMMISSION,
            "Commission received",
            ReservedGroup::IndirectIncomes,
        ),
        plain(ROUND_OFF, "Round off", ReservedGroup::IndirectIncomes),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    let mut v = invoice(base, VoucherMode::AsVoucher, SUPPLIER, None, lines);
    v.party = party;
    v.status = status;
    v.number = Some("X/0001".into());
    ok(api.execute(Command::PostVoucher(v)));
    (dir, api)
}

/// GSTR-1 names the voucher with a reason holding `part`, and its JSON and GSTR-3B are refused.
fn assert_named(api: &Api, part: &str) {
    let gstin = gstin_of(COMPANY);
    let ret = ok(api.gstr1(&gstin, october()));
    let entry = ret
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(1))
        .unwrap();
    assert_eq!(entry.bucket, Bucket::NeedsCorrection, "{entry:?}");
    assert!(
        entry.reason.as_deref().unwrap_or("").contains(part),
        "{entry:?}"
    );
    assert!(!ret.is_complete());
    match api.gstr1_json(&gstin, october()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains(part), "{}", u.reason),
        Outcome::Value(json) => panic!("the voucher was left out in silence: {json}"),
    }
    match api.gstr3b(&gstin, october()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("X/0001"), "{}", u.reason),
        Outcome::Value(w) => panic!("GSTR-3B left the voucher out in silence: {w:?}"),
    }
}

/// The voucher is no GSTR-1 document and stops nothing.
fn assert_passes(api: &Api) {
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    let entry = ret
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(1))
        .unwrap();
    assert_eq!(entry.bucket, Bucket::NotRelevant, "{entry:?}");
    assert!(ret.is_complete());
}

// The tester's case: Dr customer 1,180.00, Cr Sales 1,000.00, Cr IGST 180.00, no mark.
#[test]
fn an_unmarked_debit_note_on_a_customer_is_named() {
    let (_dir, api) = books_with(
        BaseVoucherKind::DebitNote,
        Some(MH_BUYER),
        VoucherStatus::Regular,
        vec![dr(MH_BUYER, 118_000), cr(SALES, 100_000), cr(IGST, 18_000)],
    );
    assert_named(&api, "sales ledger `Sales`");
}

// The customer is charged with no sales ledger in the note: it is still not a purchase return.
#[test]
fn an_unmarked_debit_note_on_a_customer_to_an_income_ledger_is_named() {
    let (_dir, api) = books_with(
        BaseVoucherKind::DebitNote,
        Some(MH_BUYER),
        VoucherStatus::Regular,
        vec![
            dr(MH_BUYER, 118_000),
            cr(COMMISSION, 100_000),
            cr(IGST, 18_000),
        ],
    );
    assert_named(&api, "customer `Mh Buyer`");
}

// A purchase return: Dr supplier, Cr Purchases, Cr tax. Also from a party kept under customers,
// because the purchase ledger says what was returned (round s105: "the party alone decides
// nothing"), and a supplier's price cut booked to an income ledger.
#[test]
fn a_purchase_return_still_passes() {
    for (party, other) in [
        (SUPPLIER, PURCHASE),
        (KA_BUYER, PURCHASE),
        (SUPPLIER, COMMISSION),
    ] {
        let (_dir, api) = books_with(
            BaseVoucherKind::DebitNote,
            Some(party),
            VoucherStatus::Regular,
            vec![dr(party, 118_000), cr(other, 100_000), cr(IGST, 18_000)],
        );
        assert_passes(&api);
    }
}

// The same sale kept in a journal, in a receipt from the bank, and as commission in a journal.
#[test]
fn a_sale_kept_in_an_accounts_voucher_is_named() {
    let cases = [
        (BaseVoucherKind::Journal, MH_BUYER, SALES, "`Sales`"),
        (BaseVoucherKind::Receipt, BANK, SALES, "`Sales`"),
        (
            BaseVoucherKind::Journal,
            BANK,
            COMMISSION,
            "`Commission received`",
        ),
    ];
    for (base, debit, credit, part) in cases {
        let (_dir, api) = books_with(
            base,
            None,
            VoucherStatus::Regular,
            vec![dr(debit, 118_000), cr(credit, 100_000), cr(IGST, 18_000)],
        );
        assert_named(&api, part);
    }
}

// Tax written off a customer by journal: Dr IGST 180.00, Cr customer 180.00 lowers output tax.
#[test]
fn tax_taken_off_a_customer_by_journal_is_named() {
    let (_dir, api) = books_with(
        BaseVoucherKind::Journal,
        None,
        VoucherStatus::Regular,
        vec![dr(IGST, 18_000), cr(MH_BUYER, 18_000)],
    );
    assert_named(&api, "`Mh Buyer`");
}

// None of these is a supply: a payment of tax, a purchase kept in a journal with a round-off, and
// a payment of tax rounded to the rupee.
#[test]
fn entries_that_are_no_supply_still_pass() {
    let cases = [
        (
            BaseVoucherKind::Payment,
            vec![dr(IGST, 18_000), cr(BANK, 18_000)],
        ),
        (
            BaseVoucherKind::Journal,
            vec![
                dr(PURCHASE, 100_040),
                dr(IGST, 18_000),
                cr(SUPPLIER, 118_000),
                cr(ROUND_OFF, 40),
            ],
        ),
        (
            BaseVoucherKind::Payment,
            vec![dr(IGST, 18_040), cr(BANK, 18_000), cr(ROUND_OFF, 40)],
        ),
    ];
    for (base, lines) in cases {
        let (_dir, api) = books_with(base, None, VoucherStatus::Regular, lines);
        assert_passes(&api);
    }
}
