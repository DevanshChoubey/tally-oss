//! TDS and TCS cases of round s111, worked by hand from the Act or printed by ICAI, and written
//! down before the engine was run.
//!
//! Provenance (`derived` unless a test says otherwise), read 2026-12-25:
//! * `[ITA]` Income-tax Act 2025 as enacted (Gazette print),
//!   <https://resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf>: s.393(1) Table,
//!   s.394(1), s.397(2)(b), s.398(3).
//! * `[TDS26]` ICAI, Direct Tax Laws, chapter 13, tax year 2026-27 (Act as amended by the Finance
//!   Act 2026; edition September 2026), <https://resource.cdn.icai.org/94601bos-aps5939-ch13.pdf>.
//! * The 1961 Act's limits of 2024-25 are from memory of the statute, not an official reading:
//!   each such line says so.

#![allow(
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "a test fails by panicking; amounts grouped in lakhs, and paise as rupees_paise"
)]

use ledgerly_core::{Date, Outcome, Paise};
use ledgerly_tds::{
    DeducteeType, DeductorOffice, DeductorStatus, EarlierCredit, RateBasis, TcsInput, TcsNature,
    TdsInput, TdsNature, TdsWorking, collect_tcs, deduct_tds, deposit_due_date,
    late_payment_interest,
};
use time::macros::date;

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn input(date: Date, nature: TdsNature, deductee: DeducteeType, amount: Paise) -> TdsInput {
    TdsInput {
        date,
        nature,
        deductor: DeductorStatus::NotIndividualHuf,
        deductee,
        pan_furnished: true,
        certificate: None,
        amount,
        earlier: Vec::new(),
        buyer: Some(true),
        bank_payer: false,
        senior_citizen: None,
        non_filer: Some(false),
    }
}

fn worked(i: &TdsInput) -> TdsWorking {
    match deduct_tds(i) {
        Ok(Outcome::Value(w)) => w,
        other => panic!("expected a working, got {other:?}"),
    }
}

/// The tax on one sum to a deductee with no earlier sums.
fn tax(on: Date, nature: TdsNature, deductee: DeducteeType, amount: Paise) -> Paise {
    worked(&input(on, nature, deductee, amount)).total_tax
}

/// The tax on each of a run of sums, each seeing those before it.
fn run(nature: TdsNature, deductee: DeducteeType, sums: &[(Date, i64)]) -> Vec<Paise> {
    let mut earlier: Vec<EarlierCredit> = Vec::new();
    let mut out = Vec::new();
    for (n, (on, amount)) in sums.iter().enumerate() {
        let mut i = input(*on, nature, deductee, rs(*amount));
        i.earlier.clone_from(&earlier);
        let w = worked(&i);
        let taxed = !w.total_tax.is_zero();
        if taxed {
            for e in &mut earlier {
                e.tds_deducted = true;
            }
        }
        earlier.push(EarlierCredit {
            id: format!("V{n}"),
            date: *on,
            nature,
            amount: rs(*amount),
            tds_deducted: taxed,
        });
        out.push(w.total_tax);
    }
    out
}

const TY26: Date = date!(2026 - 06 - 10);
const FY25: Date = date!(2025 - 06 - 10);
const FY24: Date = date!(2024 - 11 - 10);

#[test]
fn contractor_whose_last_bill_takes_the_year_past_one_lakh() {
    // observed in [TDS26] illustration 7: 73,000 paid without tax, then 30,000 on 1-3-2027 to an
    // individual: 1% of 1,03,000 = 1,030.
    let got = run(
        TdsNature::Contractor,
        DeducteeType::IndividualHuf,
        &[
            (date!(2026 - 05 - 01), 25_000),
            (date!(2026 - 08 - 01), 20_000),
            (date!(2026 - 12 - 01), 28_000),
            (date!(2027 - 03 - 01), 30_000),
        ],
    );
    assert_eq!(got, [Paise::ZERO, Paise::ZERO, Paise::ZERO, rs(1_030)]);
}

