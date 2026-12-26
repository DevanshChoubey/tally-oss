//! Round s111: the 180-day rule on a purchase whose payment names no bill, and on one with a debit
//! note.
//!
//! Provenance: `derived`, by hand. The purchase is 10,000.00 with CGST and SGST 900.00 each, bill
//! 11,800.00, of 5 October 2026. Its 180th day is 3 April 2027 (26 days to 31 October, 30, 31, 31,
//! 28 and 31 make 177 to 31 March, plus 3), so a monthly filer reverses in May 2027 (Rule 37(1):
//! "for the tax period immediately following the period of one hundred and eighty days",
//! "proportionate to the amount not paid"; Notification 26/2022-Central Tax,
//! <https://cbic-gst.gov.in/pdf/central-tax/ct26-2022.pdf>, read 2026-12-25). CGST Act s.34(1), as
//! quoted in `ledgerly_gst::rule37_settled`: after a credit note the value and tax payable are the
//! invoice's less the note's.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, GstFiling, Gstr3bTaxAmounts};
use ledgerly_core::{Date, LedgerId, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_gst::unpaid_bills::{BillStatus, UnpaidBillsWorking};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, LedgerLine, ReservedGroup,
    Voucher, VoucherMode,
};
use s23_fixture::{
    COMPANY, PURCHASE, SUPPLIER, SUPPLIER_GSTIN, classify_purchases, company_file, gstin_of,
    invoice, items, ok, party, plain,
};
use time::macros::date;

const BANK: LedgerId = LedgerId(70);

fn file(bill_wise: bool) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    classify_purchases(&mut api);
    let mut supplier = party(
        SUPPLIER,
        "Supplier",
        ReservedGroup::SundryCreditors,
        SUPPLIER_GSTIN,
        29,
    );
    supplier.bill_wise = bill_wise.then_some(BillWiseConfig {
        default_credit_days: None,
    });
    ok(api.execute(Command::AlterLedger(supplier)));
    let bank = plain(BANK, "Bank", ReservedGroup::BankAccounts);
    ok(api.execute(Command::CreateLedger(bank)));
    ok(api.set_gst_filing_of(&gstin_of(COMPANY), GstFiling::Monthly));
    (dir, api)
}

fn bill(kind: BillRefKind, name: &str, amount: SignedAmount) -> BillAllocation {
    BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: None,
        credit_days: None,
        amount,
    }
}

/// Posts `v` with its engine-built tax and the supplier's amount under bill `B-1` as `kind`, when
/// the ledger is kept bill by bill.
fn post(api: &mut Api, mut v: Voucher, kind: Option<BillRefKind>) {
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    for line in v.ledger_lines.iter_mut().filter(|l| l.ledger == SUPPLIER) {
        line.bills = kind
            .map(|k| bill(k, "B-1", line.amount))
            .into_iter()
            .collect();
    }
    ok(api.execute(Command::PostVoucher(v)));
}

fn document(id: u64, base: BaseVoucherKind, on: Date, qty: i64, amount: i64) -> Voucher {
    Voucher {
        id: VoucherId(id),
        number: Some(id.to_string().into()),
        date: on,
        reference: Some("B-1".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: items(qty, amount, PURCHASE).into(),
        ..invoice(
            base,
            VoucherMode::ItemInvoice,
            SUPPLIER,
            Some(29),
            Vec::new(),
        )
    }
}

fn purchase(api: &mut Api, bill_wise: bool) {
    let v = document(
        1,
        BaseVoucherKind::Purchase,
        date!(2026 - 10 - 05),
        10,
        1_000_000,
    );
    post(api, v, bill_wise.then_some(BillRefKind::New));
}

/// A return of one Widget of ten: 1,000.00 with 90.00 a head, 1,180.00 off the bill.
fn goods_return(api: &mut Api, on: Date) {
    let v = document(2, BaseVoucherKind::DebitNote, on, 1, 100_000);
    post(api, v, Some(BillRefKind::Against));
}

fn pay(api: &mut Api, on: Date, paise: i64, kind: Option<BillRefKind>) {
    let amount = Paise::new(paise);
    let line = |ledger: LedgerId, amount: SignedAmount| LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: vec![].into(),
        cost: vec![].into(),
    };
    let mut to_supplier = line(SUPPLIER, SignedAmount::dr(amount));
    if let Some(kind) = kind {
        let name = if kind == BillRefKind::OnAccount {
            ""
        } else {
            "B-1"
        };
        to_supplier
            .bills
            .push(bill(kind, name, SignedAmount::dr(amount)));
    }
    let v = Voucher {
        id: VoucherId(3),
        number: Some("3".into()),
        date: on,
        ..invoice(
            BaseVoucherKind::Payment,
            VoucherMode::AsVoucher,
            SUPPLIER,
            None,
            vec![to_supplier, line(BANK, SignedAmount::cr(amount))],
        )
    };
    ok(api.execute(Command::PostVoucher(v)));
}

