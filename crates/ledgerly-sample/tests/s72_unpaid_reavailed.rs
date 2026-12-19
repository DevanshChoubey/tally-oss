//! S72: credit re-availed under Rule 37(2) in the 180-day working (`Api::unpaid_bills`), over the
//! sample company's books plus payments made after the 180th day.
//!
//! Provenance: `derived` by hand in each test from:
//! * CGST Rules 2017 Rule 37(1) and (2) as substituted w.e.f. 1.10.2022 (CBIC tax information
//!   portal, read 2026-12-18): the credit "proportionate to the amount not paid" is reversed in
//!   GSTR-3B for the tax period immediately following the 180 days; on a later payment of "the
//!   value of such supply along with tax" the recipient "shall be entitled to re-avail" it. The
//!   re-availed share is credit x payment / value with tax (`itc_conditions` module doc).
//! * The sample's seed (crates/ledgerly-sample/assets/godavari.toml): PB/0141, supplier's bill
//!   KP/2231 of 8 Nov 2026 from Kaveri Packaging, 75,520.00 with integrated tax 11,520.00; PB/0144,
//!   NST/1145 of 20 Nov 2026 from Nilgiri Steel, 1,18,000.00 with integrated tax 18,000.00;
//!   nothing paid on either. Their 180th days are 7 May 2027 and 19 May 2027, so a monthly filer
//!   reverses both in June 2027 (11,520.00 and 18,000.00).
//! * The payments posted here: KP/2231, 30,208.00 on 25 Jun 2027 and 45,312.00 on 12 Jul 2027;
//!   NST/1145, 59,000.00 on 28 Jun 2027.
//!   - 30,208.00 / 75,520.00 = 2/5, so 11,520.00 x 2/5 = 4,608.00 re-availed, earliest in June 2027
//!     (the payment's month, the reversal's month);
//!   - 45,312.00 / 75,520.00 = 3/5, so 11,520.00 x 3/5 = 6,912.00, earliest in July 2027. Together
//!     4,608.00 + 6,912.00 = 11,520.00 = the whole reversal: nothing stays reversed;
//!   - 59,000.00 / 1,18,000.00 = 1/2, so 18,000.00 x 1/2 = 9,000.00 re-availed, earliest in June
//!     2027; 18,000.00 - 9,000.00 = 9,000.00 stays reversed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{
    Api, BillStatus, Command, GstFiling, ReavailedBill, Reavailing, UnpaidBillsWorking,
};
use ledgerly_core::{
    Clock, Gstin, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, LedgerLine, Voucher, VoucherMode, VoucherStatus,
};
use time::macros::date;
use time::{Date, OffsetDateTime};