#[test]
fn contractor_company_of_icai_illustration_9() {
    // observed in [TDS26] illustration 9: "on the whole amount of 1,02,000 from the last payment",
    // to Vilambit Ltd, 2% = 2,040; with a last contract of 14,000 the year is 99,000 and nothing.
    let first = [
        (date!(2026 - 05 - 05), 20_000),
        (date!(2026 - 06 - 06), 15_000),
        (date!(2026 - 08 - 08), 25_000),
        (date!(2026 - 12 - 10), 25_000),
    ];
    let with = |last: i64| {
        let mut all = first.to_vec();
        all.push((date!(2027 - 01 - 29), last));
        run(TdsNature::Contractor, DeducteeType::Company, &all)
    };
    assert_eq!(with(17_000).last(), Some(&rs(2_040)));
    assert!(with(14_000).iter().all(|t| t.is_zero()));
}

#[test]
fn contractor_limits_to_the_rupee() {
    // [ITA] Sl. 6(i): "exceeds" Rs 30,000 for one sum: 30,000 nil; 30,001 x 2% = 600.02, x 1% =
    // 300.01.
    use DeducteeType::{Company, IndividualHuf};
    let c = TdsNature::Contractor;
    assert_eq!(tax(TY26, c, Company, rs(30_000)), Paise::ZERO);
    assert_eq!(tax(TY26, c, Company, rs(30_001)), Paise::new(600_02));
    assert_eq!(tax(TY26, c, IndividualHuf, rs(30_001)), Paise::new(300_01));
    // Four of 25,000 make exactly 1,00,000, which does not exceed it; one rupee more takes 2% of
    // 1,00,001 = 2,000.02.
    let day = |m: u8| Date::from_calendar_date(2026, month(m), 3);
    let four: Vec<(Date, i64)> = (4..8)
        .filter_map(|m| Some((day(m).ok()?, 25_000)))
        .collect();
    assert_eq!(four.len(), 4);
    assert!(run(c, Company, &four).iter().all(|t| t.is_zero()));
    let mut five = four;
    five.push((date!(2026 - 09 - 03), 1));
    assert_eq!(run(c, Company, &five).last(), Some(&Paise::new(2_000_02)));
}

fn month(m: u8) -> time::Month {
    time::Month::try_from(m).unwrap_or(time::Month::April)
}

#[test]
fn a_bill_over_the_single_limit_leaves_the_smaller_ones_until_the_year_passes_one_lakh() {
    // [ITA] Sl. 6(i): 20,000 nil; 40,000 (over 30,000) x 2% = 800, the year being 60,000; then
    // 41,000: year 1,01,000, tax on 41,000 = 820 and on the untaxed 20,000 = 400: 1,220.
    // In all 2% of 1,01,000 = 2,020.
    let mut i = input(
        TY26,
        TdsNature::Contractor,
        DeducteeType::Company,
        rs(40_000),
    );
    let e = |id: &str, on, amount, taxed| EarlierCredit {
        id: id.to_owned(),
        date: on,
        nature: TdsNature::Contractor,
        amount: rs(amount),
        tds_deducted: taxed,
    };
    i.earlier = vec![e("A", date!(2026 - 05 - 01), 20_000, false)];
    assert_eq!(worked(&i).total_tax, rs(800));
    i.amount = rs(41_000);
    i.date = date!(2026 - 07 - 01);
    i.earlier.push(e("B", TY26, 40_000, true));
    assert_eq!(worked(&i).total_tax, rs(1_220));
}

#[test]
fn professional_and_technical_fees_at_their_limits() {
    // [ITA] Sl. 6(iii): Rs 50,000; 10% and 2%. 50,001 x 10% = 5,000.10; x 2% = 1,000.02.
    use TdsNature::{ProfessionalFees, TechnicalFees};
    let f = DeducteeType::Firm;
    for on in [TY26, FY25] {
        assert_eq!(tax(on, ProfessionalFees, f, rs(50_000)), Paise::ZERO);
        assert_eq!(
            tax(on, ProfessionalFees, f, rs(50_001)),
            Paise::new(5_000_10)
        );
        assert_eq!(tax(on, TechnicalFees, f, rs(50_001)), Paise::new(1_000_02));
    }
    // From memory of the 1961 Act before the Finance Act 2025: Rs 30,000. 30,001 x 10% = 3,000.10.
    assert_eq!(tax(FY24, ProfessionalFees, f, rs(30_000)), Paise::ZERO);
    assert_eq!(
        tax(FY24, ProfessionalFees, f, rs(30_001)),
        Paise::new(3_000_10)
    );
}

