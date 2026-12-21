//! S26 cp4: a pay head created, altered and deleted with its ledger.
//!
//! provenance: derived from the product's pay head help pages, read 2026-11-30:
//! * <https://help.tallysolutions.com/earnings-pay-head-with-calculation-type-as-attendance-payroll/>:
//!   the pay head screen takes the Name and Under (Indirect Expenses for an earning) with the
//!   payroll fields, and Ctrl+A saves it; HRA is As Computed Value On Specified Formula, a
//!   percentage of Basic Pay from an Effective From date.
//! * <https://help.tallysolutions.com/professional-tax-deduction-pay-head-tally/>: Professional
//!   Tax is an Employees' Statutory Deduction under Current Liabilities, As Computed Value On
//!   Current Earnings Total.
//!
//! The refusal words are the engine's (`ledgerly_payroll::check::check_pay_head` and
//! `Api::remove_payroll_master`), derived by hand from their code. The rule that a pay head the
//! books use is not deleted is the masters screen's (spec: "no deleting a master the books still
//! use"), like the other payroll masters'.
//!
//! Test first: see the commit message and `$TMPDIR/cp4-fail-1.log`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_payroll_fixture;

use std::collections::BTreeMap;
use std::fmt::Debug;

use ledgerly_api::payroll::pay_heads::PayHeadLedger;
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    Calculation, ComputeOn, PayHead, PayHeadType, SalaryOwner, Slab, SlabRevision, SlabValue,
    StatutoryType,
};
use ledgerly_api::payroll::vouchers::PayrollFill;
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Decimal, LedgerId, Outcome, Rate, VoucherId};
use ledgerly_model::{Books, ReservedGroup};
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

fn books(api: &Api) -> Books {
    value(api.books())
}

fn ledger_named(api: &Api, name: &str) -> Option<LedgerId> {
    books(api)
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .map(|l| l.id)
}

/// Dearness Allowance at 40% of Basic Pay from 1-4-2026 (the help's HRA example's shape).
fn dearness(ledger: LedgerId) -> PayHead {
    head(
        ledger,
        PayHeadType::Earnings,
        Calculation::Computed {
            compute: ComputeOn::Formula {
                add: vec![BASIC],
                subtract: Vec::new(),
            },
            revisions: vec![SlabRevision {
                from: date!(2026 - 04 - 01),
                slabs: vec![Slab {
                    greater_than: rs(0),
                    up_to: None,
                    value: SlabValue::Percent(Rate(Decimal::from(40))),
                }],
            }],
        },
    )
}

fn under(group: ReservedGroup, name: &str) -> PayHeadLedger {
    PayHeadLedger {
        name: name.to_owned(),
        under: group_id(group),
    }
}

#[test]
fn a_pay_head_is_created_with_its_ledger() {
    let (_dir, mut api) = payroll_file();
    let before = books(&api).masters.ledgers.len();
    let id = value(api.create_pay_head(
        &under(ReservedGroup::IndirectExpenses, "Dearness Allowance"),
        &dearness(LedgerId(0)),
    ));
    let b = books(&api);
    assert_eq!(b.masters.ledgers.len(), before + 1);
    let l = &b.masters.ledgers[&id];
    assert_eq!(l.name, "Dearness Allowance");
    assert_eq!(l.group, Some(group_id(ReservedGroup::IndirectExpenses)));
    // provenance: derived — the head as given, keyed by the new ledger's id.
    assert_eq!(api.payroll_masters().unwrap().pay_heads[&id], dearness(id));
}

#[test]
fn a_refused_pay_head_leaves_no_ledger() {
    let (_dir, mut api) = payroll_file();
    let before = books(&api).masters.ledgers.len();
    let mut pt = head(
        LedgerId(0),
        PayHeadType::EmployeeStatutoryDeductions,
        Calculation::FlatRate,
    );
    pt.statutory = Some(StatutoryType::ProfessionalTax);
    assert_eq!(
        reason(api.create_pay_head(
            &under(ReservedGroup::CurrentLiabilities, "Profession Tax"),
            &pt
        )),
        "Professional Tax: the rates, ceilings and rounding come from the law; choose the wages it is worked on, not slabs"
    );
    assert_eq!(books(&api).masters.ledgers.len(), before);
    assert_eq!(ledger_named(&api, "Profession Tax"), None);
}

