//! Round s111, review: a payment entered while the supplier was not yet kept bill by bill has no
//! bill reference at all. It is tied to no bill, so it may have paid the invoice, and the amount not
//! paid cannot be told.
//!
//! Provenance: `derived`. CGST Rules, Rule 37(1) (CBIC tax information portal, read 2026-11-27, as
//! in `s23_rule37_bills.rs`) reverses credit in proportion to "the amount not paid". That test file
//! has the same rule for a payment marked On Account.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{LedgerId, Outcome, Paise, SignedAmount, VoucherId, VoucherTypeId};
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_gst::itc_conditions::unpaid_invoice_from_bills;
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, LedgerLine, LineRare, Voucher, VoucherMode,
    VoucherRare, VoucherStatus,
};
use time::Date;
use time::macros::date;

const SUPPLIER: LedgerId = LedgerId(7);
const OTHER: LedgerId = LedgerId(8);

/// `amount` on the supplier's ledger with `bills`, the other side on another ledger.
fn voucher(id: u64, on: Date, amount: SignedAmount, bills: Vec<BillAllocation>) -> Voucher {
    let line = |ledger, amount, bills: Vec<BillAllocation>| LedgerLine {
        ledger,
        amount,
        bills: bills.into(),
        cost: vec![].into(),
        rare: LineRare::new(),
    };
    let against = SignedAmount::from_signed(amount.to_signed().unwrap().checked_neg().unwrap());
    Voucher {
        id: VoucherId(id),
        type_id: VoucherTypeId(1),
        number: Some(id.to_string().into()),
        rare: VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: Some(SUPPLIER),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: Some(on),
        narration: Box::default(),
        ledger_lines: vec![
            line(SUPPLIER, amount, bills),
            line(OTHER, against.unwrap(), vec![]),
        ]
        .into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
}

fn reference(kind: BillRefKind, amount: SignedAmount) -> Vec<BillAllocation> {
    vec![BillAllocation {
        kind,
        name: "INV-1".to_owned(),
        due_date: None,
        credit_days: None,
        amount,
    }]
}

/// The reason a purchase of 1,180.00 of 12 January 2026 has with `other`, or `None` for a figure.
fn refused(kind: BaseVoucherKind, other: &Voucher) -> Option<String> {
    let owed = SignedAmount::cr(Paise::new(118_000));
    let purchase = voucher(
        1,
        date!(2026 - 01 - 12),
        owed,
        reference(BillRefKind::New, owed),
    );
    let itc = Gstr3bTaxAmounts {
        integrated: Paise::new(18_000),
        central: Paise::ZERO,
        state_ut: Paise::ZERO,
        cess: Paise::ZERO,
    };
    match unpaid_invoice_from_bills(&purchase, SUPPLIER, [(kind, other)], itc).unwrap() {
        Outcome::Value(_) => None,
        Outcome::Unsupported(u) => Some(u.reason),
    }
}

#[test]
fn a_payment_without_any_bill_reference_may_have_paid_the_invoice() {
    let paid = SignedAmount::dr(Paise::new(118_000));
    let whole = voucher(2, date!(2026 - 02 - 01), paid, Vec::new());
    let why = refused(BaseVoucherKind::Payment, &whole).unwrap();
    assert!(why.contains("on account"), "{why}");
    // 400.00 of it against the bill leaves 780.00 tied to none.
    let part = reference(BillRefKind::Against, SignedAmount::dr(Paise::new(40_000)));
    let part = voucher(3, date!(2026 - 02 - 01), paid, part);
    let why = refused(BaseVoucherKind::Payment, &part).unwrap();
    assert!(why.contains("on account"), "{why}");
}

#[test]
fn an_earlier_credit_without_a_reference_pays_nothing() {
    let owed = SignedAmount::cr(Paise::new(50_000));
    let bought = voucher(2, date!(2025 - 12 - 01), owed, Vec::new());
    assert_eq!(refused(BaseVoucherKind::Purchase, &bought), None);
}