#[test]
fn a_directors_fee_has_no_limit() {
    // [ITA] Sl. 6(iii) threshold (ii): Nil for (c). 1,000 x 10% = 100.
    let d = TdsNature::DirectorRemuneration;
    assert_eq!(
        tax(TY26, d, DeducteeType::IndividualHuf, rs(1_000)),
        rs(100)
    );
}

#[test]
fn rent_is_tested_by_the_month() {
    // [ITA] Sl. 2(ii): Rs 50,000 "for a month or part of a month"; building 10%, plant 2%.
    // 50,001 x 10% = 5,000.10; x 2% = 1,000.02.
    use TdsNature::{RentLandBuilding, RentMachinery};
    let c = DeducteeType::Company;
    assert_eq!(tax(TY26, RentLandBuilding, c, rs(50_000)), Paise::ZERO);
    assert_eq!(
        tax(TY26, RentLandBuilding, c, rs(50_001)),
        Paise::new(5_000_10)
    );
    assert_eq!(
        tax(TY26, RentMachinery, c, rs(50_001)),
        Paise::new(1_000_02)
    );
    // Twelve months of 50,000 are Rs 6,00,000 in the year and still nil.
    let year: Vec<(Date, i64)> = (4..=12)
        .filter_map(|m| Some((Date::from_calendar_date(2026, month(m), 1).ok()?, 50_000)))
        .collect();
    assert!(run(RentLandBuilding, c, &year).iter().all(|t| t.is_zero()));
}

#[test]
fn commission_at_and_over_twenty_thousand() {
    // [ITA] Sl. 1(ii): 2% over Rs 20,000. 25,000 x 2% = 500 ([TDS26] question 2(i) takes 2% on
    // this sum). 20,000: nil.
    let c = TdsNature::Commission;
    assert_eq!(
        tax(TY26, c, DeducteeType::IndividualHuf, rs(20_000)),
        Paise::ZERO
    );
    assert_eq!(
        tax(TY26, c, DeducteeType::IndividualHuf, rs(25_000)),
        rs(500)
    );
}

#[test]
fn interest_from_a_bank_and_from_anyone_else() {
    // [TDS26] illustration 5(i): bank interest of 54,000 to a man of 45: 5,400.
    let i = |amount: i64, bank: bool, senior: bool| TdsInput {
        bank_payer: bank,
        senior_citizen: Some(senior),
        ..input(
            TY26,
            TdsNature::Interest,
            DeducteeType::IndividualHuf,
            rs(amount),
        )
    };
    assert_eq!(worked(&i(54_000, true, false)).total_tax, rs(5_400));
    // Illustration 5(iii): 28,000 does not exceed 50,000.
    assert_eq!(worked(&i(28_000, true, false)).total_tax, Paise::ZERO);
    // [ITA] Sl. 5(ii)(a): a senior citizen's limit is 1,00,000: 1,00,000 nil; 1,00,001 x 10% =
    // 10,000.10. Sl. 5(iii): any other payer 10,000: 10,001 x 10% = 1,000.10.
    assert_eq!(worked(&i(100_000, true, true)).total_tax, Paise::ZERO);
    assert_eq!(
        worked(&i(100_001, true, true)).total_tax,
        Paise::new(10_000_10)
    );
    assert_eq!(worked(&i(10_000, false, false)).total_tax, Paise::ZERO);
    assert_eq!(
        worked(&i(10_001, false, false)).total_tax,
        Paise::new(1_000_10)
    );
}

#[test]
fn purchase_of_goods_over_fifty_lakh() {
    // [ITA] Sl. 8(ii) and Note 1(b): 0.1% on the part over 50,00,000. 60,00,000: 1,000; without a
    // PAN 5% (s.397(2)(b)(i)(C)): 50,000. Exactly 50,00,000: nil.
    let p = TdsNature::PurchaseOfGoods;
    let c = DeducteeType::Company;
    assert_eq!(tax(TY26, p, c, rs(50_00_000)), Paise::ZERO);
    assert_eq!(tax(TY26, p, c, rs(60_00_000)), rs(1_000));
    let mut i = input(TY26, p, c, rs(60_00_000));
    i.pan_furnished = false;
    assert_eq!(worked(&i).total_tax, rs(50_000));
    // 48,00,000 and then 5,00,000: 3,00,000 over: 300.
    assert_eq!(
        run(
            p,
            c,
            &[(date!(2026 - 05 - 01), 48_00_000), (TY26, 5_00_000)]
        ),
        [Paise::ZERO, rs(300)]
    );
}

