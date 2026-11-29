//! S26: statutory pay heads in payroll vouchers: the PF contribution with the establishment's
//! EDLI and admin charges, and income tax that takes off what earlier vouchers deducted.
//!
//! Provenance: `derived` by hand from the rule packs' sources (EPFO wage ceiling FAQ Q13, EPF
//! Scheme para 29, Income-tax Act 2025 s.202, s.19, s.156, s.392, s.516 and Finance Bill 2026
//! cl.3(16), read 2026-11-30). Each test writes its working.
//!
//! Seen failing (round s26): the PF contribution test failed with the admin minimum and the
//! group refusal removed; the income tax test with earlier deductions ignored; the salary test
//! with the s.156(2) rebate removed (Meera's tax came off the salary payable credit).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod s26_payroll_fixture;

use std::collections::BTreeMap;
use std::fmt::Debug;

use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    Calculation, ComputeOn, EmployeeGroupId, PayHeadType, Rounding, RoundingMethod, SalaryOwner,
    StatutoryType,
};
use ledgerly_api::payroll::vouchers::{AttendanceEntry, AttendanceVoucher, PayrollFill};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Date, Decimal, DrCr, LedgerId, Outcome, Paise, VoucherId};
use s26_payroll_fixture::*;
use time::macros::date;

fn value<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn refused<T: Debug>(out: Result<Outcome<T>, ApiError>) {
    match out {
        Ok(Outcome::Unsupported(_)) => {}
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

/// Factory (Ravi, Arjun): Basic 12,000 on attendance, HRA 4,000, PF with the employer's heads.
/// Office (Meera): HRA 1,56,250 and income tax.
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
    let mut tds = head(TDS, ee, Calculation::IncomeTaxSlab);
    tds.statutory = Some(StatutoryType::IncomeTax);
    tds.rounding = Rounding {
        method: RoundingMethod::Upward,
        limit: rs(1),
    };
    for h in [
        statutory(PF_EE, ee, StatutoryType::PfAccount, basic_only()),
        statutory(EPF_ER, er, StatutoryType::PfAccount, ComputeOn::PfGross),
        statutory(EPS_ER, er, StatutoryType::EpsAccount, ComputeOn::PfGross),
        statutory(
            EDLI_ER,
            er,
            StatutoryType::EdliContribution,
            ComputeOn::PfGross,
        ),
        statutory(
            ADMIN_ER,
            PayHeadType::EmployerOtherCharges,
            StatutoryType::AdminCharges,
            ComputeOn::PfGross,
        ),
        tds,
    ] {
        ok(api.put_pay_head(&h).unwrap());
    }
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(FACTORY),
            date!(2026 - 04 - 01),
            &[
                (BASIC, Some(12_000)),
                (HRA, Some(4_000)),
                (PF_EE, None),
                (EPF_ER, None),
                (EPS_ER, None),
                (EDLI_ER, None),
                (ADMIN_ER, None),
            ],
        ))
        .unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(OFFICE),
            date!(2026 - 04 - 01),
            &[(HRA, Some(1_56_250)), (TDS, None)],
        ))
        .unwrap());
    (dir, api)
}

