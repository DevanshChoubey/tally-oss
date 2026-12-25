//! S111, review of the round: an advance the party paid back, then bills up to the year's limit.
//!
//! Provenance: `derived`, by hand in each test. A firm at two per cent; no tax on one sum of
//! Rs 30,000 or less while the year's sums stay at Rs 1,00,000 or less, and once they pass it the
//! tax is on all of them (1961 s.194C(1), (5) and its proviso, cited in `s98_tds_advance.rs`). Neither
//! Act says whether a sum the party paid back is still among "the amounts of such sums credited or
//! paid", so the person says which. Figures are in rupees.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::{PaidBack, TdsNature, TdsWorking};
use ledgerly_api::tds::voucher::{
    ADVANCE_REPAID_KEY, ADVANCE_TDS_KEY, AdvanceTds, PaidBackQuestion, stored_tds_working,
};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, DrCr, Outcome, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

fn refs(side: DrCr, kind: BillRefKind, name: &str, rupees: i64) -> Vec<BillAllocation> {
    vec![BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: None,
        credit_days: None,
        amount: match side {
            DrCr::Dr => SignedAmount::dr(rs(rupees)),
            DrCr::Cr => SignedAmount::cr(rs(rupees)),
        },
    }]
}

/// The fixture's company with bill-wise details on for the builder.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let mut master = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    master.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let result = api.execute(Command::AlterLedger(master));
    assert!(matches!(result, Ok(Outcome::Value(_))), "{result:?}");
    (dir, api)
}

fn advance(id: u64, on: Date, rupees: i64) -> Voucher {
    advance_for(TdsNature::Contractor, id, on, rupees)
}

fn advance_for(nature: TdsNature, id: u64, on: Date, rupees: i64) -> Voucher {
    let mut party = line(BUILDER, SignedAmount::dr(rs(rupees)));
    party.bills = refs(DrCr::Dr, BillRefKind::Advance, "A1", rupees).into();
    let mut v = voucher(
        id,
        BaseVoucherKind::Payment,
        on,
        vec![party, line(BANK, SignedAmount::cr(rs(rupees)))],
    );
    let details = AdvanceTds {
        nature,
        includes_gst: false,
    };
    v.rare
        .extra
        .insert(ADVANCE_TDS_KEY.to_owned(), details.to_text().unwrap());
    v
}

/// The bank receives `rupees` from the builder against the advance.
fn refund(id: u64, on: Date, rupees: i64) -> Voucher {
    let mut party = line(BUILDER, SignedAmount::cr(rs(rupees)));
    party.bills = refs(DrCr::Cr, BillRefKind::Against, "A1", rupees).into();
    voucher(
        id,
        BaseVoucherKind::Receipt,
        on,
        vec![line(BANK, SignedAmount::dr(rs(rupees))), party],
    )
}

fn bill(id: u64, on: Date, rupees: i64) -> Voucher {
    let mut v = journal(id, on, CONTRACT, BUILDER, rupees);
    v.ledger_lines[1].bills = refs(DrCr::Cr, BillRefKind::New, &format!("INV-{id}"), rupees).into();
    v
}

fn refused(api: &Api, v: Voucher) -> String {
    match api.apply_tax_at_source(v).unwrap() {
        Outcome::Unsupported(u) => format!("{} {}", u.what, u.reason),
        Outcome::Value(v) => panic!("expected a refusal: {v:?}"),
    }
}

/// `v` with what the person said of the sum paid back.
fn said(mut v: Voucher, answer: &str) -> Voucher {
    v.rare
        .extra
        .insert(ADVANCE_REPAID_KEY.to_owned(), answer.to_owned());
    v
}

fn save(api: &mut Api, v: Voucher) -> TdsWorking {
    let v = match api.apply_tax_at_source(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    post(api, v.clone());
    stored_tds_working(&v).unwrap().unwrap()
}

/// An advance of 20,000 of 1 August, within the limits and so not taxed, all of it paid back on the
/// 5th, and two bills of 30,000.
fn two_bills_after_a_refund() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = file();
    assert_eq!(
        save(&mut api, advance(1, date!(2025 - 08 - 01), 20_000)).total_tax,
        rs(0)
    );
    post(&mut api, refund(2, date!(2025 - 08 - 05), 20_000));
    for (id, on) in [(3, date!(2025 - 08 - 10)), (4, date!(2025 - 08 - 20))] {
        assert_eq!(save(&mut api, bill(id, on, 30_000)).total_tax, rs(0));
    }
    (dir, api)
}

