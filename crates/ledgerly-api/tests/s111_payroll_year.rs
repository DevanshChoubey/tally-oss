//! Round s111: one employee from October 2026 to March 2027, by hand: what is paid, deducted and owed.
//!
//! Provenance: `derived`. Ravi, Maharashtra, Basic 12,000 on attendance and HRA 4,000, present on
//! every day: 16,000 a month. ESI is worked from June 2026
//! and the administrative charges of PF from September 2026, so the months start after both.
//!
//! * PF, 12% of 12,000: 1,440 (EPF Scheme para 29). Employer: EPS 8.33% of 12,000 = 999.60, 1,000;
//!   EPF the rest, 440; EDLI 0.5%, 60; administrative charges 0.5% = 60, below the least of 500.
//!   2,000 a month.
//! * ESI on 16,000: 0.75% = 120 and the employer's 3.25% = 520 (ESI rule 51).
//! * Professional tax for a man paid above 10,000: 200 a month and 300 in February, 1,300 for the six months
//!   (Maharashtra Schedule I).
//!
//! The same sources as `s26_payroll_reports`, which works two months.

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
use ledgerly_api::payroll::rules::masters::{ComputeOn, PayHeadType, SalaryOwner, StatutoryType};
use ledgerly_api::payroll::vouchers::{AttendanceEntry, AttendanceVoucher, PayrollFill};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Period, VoucherId};
use ledgerly_model::Scenario;
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s26_payroll_fixture::*;
use time::macros::date;

fn value<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// Ravi alone, with PF, ESI, professional tax and the employer's heads.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = payroll_file();
    let mut ravi = employee(RAVI, "Ravi Patil", FACTORY);
    "3100123401".clone_into(&mut ravi.esi.esi_number);
    ok(api.put_employee(&ravi).unwrap());
    let ee = PayHeadType::EmployeeStatutoryDeductions;
    let er = PayHeadType::EmployerStatutoryContributions;
    let gross = ComputeOn::CurrentEarningsTotal;
    for h in [
        statutory(PF_EE, ee, StatutoryType::PfAccount, basic_only()),
        statutory(
            ESI_EE,
            ee,
            StatutoryType::EmployeeStateInsurance,
            gross.clone(),
        ),
        statutory(PT, ee, StatutoryType::ProfessionalTax, gross.clone()),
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
        statutory(ESI_ER, er, StatutoryType::EmployeeStateInsurance, gross),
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
                (ESI_EE, None),
                (PT, None),
                (EPF_ER, None),
                (EPS_ER, None),
                (EDLI_ER, None),
                (ADMIN_ER, None),
                (ESI_ER, None),
            ],
        ))
        .unwrap());
    (dir, api)
}

fn post(api: &mut Api, process: Process, (from, to): (Date, Date), ledger: LedgerId, id: u64) {
    let draft = value(api.payroll_draft(&PayrollFill {
        process,
        from,
        to,
        group: (process != Process::PfContribution).then_some(FACTORY),
        ledger,
        date: to,
        id: VoucherId(id),
        user_values: BTreeMap::new(),
    }));
    value(api.execute(Command::PostVoucher(draft.voucher)));
}

/// The balance of `ledger` in the Trial Balance of `day`, debit positive, in paise.
fn balance(api: &Api, ledger: LedgerId, day: Date) -> i64 {
    let name = value(api.books()).masters.ledgers[&ledger].name.clone();
    let tb = value(api.report(&ReportParams {
        kind: ReportKind::TrialBalance,
        period: Period::new(date!(2026 - 04 - 01), day).unwrap(),
        as_of: day,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }));
    let row = tb.rows.iter().find(|r| r.label == name);
    let row = row.unwrap_or_else(|| panic!("no row {name}"));
    row.cells
        .iter()
        .map(|c| {
            if let Cell::Amount(a) = c {
                a.to_signed().unwrap().get()
            } else {
                0
            }
        })
        .sum()
}

#[test]
fn six_months_of_one_employee_add_up_month_by_month() {
    let (_dir, mut api) = file();
    let (mut paid, mut tax) = (0, 0);
    let mut from = date!(2026 - 10 - 01);
    for n in 1..=6_i64 {
        let to = from.replace_day(from.month().length(from.year())).unwrap();
        let id = u64::try_from(n).unwrap();
        ok(api
            .put_attendance_voucher(&AttendanceVoucher {
                number: id,
                date: to,
                narration: String::new(),
                entries: vec![AttendanceEntry {
                    employee: RAVI,
                    attendance_type: PRESENT,
                    value: Decimal::from(to.day()),
                }],
            })
            .unwrap());
        post(
            &mut api,
            Process::Salary,
            (from, to),
            SALARY_PAYABLE,
            9000 + id,
        );
        post(
            &mut api,
            Process::PfContribution,
            (from, to),
            PF_PAYABLE,
            9100 + id,
        );
        post(
            &mut api,
            Process::EsiContribution,
            (from, to),
            ESI_PAYABLE,
            9200 + id,
        );
        let month_tax = if n == 5 { 300 } else { 200 };
        tax += month_tax;
        paid += 16_000 - 1_440 - 120 - month_tax;
        for (ledger, rupees) in [
            (BASIC, 12_000 * n),
            (HRA, 4_000 * n),
            (PF_EE, -1_440 * n),
            (ESI_EE, -120 * n),
            (PT, -tax),
            (SALARY_PAYABLE, -paid),
            (EPS_ER, 1_000 * n),
            (EPF_ER, 440 * n),
            (EDLI_ER, 60 * n),
            (ADMIN_ER, 500 * n),
            (PF_PAYABLE, -2_000 * n),
            (ESI_ER, 520 * n),
            (ESI_PAYABLE, -520 * n),
        ] {
            assert_eq!(
                balance(&api, ledger, to),
                rupees * 100,
                "{ledger:?} on {to}"
            );
        }
        from = to.next_day().unwrap();
    }
    // 96,000 - 8,640 - 720 - 1,300 = 85,340.
    assert_eq!((tax, paid), (1_300, 85_340));
}