#[test]
fn a_pay_head_with_a_formula_of_no_pay_head_leaves_no_ledger() {
    let (_dir, mut api) = payroll_file();
    let mut da = dearness(LedgerId(0));
    let Calculation::Computed { revisions, .. } = da.calculation else {
        panic!("the dearness allowance is computed");
    };
    da.calculation = Calculation::Computed {
        compute: ComputeOn::Formula {
            add: vec![LedgerId(999)],
            subtract: Vec::new(),
        },
        revisions,
    };
    assert_eq!(
        reason(api.create_pay_head(
            &under(ReservedGroup::IndirectExpenses, "Dearness Allowance"),
            &da
        )),
        "ledger 999 in the formula is not another pay head"
    );
    assert_eq!(ledger_named(&api, "Dearness Allowance"), None);
}

#[test]
fn altering_changes_the_name_and_under_and_keeps_the_ledgers_other_fields() {
    let (_dir, mut api) = payroll_file();
    let mut pt = statutory(
        PT,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::ProfessionalTax,
        ComputeOn::CurrentEarningsTotal,
    );
    ok(api.put_pay_head(&pt).unwrap());
    let tax_before = books(&api).masters.ledgers[&PT].tax;
    assert!(
        tax_before.is_some(),
        "the fixture's PT ledger has tax details"
    );
    "Profession Tax (MH)".clone_into(&mut pt.payslip_name);
    "27123456789P".clone_into(&mut pt.registration);
    value(api.alter_pay_head(&under(ReservedGroup::DutiesAndTaxes, "Profession Tax"), &pt));
    let b = books(&api);
    let l = &b.masters.ledgers[&PT];
    assert_eq!(l.name, "Profession Tax");
    assert_eq!(l.group, Some(group_id(ReservedGroup::DutiesAndTaxes)));
    assert_eq!(l.tax, tax_before);
    assert_eq!(api.payroll_masters().unwrap().pay_heads[&PT], pt);
}

#[test]
fn altering_only_the_pay_head_saves_it() {
    let (_dir, mut api) = payroll_file();
    let mut hra = head(HRA, PayHeadType::Earnings, Calculation::FlatRate);
    "HRA".clone_into(&mut hra.payslip_name);
    // The ledger is as recorded: the engine alters nothing, and the pay head must still be saved.
    value(api.alter_pay_head(
        &under(ReservedGroup::IndirectExpenses, "House Rent Allowance"),
        &hra,
    ));
    assert_eq!(api.payroll_masters().unwrap().pay_heads[&HRA], hra);
}

#[test]
fn altering_a_pay_head_to_a_refused_one_changes_nothing() {
    let (_dir, mut api) = payroll_file();
    let before = (
        books(&api).masters.ledgers.clone(),
        api.payroll_masters().unwrap(),
    );
    let mut hra = head(HRA, PayHeadType::Earnings, Calculation::FlatRate);
    hra.affects_net = true;
    hra.kind = PayHeadType::EmployerOtherCharges;
    assert_eq!(
        reason(api.alter_pay_head(&under(ReservedGroup::IndirectExpenses, "HRA"), &hra)),
        "a pay head of type Employer's Other Charges does not affect net salary"
    );
    assert_eq!(
        (
            books(&api).masters.ledgers.clone(),
            api.payroll_masters().unwrap()
        ),
        before
    );
}

/// Records the sample's three employees, Factory's salary details (Basic Pay and HRA) and Meera
/// Shah's (HRA).
fn put_salary_users(api: &mut Api) {
    for (id, name, group) in [
        (RAVI, "Ravi Patil", FACTORY),
        (ARJUN, "Arjun Rao", FACTORY),
        (MEERA, "Meera Shah", OFFICE),
    ] {
        ok(api.put_employee(&employee(id, name, group)).unwrap());
    }
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(FACTORY),
            date!(2026 - 04 - 01),
            &[(BASIC, Some(30_000)), (HRA, Some(12_000))],
        ))
        .unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Employee(MEERA),
            date!(2026 - 04 - 01),
            &[(HRA, Some(10_000))],
        ))
        .unwrap());
}