#[test]
fn without_a_pan() {
    // [ITA] s.397(2)(b)(i)(C): 20%. Contract of 2,00,000: 40,000.
    let mut i = input(
        TY26,
        TdsNature::Contractor,
        DeducteeType::Company,
        rs(2_00_000),
    );
    i.pan_furnished = false;
    let w = worked(&i);
    assert_eq!((w.total_tax, w.rate_basis), (rs(40_000), RateBasis::NoPan));
    // Below the limit there is still nothing to deduct.
    i.amount = rs(30_000);
    assert_eq!(worked(&i).total_tax, Paise::ZERO);
}

fn tcs(on: Date, nature: TcsNature, pan: bool, amount: i64) -> Paise {
    let i = TcsInput {
        date: on,
        nature,
        buyer: DeducteeType::Firm,
        pan_furnished: pan,
        manufacturing_declaration: false,
        certificate: None,
        amount: rs(amount),
        non_filer: Some(false),
    };
    match collect_tcs(&i) {
        Ok(Outcome::Value(w)) => w.tax,
        other => panic!("expected a working, got {other:?}"),
    }
}

#[test]
fn tcs_rates_on_either_side_of_1_april_2026() {
    // [TDS26] 13.4: liquor, tendu leaves, timber, scrap and minerals 2% for tax year 2026-27.
    // [ITA] s.394(1) as enacted, the rates carried from the 1961 Act: 1%, 5%, 2%, 1%, 1%.
    use TcsNature::{Liquor, Minerals, Scrap, TenduLeaves, TimberForestLease};
    let (old, new) = (date!(2026 - 03 - 31), date!(2026 - 04 - 01));
    for (nature, was) in [
        (Liquor, 1_000),
        (TenduLeaves, 5_000),
        (TimberForestLease, 2_000),
        (Scrap, 1_000),
        (Minerals, 1_000),
    ] {
        assert_eq!(
            tcs(old, nature, true, 1_00_000),
            rs(was),
            "{nature:?} before"
        );
        assert_eq!(
            tcs(new, nature, true, 1_00_000),
            rs(2_000),
            "{nature:?} after"
        );
        // s.397(2)(b)(ii): the higher of twice 2% and 5%: 5,000.
        assert_eq!(
            tcs(new, nature, false, 1_00_000),
            rs(5_000),
            "{nature:?} no PAN"
        );
    }
    // Before, tendu leaves at twice 5% = 10% without a PAN: 10,000.
    assert_eq!(tcs(old, TenduLeaves, false, 1_00_000), rs(10_000));
}

#[test]
fn deposit_days() {
    // [TDS26] rule 218: seven days from the end of the month; 30 April for March.
    let due = |on, tcs| match deposit_due_date(on, tcs, DeductorOffice::Other) {
        Ok(Outcome::Value(d)) => d,
        other => panic!("{other:?}"),
    };
    assert_eq!(due(date!(2026 - 05 - 15), false), date!(2026 - 06 - 07));
    assert_eq!(due(date!(2026 - 12 - 31), false), date!(2027 - 01 - 07));
    assert_eq!(due(date!(2027 - 02 - 28), true), date!(2027 - 03 - 07));
    assert_eq!(due(date!(2027 - 03 - 01), false), date!(2027 - 04 - 30));
    assert_eq!(due(date!(2027 - 03 - 31), true), date!(2027 - 04 - 30));
}

#[test]
fn late_payment_interest_by_both_counts() {
    // [ITA] s.398(3)(a)(ii): 1.5% "for every month or part of a month". 10,000 deducted
    // 15-5-2026, paid 8-6-2026: 25 days are one part of a month from the day, 150; May and June
    // are two calendar months, 300. The Act does not say which.
    let w = match late_payment_interest(rs(10_000), date!(2026 - 05 - 15), date!(2026 - 06 - 08)) {
        Ok(Outcome::Value(w)) => w,
        other => panic!("{other:?}"),
    };
    assert_eq!((w.from_day, w.by_calendar), (rs(150), rs(300)));
}
