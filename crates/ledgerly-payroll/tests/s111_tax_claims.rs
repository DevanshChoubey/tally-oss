//! Round s111: what an employee in the regular regime claims: the exemption of house rent
//! allowance, and the year's deductions and house property loss.
//!
//! Provenance: `derived` by hand from Income-tax Act 2025 s.109(1)(b), s.123, s.124(3), s.126,
//! s.129 and s.202(2), and Rule 279 as ICAI's unit on salaries states it
//! (resource.cdn.icai.org/93396bos-aps5909-ch3u1.pdf, read 2026-12-25), whose two worked examples
//! are the first two tests. Slab figures as in `s110_income_tax.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use ledgerly_core::{Date, Outcome, Paise};
use ledgerly_payroll::income_tax::{NpsInput, TaxInput, TaxWorking, monthly_tds_with};
use ledgerly_payroll::masters::{
    Calculation, Employee, PayHeadType, SalaryDetails, SalaryLine, SalaryOwner, StatutoryType,
    TaxComponent, TaxRegime,
};
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate};
use ledgerly_payroll::tax_claims::{
    Relief, RentCity, RentMonth, RentPaid, TaxDeclaration, rent_exempt,
};
use ledgerly_payroll::{PayInput, Process, check_employee, compute_pay};
use time::Month;
use time::macros::date;

/// The month `n` of the tax year 2026-27, April being 0.
fn month(n: u8) -> Date {
    let (year, m) = if n < 9 { (2026, n + 4) } else { (2027, n - 8) };
    Date::from_calendar_date(year, Month::try_from(m).unwrap(), 1).unwrap()
}

fn paid(n: u8, received: i64, salary: i64) -> RentMonth {
    RentMonth {
        month: month(n),
        received: rs(received),
        salary: rs(salary),
    }
}

fn rent(from: Date, monthly: i64, city: RentCity) -> RentPaid {
    RentPaid {
        from,
        monthly: rs(monthly),
        city,
    }
}

fn tenant(rents: Vec<RentPaid>) -> Employee {
    let mut e = employee(1, "Asha", date!(2020 - 04 - 01));
    e.tax_regime = TaxRegime::Regular;
    e.date_of_birth = Some(date!(1990 - 06 - 15));
    e.tax_claims.rents = rents;
    e
}

