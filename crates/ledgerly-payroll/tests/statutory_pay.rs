//! Statutory pay heads inside a month's pay: PF, ESI, professional tax and income tax worked by
//! their rule packs from the pay heads they are computed on.
//!
//! Provenance: `derived` by hand from the rule packs' sources (cited in `pf.rs`, `esi.rs`,
//! `pt.rs` and `income_tax.rs`, read 2026-11-30); November 2026 has 30 days. Each test writes its
//! working.
//!
//! Seen failing (round s26): the four value tests failed on their assertions against a
//! statutory module that refused every head; the two refusal tests failed with the PAN check
//! and the earning-after-income-tax check removed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use ledgerly_core::{Date, LedgerId, Outcome, Paise};
use ledgerly_payroll::masters::{
    Calculation, ComputeOn, Employee, PayHead, PayHeadType, Rounding, RoundingMethod,
    SalaryDetails, SalaryLine, SalaryOwner, StatutoryType,
};
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate};
use ledgerly_payroll::{PayInput, PayWorking, Process, compute_pay};
use time::macros::date;

fn flat(ledger: LedgerId) -> PayHead {
    head(ledger, PayHeadType::Earnings, Calculation::FlatRate)
}

fn earnings_total() -> ComputeOn {
    ComputeOn::CurrentEarningsTotal
}

/// Basic 12,000 and HRA 4,000, with every statutory head.
fn heads() -> Vec<(PayHead, Option<Paise>)> {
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
    let ee = PayHeadType::EmployeeStatutoryDeductions;
    let er = PayHeadType::EmployerStatutoryContributions;
    vec![
        (flat(BASIC), Some(rs(12_000))),
        (flat(HRA), Some(rs(4_000))),
        (
            statutory(PF_EE, ee, StatutoryType::PfAccount, basic_only()),
            None,
        ),
        (
            statutory(
                ESI_EE,
                ee,
                StatutoryType::EmployeeStateInsurance,
                earnings_total(),
            ),
            None,
        ),
        (
            statutory(PT, ee, StatutoryType::ProfessionalTax, earnings_total()),
            None,
        ),
        (
            statutory(EPF_ER, er, StatutoryType::PfAccount, ComputeOn::PfGross),
            None,
        ),
        (
            statutory(EPS_ER, er, StatutoryType::EpsAccount, ComputeOn::PfGross),
            None,
        ),
        (
            statutory(
                EDLI_ER,
                er,
                StatutoryType::EdliContribution,
                ComputeOn::PfGross,
            ),
            None,
        ),
        (
            statutory(
                ADMIN_ER,
                PayHeadType::EmployerOtherCharges,
                StatutoryType::AdminCharges,
                ComputeOn::PfGross,
            ),
            None,
        ),
        (
            statutory(
                ESI_ER,
                er,
                StatutoryType::EmployeeStateInsurance,
                earnings_total(),
            ),
            None,
        ),
        (tds, None),
    ]
}

fn ravi() -> Employee {
    let mut e = employee(1, "Ravi Patil", date!(2026 - 04 - 01));
    e.date_of_birth = Some(date!(1990 - 06 - 15));
    e.pf.joined = Some(date!(2026 - 04 - 01));
    "3100123456".clone_into(&mut e.esi.esi_number);
    e
}

fn run(
    employee: &Employee,
    list: &[(PayHead, Option<Paise>)],
    process: Process,
    from: Date,
    to: Date,
) -> Outcome<PayWorking> {
    let ctx = StatutoryContext {
        pf_rate: Some(pct(12, 0)),
        tax_to_date: TaxToDate::default(),
        esi_covered_earlier: None,
    };
    run_with(employee, list, process, (from, to), &ctx)
}

fn run_with(
    employee: &Employee,
    list: &[(PayHead, Option<Paise>)],
    process: Process,
    (from, to): (Date, Date),
    ctx: &StatutoryContext,
) -> Outcome<PayWorking> {
    let heads: BTreeMap<LedgerId, PayHead> =
        list.iter().map(|(h, _)| (h.ledger, h.clone())).collect();
    let details = SalaryDetails {
        owner: SalaryOwner::Employee(employee.id),
        from: date!(2026 - 04 - 01),
        lines: list
            .iter()
            .map(|(h, rate)| SalaryLine {
                pay_head: h.ledger,
                rate: *rate,
            })
            .collect(),
    };
    compute_pay(&PayInput {
        employee,
        heads: &heads,
        attendance_types: &BTreeMap::new(),
        details: &details,
        from,
        to,
        attendance: &BTreeMap::new(),
        user_values: &BTreeMap::new(),
        statutory: ctx,
        process,
    })
    .unwrap()
}

