//! S26: payroll masters saved in the company file and read back.
//!
//! Provenance: `derived` from the product's payroll help pages (help.tallysolutions.com
//! /tally-prime/payroll/..., read 2026-11-30): employee groups sit under Primary or another
//! group; an employee is under a group; a pay head is a ledger with payroll settings whose
//! formula names other pay heads; salary details list pay heads with a rate for flat-rate,
//! on-attendance and on-production heads only; a revision is effective from its date. PF rate:
//! Code on Social Security 2020 s.16(1)(a), 10% or 12% for notified establishments.
//!
//! Seen failing (round s26): these were written after the API code, so they were checked by
//! breaking it and watching the assertions fail, then restoring it:
//! - M1 a revision with the same date kept instead of replaced:
//!   `a_revision_with_the_same_date_replaces_the_old_one_and_others_are_kept`.
//! - M2 a missing rate accepted: `salary_details_need_a_rate_exactly_where_the_calculation_uses_one`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_payroll_fixture;

use ledgerly_api::payroll::masters::PayrollConfig;
use ledgerly_api::payroll::rules::masters::{
    Calculation, ComputeOn, EmployeeGroup, EmployeeGroupId, PayHeadType, SalaryOwner, StatutoryType,
};
use ledgerly_core::{Decimal, LedgerId, Rate};
use s26_payroll_fixture::*;
use time::macros::date;

#[test]
fn masters_are_saved_and_read_back() {
    // provenance: derived — what is read back is what was saved.
    let (_dir, mut api) = payroll_file();
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(FACTORY),
            date!(2026 - 04 - 01),
            &[(BASIC, Some(15_000)), (HRA, Some(3_000))],
        ))
        .unwrap());
    let m = api.payroll_masters().unwrap();
    assert_eq!(m.config.unwrap().pf_rate, twelve());
    assert_eq!(m.groups.len(), 2);
    assert_eq!(m.attendance_types.len(), 3);
    assert_eq!(m.pay_heads.len(), 5);
    assert_eq!(m.employees[&RAVI].name, "Ravi Patil");
    assert_eq!(m.salary.len(), 1);
    assert_eq!(m.salary[0].lines[1].rate, Some(rs(3_000)));
}

#[test]
fn a_revision_with_the_same_date_replaces_the_old_one_and_others_are_kept() {
    // provenance: derived — two revisions are kept by date; saving the 1-10-2026 one again
    // replaces it.
    let (_dir, mut api) = payroll_file();
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    let owner = SalaryOwner::Employee(RAVI);
    for (from, basic) in [
        (date!(2026 - 04 - 01), 15_000),
        (date!(2026 - 10 - 01), 16_000),
        (date!(2026 - 10 - 01), 17_000),
    ] {
        ok(api
            .put_salary_details(&salary(owner, from, &[(BASIC, Some(basic))]))
            .unwrap());
    }
    let m = api.payroll_masters().unwrap();
    let rates: Vec<_> = m.salary.iter().map(|d| (d.from, d.lines[0].rate)).collect();
    assert_eq!(
        rates,
        vec![
            (date!(2026 - 04 - 01), Some(rs(15_000))),
            (date!(2026 - 10 - 01), Some(rs(17_000))),
        ]
    );
}

#[test]
fn salary_details_need_a_rate_exactly_where_the_calculation_uses_one() {
    // provenance: derived — the help leaves the rate blank for As User Defined Value and As
    // Computed Value heads.
    let (_dir, mut api) = payroll_file();
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    let owner = SalaryOwner::Employee(RAVI);
    let from = date!(2026 - 04 - 01);
    assert!(
        api.put_salary_details(&salary(owner, from, &[(BASIC, None)]))
            .unwrap()
            .is_unsupported()
    );
    assert!(
        api.put_salary_details(&salary(owner, from, &[(CANTEEN, Some(100))]))
            .unwrap()
            .is_unsupported()
    );
    assert!(
        api.put_salary_details(&salary(owner, from, &[(PT, Some(200))]))
            .unwrap()
            .is_unsupported(),
        "Professional Tax is not a pay head yet"
    );
    ok(api
        .put_salary_details(&salary(
            owner,
            from,
            &[(BASIC, Some(15_000)), (CANTEEN, None)],
        ))
        .unwrap());
}

#[test]
fn a_pay_head_must_be_a_ledger_and_its_formula_must_name_pay_heads() {
    // provenance: derived — a pay head is a ledger; "On Specified Formula" adds other pay heads.
    let (_dir, mut api) = payroll_file();
    let pf = statutory(
        PF_EE,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::PfAccount,
        basic_only(),
    );
    ok(api.put_pay_head(&pf).unwrap());
    let mut missing = pf.clone();
    missing.ledger = LedgerId(999);
    assert!(api.put_pay_head(&missing).unwrap().is_unsupported());
    let mut bad_formula = statutory(
        ESI_EE,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::EmployeeStateInsurance,
        ComputeOn::Formula {
            add: vec![BASIC, SALARY_PAYABLE],
            subtract: Vec::new(),
        },
    );
    assert!(api.put_pay_head(&bad_formula).unwrap().is_unsupported());
    bad_formula.calculation = Calculation::Statutory {
        compute: ComputeOn::CurrentEarningsTotal,
    };
    ok(api.put_pay_head(&bad_formula).unwrap());
}