fn exempt(e: &Employee, months: &[RentMonth]) -> Paise {
    match rent_exempt(e, months).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

#[test]
fn icai_illustration_1_at_kanpur() {
    // Salary 46,000, HRA 15,000, rent 16,000 a month: 16,000 - 4,600 = 11,400 is the least
    // (40% of salary is 18,400); 11,400 x 12 = 1,36,800, ICAI's figure.
    let e = tenant(vec![rent(month(0), 16_000, RentCity::Other)]);
    let year: Vec<_> = (0..12).map(|n| paid(n, 15_000, 46_000)).collect();
    assert_eq!(exempt(&e, &year), rs(1_36_800));
}

#[test]
fn icai_example_with_a_move_from_ghaziabad_to_delhi() {
    // No rent in April and May; 6,000 at Ghaziabad from June; 8,000 at Delhi from November. HRA
    // 6,000, from January 7,000; salary 15,000, from February 16,500.
    // June to October: least of 6,000, 4,500 and 40% = 6,000: 4,500 x 5 = 22,500.
    // November, December: 6,000, 6,500, 50% = 7,500: 6,000 x 2 = 12,000. January: 7,000, 6,500,
    // 7,500: 6,500. February, March: 7,000, 6,350, 8,250: 12,700. In all 53,700.
    let e = tenant(vec![
        rent(month(2), 6_000, RentCity::Other),
        rent(month(7), 8_000, RentCity::Delhi),
    ]);
    let mut year: Vec<_> = (0..9).map(|n| paid(n, 6_000, 15_000)).collect();
    year.push(paid(9, 7_000, 15_000));
    year.push(paid(10, 7_000, 16_500));
    year.push(paid(11, 7_000, 16_500));
    assert_eq!(exempt(&e, &year), rs(53_700));
}

#[test]
fn the_rent_of_a_part_month_is_taken_for_the_days_employed() {
    // Joined 16 June: 15 of 30 days. Rent 6,000 / 2 = 3,000 less 10% of 7,500 = 2,250; HRA 3,000
    // and 40% of 7,500 = 3,000 are more.
    let mut e = tenant(vec![rent(month(0), 6_000, RentCity::Other)]);
    e.joined = date!(2026 - 06 - 16);
    assert_eq!(exempt(&e, &[paid(2, 3_000, 7_500)]), rs(2_250));
}

#[test]
fn what_the_books_or_the_rule_do_not_tell_is_refused() {
    let e = tenant(vec![rent(date!(2025 - 04 - 01), 6_000, RentCity::Pune)]);
    let refused = |m: RentMonth| matches!(rent_exempt(&e, &[m]).unwrap(), Outcome::Unsupported(_));
    // No earning marked as basic pay or dearness allowance.
    assert!(refused(paid(0, 6_000, 0)));
    // March 2026, in 2025-26: the earlier rule's cities were not read.
    assert!(refused(RentMonth {
        month: date!(2026 - 03 - 01),
        ..paid(0, 6_000, 15_000)
    }));
    // No allowance received: nothing is exempt, and nothing is refused.
    assert!(!refused(paid(0, 0, 0)));
    // A rent from the middle of a month, and a year declared twice, are not stored.
    let mid = tenant(vec![rent(date!(2026 - 06 - 15), 6_000, RentCity::Pune)]);
    assert!(matches!(check_employee(&mid), Outcome::Unsupported(_)));
    let mut twice = tenant(Vec::new());
    twice.tax_claims.declarations = vec![
        TaxDeclaration {
            tax_year: 2026,
            ..TaxDeclaration::default()
        };
        2
    ];
    assert!(matches!(check_employee(&twice), Outcome::Unsupported(_)));
}

/// The year's tax on a salary of 20,00,000 with every claim above its limit.
fn with_claims(regime: TaxRegime) -> TaxWorking {
    let input = TaxInput {
        regime,
        resident: true,
        pan_furnished: true,
        date_of_birth: Some(date!(1990 - 06 - 15)),
        month: date!(2027 - 03 - 01),
        salary_to_date: rs(20_00_000),
        salary_this_month: Paise::ZERO,
        projected: Paise::ZERO,
        leaving: None,
        previous_salary: Paise::ZERO,
        professional_tax: Paise::ZERO,
        tax_to_date: Paise::ZERO,
        previous_tax: Paise::ZERO,
        nps: NpsInput::default(),
    };
    let relief = Relief {
        rent_exempt: Paise::ZERO,
        declared: TaxDeclaration {
            tax_year: 2026,
            investments: rs(2_00_000),
            own_nps: rs(60_000),
            health_family: rs(30_000),
            family_senior: false,
            health_parents: rs(60_000),
            parents_senior: true,
            education_loan: rs(40_000),
            house_property_loss: rs(2_50_000),
        },
    };
    match monthly_tds_with(&input, &relief).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

#[test]
fn the_deductions_are_kept_within_the_acts_limits() {
    // 1,50,000 + 50,000 + 25,000 + 50,000 + 40,000 = 3,15,000; loss 2,00,000. 20,00,000 less
    // 50,000 less 2,00,000 less 3,15,000 = 14,35,000; tax 1,12,500 + 30% of 4,35,000 =
    // 2,43,000; cess 9,720.
    let w = with_claims(TaxRegime::Regular);
    assert_eq!(w.declared_deductions, rs(3_15_000));
    assert_eq!(w.house_property_loss, rs(2_00_000));
    assert_eq!(w.total_income, rs(14_35_000));
    assert_eq!(w.annual, rs(2_52_720));
}

#[test]
fn nothing_claimed_counts_under_section_202() {
    // 20,00,000 less 75,000 = 19,25,000; tax 1,85,000; cess 7,400.
    let w = with_claims(TaxRegime::Section202);
    assert_eq!(w.declared_deductions, Paise::ZERO);
    assert_eq!(w.house_property_loss, Paise::ZERO);
    assert_eq!(w.annual, rs(1_92_400));
}

#[test]
fn the_months_tax_counts_the_exemption_of_the_year() {
    // April: basic 1,00,000, HRA 40,000, rent 35,000 at Pune. A month: 40,000; 35,000 - 10,000 =
    // 25,000; 50% = 50,000: 25,000, x 12 = 3,00,000. 16,80,000 less 3,00,000 less 50,000 =
    // 13,30,000; tax 1,12,500 + 99,000 = 2,11,500; cess 8,460; 2,19,960 / 12 = 18,330.
    let e = tenant(vec![rent(month(0), 35_000, RentCity::Pune)]);
    let mut basic = head(BASIC, PayHeadType::Earnings, Calculation::FlatRate);
    basic.nps_salary = true;
    let mut hra = head(HRA, PayHeadType::Earnings, Calculation::FlatRate);
    hra.tax_component = TaxComponent::HouseRent;
    let mut tds = head(
        TDS,
        PayHeadType::EmployeeStatutoryDeductions,
        Calculation::IncomeTaxSlab,
    );
    tds.statutory = Some(StatutoryType::IncomeTax);
    let line = |pay_head, rate| SalaryLine { pay_head, rate };
    let details = SalaryDetails {
        owner: SalaryOwner::Employee(e.id),
        from: month(0),
        lines: vec![
            line(BASIC, Some(rs(1_00_000))),
            line(HRA, Some(rs(40_000))),
            line(TDS, None),
        ],
    };
    let ctx = StatutoryContext {
        pf_rate: Some(pct(12, 0)),
        tax_to_date: TaxToDate::default(),
        esi_covered_earlier: None,
    };
    let out = compute_pay(&PayInput {
        employee: &e,
        heads: &[basic, hra, tds]
            .into_iter()
            .map(|h| (h.ledger, h))
            .collect(),
        attendance_types: &BTreeMap::new(),
        details: &details,
        from: month(0),
        to: date!(2026 - 04 - 30),
        attendance: &BTreeMap::new(),
        user_values: &BTreeMap::new(),
        statutory: &ctx,
        process: Process::Salary,
    })
    .unwrap();
    let Outcome::Value(w) = out else {
        panic!("{out:?}")
    };
    let tax = w.lines.iter().find(|l| l.pay_head == TDS).unwrap();
    assert_eq!(tax.amount, rs(18_330));
    assert!(
        tax.working.contains("house rent allowance exempt 300000"),
        "{}",
        tax.working
    );
}
