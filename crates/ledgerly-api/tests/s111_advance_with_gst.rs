//! S111: TDS on an advance for services with GST in it.
//!
//! Provenance: `derived`, by hand in each test. CBDT Circular 23/2017 of 19 July 2017, as ICAI
//! quotes it (resource.cdn.icai.org/94601bos-aps5939-ch13.pdf, 13.60, 13.61 and 13.66, read
//! 2026-12-25): where the agreement shows the GST on services separately, tax is deducted "on the
//! amount paid or payable without including such 'GST on services' component". A firm is deducted
//! from at two per cent; none on one sum of Rs 30,000 or less while the year's sums stay at
//! Rs 1,00,000 or less (1961 s.194C(1), (5), cited in `s98_tds_advance.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::{DeductionStatus, TdsNature, TdsWorking};
use ledgerly_api::tds::voucher::{
    ADVANCE_TDS_KEY, AdvanceTds, stored_advance_gst, stored_advance_tds, stored_tds_working,
};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_model::{BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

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

fn reference(kind: BillRefKind, name: &str, amount: SignedAmount) -> BillAllocation {
    BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: None,
        credit_days: None,
        amount,
    }
}

/// A payment of `paid` to the builder on Advance reference A1, with `gst` in it when given.
fn advance_for(nature: TdsNature, paid: Paise, gst: Option<Paise>) -> Voucher {
    let mut party = line(BUILDER, SignedAmount::dr(paid));
    party.bills = vec![reference(
        BillRefKind::Advance,
        "A1",
        SignedAmount::dr(paid),
    )]
    .into();
    let mut v = voucher(
        1,
        BaseVoucherKind::Payment,
        date!(2025 - 08 - 01),
        vec![party, line(BANK, SignedAmount::cr(paid))],
    );
    let details = AdvanceTds {
        nature,
        includes_gst: true,
    };
    v.rare.extra.insert(
        ADVANCE_TDS_KEY.to_owned(),
        details.to_text_with_gst(gst).unwrap(),
    );
    v
}

fn advance(paid: Paise, gst: Paise) -> Voucher {
    advance_for(TdsNature::Contractor, paid, Some(gst))
}

/// A bill of `value` and `gst`, credited to the builder on these references.
fn bill(
    id: u64,
    on: Date,
    value: Paise,
    gst: Paise,
    refs: &[(BillRefKind, &str, Paise)],
) -> Voucher {
    let total = value.checked_add(gst).unwrap();
    let mut party = line(BUILDER, SignedAmount::cr(total));
    party.bills = refs
        .iter()
        .map(|(kind, name, amount)| reference(*kind, name, SignedAmount::cr(*amount)))
        .collect::<Vec<_>>()
        .into();
    let mut lines = vec![line(CONTRACT, SignedAmount::dr(value))];
    if !gst.is_zero() {
        lines.push(line(IGST, SignedAmount::dr(gst)));
    }
    lines.push(party);
    voucher(id, BaseVoucherKind::Journal, on, lines)
}

