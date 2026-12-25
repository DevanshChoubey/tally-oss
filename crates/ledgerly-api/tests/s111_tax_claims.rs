//! Round s111: an employee's tax claims over a company file: the month's tax counts the house
//! rent allowance of the months already posted, and Form 16 the same claims.
//!
//! Provenance: `derived` by hand from Rule 279 and s.123 (sources in
//! `ledgerly_payroll::tax_claims`). Meera, in the regular regime, is paid basic 5,00,000 and HRA
//! 2,00,000 in April and May 2026, when she leaves, and pays a rent of 1,50,000 at Pune. A
//! month's exemption is the least of 2,00,000, 1,50,000 - 50,000 = 1,00,000 and 50% = 2,50,000:
//! 1,00,000. The year: 14,00,000 less 2,00,000 exempt less 50,000 less 1,50,000 invested (the limit;
//! 1,80,000 declared) = 10,00,000; tax 12,500 + 1,00,000 = 1,12,500; cess 4,500: 1,17,000, which
//! is 58,500 in each of the two months.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod s26_payroll_fixture;

use ledgerly_api::payroll::rules::masters::{
    Calculation, PayHeadType, SalaryOwner, TaxComponent, TaxRegime,
};
use ledgerly_api::payroll::rules::tax_claims::{RentCity, RentPaid, TaxDeclaration};
use ledgerly_core::{Outcome, Paise};
use s26_payroll_fixture::*;
use time::macros::date;

#[test]
fn the_claims_count_in_each_months_tax_and_in_form_16() {
    let (_dir, mut api) = form_138_books();
    let mut basic = head(BASIC, PayHeadType::Earnings, Calculation::FlatRate);
    basic.nps_salary = true;
    ok(api.put_pay_head(&basic).unwrap());
    let mut hra = head(HRA, PayHeadType::Earnings, Calculation::FlatRate);
    hra.tax_component = TaxComponent::HouseRent;
    ok(api.put_pay_head(&hra).unwrap());
    let mut meera = employee(MEERA, "Meera Shah", OFFICE);
    meera.tax_regime = TaxRegime::Regular;
    meera.resigned = Some(date!(2026 - 05 - 31));
    meera.tax_claims.rents = vec![RentPaid {
        from: date!(2026 - 04 - 01),
        monthly: rs(1_50_000),
        city: RentCity::Pune,
    }];
    meera.tax_claims.declarations = vec![TaxDeclaration {
        tax_year: 2026,
        investments: rs(1_80_000),
        ..TaxDeclaration::default()
    }];
    ok(api.put_employee(&meera).unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Employee(MEERA),
            date!(2026 - 04 - 01),
            &[(BASIC, Some(5_00_000)), (HRA, Some(2_00_000)), (TDS, None)],
        ))
        .unwrap());
    // The claims are stored with the employee.
    let stored = api.payroll_masters().unwrap();
    assert_eq!(stored.employees[&MEERA], meera);

    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    salary_month(&mut api, 2026, 5, date!(2026 - 05 - 31), 9102);
    let Outcome::Value(rows) = api.form_24q(1).unwrap() else {
        panic!("the quarter's rows")
    };
    let tax: Vec<Paise> = rows
        .iter()
        .filter(|r| r.employee == MEERA)
        .map(|r| r.tax_deducted)
        .collect();
    assert_eq!(tax, vec![rs(58_500), rs(58_500)]);

    let Outcome::Value(f) = api.form_16(MEERA).unwrap() else {
        panic!("Form 16 of an employee who left")
    };
    assert_eq!(f.computation.rent_exempt, rs(2_00_000));
    assert_eq!(f.computation.declared_deductions, rs(1_50_000));
    assert_eq!(f.computation.total_income, rs(10_00_000));
    assert_eq!(f.computation.annual, rs(1_17_000));
    assert_eq!(f.deducted, rs(1_17_000));
}
