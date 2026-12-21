//! Round s110: an employer's NPS contribution of earlier months in the salary's income tax, and
//! the statements that do not settle it.
//!
//! Provenance: `derived` by hand (Income-tax Act 2025 s.124, s.202; see `income_tax/nps.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod s26_payroll_fixture;

use std::collections::BTreeMap;

use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    Calculation, ComputeOn, PayHeadType, Rounding, RoundingMethod, SalaryOwner, Slab, SlabRevision,
    SlabValue, StatutoryType,
};
use ledgerly_api::payroll::vouchers::PayrollFill;
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Paise, Rate, VoucherId};
use s26_payroll_fixture::*;
use time::macros::date;

/// The employer's NPS head, on a ledger of the fixture this file does not otherwise use.
const NPS_ER: LedgerId = ESI_ER;

fn tax(api: &mut Api, from: Date, to: Date, id: u64) -> Paise {
    let draft = match api
        .payroll_draft(&PayrollFill {
            process: Process::Salary,
            from,
            to,
            group: Some(OFFICE),
            ledger: SALARY_PAYABLE,
            date: to,
            id: VoucherId(id),
            user_values: BTreeMap::new(),
        })
        .unwrap()
    {
        Outcome::Value(d) => d,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let amount = draft
        .voucher
        .ledger_lines
        .iter()
        .find(|l| l.ledger == TDS)
        .unwrap()
        .amount
        .amount;
    match api.execute(Command::PostVoucher(draft.voucher)).unwrap() {
        Outcome::Value(_) => amount,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn earlier_months_nps_counts_and_the_statements_refuse_it() {
    // Pay 1,56,250 a month, 18,75,000 for the year, all of it marked for the NPS limit; the
    // employer's NPS at 20% is 31,250 a month, 3,75,000. Limit 14% of 18,75,000 = 2,62,500.
    // 22,50,000 less 75,000 less 2,62,500 = 19,12,500; tax 1,20,000 + 20% of 3,12,500 =
    // 1,82,500; cess 7,300; 1,89,800. April 1,89,800 ÷ 12 = 15,816.67, upward 15,817. May the
    // same year's tax: (1,89,800 − 15,817) ÷ 11 = 15,816.64, upward 15,817.
    let (_dir, mut api) = payroll_file();
    ok(api
        .put_employee(&employee(MEERA, "Meera Shah", OFFICE))
        .unwrap());
    let mut pay = head(HRA, PayHeadType::Earnings, Calculation::FlatRate);
    pay.nps_salary = true;
    let mut nps = head(
        NPS_ER,
        PayHeadType::EmployerStatutoryContributions,
        Calculation::Computed {
            compute: ComputeOn::CurrentEarningsTotal,
            revisions: vec![SlabRevision {
                from: date!(2026 - 04 - 01),
                slabs: vec![Slab {
                    greater_than: Paise::ZERO,
                    up_to: None,
                    value: SlabValue::Percent(Rate(Decimal::from(20))),
                }],
            }],
        },
    );
    nps.statutory = Some(StatutoryType::NpsTier1);
    let mut tds = head(
        TDS,
        PayHeadType::EmployeeStatutoryDeductions,
        Calculation::IncomeTaxSlab,
    );
    tds.statutory = Some(StatutoryType::IncomeTax);
    tds.rounding = Rounding {
        method: RoundingMethod::Upward,
        limit: rs(1),
    };
    for h in [pay, nps, tds] {
        ok(api.put_pay_head(&h).unwrap());
    }
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(OFFICE),
            date!(2026 - 04 - 01),
            &[(HRA, Some(1_56_250)), (NPS_ER, None), (TDS, None)],
        ))
        .unwrap());
    assert_eq!(
        tax(&mut api, date!(2026 - 04 - 01), date!(2026 - 04 - 30), 9001),
        rs(15_817)
    );
    assert_eq!(
        tax(&mut api, date!(2026 - 05 - 01), date!(2026 - 05 - 31), 9002),
        rs(15_817)
    );
    match api.form_24q(1).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("employer NPS"), "{}", u.reason),
        Outcome::Value(rows) => panic!("{rows:?}"),
    }
}
