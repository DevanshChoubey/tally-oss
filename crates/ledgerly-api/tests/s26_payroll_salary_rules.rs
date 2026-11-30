//! S26 cp5: the order rules of salary details, and deleting one revision of them.
//!
//! provenance: derived from <https://help.tallysolutions.com/define-salary-structure-for-employees-and-employee-groups/>
//! (read 2026-11-30), its prerequisites:
//! * step 5: pay heads "with Calculation Type set to As Computed Value" and computed on the
//!   current earnings total come before any "Deduction or Contribution pay heads";
//! * step 6: the ESI Contribution pay head is "added in the salary details after Basic, HRA,
//!   Conveyance", Overtime and the employee deductions.
//!
//! and from the engine (`ledgerly_payroll::compute::compute_pay`), which works the lines in their
//! order: a formula adds the amounts of pay heads already worked, and "On PF Gross" is the wages
//! of the first PF Account pay head worked. A wrong order there is refused on save, not when the
//! salary is processed.
//!
//! Deleting: the help says "You can add, delete, or modify pay head components or values". A
//! posted payroll voucher does not record which revision it was worked from, so a revision is
//! refused while a posted voucher pays an employee it covers (the employee, or one in the group
//! or its sub-groups) for a month ending on or after its Effective From.
//!
//! Test first: run against the API before cp5 (no order rules; `delete_salary_details` a stub
//! answering `Value(())` without removing anything): see `$TMPDIR/cp5-fail-1.log`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_payroll_fixture;

use std::collections::BTreeMap;
use std::fmt::Debug;

use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    Calculation, ComputeOn, PayHeadType, SalaryOwner, Slab, SlabRevision, SlabValue, StatutoryType,
};
use ledgerly_api::payroll::vouchers::{AttendanceEntry, AttendanceVoucher, PayrollFill};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Decimal, LedgerId, Outcome, Paise, Rate, VoucherId};
use s26_payroll_fixture::*;
use time::macros::date;

fn value<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// The reason of a refusal; the test fails on an assertion when the call was accepted.
fn reason<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    let out = out.unwrap();
    assert!(out.is_unsupported(), "expected a refusal, got {out:?}");
    match out {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(_) => String::new(),
    }
}

/// The payroll file with three employees and the statutory heads the order rules name:
/// Employee PF on Basic Pay, Employer EPF on the PF gross, Employer ESI on the current earnings
/// total, and Canteen Recovery as a deduction computed at 1% of the current earnings total.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = payroll_file();
    for (id, name, group) in [
        (RAVI, "Ravi Patil", FACTORY),
        (ARJUN, "Arjun Rao", FACTORY),
        (MEERA, "Meera Shah", OFFICE),
    ] {
        ok(api.put_employee(&employee(id, name, group)).unwrap());
    }
    let ee = PayHeadType::EmployeeStatutoryDeductions;
    let er = PayHeadType::EmployerStatutoryContributions;
    for h in [
        statutory(PF_EE, ee, StatutoryType::PfAccount, basic_only()),
        statutory(EPF_ER, er, StatutoryType::PfAccount, ComputeOn::PfGross),
        statutory(
            ESI_ER,
            er,
            StatutoryType::EmployeeStateInsurance,
            ComputeOn::CurrentEarningsTotal,
        ),
        head(
            CANTEEN,
            PayHeadType::Deductions,
            Calculation::Computed {
                compute: ComputeOn::CurrentEarningsTotal,
                revisions: vec![SlabRevision {
                    from: date!(2026 - 04 - 01),
                    slabs: vec![Slab {
                        greater_than: Paise::ZERO,
                        up_to: None,
                        value: SlabValue::Percent(Rate(Decimal::ONE)),
                    }],
                }],
            },
        ),
    ] {
        ok(api.put_pay_head(&h).unwrap());
    }
    (dir, api)
}

