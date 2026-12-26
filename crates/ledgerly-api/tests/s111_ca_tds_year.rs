//! A year of TDS and TCS in the books of round s111, tax year 2026-27: sums worked by hand or
//! printed by ICAI, written down before the engine was run.
//!
//! Provenance, read 2026-12-25: `[TDS26]` ICAI, Direct Tax Laws, chapter 13, tax year 2026-27,
//! <https://resource.cdn.icai.org/94601bos-aps5939-ch13.pdf> (the Act as amended by the Finance
//! Act 2026). Whether tax is collected on the GST in the price of scrap is not said there; the
//! Act's words "amount payable by the buyer" are followed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::TdsNature;
use ledgerly_api::tds::voucher::{ADVANCE_TDS_KEY, AdvanceTds, stored_tds_working};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_model::{BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

#[test]
fn icai_illustration_9_through_the_books_and_the_statement() {
    // observed in [TDS26] illustration 9: payments of 20,000, 15,000, 25,000, 25,000 and 17,000
    // to one contractor: tax "on the whole amount of 1,02,000 from the last payment"; 2% = 2,040,
    // so the last bill leaves 14,960 to pay.
    let (_dir, mut api) = tds_file();
    for (id, on, rupees) in [
        (1, date!(2026 - 05 - 05), 20_000),
        (2, date!(2026 - 06 - 06), 15_000),
        (3, date!(2026 - 08 - 08), 25_000),
        (4, date!(2026 - 12 - 10), 25_000),
    ] {
        let v = applied(&api, journal(id, on, CONTRACT, BUILDER, rupees));
        assert_eq!(amount_on(&v, TDS_CONTRACT), None, "bill {id}");
        post(&mut api, v);
    }
    let last = applied(
        &api,
        journal(5, date!(2027 - 01 - 29), CONTRACT, BUILDER, 17_000),
    );
    assert_eq!(
        amount_on(&last, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(2_040)))
    );
    assert_eq!(
        amount_on(&last, BUILDER),
        Some(SignedAmount::cr(rs(14_960)))
    );
    post(&mut api, last);
    // [TDS26] rule 218 and 219: due on 7 February 2027; Form 140 for the quarter to 31 March.
    let o = match api
        .tds_outstandings(TaxKind::Tds, date!(2027 - 02 - 10))
        .unwrap()
    {
        Outcome::Value(o) => o,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(o.total_pending, rs(2_040));
    assert!(o.rows.iter().all(|r| r.overdue_days == Some(3)));
    let q4 = match api.quarterly_return(TaxKind::Tds, 2026, 4).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(q4.form, "Form 140");
    assert_eq!(
        (q4.from, q4.to),
        (date!(2027 - 01 - 01), date!(2027 - 03 - 31))
    );
}

#[test]
fn tax_is_not_deducted_on_gst_shown_apart() {
    // [TDS26] 13.4 (after CBDT Circular 23/2017): GST "indicated separately" is outside the sum.
    // A fee of 60,000 with 10,800 of GST, no PAN: 20% of 60,000 = 12,000; 58,800 is left to pay.
    let (_dir, api) = tds_file();
    let mut v = journal(
        1,
        date!(2026 - 07 - 01),
        PROFESSIONAL,
        CONSULTANT_NO_PAN,
        60_000,
    );
    v.push_ledger_line(line(IGST, SignedAmount::dr(rs(10_800))));
    for l in &mut v.ledger_lines {
        if l.ledger == CONSULTANT_NO_PAN {
            l.amount = SignedAmount::cr(rs(70_800));
        }
    }
    let v = applied(&api, v);
    let w = stored_tds_working(&v).unwrap().unwrap();
    assert_eq!((w.base, w.total_tax), (rs(60_000), rs(12_000)));
    assert_eq!(
        amount_on(&v, CONSULTANT_NO_PAN),
        Some(SignedAmount::cr(rs(58_800)))
    );
}

#[test]
fn scrap_is_two_per_cent_from_april_2026() {
    // [TDS26] 13.4: scrap 2%. 1,00,000 + IGST 18,000 payable by the buyer: 1% = 1,180 on 31 March
    // 2026 and 2% = 2,360 on 1 April 2026.
    let (_dir, api) = tds_file();
    for (on, tax) in [
        (date!(2026 - 03 - 31), 1_180),
        (date!(2026 - 04 - 01), 2_360),
    ] {
        let mut v = voucher(
            1,
            BaseVoucherKind::Sales,
            on,
            vec![
                line(SCRAP_BUYER, SignedAmount::dr(rs(1_18_000))),
                line(SCRAP_SALES, SignedAmount::cr(rs(1_00_000))),
                line(IGST, SignedAmount::cr(rs(18_000))),
            ],
        );
        v.party = Some(SCRAP_BUYER);
        let v = match api.apply_tcs(v).unwrap() {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
        assert_eq!(amount_on(&v, TCS_ANY), Some(SignedAmount::cr(rs(tax))));
        assert_eq!(
            amount_on(&v, SCRAP_BUYER),
            Some(SignedAmount::dr(rs(1_18_000 + tax)))
        );
    }
}

// ---- Second pass: an advance, then the bill set against it ----

/// The file with bill-wise tracking on the party and, for `goods`, the professional fees ledger
/// made one for goods, the company being a buyer in 2026-27.
fn advance_file(goods: bool) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!()
    };
    let mut party = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    party.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let r = api.execute(Command::AlterLedger(party)).unwrap();
    assert!(matches!(r, Outcome::Value(_)), "{r:?}");
    if goods {
        let mut details = deductor();
        details.buyer_years.insert(2026, true);
        let role = TdsLedgerRole::Expense {
            nature: TdsNature::PurchaseOfGoods,
        };
        let set = api.set_deductor_details(TaxKind::Tds, Some(&details));
        assert_eq!(set.unwrap(), Outcome::Value(()));
        let set = api.set_tds_ledger_role(PROFESSIONAL, Some(&role));
        assert_eq!(set.unwrap(), Outcome::Value(()));
    }
    (dir, api)
}