#[test]
fn an_on_production_head_needs_a_production_type() {
    // provenance: derived — "On Production" is worked on a production type.
    let (_dir, mut api) = payroll_file();
    let h = head(
        PIECE,
        PayHeadType::Earnings,
        Calculation::OnProduction {
            production: PRESENT,
        },
    );
    assert!(api.put_pay_head(&h).unwrap().is_unsupported());
}

#[test]
fn group_names_are_unique_and_groups_cannot_loop() {
    // provenance: derived — a group cannot be under itself, directly or through another.
    let (_dir, mut api) = payroll_file();
    assert!(
        api.put_employee_group(&EmployeeGroup {
            id: EmployeeGroupId(9),
            name: "factory".to_owned(),
            under: None,
        })
        .unwrap()
        .is_unsupported()
    );
    ok(api
        .put_employee_group(&EmployeeGroup {
            id: EmployeeGroupId(3),
            name: "Assembly".to_owned(),
            under: Some(FACTORY),
        })
        .unwrap());
    assert!(
        api.put_employee_group(&EmployeeGroup {
            id: FACTORY,
            name: "Factory".to_owned(),
            under: Some(EmployeeGroupId(3)),
        })
        .unwrap()
        .is_unsupported()
    );
}

#[test]
fn an_employee_needs_an_existing_group_and_a_unique_name() {
    // provenance: derived — "Under" names an employee group.
    let (_dir, mut api) = payroll_file();
    assert!(
        api.put_employee(&employee(RAVI, "Ravi Patil", EmployeeGroupId(77)))
            .unwrap()
            .is_unsupported()
    );
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    assert!(
        api.put_employee(&employee(MEERA, "ravi patil", OFFICE))
            .unwrap()
            .is_unsupported()
    );
}

#[test]
fn the_pf_rate_is_ten_or_twelve_percent() {
    // provenance: derived — Code on Social Security 2020 s.16(1)(a): 10%, or 12% for notified
    // establishments.
    let (_dir, mut api) = bare_file();
    let mut c = PayrollConfig {
        pf_rate: Rate(Decimal::from(11_u8)),
        pf_establishment: String::new(),
        esi_employer_code: String::new(),
        pt_registration: String::new(),
        registrations: ledgerly_api::payroll::masters::PayrollRegistrations::default(),
    };
    assert!(api.set_payroll_config(&c).unwrap().is_unsupported());
    c.pf_rate = Rate(Decimal::from(10_u8));
    ok(api.set_payroll_config(&c).unwrap());
}

#[test]
fn a_removed_master_is_gone() {
    // provenance: derived — removing an employee leaves the others.
    let (_dir, mut api) = payroll_file();
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    ok(api
        .put_employee(&employee(MEERA, "Meera Joshi", OFFICE))
        .unwrap());
    ok(api.remove_payroll_master("payroll.employee.1").unwrap());
    let m = api.payroll_masters().unwrap();
    assert_eq!(m.employees.keys().copied().collect::<Vec<_>>(), vec![MEERA]);
    assert!(
        api.remove_payroll_master("payroll.config")
            .unwrap()
            .is_unsupported()
    );
}

#[test]
fn a_pf_or_esi_number_of_another_employee_is_refused() {
    // provenance: derived: round s110. The number is the member's own; one held by somebody who
    // left before this employee joined may be the same person, employed again.
    let (_dir, mut api) = payroll_file();
    let mut ravi = employee(RAVI, "Ravi Patil", FACTORY);
    "3100123401".clone_into(&mut ravi.esi.esi_number);
    ok(api.put_employee(&ravi).unwrap());
    let mut meera = employee(MEERA, "Meera Shah", OFFICE);
    meera.pf.pf_number = ravi.pf.pf_number.to_lowercase();
    assert!(api.put_employee(&meera).unwrap().is_unsupported());
    let mut meera = employee(MEERA, "Meera Shah", OFFICE);
    meera.esi.esi_number = format!(" {} ", ravi.esi.esi_number);
    assert!(api.put_employee(&meera).unwrap().is_unsupported());
    // Saved again, an employee keeps their own numbers.
    ravi.resigned = Some(date!(2026 - 06 - 30));
    ok(api.put_employee(&ravi).unwrap());
    let mut again = employee(ARJUN, "Ravi Patil (from August)", FACTORY);
    again.joined = date!(2026 - 08 - 01);
    again.pf.pf_number.clone_from(&ravi.pf.pf_number);
    again.esi.esi_number.clone_from(&ravi.esi.esi_number);
    ok(api.put_employee(&again).unwrap());
}
