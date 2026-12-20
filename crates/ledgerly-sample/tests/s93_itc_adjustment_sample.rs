//! S93: input credit reversed and reclaimed by a journal, over the sample company
//! (`Api::itc_adjustment_draft`, the save refusal, `Api::gstr3b`). Not built or run when written.
//!
//! Provenance: `derived` by hand.
//! * CBIC Circular 170/02/2022-GST para 4.3 C (read 2026-12-20, gstcouncil.gov.in): credit
//!   reversed that can be reclaimed later goes in Table 4(B)(2); the reclaim "may be reclaimed in
//!   Table 4(A)(5)" and is "also shown in Table 4(D)(1)".
//! * The sample's June 2027 return (see `s73_gstr3b_rule37.rs`): no purchase, so 4(A) is nil, and
//!   the Rule 37 reversal of the two unpaid bills is 29,520.00 IGST (2,952,000 paise).
//! * The journals: a reversal of 1,000.00 IGST dated 25 Nov 2026, a reclaim of 400.00 dated 20
//!   Jun 2027. Room left on 25 Jun 2027 is 1,000.00 - 400.00 = 600.00, so a reclaim of 700.00
//!   is refused and one of 600.00 is taken.
//! * June 2027: 4(D)(1) = 4(A)(5) reclaim = 40,000 paise; 4(B)(2) from journals is nil, so the
//!   journal reversal is not counted again in June; the Rule 37 reversal stays 2,952,000; 4(C)
//!   before it is 0 + 40,000 = 40,000 (4(A) nil).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests stop on any failure"
)]

use ledgerly_api::{
    AdjustmentKind, AdjustmentReason, Api, Command, GstFiling, Gstr3bTaxAmounts, HeadLedgers,
    ITC_ADJUSTMENT_KEY, ItcTable4,
};
use ledgerly_core::{Clock, Date, Gstin, LedgerId, Outcome, Paise, Period};
use ledgerly_model::Voucher;
use time::OffsetDateTime;
use time::macros::date;

fn sample(dir: &std::path::Path) -> Api {
    let mut api = ledgerly_sample::create(
        &dir.join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    assert!(matches!(
        api.set_gst_filing(GstFiling::Monthly),
        Ok(Outcome::Value(()))
    ));
    api
}

fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn june() -> Period {
    Period::new(date!(2027 - 06 - 01), date!(2027 - 06 - 30)).unwrap()
}

fn igst(paise: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(paise),
        ..Gstr3bTaxAmounts::default()
    }
}

fn cash(api: &Api) -> LedgerId {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Cash")
        .map(|l| l.id)
        .unwrap()
}

fn draft(api: &Api, on: Date, kind: AdjustmentKind, paise: i64) -> Voucher {
    let other = cash(api);
    match api
        .itc_adjustment_draft(
            on,
            kind,
            AdjustmentReason::SupplierUnpaid,
            igst(paise),
            other,
            HeadLedgers::default(),
        )
        .unwrap()
    {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("no draft: {u:?}"),
    }
}

fn june_table(api: &Api) -> ItcTable4 {
    let Outcome::Value(w) = api.gstr3b(&gstin(), june()).unwrap() else {
        panic!("no working");
    };
    match w.itc_table_4 {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn reversed_in_november(api: &mut Api) {
    let v = draft(
        api,
        date!(2026 - 11 - 25),
        AdjustmentKind::Reversal,
        100_000,
    );
    assert!(matches!(
        api.execute(Command::PostVoucher(v)),
        Ok(Outcome::Value(_))
    ));
}

#[test]
fn a_reclaim_in_june_is_in_4a5_and_4d1_beside_the_rule_37_reversal_and_not_counted_twice() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path());
    reversed_in_november(&mut api);
    let v = draft(&api, date!(2027 - 06 - 20), AdjustmentKind::Reclaim, 40_000);
    assert!(matches!(
        api.execute(Command::PostVoucher(v)),
        Ok(Outcome::Value(_))
    ));
    let t = june_table(&api);
    assert_eq!(t.reclaimed, igst(40_000));
    assert_eq!(t.reversed_other, Gstr3bTaxAmounts::default());
    assert_eq!(t.reversed_rule_37, Outcome::Value(igst(2_952_000)));
    assert_eq!(t.net_before_4b2, igst(40_000));
}

#[test]
fn a_reclaim_above_the_room_is_refused_with_the_amount_left() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path());
    reversed_in_november(&mut api);
    let first = draft(&api, date!(2027 - 06 - 20), AdjustmentKind::Reclaim, 40_000);
    assert!(matches!(
        api.execute(Command::PostVoucher(first)),
        Ok(Outcome::Value(_))
    ));
    let room = api
        .itc_adjustment_room(date!(2027 - 06 - 25), None)
        .unwrap();
    assert_eq!(room, Outcome::Value(igst(60_000)));
    let too_much = draft(&api, date!(2027 - 06 - 25), AdjustmentKind::Reclaim, 70_000);
    let message = match api.execute(Command::PostVoucher(too_much)) {
        Err(e) => e.to_string(),
        Ok(done) => panic!("the reclaim was taken: {done:?}"),
    };
    assert!(message.contains("Left to reclaim: IGST 600"), "{message}");
    let exact = draft(&api, date!(2027 - 06 - 25), AdjustmentKind::Reclaim, 60_000);
    assert!(matches!(
        api.execute(Command::PostVoucher(exact)),
        Ok(Outcome::Value(_))
    ));
}

#[test]
fn altering_the_journal_keeps_the_adjustment() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path());
    reversed_in_november(&mut api);
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    let mut stored = books
        .vouchers
        .values()
        .find(|v| v.rare.extra.contains_key(ITC_ADJUSTMENT_KEY))
        .cloned()
        .unwrap();
    stored.narration = "Supplier has not paid the tax".into();
    assert!(matches!(
        api.execute(Command::AlterVoucher(stored)),
        Ok(Outcome::Value(_))
    ));
    let Outcome::Value(after) = api.books().unwrap() else {
        panic!("no books");
    };
    let kept = after
        .vouchers
        .values()
        .filter(|v| v.rare.extra.contains_key(ITC_ADJUSTMENT_KEY))
        .count();
    assert_eq!(kept, 1);
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

#[test]
fn the_payment_of_tax_is_unsupported_when_a_reclaim_has_lost_its_reversal() {
    // provenance: derived — a reversal of 1,000.00 on 25 Nov 2026 and a reclaim of 400.00 on 26 Nov
    // are consistent; with the reversal cancelled the reclaim is 400.00 above what was reversed, so
    // table 4 of November is not worked out and the payment must not be worked out as if the
    // journals did not exist.
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path());
    reversed_in_november(&mut api);
    let reclaim = draft(&api, date!(2026 - 11 - 26), AdjustmentKind::Reclaim, 40_000);
    assert!(matches!(
        api.execute(Command::PostVoucher(reclaim)),
        Ok(Outcome::Value(_))
    ));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    let reversal = books
        .vouchers
        .values()
        .find(|v| {
            v.rare
                .extra
                .get(ITC_ADJUSTMENT_KEY)
                .is_some_and(|k| k == "reversal")
        })
        .map(|v| v.id)
        .unwrap();
    assert!(matches!(
        api.execute(Command::CancelVoucher(reversal)),
        Ok(Outcome::Value(_))
    ));
    match api.gstr3b_payment(&gstin(), november()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("voucher"), "{u:?}"),
        Outcome::Value(p) => panic!("a payment was worked out: {p:?}"),
    }
}