fn june(api: &Api) -> UnpaidBillsWorking {
    ok(api.unpaid_bills(&gstin_of(COMPANY), date!(2027 - 06 - 01)))
}

fn assert_paid(api: &Api) {
    let w = june(api);
    assert_eq!(w.bills, Vec::new());
    assert_eq!(w.paid_in_time, 1);
}

fn assert_refused(api: &Api, part: &str) {
    let w = june(api);
    assert_eq!(w.paid_in_time, 0);
    match &w.bills[0].status {
        Outcome::Unsupported(u) => assert!(u.reason.contains(part), "{u:?}"),
        Outcome::Value(s) => panic!("expected a refusal, got {s:?}"),
    }
}

// derived: 11,800.00 credited and 11,800.00 paid on 1 December: the supplier is owed nothing, so
// this invoice is paid whatever the payment was for.
#[test]
fn a_ledger_not_kept_by_bill_and_paid_in_full_reverses_nothing() {
    let (_dir, mut api) = file(false);
    purchase(&mut api, false);
    pay(&mut api, date!(2026 - 12 - 01), 1_180_000, None);
    assert_paid(&api);
}

// derived: 5,000.00 of 11,800.00 is paid and nothing says for which invoice, so the amount not paid
// on this one is not known.
#[test]
fn a_ledger_not_kept_by_bill_with_a_balance_left_stays_refused() {
    let (_dir, mut api) = file(false);
    purchase(&mut api, false);
    pay(&mut api, date!(2026 - 12 - 01), 500_000, None);
    assert_refused(&api, "bill references");
}

// derived: the same with a payment on account in a ledger kept by bill.
#[test]
fn a_payment_on_account_that_leaves_nothing_owed_reverses_nothing() {
    let (_dir, mut api) = file(true);
    purchase(&mut api, true);
    let on = date!(2026 - 12 - 01);
    pay(&mut api, on, 1_180_000, Some(BillRefKind::OnAccount));
    assert_paid(&api);
}

// derived: 4 April 2027 is after the 180th day, 3 April: on that day all of it was owed.
#[test]
fn a_payment_on_account_after_the_180th_day_stays_refused() {
    let (_dir, mut api) = file(true);
    purchase(&mut api, true);
    let on = date!(2027 - 04 - 04);
    pay(&mut api, on, 1_180_000, Some(BillRefKind::OnAccount));
    assert_refused(&api, "on account");
}

// derived: 11,800.00 less the return of 1,180.00 leaves 10,620.00 payable, all of it paid.
#[test]
fn a_bill_paid_net_of_a_return_reverses_nothing() {
    let (_dir, mut api) = file(true);
    purchase(&mut api, true);
    goods_return(&mut api, date!(2026 - 11 - 02));
    let on = date!(2026 - 12 - 01);
    pay(&mut api, on, 1_062_000, Some(BillRefKind::Against));
    assert_paid(&api);
}

// derived: payable 1,062,000; paid 531,000; not paid 531,000. The credit kept is 90,000 - 9,000 =
// 81,000 a head, so the reversal is 81,000 x 531,000 / 1,062,000 = 40,500 a head, in May 2027.
#[test]
fn a_bill_part_paid_net_of_a_return_reverses_the_share_of_the_net_credit() {
    let (_dir, mut api) = file(true);
    purchase(&mut api, true);
    goods_return(&mut api, date!(2026 - 11 - 02));
    let on = date!(2026 - 12 - 01);
    pay(&mut api, on, 531_000, Some(BillRefKind::Against));
    let w = june(&api);
    let Outcome::Value(BillStatus::Due(r)) = &w.bills[0].status else {
        panic!("{:?}", w.bills[0].status);
    };
    assert_eq!(r.unpaid, Paise::new(531_000));
    assert_eq!(r.tax_period.from(), date!(2027 - 05 - 01));
    assert_eq!(
        r.reversal,
        Gstr3bTaxAmounts {
            central: Paise::new(40_500),
            state_ut: Paise::new(40_500),
            ..Gstr3bTaxAmounts::default()
        }
    );
}

// derived: on 3 April 2027 all 11,800.00 was unpaid; a return of 10 April comes after the reversal
// was due, and no text read says what it does to it.
#[test]
fn a_return_after_the_180_days_on_an_unpaid_bill_is_refused() {
    let (_dir, mut api) = file(true);
    purchase(&mut api, true);
    goods_return(&mut api, date!(2027 - 04 - 10));
    assert_refused(&api, "dated after its 180 days");
}
