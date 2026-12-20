//! S73: GSTR-3B table 4(B)(2), the Rule 37(1) reversal of the return, over the sample company
//! (`Api::gstr3b`). Not built or run when written.
//!
//! Provenance: `derived` by hand.
//! * CBIC Circular 170/02/2022-GST para 4.3 C (read 2026-12-20, gstcouncil.gov.in): the reversal
//!   "on account of rule 37 of CGST Rules (non-payment of consideration to supplier within 180
//!   days)" goes in Table 4(B)(2).
//! * Rule 37(1) (CGST Rules 2017 as substituted w.e.f. 1.10.2022): the credit "proportionate to
//!   the amount not paid" is reversed in GSTR-3B "for the tax period immediately following the
//!   period of one hundred and eighty days".
//! * The sample's seed (crates/ledgerly-sample/assets/godavari.toml), as in
//!   `s72_unpaid_reavailed.rs`: KP/2231 of 8 Nov 2026, 75,520.00 with 11,520.00 integrated tax
//!   (180th day 7 May 2027); NST/1145 of 20 Nov 2026, 1,18,000.00 with 18,000.00 (19 May 2027).
//!   A monthly filer reverses both in June 2027: 11,520.00 + 18,000.00 = 29,520.00.
//! * The three opening bills (KP/2198 of 28 Sep 2026, NST/1102 of 10 Oct 2026, VL/861 of 5 Oct
//!   2026) carry no tax line, so their credit is not known and each is a row with a reason. Their
//!   180th days are 27 Mar, 8 Apr and 3 Apr 2027, so their returns are April (KP/2198) and May
//!   2027 (the other two): they block April and May 2027 and no other month.
//! * Part paid before the 180th day: 30,208.00 of KP/2231 on 1 Mar 2027 is 2/5 of 75,520.00, so
//!   3/5 is unpaid and 11,520.00 x 3/5 = 6,912.00 is reversed; with NST/1145's 18,000.00 the
//!   June total is 24,912.00.
//! * June 2027 has no purchase, so 4(A) is nil and 4(C) after a 29,520.00 reversal would be
//!   negative: not worked out.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests stop on any failure"
)]

use ledgerly_api::{Api, Command, GstFiling, Gstr3bTaxAmounts, ItcTable4};
use ledgerly_core::{
    Clock, Gstin, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, LedgerLine, Voucher, VoucherMode, VoucherStatus,
};
use time::Date;
use time::OffsetDateTime;
use time::macros::date;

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

fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn period(from: Date, to: Date) -> Period {
    Period::new(from, to).unwrap()
}

fn igst(paise: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(paise),
        ..Gstr3bTaxAmounts::default()
    }
}

fn table_4(api: &Api, p: Period) -> ItcTable4 {
    let Outcome::Value(w) = api.gstr3b(&gstin(), p).unwrap() else {
        panic!("no working");
    };
    match w.itc_table_4 {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn june() -> Period {
    period(date!(2027 - 06 - 01), date!(2027 - 06 - 30))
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
        .map_or_else(|| panic!("no ledger {name}"), |l| l.id)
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

#[test]
fn june_2027_reverses_the_two_unpaid_bills() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), Some(GstFiling::Monthly));
    let t = table_4(&api, june());
    assert_eq!(t.reversed_rule_37, Outcome::Value(igst(2_952_000)));
    // 4(A) is nil (no purchase in June 2027), so 4(C) after the reversal would be negative.
    assert_eq!(t.net_before_4b2, Gstr3bTaxAmounts::default());
    assert!(matches!(t.net().unwrap(), Outcome::Unsupported(_)));
}

#[test]
fn a_month_with_no_such_bill_is_nil_and_4c_is_as_before() {
    // February 2027: no bill has its return then (the earliest is April 2027).
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), Some(GstFiling::Monthly));
    let t = table_4(&api, period(date!(2027 - 02 - 01), date!(2027 - 02 - 28)));
    assert_eq!(
        t.reversed_rule_37,
        Outcome::Value(Gstr3bTaxAmounts::default())
    );
    assert_eq!(t.net().unwrap(), Outcome::Value(t.net_before_4b2));
}

#[test]
fn part_paid_before_the_180th_day_reverses_only_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path(), Some(GstFiling::Monthly));
    pay(
        &mut api,
        "Kaveri Packaging Pvt Ltd",
        "KP/2231",
        date!(2027 - 03 - 01),
        3_020_800,
    );
    let t = table_4(&api, june());
    assert_eq!(t.reversed_rule_37, Outcome::Value(igst(2_491_200)));
}

#[test]
fn an_opening_bill_that_cannot_be_worked_out_blocks_its_own_month_only() {
    // NST/1102 and VL/861 have their return in May 2027, KP/2198 in April 2027.
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), Some(GstFiling::Monthly));
    for (from, to) in [
        (date!(2027 - 04 - 01), date!(2027 - 04 - 30)),
        (date!(2027 - 05 - 01), date!(2027 - 05 - 31)),
    ] {
        match table_4(&api, period(from, to)).reversed_rule_37 {
            Outcome::Unsupported(u) => assert!(u.reason.contains("voucher"), "{u:?}"),
            Outcome::Value(v) => panic!("a partial sum was given: {v:?}"),
        }
    }
}

#[test]
fn with_no_filing_frequency_4b2_is_unsupported_and_4c_stays_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), None);
    let t = table_4(&api, june());
    match &t.reversed_rule_37 {
        Outcome::Unsupported(u) => assert!(u.reason.contains("filing frequency"), "{u:?}"),
        Outcome::Value(v) => panic!("{v:?}"),
    }
    assert!(matches!(t.net().unwrap(), Outcome::Unsupported(_)));
    assert_eq!(t.net_before_4b2, Gstr3bTaxAmounts::default());
}

#[test]
fn a_quarterly_filer_has_return_periods_of_a_quarter() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), Some(GstFiling::Quarterly));
    // January to March 2027: no bill has its return then.
    let q1 = period(date!(2027 - 01 - 01), date!(2027 - 03 - 31));
    assert_eq!(
        table_4(&api, q1).reversed_rule_37,
        Outcome::Value(Gstr3bTaxAmounts::default())
    );
    // April to June 2027: KP/2198 (180th day 27 Mar 2027, in the quarter before) cannot be
    // worked out and has its return then.
    let q2 = period(date!(2027 - 04 - 01), date!(2027 - 06 - 30));
    assert!(matches!(
        table_4(&api, q2).reversed_rule_37,
        Outcome::Unsupported(_)
    ));
    // A month is not a return period of a quarterly filer.
    match table_4(&api, june()).reversed_rule_37 {
        Outcome::Unsupported(u) => assert!(u.reason.contains("return period"), "{u:?}"),
        Outcome::Value(v) => panic!("{v:?}"),
    }
}