#[test]
fn a_bill_can_be_entered_leaving_out_what_was_paid_back() {
    // derived: left out, the year is 30 + 30 + 30 = 90 thousand, within 1,00,000: nil.
    let (_dir, mut api) = two_bills_after_a_refund();
    let w = save(
        &mut api,
        said(bill(5, date!(2025 - 09 - 01), 30_000), "left_out"),
    );
    assert_eq!((w.total_tax, w.year_total), (rs(0), rs(90_000)));
    assert_eq!(w.paid_back, Some(PaidBack::LeftOut));
    // The next bill follows it: 1,20,000 of bills are above the limit, 2% of them all = 2,400, and
    // nothing is taken on the advance.
    let w = save(&mut api, bill(6, date!(2025 - 09 - 10), 30_000));
    assert_eq!((w.total_tax, w.year_total), (rs(2_400), rs(120_000)));
    assert_eq!(w.paid_back, Some(PaidBack::LeftOut));
    assert!(w.catch_up.iter().all(|c| c.id != "1"), "{w:?}");
}

#[test]
fn until_the_person_says_the_refusal_names_both_taxes_and_asks() {
    // derived: counted, the year is 20 + 30 + 30 + 30 = 1,10,000: 2% of it all = 2,200. Left out it is
    // 90,000: nil. The two bills before were within the limit either way and asked nothing.
    let (_dir, api) = two_bills_after_a_refund();
    let third = bill(5, date!(2025 - 09 - 01), 30_000);
    let text = refused(&api, third.clone());
    assert!(
        text.contains("2200.00 with it counted and 0.00 with it left out"),
        "{text}"
    );
    assert!(text.contains("choose one"), "{text}");
    assert_eq!(
        api.paid_back_question(&third).unwrap(),
        Some(PaidBackQuestion {
            said: None,
            counted: Some(rs(2_200)),
            left_out: Some(rs(0)),
        })
    );
    // One of 10,000 stays within the limit either way (90,000 or 70,000): nothing is asked.
    let small = bill(5, date!(2025 - 09 - 01), 10_000);
    assert_eq!(api.paid_back_question(&small).unwrap(), None);
    // An answer that is neither is asked again.
    assert!(refused(&api, said(third, "perhaps")).contains("choose one"));
}

#[test]
fn counted_it_is_taxed_with_the_bills_and_the_next_bill_follows() {
    // derived: 2,200 as above, 400 of it on the advance of 20,000; then 2% of 30,000 = 600.
    let (_dir, mut api) = two_bills_after_a_refund();
    let w = save(
        &mut api,
        said(bill(5, date!(2025 - 09 - 01), 30_000), "counted"),
    );
    assert_eq!((w.total_tax, w.tax_on_bill), (rs(2_200), rs(600)));
    let on_advance = w.catch_up.iter().find(|c| c.id == "1").unwrap();
    assert_eq!(on_advance.tax, rs(400));
    let w = save(&mut api, bill(6, date!(2025 - 09 - 10), 30_000));
    assert_eq!(w.total_tax, rs(600));
    assert_eq!(w.paid_back, Some(PaidBack::Counted));
}

#[test]
fn earlier_bills_that_differ_are_not_followed() {
    // derived: bill 5 leaves the sum out (nil). Bill 6 counts it: 1,40,000 in all, 2% = 2,800. Bill 7
    // has two answers before it, so it asks; on either its own 2% is 600.
    let (_dir, mut api) = two_bills_after_a_refund();
    save(
        &mut api,
        said(bill(5, date!(2025 - 09 - 01), 30_000), "left_out"),
    );
    let w = save(
        &mut api,
        said(bill(6, date!(2025 - 09 - 10), 30_000), "counted"),
    );
    assert_eq!(w.total_tax, rs(2_800));
    let next = bill(7, date!(2025 - 09 - 20), 30_000);
    assert!(refused(&api, next.clone()).contains("choose one"));
    assert_eq!(save(&mut api, said(next, "left_out")).total_tax, rs(600));
}