fn november(
    employee: &Employee,
    list: &[(PayHead, Option<Paise>)],
    process: Process,
) -> PayWorking {
    match run(
        employee,
        list,
        process,
        date!(2026 - 11 - 01),
        date!(2026 - 11 - 30),
    ) {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

#[test]
fn the_salary_deducts_pf_esi_pt_and_income_tax() {
    // provenance: derived — earnings 12,000 + 4,000 = 16,000. PF 12% of Basic 12,000 = 1,440.
    // ESI 0.75% of 16,000 = 120. PT Maharashtra, a man above 10,000: 200. Income tax: 16,000 a
    // month projected is 1,92,000 for the year, below the standard deduction: nil.
    // Net 16,000 − 1,440 − 120 − 200 = 14,240.
    let w = november(&ravi(), &heads(), Process::Salary);
    assert_eq!(w.amount_of(PF_EE), Some(rs(1_440)));
    assert_eq!(w.amount_of(ESI_EE), Some(rs(120)));
    assert_eq!(w.amount_of(PT), Some(rs(200)));
    assert_eq!(w.amount_of(TDS), Some(Paise::ZERO));
    assert_eq!(w.deductions, rs(1_760));
    assert_eq!(w.net, rs(14_240));
    // The employer's heads are not worked for the salary.
    assert_eq!(w.amount_of(EPF_ER), None);
}

#[test]
fn the_pf_contribution_works_the_employer_shares_on_the_pf_wages() {
    // provenance: derived — PF wages 12,000: EPS 8.33% = 999.60 → 1,000; employer 12% = 1,440,
    // EPF 1,440 − 1,000 = 440; EDLI and admin 0.5% = 60.00 each (the member's shares).
    let w = november(&ravi(), &heads(), Process::PfContribution);
    let included: Vec<(LedgerId, Paise)> = w
        .lines
        .iter()
        .filter(|l| l.included)
        .map(|l| (l.pay_head, l.amount))
        .collect();
    assert_eq!(
        included,
        vec![
            (EPF_ER, rs(440)),
            (EPS_ER, rs(1_000)),
            (EDLI_ER, rs(60)),
            (ADMIN_ER, rs(60)),
        ]
    );
}

#[test]
fn the_esi_contribution_is_the_employers_share() {
    // provenance: derived — 3.25% of 16,000 = 520.
    let w = november(&ravi(), &heads(), Process::EsiContribution);
    let included: Vec<(LedgerId, Paise)> = w
        .lines
        .iter()
        .filter(|l| l.included)
        .map(|l| (l.pay_head, l.amount))
        .collect();
    assert_eq!(included, vec![(ESI_ER, rs(520))]);
}

#[test]
fn income_tax_is_the_years_tax_spread_and_rounded_up_by_the_head() {
    // provenance: derived — April: Basic 1,56,250 a month, 18,75,000 for the year; total income
    // 18,00,000; the year's tax 1,66,400 (see income_tax.rs); April 1,66,400 ÷ 12 = 13,866.67,
    // rounded upward to the rupee 13,867.
    let list: Vec<(PayHead, Option<Paise>)> = heads()
        .into_iter()
        .filter(|(h, _)| h.ledger == BASIC || h.ledger == TDS)
        .map(|(h, r)| {
            (
                h,
                if r.is_some() {
                    Some(rs(1_56_250))
                } else {
                    None
                },
            )
        })
        .collect();
    let w = match run(
        &ravi(),
        &list,
        Process::Salary,
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
    ) {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(w.amount_of(TDS), Some(rs(13_867)));
    assert_eq!(w.net, rs(1_56_250 - 13_867));
}

#[test]
fn an_employee_with_no_pan_or_an_unsourced_state_is_refused() {
    let mut no_pan = ravi();
    no_pan.pan = ledgerly_payroll::masters::PanEntry::NotAvailable;
    assert!(
        run(
            &no_pan,
            &heads(),
            Process::Salary,
            date!(2026 - 11 - 01),
            date!(2026 - 11 - 30)
        )
        .is_unsupported()
    );
    // Tamil Nadu (33): its professional tax is levied half-yearly by each local body, which the
    // rule pack does not hold (Karnataka, used here before, now has a source).
    let mut tamil_nadu = ravi();
    tamil_nadu.pt_state = ledgerly_core::StateCode::new(33).ok();
    assert!(
        run(
            &tamil_nadu,
            &heads(),
            Process::Salary,
            date!(2026 - 11 - 01),
            date!(2026 - 11 - 30)
        )
        .is_unsupported()
    );
}

#[test]
fn an_earning_after_the_income_tax_head_is_refused() {
    let mut list = heads();
    list.push((flat(CONVEYANCE), Some(rs(1_600))));
    assert!(
        run(
            &ravi(),
            &list,
            Process::Salary,
            date!(2026 - 11 - 01),
            date!(2026 - 11 - 30)
        )
        .is_unsupported()
    );
}

#[test]
fn a_pf_head_without_the_companys_pf_rate_is_refused() {
    // provenance: derived — the PF share is the company's rate of the PF wages (EPF Scheme 1952
    // para 29 as the rule pack cites); with no rate recorded there is no figure to give.
    // Seen failing (round s26 cp8): with the missing rate read as 12%, the salary was worked
    // (`$TMPDIR/cp8-fail-5.log`).
    let ctx = StatutoryContext {
        pf_rate: None,
        tax_to_date: TaxToDate::default(),
        esi_covered_earlier: None,
    };
    match run_with(
        &ravi(),
        &heads(),
        Process::Salary,
        (date!(2026 - 11 - 01), date!(2026 - 11 - 30)),
        &ctx,
    ) {
        Outcome::Unsupported(u) => assert_eq!(
            u.reason,
            "the company's PF rate is not recorded; record the payroll settings first"
        ),
        Outcome::Value(w) => panic!("worked without a PF rate: {w:?}"),
    }
}