/// Posts Factory's salary for November 2026, after the attendance of Ravi Patil and Arjun Rao.
fn post_factory_salary(api: &mut Api) {
    ok(api
        .put_attendance_voucher(&ledgerly_api::payroll::vouchers::AttendanceVoucher {
            number: 1,
            date: date!(2026 - 11 - 30),
            narration: String::new(),
            entries: [RAVI, ARJUN]
                .into_iter()
                .map(
                    |employee| ledgerly_api::payroll::vouchers::AttendanceEntry {
                        employee,
                        attendance_type: PRESENT,
                        value: Decimal::from(30),
                    },
                )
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
}

#[test]
fn a_pay_head_in_salary_details_or_a_formula_or_a_posted_voucher_is_not_deleted() {
    let (_dir, mut api) = payroll_file();
    put_salary_users(&mut api);
    // provenance: derived — HRA is in Factory's and Meera Shah's salary details.
    assert_eq!(
        reason(api.delete_pay_head(HRA)),
        "House Rent Allowance is in use: salary details of Factory, Meera Shah"
    );
    let da = value(api.create_pay_head(
        &under(ReservedGroup::IndirectExpenses, "Dearness Allowance"),
        &dearness(LedgerId(0)),
    ));
    let mut ee_pf = statutory(
        PF_EE,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::PfAccount,
        ComputeOn::Formula {
            add: vec![CONVEYANCE],
            subtract: vec![PIECE],
        },
    );
    ee_pf.affects_net = true;
    ok(api.put_pay_head(&ee_pf).unwrap());
    // provenance: derived — Conveyance is added and Piece Rate Wages subtracted in the formula
    // of Employee PF; neither is in salary details or a voucher.
    assert_eq!(
        reason(api.delete_pay_head(CONVEYANCE)),
        "Conveyance is in use: the formulas of Employee PF @ 12%"
    );
    assert_eq!(
        reason(api.remove_payroll_master(&format!("payroll.pay_head.{}", PIECE.0))),
        "Piece Rate Wages is in use: the formulas of Employee PF @ 12%"
    );
    assert!(reason(api.delete_pay_head(BASIC)).starts_with(
        "Basic Pay is in use: salary details of Factory; the formulas of Dearness Allowance"
    ),);
    post_factory_salary(&mut api);
    let r = reason(api.delete_pay_head(BASIC));
    assert!(
        r.starts_with(
            "Basic Pay is in use: salary details of Factory; the formulas of Dearness Allowance; payroll vouchers "
        ),
        "{r}"
    );
    let m = api.payroll_masters().unwrap();
    for id in [BASIC, HRA, CONVEYANCE, PIECE, da] {
        assert!(m.pay_heads.contains_key(&id), "pay head {id:?} was removed");
        assert!(books(&api).masters.ledgers.contains_key(&id));
    }
}

#[test]
fn an_unused_pay_head_is_deleted_with_its_ledger() {
    let (_dir, mut api) = payroll_file();
    value(api.delete_pay_head(CANTEEN));
    assert!(
        !api.payroll_masters()
            .unwrap()
            .pay_heads
            .contains_key(&CANTEEN)
    );
    assert!(!books(&api).masters.ledgers.contains_key(&CANTEEN));
}

#[test]
fn the_ledger_of_a_pay_head_is_not_deleted_on_its_own() {
    // provenance: derived — HRA is in Factory's and Meera Shah's salary details, so the pay head
    // cannot go (above), and neither can its ledger from the ledger master. Canteen is used by
    // nothing, but deleting only its ledger would leave a pay head with none.
    let (_dir, mut api) = payroll_file();
    put_salary_users(&mut api);
    for id in [HRA, CANTEEN] {
        let r = reason(api.execute(Command::DeleteLedger(id)));
        assert!(r.contains("it is a pay head"), "{r}");
        assert!(books(&api).masters.ledgers.contains_key(&id));
    }
}