fn present(api: &mut Api, number: u64, date: Date) {
    ok(api
        .put_attendance_voucher(&AttendanceVoucher {
            number,
            date,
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
}

fn fill(process: Process, from: Date, to: Date, ledger: LedgerId, id: u64) -> PayrollFill {
    PayrollFill {
        process,
        from,
        to,
        group: None,
        ledger,
        date: to,
        id: VoucherId(id),
        user_values: BTreeMap::new(),
    }
}

fn line(v: &ledgerly_model::Voucher, ledger: LedgerId) -> (DrCr, Paise) {
    let l = v
        .ledger_lines
        .iter()
        .find(|l| l.ledger == ledger)
        .unwrap_or_else(|| panic!("no line for ledger {}", ledger.0));
    (l.amount.side, l.amount.amount)
}

const NOV: (Date, Date) = (date!(2026 - 11 - 01), date!(2026 - 11 - 30));

#[test]
fn the_salary_voucher_credits_the_employees_pf() {
    // provenance: derived — Ravi and Arjun each: PF 12% of Basic 12,000 = 1,440, Cr 2,880.
    // Meera: HRA 1,56,250 a month; with no earlier voucher in the year November is worked as
    // 1,56,250 × 5 months (November to March) = 7,81,250 less 75,000 = 7,06,250: tax 5% of
    // 3,06,250 = 15,312.50, rebated in full (s.156(2), up to 12,00,000): nil, no TDS line.
    let (_dir, mut api) = file();
    present(&mut api, 1, NOV.1);
    let draft =
        value(api.payroll_draft(&fill(Process::Salary, NOV.0, NOV.1, SALARY_PAYABLE, 9001)));
    let v = &draft.voucher;
    assert_eq!(line(v, PF_EE), (DrCr::Cr, rs(2_880)));
    // Net: Ravi and Arjun 16,000 − 1,440 = 14,560 each; Meera 1,56,250.
    assert_eq!(
        line(v, SALARY_PAYABLE),
        (DrCr::Cr, rs(14_560 * 2 + 1_56_250))
    );
    assert!(
        v.ledger_lines
            .iter()
            .all(|l| l.ledger != EPF_ER && l.ledger != TDS)
    );
}

#[test]
fn the_pf_contribution_rounds_edli_and_admin_for_the_establishment() {
    // provenance: derived — two members on PF wages 12,000: EPF 440 each = 880; EPS 1,000 each
    // = 2,000; EDLI 60 + 60 = 120; admin 120, below the 500 minimum: 500. Cr PF Payable 880 +
    // 2,000 + 120 + 500 = 3,500.
    let (_dir, mut api) = file();
    present(&mut api, 1, NOV.1);
    let draft = value(api.payroll_draft(&fill(
        Process::PfContribution,
        NOV.0,
        NOV.1,
        PF_PAYABLE,
        9001,
    )));
    let v = &draft.voucher;
    assert_eq!(line(v, EPF_ER), (DrCr::Dr, rs(880)));
    assert_eq!(line(v, EPS_ER), (DrCr::Dr, rs(2_000)));
    assert_eq!(line(v, EDLI_ER), (DrCr::Dr, rs(120)));
    assert_eq!(line(v, ADMIN_ER), (DrCr::Dr, rs(500)));
    assert_eq!(line(v, PF_PAYABLE), (DrCr::Cr, rs(3_500)));
    assert_eq!(v.ledger_lines.len(), 5);
    value(api.execute(Command::PostVoucher(draft.voucher.clone())));
    // A second PF contribution for November, and one for a single group, are refused.
    refused(api.payroll_draft(&fill(
        Process::PfContribution,
        NOV.0,
        NOV.1,
        PF_PAYABLE,
        9002,
    )));
    let mut one_group = fill(
        Process::PfContribution,
        date!(2026 - 12 - 01),
        date!(2026 - 12 - 31),
        PF_PAYABLE,
        9003,
    );
    one_group.group = Some(EmployeeGroupId(1));
    refused(api.payroll_draft(&one_group));
}

#[test]
fn income_tax_takes_off_what_the_april_voucher_deducted() {
    // provenance: derived — Meera, HRA 1,56,250 a month, 18,75,000 for the year, total income
    // 18,00,000, the year's tax 1,66,400. April: 1,66,400 ÷ 12 = 13,866.67, upward 13,867.
    // May: 1,56,250 paid in April + May's 1,56,250 + 1,56,250 × 10 = 18,75,000 again; deducted
    // 13,867; (1,66,400 − 13,867) ÷ 11 = 13,866.64, upward 13,867. (Without April's salary the
    // May figure would be 10,913; without April's tax 15,128.)
    let (_dir, mut api) = file();
    let mut april = fill(
        Process::Salary,
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
        SALARY_PAYABLE,
        9001,
    );
    april.group = Some(OFFICE);
    let draft = value(api.payroll_draft(&april));
    assert_eq!(line(&draft.voucher, TDS), (DrCr::Cr, rs(13_867)));
    value(api.execute(Command::PostVoucher(draft.voucher.clone())));
    let mut may = fill(
        Process::Salary,
        date!(2026 - 05 - 01),
        date!(2026 - 05 - 31),
        SALARY_PAYABLE,
        9002,
    );
    may.group = Some(OFFICE);
    let draft = value(api.payroll_draft(&may));
    assert_eq!(line(&draft.voucher, TDS), (DrCr::Cr, rs(13_867)));
}