/// Saves Factory's salary details from 01-04-2026 with `lines`.
fn put(api: &mut Api, lines: &[(LedgerId, Option<i64>)]) -> Result<Outcome<()>, ApiError> {
    api.put_salary_details(&salary(
        SalaryOwner::Group(FACTORY),
        date!(2026 - 04 - 01),
        lines,
    ))
}

#[test]
fn a_formula_head_listed_before_the_head_it_adds_is_refused() {
    // provenance: derived — Employee PF @ 12% adds Basic Pay (basic_only), and the engine adds
    // only the amounts already worked.
    let (_dir, mut api) = file();
    assert_eq!(
        reason(put(&mut api, &[(PF_EE, None), (BASIC, Some(30_000))])),
        "Employee PF @ 12% adds Basic Pay, which must be listed before it"
    );
    ok(put(&mut api, &[(BASIC, Some(30_000)), (PF_EE, None)]).unwrap());
}

#[test]
fn a_pf_gross_head_needs_a_pf_account_head_before_it() {
    // provenance: derived — Employer EPF is worked on the PF gross, the wages of the first PF
    // Account pay head worked; Employer EPF is itself a PF Account head on the PF gross, so it
    // cannot be that first one.
    let (_dir, mut api) = file();
    assert_eq!(
        reason(put(&mut api, &[(BASIC, Some(30_000)), (EPF_ER, None)])),
        "Employer EPF is worked on the PF gross: list a PF Account pay head worked on another base before it"
    );
    ok(put(
        &mut api,
        &[(BASIC, Some(30_000)), (PF_EE, None), (EPF_ER, None)],
    )
    .unwrap());
}

#[test]
fn a_head_computed_on_current_earnings_comes_before_the_deductions() {
    // provenance: derived from the help's step 5 — Canteen Recovery is As Computed Value on the
    // current earnings total; Employee PF @ 12% is a deduction.
    let (_dir, mut api) = file();
    assert_eq!(
        reason(put(
            &mut api,
            &[(BASIC, Some(30_000)), (PF_EE, None), (CANTEEN, None)]
        )),
        "Canteen Recovery is computed on the current earnings total and must come before the deduction and contribution pay heads; move it above Employee PF @ 12%"
    );
    ok(put(
        &mut api,
        &[(BASIC, Some(30_000)), (CANTEEN, None), (PF_EE, None)],
    )
    .unwrap());
}

#[test]
fn the_esi_contribution_comes_after_the_earnings_and_the_employee_deductions() {
    // provenance: derived from the help's step 6 — Employer ESI @ 3.25% is the ESI contribution;
    // House Rent Allowance is an earning and Employee PF @ 12% an employee deduction.
    let (_dir, mut api) = file();
    assert_eq!(
        reason(put(
            &mut api,
            &[(BASIC, Some(30_000)), (ESI_ER, None), (HRA, Some(12_000))]
        )),
        "Employer ESI @ 3.25% is an ESI contribution and must come after every earning and employee deduction; move it below House Rent Allowance"
    );
    assert_eq!(
        reason(put(
            &mut api,
            &[(BASIC, Some(30_000)), (ESI_ER, None), (PF_EE, None)]
        )),
        "Employer ESI @ 3.25% is an ESI contribution and must come after every earning and employee deduction; move it below Employee PF @ 12%"
    );
    ok(put(
        &mut api,
        &[
            (BASIC, Some(30_000)),
            (HRA, Some(12_000)),
            (PF_EE, None),
            (ESI_ER, None),
        ],
    )
    .unwrap());
}