fn value(outcome: Outcome<Voucher>) -> Voucher {
    match outcome {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn refused(api: &Api, v: Voucher) -> String {
    match api.apply_tax_at_source(v).unwrap() {
        Outcome::Unsupported(u) => format!("{} {}", u.what, u.reason),
        Outcome::Value(v) => panic!("expected a refusal: {v:?}"),
    }
}

fn save(api: &mut Api, v: Voucher) -> Voucher {
    let v = value(api.apply_tax_at_source(v).unwrap());
    post(api, v.clone());
    v
}

fn worked(v: &Voucher) -> TdsWorking {
    stored_tds_working(v).unwrap().unwrap()
}

fn on(v: &Voucher, ledger: LedgerId) -> Paise {
    amount_on(v, ledger).map_or(Paise::ZERO, |a| a.amount)
}

#[test]
fn an_advance_is_taxed_without_the_gst_the_agreement_shows() {
    // derived: 1,18,000 paid, 18,000 of it GST: 2% of 1,00,000 = 2,000. The bank pays 1,18,000 -
    // 2,000 = 1,16,000 and the party is debited with the whole 1,18,000. The quarter's row is the
    // amount without GST.
    let (_dir, mut api) = file();
    let v = save(&mut api, advance(rs(118_000), rs(18_000)));
    let w = worked(&v);
    assert_eq!((w.base, w.total_tax), (rs(100_000), rs(2_000)));
    assert_eq!(on(&v, BANK), rs(116_000));
    assert_eq!(on(&v, BUILDER), rs(118_000));
    assert_eq!(on(&v, TDS_CONTRACT), rs(2_000));
    let Outcome::Value(data) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
        panic!("return unsupported")
    };
    assert_eq!(data.deductees[0].amount, rs(100_000));
    assert_eq!(data.deductees[0].tax, rs(2_000));
}

#[test]
fn the_limit_is_tested_without_the_gst() {
    // derived: 35,400 with 5,400 of GST is a sum of 30,000, which is not above 30,000: nil.
    let (_dir, api) = file();
    let v = value(
        api.apply_tax_at_source(advance(rs(35_400), rs(5_400)))
            .unwrap(),
    );
    assert_eq!(worked(&v).status, DeductionStatus::BelowThreshold);
    assert_eq!(worked(&v).year_total, rs(30_000));
}

#[test]
fn a_bill_against_it_is_taxed_on_the_value_the_advance_did_not_pay() {
    // derived: the advance of 1,18,000 paid 1,00,000 of value and 18,000 of GST. A bill of
    // 1,50,000 and 27,000 GST (18% too) against it, 59,000 new: 1,50,000 - 1,00,000 = 50,000 is
    // left, 2% = 1,000, off the new reference: 58,000. 2,000 + 1,000 = 2% of 1,50,000.
    let (_dir, mut api) = file();
    save(&mut api, advance(rs(118_000), rs(18_000)));
    let v = save(
        &mut api,
        bill(
            2,
            date!(2025 - 08 - 20),
            rs(150_000),
            rs(27_000),
            &[
                (BillRefKind::Against, "A1", rs(118_000)),
                (BillRefKind::New, "INV-2", rs(59_000)),
            ],
        ),
    );
    let w = worked(&v);
    assert_eq!((w.base, w.total_tax), (rs(50_000), rs(1_000)));
    assert_eq!(w.advance_cover[0].amount, rs(100_000));
    assert_eq!(w.year_total, rs(150_000));
    assert_eq!(on(&v, BUILDER), rs(176_000));
}

#[test]
fn parts_of_the_advance_never_add_up_to_more_than_its_value() {
    // derived: 50,000 paid at 18%: GST 50,000 x 18/118 = 7,627.12, value 42,372.88, tax 2% =
    // 847.4576, 847.46. Two bills of 21,186.44 + 3,813.56 (18% is 3,813.5592) = 25,000 each use
    // half: 42,372.88 / 2 = 21,186.44 of value each, so neither leaves anything to tax.
    let (_dir, mut api) = file();
    let v = save(&mut api, advance(rs(50_000), Paise::new(762_712)));
    assert_eq!(worked(&v).base, Paise::new(4_237_288));
    assert_eq!(worked(&v).total_tax, Paise::new(84_746));
    for (id, day) in [(2, date!(2025 - 08 - 20)), (3, date!(2025 - 08 - 21))] {
        let v = save(
            &mut api,
            bill(
                id,
                day,
                Paise::new(2_118_644),
                Paise::new(381_356),
                &[(BillRefKind::Against, "A1", rs(25_000))],
            ),
        );
        assert_eq!(worked(&v).total_tax, Paise::ZERO);
        assert_eq!(worked(&v).advance_cover[0].amount, Paise::new(2_118_644));
    }
}

#[test]
fn a_bill_whose_gst_is_in_another_proportion_is_refused() {
    // The advance is 18 of GST to 100 of value. A bill at 5%, and one with no GST on it (reverse
    // charge, say), do not say how much of their value the advance paid.
    let (_dir, mut api) = file();
    save(&mut api, advance(rs(118_000), rs(18_000)));
    for (value, gst) in [(rs(100_000), rs(5_000)), (rs(118_000), Paise::ZERO)] {
        let total = value.checked_add(gst).unwrap();
        let refs = [(BillRefKind::Against, "A1", total)];
        let text = refused(&api, bill(2, date!(2025 - 08 - 20), value, gst, &refs));
        assert!(text.contains("same proportion"), "{text}");
    }
}

#[test]
fn a_bill_after_part_of_it_was_paid_back_is_refused() {
    let (_dir, mut api) = file();
    save(&mut api, advance(rs(118_000), rs(18_000)));
    let mut party = line(BUILDER, SignedAmount::cr(rs(59_000)));
    party.bills = vec![reference(
        BillRefKind::Against,
        "A1",
        SignedAmount::cr(rs(59_000)),
    )]
    .into();
    save(
        &mut api,
        voucher(
            2,
            BaseVoucherKind::Receipt,
            date!(2025 - 08 - 10),
            vec![line(BANK, SignedAmount::dr(rs(59_000))), party],
        ),
    );
    let refs = [(BillRefKind::Against, "A1", rs(59_000))];
    let text = refused(
        &api,
        bill(3, date!(2025 - 08 - 20), rs(50_000), rs(9_000), &refs),
    );
    assert!(text.contains("was paid back"), "{text}");
}

#[test]
fn an_advance_whose_gst_is_not_told_or_not_possible_is_refused() {
    let (_dir, api) = file();
    let paid = rs(118_000);
    let nature = TdsNature::Contractor;
    let missing = refused(&api, advance_for(nature, paid, None));
    assert!(missing.contains("Alt+J"), "{missing}");
    for gst in [Paise::ZERO, paid] {
        let text = refused(&api, advance(paid, gst));
        assert!(text.contains("less than the advance"), "{text}");
    }
    // Goods paid for before the bill are taxed on the whole amount, which the bill cannot follow.
    let goods = advance_for(TdsNature::PurchaseOfGoods, paid, Some(rs(18_000)));
    let text = refused(&api, goods);
    assert!(text.contains("whole amount"), "{text}");
}

#[test]
fn the_gst_is_kept_beside_the_answers_and_an_older_payment_has_none() {
    let v = advance(rs(118_000), rs(18_000));
    assert_eq!(
        v.rare.extra.get(ADVANCE_TDS_KEY).map(String::as_str),
        Some(r#"{"nature":"contractor","includes_gst":true,"gst":1800000}"#)
    );
    assert_eq!(stored_advance_gst(&v), Some(rs(18_000)));
    let details = stored_advance_tds(&v).unwrap().unwrap();
    assert!(details.includes_gst);
    // The text round s98 kept.
    let mut old = v;
    old.rare.extra.insert(
        ADVANCE_TDS_KEY.to_owned(),
        r#"{"nature":"contractor","includes_gst":false}"#.to_owned(),
    );
    assert_eq!(stored_advance_gst(&old), None);
    assert!(!stored_advance_tds(&old).unwrap().unwrap().includes_gst);
}