fn with_refs(mut v: Voucher, refs: &[(BillRefKind, &str, SignedAmount)]) -> Voucher {
    for l in &mut v.ledger_lines {
        if l.ledger == BUILDER {
            l.bills = refs
                .iter()
                .map(|(kind, name, amount)| BillAllocation {
                    kind: *kind,
                    name: (*name).to_owned(),
                    due_date: None,
                    credit_days: None,
                    amount: *amount,
                })
                .collect();
        }
    }
    v
}

/// The tax on an advance of `advance` on 1 May 2026, then on a bill of `bill` on 1 June set
/// against it; `None` where the engine refuses.
fn advance_then_bill(
    nature: TdsNature,
    expense: LedgerId,
    (advance, bill): (i64, i64),
    includes_gst: bool,
) -> (Option<Paise>, Option<Paise>) {
    let (_dir, mut api) = advance_file(nature == TdsNature::PurchaseOfGoods);
    let on: Date = date!(2026 - 05 - 01);
    let paid = SignedAmount::dr(rs(advance));
    let mut first = voucher(
        1,
        BaseVoucherKind::Payment,
        on,
        vec![
            line(BUILDER, paid),
            line(BANK, SignedAmount::cr(rs(advance))),
        ],
    );
    first = with_refs(first, &[(BillRefKind::Advance, "A1", paid)]);
    let details = AdvanceTds {
        nature,
        includes_gst,
    };
    first
        .rare
        .extra
        .insert(ADVANCE_TDS_KEY.to_owned(), details.to_text().unwrap());
    let tax = |v: &Voucher| stored_tds_working(v).unwrap().unwrap().total_tax;
    let on_advance = match api.apply_tax_at_source(first).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(_) => return (None, None),
    };
    let first_tax = tax(&on_advance);
    post(&mut api, on_advance);
    let rest = SignedAmount::cr(rs(bill - advance));
    let second = with_refs(
        journal(2, date!(2026 - 06 - 01), expense, BUILDER, bill),
        &[
            (BillRefKind::Against, "A1", SignedAmount::cr(rs(advance))),
            (BillRefKind::New, "B1", rest),
        ],
    );
    match api.apply_tax_at_source(second).unwrap() {
        Outcome::Value(v) => (Some(first_tax), Some(tax(&v))),
        Outcome::Unsupported(_) => (Some(first_tax), None),
    }
}

#[test]
fn an_advance_then_its_bill_are_taxed_once() {
    // Income-tax Act 2025 s.393(1)(c): at credit or payment, "whichever is earlier".
    // Contractor, a firm, 2%: 40,000 -> 800; a bill of 60,000 -> the other 20,000: 400.
    let c = advance_then_bill(TdsNature::Contractor, CONTRACT, (40_000, 60_000), false);
    assert_eq!(c, (Some(rs(800)), Some(rs(400))));
    // Professional, 10%: 60,000 -> 6,000; a bill of 1,00,000 -> 4,000.
    let p = advance_then_bill(
        TdsNature::ProfessionalFees,
        PROFESSIONAL,
        (60_000, 1_00_000),
        false,
    );
    assert_eq!(p, (Some(rs(6_000)), Some(rs(4_000))));
}

#[test]
fn an_advance_for_goods_counts_towards_fifty_lakh() {
    // [TDS26] on Sl. 8(ii), answer 5: the deduction applies to an advance. 50,00,000 is not over
    // the limit: nil; the bill of 60,00,000 set against it is 10,00,000 over: 0.1% = 1,000.
    let g = |sums| advance_then_bill(TdsNature::PurchaseOfGoods, PROFESSIONAL, sums, false);
    assert_eq!(
        g((50_00_000, 60_00_000)),
        (Some(Paise::ZERO), Some(rs(1_000)))
    );
    // An advance of 60,00,000 is 10,00,000 over: 1,000. The bill of 70,00,000 set against it adds
    // the 10,00,000 the advance did not pay: 1,000. Together 0.1% of the year's 20,00,000 over.
    // Refused until round s111, which taxes each part once.
    assert_eq!(
        g((60_00_000, 70_00_000)),
        (Some(rs(1_000)), Some(rs(1_000)))
    );
}

#[test]
fn an_advance_with_gst_in_it_gets_no_figure() {
    // [TDS26] on Sl. 8(ii), the table after CBDT Circular 13/2021: on payment before credit, the
    // "whole amount", the tax in it not being identifiable: 59,00,000 -> 900 by hand. For a
    // contractor's 59,000 no text read says what is left out. The engine refuses both.
    let goods = TdsNature::PurchaseOfGoods;
    let g = advance_then_bill(goods, PROFESSIONAL, (59_00_000, 60_00_000), true);
    assert_eq!(g, (None, None));
    let c = advance_then_bill(TdsNature::Contractor, CONTRACT, (59_000, 60_000), true);
    assert_eq!(c, (None, None));
}
