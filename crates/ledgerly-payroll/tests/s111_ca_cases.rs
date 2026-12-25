//! Payroll cases of round s111, worked by hand from the law or printed by ICAI, and written down
//! before the engine was run.
//!
//! Provenance (`derived` unless a test says otherwise), read 2026-12-25:
//! * `[EPF]` S.O. 5109(E) of 17-9-2026, wage ceiling Rs 25,000,
//!   <https://www.labour.gov.in/static/uploads/2026/09/2b0f1dbbd3769fc388416186ec145328.pdf>.
//! * `[LAR]` Ministry of Labour, Annual Report 2025-26, ch. 6: EPS 8.33% of wages out of the
//!   employer's share; EDLI 0.5%.
//!   <https://www.labour.gov.in/static/uploads/2026/06/4b7ec0e8206aa4860576d6f75b432e97.pdf>
//! * `[SSR]` Social Security (Central) Rules 2026, rule 19 (ESI 3.25% and 0.75%, each to the next
//!   higher rupee),
//!   <https://www.labour.gov.in/static/uploads/2026/05/49aa9b62c2125499c37399b90e969d67.pdf>.
//! * `[IT26]` ICAI, Income-tax Law, chapter 1, tax year 2026-27,
//!   <https://resource.cdn.icai.org/93394bos-aps5909-ch1.pdf>; `[IT25]` the same for A.Y. 2026-27,
//!   <https://resource.cdn.icai.org/88211bos-aps2299-m1-ch1.pdf>; `[TDS26]` ICAI chapter 13,
//!   <https://resource.cdn.icai.org/94601bos-aps5939-ch13.pdf>.
//! * Maharashtra professional tax: Maharashtra Act XIX of 2023 s.3 (from 1-4-2023), the Gazette
//!   text at the end of
//!   <https://prsindia.org/files/bills_acts/acts_states/maharashtra/1975/1975Maharashtra16.pdf>.
//! * Karnataka professional tax: L.A. Bill 8 of 2025 as introduced, the Bill and not the Act,
//!   <https://prsindia.org/files/bills_acts/bills_states/karnataka/2025/Bill8of2025KA.pdf>.
//! * September 2026's split of the ceiling, the Rs 176 a day and the other States' slabs:
//!   SECONDARY sources only (search extracts of guides); no official page could be opened.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod common;

use common::{pct, rs};
use ledgerly_core::{Date, Decimal, Outcome, Paise, StateCode};
use ledgerly_payroll::esi::{EsiInput, EsiPay, esi_shares};
use ledgerly_payroll::income_tax::{NpsInput, TaxInput, TaxWorking, monthly_tds, months_left};
use ledgerly_payroll::masters::{Gender, TaxRegime};
use ledgerly_payroll::pf::{PfInput, PfShares, establishment_total, pf_shares};
use ledgerly_payroll::pt::{PtInput, professional_tax};
use time::macros::date;