fn sample(dir: &std::path::Path, filing: Option<GstFiling>) -> Api {
    let mut api = ledgerly_sample::create(
        &dir.join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    if let Some(f) = filing {
        assert!(matches!(api.set_gst_filing(f), Ok(Outcome::Value(()))));
    }
    api
}

fn ledger_named(api: &Api, name: &str) -> LedgerId {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .map(|l| l.id)
        .unwrap_or_else(|| panic!("no ledger {name}"))
}

/// Pays `paise` to `supplier` from Cash on `on` against the bill `bill`.
fn pay(api: &mut Api, supplier: &str, bill: &str, on: Date, paise: i64) {
    let (party, cash) = (ledger_named(api, supplier), ledger_named(api, "Cash"));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    let next = books.vouchers.keys().map(|k| k.0).max().unwrap() + 1;
    let type_id: VoucherTypeId = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .map(|t| t.id)
        .unwrap();
    let amount = SignedAmount::dr(Paise::new(paise));
    let line = |ledger, amount, bills: Vec<BillAllocation>| LedgerLine {
        ledger,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    };
    let v = Voucher {
        id: VoucherId(next),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(
                party,
                amount,
                vec![BillAllocation {
                    kind: BillRefKind::Against,
                    name: bill.to_owned(),
                    due_date: None,
                    credit_days: None,
                    amount,
                }],
            ),
            line(cash, SignedAmount::cr(Paise::new(paise)), Vec::new()),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    match api.execute(Command::PostVoucher(v)) {
        Ok(Outcome::Value(_)) => {}
        other => panic!("the payment was not posted: {other:?}"),
    }
}

fn paid_late(api: &mut Api) {
    pay(
        api,
        "Kaveri Packaging Pvt Ltd",
        "KP/2231",
        date!(2027 - 06 - 25),
        3_020_800,
    );
    pay(
        api,
        "Kaveri Packaging Pvt Ltd",
        "KP/2231",
        date!(2027 - 07 - 12),
        4_531_200,
    );
    pay(
        api,
        "Nilgiri Steel Traders",
        "NST/1145",
        date!(2027 - 06 - 28),
        5_900_000,
    );
}

fn working(api: &Api, on: Date) -> UnpaidBillsWorking {
    let gstin = Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap();
    match api.unpaid_bills(&gstin, on).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn part<'a>(w: &'a UnpaidBillsWorking, invoice: &str) -> &'a ReavailedBill {
    w.reavailed
        .iter()
        .find(|b| b.invoice.as_deref() == Some(invoice))
        .unwrap_or_else(|| panic!("{invoice} not in {:?}", w.reavailed))
}

fn reavailing(b: &ReavailedBill) -> &Reavailing {
    match &b.reavailing {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn month(from: Date, to: Date) -> Period {
    Period::new(from, to).unwrap()
}

fn igst(rupees_paise: i64) -> ledgerly_api::Gstr3bTaxAmounts {
    ledgerly_api::Gstr3bTaxAmounts {
        integrated: Paise::new(rupees_paise),
        ..ledgerly_api::Gstr3bTaxAmounts::default()
    }
}

#[test]
fn bills_paid_after_the_180th_day_show_what_came_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path(), Some(GstFiling::Monthly));
    paid_late(&mut api);
    let w = working(&api, date!(2027 - 07 - 15));
    assert_eq!(w.reavailed.len(), 2);
    let june = month(date!(2027 - 06 - 01), date!(2027 - 06 - 30));
    let july = month(date!(2027 - 07 - 01), date!(2027 - 07 - 31));

    let kp = reavailing(part(&w, "KP/2231"));
    assert_eq!(kp.reversal.tax_period, june);
    assert_eq!(kp.reversal.reversal, igst(1_152_000));
    assert_eq!(kp.claims.claims.len(), 2);
    assert_eq!(kp.claims.claims[0].payment_date, date!(2027 - 06 - 25));
    assert_eq!(kp.claims.claims[0].credit, igst(460_800));
    assert_eq!(kp.claims.claims[0].earliest_period, june);
    assert_eq!(kp.claims.claims[1].payment_date, date!(2027 - 07 - 12));
    assert_eq!(kp.claims.claims[1].credit, igst(691_200));
    assert_eq!(kp.claims.claims[1].earliest_period, july);
    assert_eq!(kp.claims.total, igst(1_152_000));
    assert_eq!(
        kp.claims.still_reversed,
        ledgerly_api::Gstr3bTaxAmounts::default()
    );

    // Half of Nilgiri's bill: half of its credit back, half still reversed.
    let nst = reavailing(part(&w, "NST/1145"));
    assert_eq!(nst.claims.claims.len(), 1);
    assert_eq!(nst.claims.claims[0].payment_counted, Paise::new(5_900_000));
    assert_eq!(nst.claims.claims[0].credit, igst(900_000));
    assert_eq!(nst.claims.claims[0].earliest_period, june);
    assert_eq!(nst.claims.still_reversed, igst(900_000));
}

#[test]
fn the_rows_listed_before_keep_their_figures() {
    // The reversals of 11,520.00 and 18,000.00 stay as Rule 37(1) gave them on the 180th day;
    // the part for re-availed credit is a second fact, not a change to the first.
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path(), Some(GstFiling::Monthly));
    paid_late(&mut api);
    let w = working(&api, date!(2027 - 07 - 15));
    for (invoice, unpaid, reversal) in [
        ("KP/2231", 7_552_000, 1_152_000),
        ("NST/1145", 11_800_000, 1_800_000),
    ] {
        let b = w
            .bills
            .iter()
            .find(|b| b.invoice.as_deref() == Some(invoice))
            .unwrap();
        let Outcome::Value(BillStatus::Due(r)) = &b.status else {
            panic!("{:?}", b.status)
        };
        assert_eq!(r.unpaid, Paise::new(unpaid));
        assert_eq!(r.reversal, igst(reversal));
    }
    assert_eq!(w.paid_in_time, 3);
}

#[test]
fn a_payment_after_the_day_is_not_counted() {
    // On 26 Jun 2027 only KP/2231's first payment (25 Jun) is made: 4,608.00 back, and
    // 11,520.00 - 4,608.00 = 6,912.00 stays reversed. NST/1145 is paid on 28 Jun: not yet.
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path(), Some(GstFiling::Monthly));
    paid_late(&mut api);
    let w = working(&api, date!(2027 - 06 - 26));
    assert_eq!(w.reavailed.len(), 1);
    let kp = reavailing(part(&w, "KP/2231"));
    assert_eq!(kp.claims.claims.len(), 1);
    assert_eq!(kp.claims.total, igst(460_800));
    assert_eq!(kp.claims.still_reversed, igst(691_200));
}

#[test]
fn nothing_paid_late_is_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), Some(GstFiling::Monthly));
    let w = working(&api, date!(2027 - 06 - 15));
    assert_eq!(w.reavailed, Vec::new());
    assert_eq!(w.bills.len(), 5);
}

#[test]
fn with_no_filing_frequency_the_part_is_unsupported_per_bill() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path(), None);
    paid_late(&mut api);
    let w = working(&api, date!(2027 - 07 - 15));
    assert_eq!(w.reavailed.len(), 2);
    for b in &w.reavailed {
        match &b.reavailing {
            Outcome::Unsupported(u) => assert!(u.reason.contains("filing frequency"), "{u:?}"),
            Outcome::Value(_) => panic!("{b:?}"),
        }
    }
}