#[test]
fn a_bill_with_an_answer_opens_for_alteration_and_can_change_it() {
    let (_dir, mut api) = two_bills_after_a_refund();
    save(
        &mut api,
        said(bill(5, date!(2025 - 09 - 01), 30_000), "left_out"),
    );
    let Outcome::Value(typed) = api.tax_at_source_alteration(VoucherId(5)).unwrap() else {
        panic!("not opened")
    };
    assert_eq!(
        typed.rare.extra.get(ADVANCE_REPAID_KEY).map(String::as_str),
        Some("left_out")
    );
    // derived: counted instead, 2,200 as above.
    let Outcome::Value(again) = api
        .apply_tax_at_source_altered(said(typed, "counted"))
        .unwrap()
    else {
        panic!("not worked")
    };
    assert_eq!(
        stored_tds_working(&again).unwrap().unwrap().total_tax,
        rs(2_200)
    );
}

#[test]
fn an_answer_nothing_turns_on_is_not_kept() {
    let (_dir, api) = file();
    let Outcome::Value(v) = api
        .apply_tax_at_source(said(bill(1, date!(2025 - 09 - 01), 40_000), "counted"))
        .unwrap()
    else {
        panic!("not worked")
    };
    assert_eq!(v.rare.extra.get(ADVANCE_REPAID_KEY), None);
}

#[test]
fn the_receipt_of_an_advance_paid_back_is_known() {
    let (_dir, mut api) = file();
    save(&mut api, advance(1, date!(2025 - 08 - 01), 20_000));
    let back = refund(2, date!(2025 - 08 - 05), 20_000);
    assert!(api.pays_back_an_advance(&back).unwrap());
    let mut other = back;
    other.ledger_lines[1].bills = refs(DrCr::Cr, BillRefKind::New, "X", 20_000).into();
    assert!(!api.pays_back_an_advance(&other).unwrap());
}

#[test]
fn goods_paid_for_in_advance_and_paid_back_ask_the_same() {
    // derived, 1961 s.194Q(1), 0.1% above 50 lakh in the year (`s111_goods_advance.rs`): an advance of
    // 60 lakh is taxed on 10 (1,000) and comes back whole. A purchase of 20: counted, the year is 80,
    // 30 above, 10 taxed: 2,000 on 20. Left out the year is 20: nil. Left out, a purchase of 45 more
    // makes 65: 15 above, 10 of them taxed at the advance, whose tax may be adjusted against the next
    // purchase (CBDT Circular 13/2021 as ICAI gives it, 13.67): 500 on 5.
    const LAKH: i64 = 100_000;
    let (_dir, mut api) = file();
    let mut details = deductor();
    details.buyer_years.insert(2025, true);
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&details))
            .unwrap(),
        Outcome::Value(())
    );
    let role = TdsLedgerRole::Expense {
        nature: TdsNature::PurchaseOfGoods,
    };
    assert_eq!(
        api.set_tds_ledger_role(PROFESSIONAL, Some(&role)).unwrap(),
        Outcome::Value(())
    );
    let purchase = |id: u64, on: Date, lakhs: i64| {
        let mut v = journal(id, on, PROFESSIONAL, BUILDER, lakhs * LAKH);
        v.ledger_lines[1].bills = refs(
            DrCr::Cr,
            BillRefKind::New,
            &format!("INV-{id}"),
            lakhs * LAKH,
        )
        .into();
        v
    };
    let paid = advance_for(
        TdsNature::PurchaseOfGoods,
        1,
        date!(2025 - 08 - 01),
        60 * LAKH,
    );
    assert_eq!(save(&mut api, paid).total_tax, rs(1_000));
    post(&mut api, refund(2, date!(2025 - 08 - 05), 60 * LAKH));
    let first = purchase(3, date!(2025 - 09 - 01), 20);
    assert_eq!(
        api.paid_back_question(&first).unwrap(),
        Some(PaidBackQuestion {
            said: None,
            counted: Some(rs(2_000)),
            left_out: Some(rs(0)),
        })
    );
    assert_eq!(save(&mut api, said(first, "left_out")).total_tax, rs(0));
    let w = save(&mut api, purchase(4, date!(2025 - 10 - 01), 45));
    assert_eq!((w.total_tax, w.taxed), (rs(500), Some(rs(5 * LAKH))));
}
