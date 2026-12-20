//! S95: the Rule 42 journals and the kept marks over the sample company
//! (`Api::itc_adjustment_draft`, `Api::gstr3b`, `Api::rule42_month`, `Api::set_rule42_marks`).
//! Not built or run when written.
//!
//! Provenance: `derived` by hand.
//! * CBIC Circular 170/02/2022-GST para 4.3 B (read 2026-12-20, gstcouncil.gov.in): reversals under
//!   rule 42 are reported in table 4(B)(1); para 4.3 D: 4(C) is 4(A) less 4(B)(1) and 4(B)(2). So a
//!   Rule 42 reversal of 1,000.00 (100,000 paise) of integrated tax dated 25 Nov 2026 adds 100,000
//!   to 4(B)(1) of November and takes 100,000 off 4(C), and adds nothing to 4(B)(2).
//! * A reclaim under Rule 42(2)(b) is set against Rule 42 reversals only: with 1,000.00 reversed
//!   for another reason and none under Rule 42, nothing is left to reclaim under Rule 42; after a
//!   Rule 42 reversal of 1,000.00 and a claim of 400.00, 600.00 is left.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests stop on any failure"
)]

use ledgerly_api::{
    AdjustmentKind, AdjustmentReason, Api, Command, GstFiling, Gstr3bTaxAmounts, HeadLedgers,
    ITC_ADJUSTMENT_REASON_KEY, ItcTable4, Rule42Marks,
};
use ledgerly_core::{Clock, Date, FinancialYear, Gstin, LedgerId, Outcome, Paise, Period, UserId};
use ledgerly_model::Voucher;
use ledgerly_store::{Actor, AuditMeta, Event, SqliteStore, Store};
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

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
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

fn draft(
    api: &Api,
    on: Date,
    kind: AdjustmentKind,
    reason: AdjustmentReason,
    paise: i64,
) -> Voucher {
    let other = cash(api);
    match api
        .itc_adjustment_draft(on, kind, reason, igst(paise), other, HeadLedgers::default())
        .unwrap()
    {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("no draft: {u:?}"),
    }
}

fn post(api: &mut Api, v: Voucher) {
    assert!(matches!(
        api.execute(Command::PostVoucher(v)),
        Ok(Outcome::Value(_))
    ));
}

fn november_table(api: &Api) -> ItcTable4 {
    let Outcome::Value(w) = api.gstr3b(&gstin(), november()).unwrap() else {
        panic!("no working");
    };
    match w.itc_table_4 {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_rule_42_reversal_is_in_4b1_and_not_in_4b2() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path());
    let before = november_table(&api);
    let v = draft(
        &api,
        date!(2026 - 11 - 25),
        AdjustmentKind::Reversal,
        AdjustmentReason::Rule42Monthly,
        100_000,
    );
    assert_eq!(
        v.rare
            .extra
            .get(ITC_ADJUSTMENT_REASON_KEY)
            .map(String::as_str),
        Some("rule42_monthly")
    );
    post(&mut api, v);
    let after = november_table(&api);
    assert_eq!(
        after.reversed_permanently.integrated,
        before
            .reversed_permanently
            .integrated
            .checked_add(Paise::new(100_000))
            .unwrap()
    );
    assert_eq!(after.reversed_other, before.reversed_other);
    assert_eq!(
        after.net_before_4b2.integrated,
        before
            .net_before_4b2
            .integrated
            .checked_sub(Paise::new(100_000))
            .unwrap()
    );
}