/// The file with Factory's salary from 01-04-2026 (Basic Pay and House Rent Allowance), and its
/// November 2026 salary posted as voucher 9001.
fn posted() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = file();
    ok(put(&mut api, &[(BASIC, Some(30_000)), (HRA, Some(12_000))]).unwrap());
    ok(api
        .put_attendance_voucher(&AttendanceVoucher {
            number: 1,
            date: date!(2026 - 11 - 30),
            narration: String::new(),
            entries: [RAVI, ARJUN]
                .into_iter()
                .map(|employee| AttendanceEntry {
                    employee,
                    attendance_type: PRESENT,
                    value: Decimal::from(30),
                })
                .collect(),
        })
        .unwrap());
    let draft = value(api.payroll_draft(&PayrollFill {
        process: Process::Salary,
        from: date!(2026 - 11 - 01),
        to: date!(2026 - 11 - 30),
        group: Some(FACTORY),
        ledger: SALARY_PAYABLE,
        date: date!(2026 - 11 - 30),
        id: VoucherId(9001),
        user_values: BTreeMap::new(),
    }));
    value(api.execute(Command::PostVoucher(draft.voucher)));
    (dir, api)
}

fn revisions(api: &Api, owner: SalaryOwner) -> Vec<time::Date> {
    api.payroll_masters()
        .unwrap()
        .salary
        .iter()
        .filter(|d| d.owner == owner)
        .map(|d| d.from)
        .collect()
}

#[test]
fn a_revision_a_posted_voucher_may_have_used_is_not_deleted() {
    // provenance: derived — voucher 9001 pays Ravi Patil and Arjun Rao (Factory) for November
    // 2026, which ends after 01-04-2026, so Factory's revision from then is refused; so is one
    // from 01-10-2026 added after the posting, since Ledgerly cannot tell which revision was used.
    let (_dir, mut api) = posted();
    let factory = SalaryOwner::Group(FACTORY);
    let r = reason(api.delete_salary_details(factory, date!(2026 - 04 - 01)));
    assert!(
        r.starts_with("Factory from 2026-04-01 is in use: payroll vouchers "),
        "{r}"
    );
    ok(api
        .put_salary_details(&salary(
            factory,
            date!(2026 - 10 - 01),
            &[(BASIC, Some(31_000)), (HRA, Some(12_000))],
        ))
        .unwrap());
    let r = reason(api.delete_salary_details(factory, date!(2026 - 10 - 01)));
    assert!(
        r.starts_with("Factory from 2026-10-01 is in use: payroll vouchers "),
        "{r}"
    );
    // The setting key holding every revision is not removed past the check either.
    let r = reason(api.remove_payroll_master("payroll.salary.group.1"));
    assert!(r.starts_with("Factory is in use: payroll vouchers "), "{r}");
    assert_eq!(
        revisions(&api, factory),
        vec![date!(2026 - 04 - 01), date!(2026 - 10 - 01)]
    );
}

#[test]
fn a_revision_no_posted_voucher_used_is_deleted_and_the_others_stay() {
    // provenance: derived — no posted month ends on or after 01-12-2026, and Meera Shah (Office)
    // has no posted salary.
    let (_dir, mut api) = posted();
    let factory = SalaryOwner::Group(FACTORY);
    ok(api
        .put_salary_details(&salary(
            factory,
            date!(2026 - 12 - 01),
            &[(BASIC, Some(32_000)), (HRA, Some(12_000))],
        ))
        .unwrap());
    ok(api
        .delete_salary_details(factory, date!(2026 - 12 - 01))
        .unwrap());
    assert_eq!(revisions(&api, factory), vec![date!(2026 - 04 - 01)]);
    let meera = SalaryOwner::Employee(MEERA);
    ok(api
        .put_salary_details(&salary(
            meera,
            date!(2026 - 04 - 01),
            &[(HRA, Some(10_000))],
        ))
        .unwrap());
    ok(api
        .delete_salary_details(meera, date!(2026 - 04 - 01))
        .unwrap());
    assert_eq!(revisions(&api, meera), Vec::<time::Date>::new());
    // With her last revision gone nothing uses her, so she can be deleted.
    ok(api.remove_payroll_master("payroll.employee.2").unwrap());
    assert_eq!(
        reason(api.delete_salary_details(factory, date!(2027 - 01 - 01))),
        "Factory has no salary details from 2027-01-01"
    );
}