fn value<T: std::fmt::Debug>(o: Outcome<T>) -> T {
    match o {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn pf(wages: i64, from: Date) -> PfShares {
    value(
        pf_shares(&PfInput {
            wages: rs(wages),
            from,
            rate: pct(12, 0),
            eps_member: true,
            eps_joined: Some(date!(2020 - 04 - 01)),
            outside_eps_confirmed: false,
            employed_from: date!(2020 - 04 - 01),
            employed_to: None,
            joined: Some(date!(2020 - 04 - 01)),
            relieved: None,
            date_of_birth: Some(date!(1990 - 06 - 15)),
        })
        .unwrap(),
    )
}

/// (employee, EPS, employer's EPF) in rupees.
fn split(p: &PfShares) -> (Paise, Paise, Paise) {
    (p.employee, p.eps, p.employer_epf)
}

#[test]
fn provident_fund_at_the_old_and_the_new_ceiling() {
    let (aug, oct) = (date!(2026 - 08 - 01), date!(2026 - 10 - 01));
    // 15,000: 12% = 1,800; 8.33% = 1,249.50, to the rupee 1,250; 1,800 - 1,250 = 550; EDLI 75.
    let old = pf(15_000, aug);
    assert_eq!(split(&old), (rs(1_800), rs(1_250), rs(550)));
    assert_eq!(old.edli, rs(75));
    // Wages of 20,000 were capped at 15,000 in August and are not in October:
    // 2,400; 1,666; 734; EDLI 100.
    assert_eq!(split(&pf(20_000, aug)), split(&old));
    let new = pf(20_000, oct);
    assert_eq!(split(&new), (rs(2_400), rs(1_666), rs(734)));
    assert_eq!((new.edli, new.admin), (rs(100), Some(rs(100))));
    // [EPF]: 25,000: 3,000; 2,082.50, to the rupee 2,083; 917; EDLI 125. One rupee over changes
    // nothing.
    for wages in [25_000, 25_001, 80_000] {
        let p = pf(wages, oct);
        assert_eq!(split(&p), (rs(3_000), rs(2_083), rs(917)), "{wages}");
        assert_eq!(p.edli, rs(125));
    }
    // Rupee rounding below the ceiling: 14,999: 1,799.88 -> 1,800; 1,249.4167 -> 1,249; 551.
    assert_eq!(split(&pf(14_999, aug)), (rs(1_800), rs(1_249), rs(551)));
}

#[test]
fn provident_fund_for_september_2026() {
    // SECONDARY (guides quoting EPFO's FAQ): 1 to 16 September at 15,000 and 17 to 30 at 25,000,
    // by thirtieths. Wages 20,000: 8,000 + 9,333.33 = 17,333.33: 12% = 2,080; 8.33% = 1,443.87,
    // 1,444. Wages 30,000: 8,000 + 11,666.67 = 19,666.67: 2,360; 1,638.23, 1,638.
    let sep = date!(2026 - 09 - 01);
    assert_eq!(split(&pf(20_000, sep)), (rs(2_080), rs(1_444), rs(636)));
    assert_eq!(split(&pf(30_000, sep)), (rs(2_360), rs(1_638), rs(722)));
}

#[test]
fn admin_charges_have_a_least_amount() {
    // Rs 500 a month for an establishment (SECONDARY: EPFO's rate page, by search extract).
    // One member on 25,000: 125, so 500; five on 25,000: 625.
    assert_eq!(establishment_total(&[rs(125)], true).unwrap(), rs(500));
    assert_eq!(establishment_total(&[rs(125); 5], true).unwrap(), rs(625));
    assert_eq!(establishment_total(&[rs(125)], false).unwrap(), rs(125));
}

fn esi(wages: i64, earlier: Option<bool>, since: Date) -> (Paise, Paise) {
    esi_in(date!(2026 - 12 - 01), wages, earlier, since)
}

fn esi_in(from: Date, wages: i64, earlier: Option<bool>, since: Date) -> (Paise, Paise) {
    let s = value(
        esi_shares(&EsiInput {
            wages: rs(wages),
            full_wages: rs(wages),
            from,
            days: 31,
            disabled: false,
            registered: true,
            pay: EsiPay::Monthly,
            rates_since: since,
            covered_earlier: earlier,
        })
        .unwrap(),
    );
    (s.employee, s.employer)
}

#[test]
fn state_insurance_rounds_up_and_runs_to_the_end_of_the_period() {
    let april = date!(2026 - 04 - 01);
    // [SSR] rule 19: 20,000: 150 and 650 exactly; 21,000: 157.50 -> 158 and 682.50 -> 683.
    assert_eq!(esi(20_000, None, april), (rs(150), rs(650)));
    assert_eq!(esi(21_000, None, april), (rs(158), rs(683)));
    // A rupee over the ceiling since before the period: not covered.
    assert_eq!(esi(21_001, None, april), (Paise::ZERO, Paise::ZERO));
    // Raised to 22,000 on 1 November, covered in October: to 31 March on the whole wage (Ministry
    // FAQ 124 of 25-10-2026): 165 and 715.
    let raised = date!(2026 - 11 - 01);
    assert_eq!(esi(22_000, Some(true), raised), (rs(165), rs(715)));
}

#[test]
fn state_insurance_share_of_the_lowest_paid() {
    // SECONDARY (search extracts): S.O. 6338(E) of 20-11-2026, from 21-11-2026, exempts from the
    // employee's share one whose average daily wage is that of rule 52 of the 1950 Rules, Rs 176.
    // Rs 4,576 a month over 26 days is Rs 176: nil, and 3.25% = 148.72 -> 149. Rs 4,577: 34.3275
    // -> 35 and 148.7525 -> 149.
    let since = date!(2026 - 04 - 01);
    let december = date!(2026 - 12 - 01);
    let e = |wages| esi_in(december, wages, None, since);
    assert_eq!(e(4_576), (Paise::ZERO, rs(149)));
    assert_eq!(e(4_577), (rs(35), rs(149)));
}

fn pt(state: u8, wages: i64, from: Date, gender: Gender) -> Outcome<Paise> {
    professional_tax(&PtInput {
        state: StateCode::new(state).ok(),
        wages: rs(wages),
        from,
        whole_month: true,
        gender: Some(gender),
    })
    .map(|a| a.tax)
}

#[test]
fn professional_tax_at_the_edges_of_the_slabs() {
    // Maharashtra (27) and Karnataka (29) as cited above; the other States SECONDARY.
    use Gender::{Female, Male};
    let (jan, feb) = (date!(2027 - 01 - 01), date!(2027 - 02 - 01));
    for (state, wages, month, gender, tax) in [
        (27, 7_500, jan, Male, 0),
        (27, 7_501, jan, Male, 175),
        (27, 10_000, feb, Male, 175),
        (27, 10_001, jan, Male, 200),
        (27, 10_001, feb, Male, 300),
        (27, 25_000, feb, Female, 0),
        (27, 25_001, jan, Female, 200),
        (27, 25_001, feb, Female, 300),
        (29, 24_999, feb, Male, 0),
        (29, 25_000, jan, Male, 200),
        (29, 25_000, feb, Male, 300),
        (36, 15_000, feb, Male, 0),
        (36, 15_001, jan, Male, 150),
        (36, 20_000, jan, Male, 150),
        (36, 20_001, feb, Male, 200),
        (37, 20_001, jan, Male, 200),
        (24, 12_000, jan, Male, 0),
        (24, 12_001, feb, Male, 200),
    ] {
        let got = pt(state, wages, month, gender);
        assert_eq!(got, Outcome::Value(rs(tax)), "{state} {wages} {month}");
    }
    // West Bengal to September 2026.
    let sep = date!(2026 - 09 - 01);
    for (wages, tax) in [
        (10_000, 0),
        (10_001, 110),
        (15_001, 130),
        (25_001, 150),
        (40_001, 200),
    ] {
        assert_eq!(
            pt(19, wages, sep, Male),
            Outcome::Value(rs(tax)),
            "WB {wages}"
        );
    }
}

fn year(regime: TaxRegime, born: Date, gross: i64) -> TaxWorking {
    value(
        monthly_tds(&TaxInput {
            regime,
            resident: true,
            pan_furnished: true,
            date_of_birth: Some(born),
            month: date!(2027 - 03 - 01),
            salary_to_date: Paise::ZERO,
            salary_this_month: rs(gross),
            projected: Paise::ZERO,
            leaving: None,
            previous_salary: Paise::ZERO,
            professional_tax: Paise::ZERO,
            tax_to_date: Paise::ZERO,
            previous_tax: Paise::ZERO,
            nps: NpsInput::default(),
        })
        .unwrap(),
    )
}

const YOUNG: Date = date!(1980 - 06 - 15);

/// The year's tax on a total income under the default regime (gross 75,000 more).
fn new(income: i64) -> Paise {
    year(TaxRegime::Section202, YOUNG, income + 75_000).annual
}

/// The year's tax on a total income under the regular regime (gross 50,000 more).
fn old(income: i64, born: Date) -> Paise {
    year(TaxRegime::Regular, born, income + 50_000).annual
}

#[test]
fn the_rebate_and_its_relief_at_twelve_lakh() {
    // 12,00,000: tax 60,000, rebate 60,000. 12,10,000: tax 61,500, held to 10,000, cess 400.
    assert_eq!(new(12_00_000), Paise::ZERO);
    assert_eq!(new(12_00_010), rs(10)); // held to 10; cess 0.40; 10.40 to the nearest ten
    assert_eq!(new(12_10_000), rs(10_400));
    // observed in [IT25]: 12,15,000: 62,250 held to 15,000, cess 600: 15,600.
    assert_eq!(new(12_15_000), rs(15_600));
    // 12,70,000: 60,000 + 10,500 = 70,500, held to 70,000, with cess 72,800.
    assert_eq!(new(12_70_000), rs(72_800));
    // 12,71,000: 70,650 is under 71,000, so no relief: 70,650 + 2,826 = 73,476, rounded 73,480.
    assert_eq!(new(12_71_000), rs(73_480));
}

#[test]
fn icai_answers_on_salary() {
    // observed in [TDS26] question 11(iii): gross 13,50,000 less 75,000 = 12,75,000: 74,100.
    let w = year(TaxRegime::Section202, YOUNG, 13_50_000);
    assert_eq!((w.total_income, w.annual), (rs(12_75_000), rs(74_100)));
    // The average each month from April: 74,100 / 12 = 6,175 on 1,12,500 a month.
    let april = date!(2026 - 04 - 01);
    let w = value(
        monthly_tds(&TaxInput {
            regime: TaxRegime::Section202,
            resident: true,
            pan_furnished: true,
            date_of_birth: Some(YOUNG),
            month: april,
            salary_to_date: Paise::ZERO,
            salary_this_month: rs(1_12_500),
            projected: rs(1_12_500 * i64::from(months_left(april))),
            leaving: None,
            previous_salary: Paise::ZERO,
            professional_tax: Paise::ZERO,
            tax_to_date: Paise::ZERO,
            previous_tax: Paise::ZERO,
            nps: NpsInput::default(),
        })
        .unwrap(),
    );
    assert_eq!(w.monthly, Decimal::from(6_175));
}

#[test]
fn surcharge_and_its_relief_in_icai_illustrations() {
    // observed in [IT26] illustrations 5 to 8.
    assert_eq!(old(51_00_000, YOUNG), rs(14_69_000));
    assert_eq!(new(1_01_00_000), rs(30_55_520));
    assert_eq!(old(2_01_00_000, YOUNG), rs(70_55_750));
    // Illustration 8, aged 65: the default regime stops at 25%, the regular one is 37%.
    let elder = date!(1961 - 06 - 15);
    assert_eq!(new(5_01_00_000), rs(1_89_93_000));
    assert_eq!(old(5_01_00_000, elder), rs(1_93_57_000));
}

#[test]
fn surcharge_just_over_fifty_lakh_and_two_crore() {
    // 50,00,000: 3,00,000 + 30% of 26,00,000 = 10,80,000; no surcharge; cess 43,200.
    assert_eq!(new(50_00_000), rs(11_23_200));
    // 50,10,000: 10,83,000 + 10% = 11,91,300, held to 10,80,000 + 10,000 = 10,90,000; + 4%.
    assert_eq!(new(50_10_000), rs(11_33_600));
    // 2,00,10,000: 55,83,000 + 25% = 69,78,750, held to 55,80,000 x 1.15 + 10,000 = 64,27,000;
    // + 4% = 66,84,080.
    assert_eq!(new(2_00_10_000), rs(66_84_080));
}

#[test]
fn the_regular_regimes_rebate_has_no_relief() {
    // [IT26] step 10: up to 5,00,000 nil; 5,00,010: 12,500 + 2 = 12,502, + 4% = 13,002.08,
    // rounded 13,000.
    assert_eq!(old(5_00_000, YOUNG), Paise::ZERO);
    assert_eq!(old(5_00_010, YOUNG), rs(13_000));
}

// ---- Second pass: the monthly deduction for tax year 2026-27 ----

/// One month under the default regime: pay to date, this month's, all the months left, the tax
/// deducted, and salary and tax of an earlier employer. Rupees.
fn deduction(month: Date, pay: [i64; 3], deducted: i64, earlier: (i64, i64)) -> TaxWorking {
    value(
        monthly_tds(&TaxInput {
            regime: TaxRegime::Section202,
            resident: true,
            pan_furnished: true,
            date_of_birth: Some(YOUNG),
            month,
            salary_to_date: rs(pay[0]),
            salary_this_month: rs(pay[1]),
            projected: rs(pay[2]),
            leaving: None,
            previous_salary: rs(earlier.0),
            professional_tax: Paise::ZERO,
            tax_to_date: rs(deducted),
            previous_tax: rs(earlier.1),
            nps: NpsInput::default(),
        })
        .unwrap(),
    )
}

#[test]
fn a_raise_in_october_is_spread_over_the_months_left() {
    // Income-tax Act 2025 s.392(1) and (5): the average rate on the year's estimated salary, with
    // an earlier shortfall made good in later deductions.
    // 1,00,000 a month from April: 12,00,000 - 75,000 = 11,25,000: nil.
    let april = deduction(date!(2026 - 04 - 01), [0, 1_00_000, 11_00_000], 0, (0, 0));
    assert_eq!(april.monthly, Decimal::ZERO);
    // 1,50,000 from October: 6,00,000 + 9,00,000 - 75,000 = 14,25,000: 60,000 + 15% of 2,25,000
    // = 93,750; cess 3,750; 97,500 over six months = 16,250.
    let october = deduction(
        date!(2026 - 10 - 01),
        [6_00_000, 1_50_000, 7_50_000],
        0,
        (0, 0),
    );
    assert_eq!(october.annual, rs(97_500));
    assert_eq!(october.monthly, Decimal::from(16_250));
    // March takes what is left: 97,500 - 81,250 = 16,250; 17,500 when only 80,000 was deducted;
    // nothing when 98,000 was.
    for (before, march) in [(81_250, 16_250), (80_000, 17_500), (98_000, 0)] {
        let w = deduction(
            date!(2027 - 03 - 01),
            [13_50_000, 1_50_000, 0],
            before,
            (0, 0),
        );
        assert_eq!(w.monthly, Decimal::from(march), "{before}");
    }
}

#[test]
fn joining_in_october_with_and_without_an_earlier_salary() {
    // s.392(4): the earlier employer's 6,00,000 and its tax of 10,000 count: (97,500 - 10,000)
    // / 6 = 14,583.33. Without them 9,00,000 - 75,000 = 8,25,000: nil.
    let october = date!(2026 - 10 - 01);
    let pay = [0, 1_50_000, 7_50_000];
    let with = deduction(october, pay, 0, (6_00_000, 10_000));
    assert_eq!(with.annual, rs(97_500));
    assert_eq!(with.monthly.round_dp(2), Decimal::new(14_583_33, 2));
    assert_eq!(deduction(october, pay, 0, (0, 0)).monthly, Decimal::ZERO);
}

#[test]
fn a_bonus_in_march_takes_the_years_balance() {
    // 1,10,000 a month: 13,20,000 - 75,000 = 12,45,000: 66,750 held to 45,000, cess 1,800:
    // 46,800, or 3,900 a month. A bonus of 2,00,000 in March: 14,45,000: 60,000 + 36,750 =
    // 96,750, cess 3,870: 1,00,620, less 11 x 3,900 = 42,900: 57,720.
    let april = deduction(date!(2026 - 04 - 01), [0, 1_10_000, 12_10_000], 0, (0, 0));
    assert_eq!(april.monthly, Decimal::from(3_900));
    let march = deduction(
        date!(2027 - 03 - 01),
        [12_10_000, 3_10_000, 0],
        42_900,
        (0, 0),
    );
    assert_eq!(march.annual, rs(1_00_620));
    assert_eq!(march.monthly, Decimal::from(57_720));
}