#[test]
fn a_rule_42_claim_is_set_against_rule_42_reversals_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path());
    post(
        &mut api,
        draft(
            &api,
            date!(2026 - 11 - 20),
            AdjustmentKind::Reversal,
            AdjustmentReason::SupplierUnpaid,
            100_000,
        ),
    );
    let claim = draft(
        &api,
        date!(2026 - 11 - 26),
        AdjustmentKind::Reclaim,
        AdjustmentReason::Rule42Reclaim,
        40_000,
    );
    let message = match api.execute(Command::PostVoucher(claim)) {
        Err(e) => e.to_string(),
        Ok(done) => panic!("the claim was taken: {done:?}"),
    };
    assert!(message.contains("Left to reclaim"), "{message}");
    post(
        &mut api,
        draft(
            &api,
            date!(2026 - 11 - 21),
            AdjustmentKind::Reversal,
            AdjustmentReason::Rule42Monthly,
            100_000,
        ),
    );
    post(
        &mut api,
        draft(
            &api,
            date!(2026 - 11 - 26),
            AdjustmentKind::Reclaim,
            AdjustmentReason::Rule42Reclaim,
            40_000,
        ),
    );
    let on = date!(2026 - 11 - 28);
    assert_eq!(
        api.itc_adjustment_room_for(on, None, true).unwrap(),
        Outcome::Value(igst(60_000))
    );
    assert_eq!(
        api.itc_adjustment_room_for(on, None, false).unwrap(),
        Outcome::Value(igst(100_000))
    );
}

#[test]
fn a_reason_that_does_not_go_with_the_kind_is_refused_when_saved() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path());
    let wrong = draft(
        &api,
        date!(2026 - 11 - 25),
        AdjustmentKind::Reversal,
        AdjustmentReason::Rule42Reclaim,
        100_000,
    );
    match api.execute(Command::PostVoucher(wrong)) {
        Err(e) => assert!(e.to_string().contains("reason does not go with"), "{e}"),
        Ok(done) => panic!("the journal was taken: {done:?}"),
    }
}

#[test]
fn the_marks_are_kept_in_the_company_file_and_come_back_in_the_working() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path());
    let from = november().from();
    assert_eq!(api.rule42_marks(from).unwrap(), Rule42Marks::default());
    let marks = Rule42Marks {
        taxable_only: igst(10_000),
        partly_non_business: true,
        ..Rule42Marks::default()
    };
    assert!(matches!(
        api.set_rule42_marks(from, marks),
        Ok(Outcome::Value(()))
    ));
    assert_eq!(api.rule42_marks(from).unwrap(), marks);
    // Another month keeps none.
    assert_eq!(
        api.rule42_marks(date!(2026 - 10 - 01)).unwrap(),
        Rule42Marks::default()
    );
    // Keeping the same again writes nothing and still succeeds.
    assert!(matches!(
        api.set_rule42_marks(from, marks),
        Ok(Outcome::Value(()))
    ));
    match api.rule42_month(&gstin(), november()).unwrap() {
        Outcome::Value(m) => assert_eq!(m.marks, marks),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// Keeps `text` as the marks of the period that starts on `from`, behind the Api's back.
fn keep_raw(path: &std::path::Path, from: Date, text: &str) {
    let mut store = SqliteStore::open(path).unwrap();
    let meta = AuditMeta {
        actor: Actor::User(UserId(1)),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: None,
        app_version: "test".to_owned(),
    };
    store
        .commit(
            &[Event::SettingChanged {
                key: format!("gst.rule42.{from}"),
                before: String::new(),
                after: text.to_owned(),
            }],
            &meta,
        )
        .unwrap();
}

#[test]
fn marks_that_cannot_be_read_make_the_month_and_the_year_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.ledgerly");
    drop(sample(dir.path()));
    keep_raw(&path, november().from(), "this is not a set of marks");
    let api = Api::open(&path).unwrap();
    assert_eq!(api.rule42_unreadable().unwrap(), vec![november().from()]);
    match api.rule42_month(&gstin(), november()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("cannot be read"), "{u:?}"),
        Outcome::Value(m) => panic!("a working was given: {m:?}"),
    }
    let fy = FinancialYear::containing(november().from()).unwrap();
    match api.rule42_year(&gstin(), fy).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("cannot be read"), "{u:?}"),
        Outcome::Value(y) => panic!("a working was given: {y:?}"),
    }
}
