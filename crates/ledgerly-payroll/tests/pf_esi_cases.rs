//! PF and ESI cases of round s110: the ceiling split of September 2026 on heads worked from the PF
//! gross, joiners and leavers of that month, members outside EPS from 17-09-2026, pay whose
//! allowances exceed half of all remuneration, the ESI exemption for a low average daily wage, and
//! ESI cover to the end of the contribution period.
//!
//! Provenance: the sources are cited in `pf.rs`, `esi.rs` and `wage_test.rs`. A refusal carries no figure.
//! Each value writes its working. Not run when written (the owner runs the round's tests together);
//! against the code before the round, the split test gives EPS 1,340, and the EPS and half-of-pay
//! refusals give a figure.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; paise grouped as rupees_paise"
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Paise};
use ledgerly_payroll::esi::{
    EsiInput, EsiPay, EsiShares, contribution_period_start, esi_shares, was_covered,
};
use ledgerly_payroll::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, CalcPeriod, Calculation, ComputeOn, Employee,
    PayHead, PayHeadType, PerDayBasis, PfDetails, SalaryDetails, SalaryLine, SalaryOwner,
    StatutoryType,
};
use ledgerly_payroll::pf::{PfInput, PfShares, pf_shares};
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate};
use ledgerly_payroll::wage_test::exceeds_half;
use ledgerly_payroll::{PayInput, PayWorking, Process, compute_pay};
use time::macros::date;

fn value<T: std::fmt::Debug>(o: Outcome<T>) -> T {
    match o {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn refused(i: &PfInput) -> bool {
    pf_shares(i).unwrap().is_unsupported()
}

fn member(wages: Paise, from: Date) -> PfInput {
    PfInput {
        wages,
        from,
        rate: pct(12, 0),
        eps_member: true,
        eps_joined: Some(date!(2026 - 04 - 01)),
        outside_eps_confirmed: false,
        employed_from: date!(2026 - 04 - 01),
        employed_to: None,
        joined: Some(date!(2026 - 04 - 01)),
        relieved: None,
        date_of_birth: Some(date!(1990 - 06 - 15)),
    }
}

fn pf(input: &PfInput) -> PfShares {
    value(pf_shares(input).unwrap())
}

#[test]
fn september_2026_needs_the_date_of_joining_eps() {
    let mut i = member(rs(20_000), date!(2026 - 09 - 01));
    // provenance: observed, EPFO FAQ Q7 scenario C (a member of EPS all month): EPS 1,443.87, to
    // the rupee 1,444.
    assert_eq!(pf(&i).eps, rs(1_444));
    // provenance: derived: brought into EPS on the 17th (G.S.R. 847(E)), the pension share is due
    // on 17 to 30 September alone: 20,000 x 14/30 = 9,333.33; x 8.33% = 777.47, so 777.
    i.eps_joined = Some(date!(2026 - 09 - 17));
    assert_eq!(pf(&i).eps, rs(777));
    // The date not recorded: no figure.
    i.eps_joined = None;
    assert!(refused(&i));
    // From October the member is in EPS all month: 20,000 x 8.33% = 1,666 (FAQ Q13).
    i.from = date!(2026 - 10 - 01);
    i.eps_joined = Some(date!(2026 - 09 - 17));
    assert_eq!(pf(&i).eps, rs(1_666));
}

#[test]
fn a_member_outside_eps_on_wages_up_to_the_new_ceiling_is_refused_until_confirmed() {
    let mut i = member(rs(20_000), date!(2026 - 10 - 01));
    i.eps_member = false;
    i.eps_joined = None;
    assert!(refused(&i));
    i.from = date!(2026 - 09 - 01);
    assert!(refused(&i));
    // provenance: derived: outside EPS the employer's 12% is all EPF: 20,000 x 12% = 2,400.
    i.from = date!(2026 - 10 - 01);
    i.outside_eps_confirmed = true;
    let s = pf(&i);
    assert_eq!((s.eps, s.employer_epf), (Paise::ZERO, rs(2_400)));
    // Before September 2026, and above the ceiling, nothing needs confirming.
    i.outside_eps_confirmed = false;
    i.from = date!(2026 - 08 - 01);
    assert_eq!(pf(&i).eps, Paise::ZERO);
    i.from = date!(2026 - 10 - 01);
    i.wages = rs(25_001);
    assert_eq!(pf(&i).eps, Paise::ZERO);
}

#[test]
fn a_joiner_or_leaver_of_september_2026_within_every_reading_of_the_ceiling() {
    // provenance: derived from S.O. 5109(E): a hire of 17-09-2026 serves 14 days; the lowest
    // ceiling any reading gives is 25,000 x 14/30 = 11,666.67. Wages 10,000 are under it and are
    // contributed on whole: 1,200 / 833 / 367. Wages 11,667 are over it and are refused.
    let mut i = member(rs(10_000), date!(2026 - 09 - 01));
    i.employed_from = date!(2026 - 09 - 17);
    i.joined = Some(date!(2026 - 09 - 17));
    i.eps_joined = i.joined;
    let s = pf(&i);
    assert_eq!(s.wages, rs(10_000));
    assert_eq!(
        (s.employee, s.eps, s.employer_epf),
        (rs(1_200), rs(833), rs(367))
    );
    i.wages = rs(11_667);
    assert!(refused(&i));
    // A leaver of 10-09-2026: 15,000 x 10/30 = 5,000 is the limit; 5,000 x 12% = 600.
    let mut out = member(rs(5_000), date!(2026 - 09 - 01));
    out.employed_to = Some(date!(2026 - 09 - 10));
    out.relieved = out.employed_to;
    assert_eq!(pf(&out).employee, rs(600));
    out.wages = rs(5_001);
    assert!(refused(&out));
}

#[test]
fn fund_membership_starting_or_ending_while_the_employment_runs_on_is_refused() {
    // The month's wages then cover days outside the fund, which nothing tells apart.
    let mut i = member(rs(10_000), date!(2026 - 11 - 01));
    i.joined = Some(date!(2026 - 11 - 10));
    assert!(refused(&i));
    let mut out = member(rs(10_000), date!(2026 - 11 - 01));
    out.relieved = Some(date!(2026 - 11 - 10));
    assert!(refused(&out));
    // Leaving service that day too, the wages are those of the membership: 12% = 1,200.
    out.employed_to = out.relieved;
    assert_eq!(pf(&out).employee, rs(1_200));
}

#[test]
fn pf_details_saved_before_the_eps_fields_still_load() {
    let old = r#"{"uan":"","pf_number":"","eps_member":true,"eps_number":"","joined":null,"relieved":null}"#;
    let d: PfDetails = serde_json::from_str(old).unwrap();
    assert_eq!((d.eps_joined, d.outside_eps_confirmed), (None, false));
}

#[test]
fn the_half_of_remuneration_limit() {
    // provenance: derived in wage_test.rs: in doubt when pay > wages x (2 - rate). At 12%,
    // 10,000 x 1.88 = 18,800; with no PF contribution, 10,000 x 2 = 20,000.
    let pf = Some(pct(12, 0));
    assert!(!exceeds_half(rs(10_000), rs(18_800), pf).unwrap());
    assert!(exceeds_half(rs(10_000), rs(18_801), pf).unwrap());
    assert!(!exceeds_half(rs(10_000), rs(20_000), None).unwrap());
    assert!(exceeds_half(rs(10_000), rs(20_001), None).unwrap());
}

fn insured(wages: Paise, from: Date) -> EsiInput {
    EsiInput {
        wages,
        full_wages: wages,
        from,
        days: from.month().length(from.year()),
        disabled: false,
        registered: true,
        pay: EsiPay::Monthly,
        rates_since: date!(2026 - 04 - 01),
        covered_earlier: None,
    }
}

fn esi(input: &EsiInput) -> EsiShares {
    value(esi_shares(input).unwrap())
}

#[test]
fn an_average_daily_wage_up_to_176_exempts_the_employees_share_only() {
    // provenance: derived: ESIC "Contribution" (up to Rs 176) and rule 2(h)(i) of the 2026
    // Rules: monthly rated wages ÷ 26; 176 × 26 = 4,576.
    // Employer 4,576 × 3.25% = 148.72 → 149. One rupee more: 4,577 × 0.75% = 34.3275 → 35 and
    // × 3.25% = 148.7525 → 149.
    let from = date!(2026 - 11 - 01);
    let s = esi(&insured(rs(4_576), from));
    assert!(s.covered);
    assert_eq!((s.employee, s.employer), (Paise::ZERO, rs(149)));
    let s = esi(&insured(rs(4_577), from));
    assert_eq!((s.employee, s.employer), (rs(35), rs(149)));
    // Absence does not make the daily wage low: 16,000 a month with 10 of 31 days present pays
    // 5,161, and 16,000 / 26 = 615.38. 5,161 x 0.75% = 38.7075, so 39; x 3.25% = 167.7325, so 168.
    let mut part = insured(rs(5_161), date!(2026 - 12 - 01));
    part.full_wages = rs(16_000);
    let s = esi(&part);
    assert_eq!((s.employee, s.employer), (rs(39), rs(168)));
    // Other pay: only wages over 176 × 30 = 5,280 are over it for any count of days.
    let mut other = insured(rs(5_280), from);
    other.pay = EsiPay::Other;
    assert!(esi_shares(&other).unwrap().is_unsupported());
    // 5,281 × 0.75% = 39.6075 → 40.
    other.wages = rs(5_281);
    other.full_wages = other.wages;
    assert_eq!(esi(&other).employee, rs(40));
}

#[test]
fn an_employee_covered_earlier_in_the_period_stays_covered_above_the_ceiling() {
    // provenance: derived: Ministry of Labour FAQs 123 and 124: payable till the end of the
    // contribution period, on the wages: 24,000 x 0.75% = 180; x 3.25% = 780. The rate went
    // above the ceiling on 1 December, inside the period that began on 1 October.
    let mut i = insured(rs(24_000), date!(2026 - 12 - 01));
    i.rates_since = date!(2026 - 12 - 01);
    i.covered_earlier = Some(true);
    let s = esi(&i);
    assert!(s.covered);
    assert_eq!((s.employee, s.employer), (rs(180), rs(780)));
    i.covered_earlier = Some(false);
    assert!(!esi(&i).covered);
    // Nothing shows whether the wages were within the ceiling when the period began.
    i.covered_earlier = None;
    assert!(esi_shares(&i).unwrap().is_unsupported());
    // At the same fixed rate since before 1 October: never within it, so not covered.
    i.rates_since = date!(2026 - 10 - 01);
    assert!(!esi(&i).covered);
}

#[test]
fn the_ceiling_is_tested_on_the_rate_of_wages_and_not_on_pay_after_absence() {
    // provenance: derived: Code on Social Security s.2(26) and s.2(88), wages payable if the terms
    // of employment were fulfilled: 24,000 a month is above 21,000, whatever 25 of 31 days pay
    // (24,000 x 25 / 31 = 19,354.84, 19,355).
    let mut i = insured(rs(19_355), date!(2026 - 12 - 01));
    i.full_wages = rs(24_000);
    let s = esi(&i);
    assert!(!s.covered);
    assert_eq!((s.employee, s.employer), (Paise::ZERO, Paise::ZERO));
}

#[test]
fn what_a_posted_month_shows_of_cover() {
    // provenance: derived: a contribution means cover; a nil share on more than 176 x 31 = 5,456
    // cannot be the exemption, so the employee was not covered; on less it may be either.
    assert_eq!(was_covered(rs(18_000), rs(135), false), Some(true));
    assert_eq!(was_covered(rs(19_355), Paise::ZERO, false), Some(false));
    assert_eq!(was_covered(rs(5_456), Paise::ZERO, false), None);
    assert_eq!(was_covered(Paise::ZERO, Paise::ZERO, false), None);
}

#[test]
fn contribution_periods_start_in_april_and_october() {
    // provenance: derived: ESIC "Contribution": 1 April to 30 September, 1 October to 31 March.
    for (on, start) in [
        (date!(2026 - 04 - 01), date!(2026 - 04 - 01)),
        (date!(2026 - 09 - 30), date!(2026 - 04 - 01)),
        (date!(2026 - 12 - 31), date!(2026 - 10 - 01)),
        (date!(2027 - 03 - 31), date!(2026 - 10 - 01)),
    ] {
        assert_eq!(contribution_period_start(on), Some(start), "{on}");
    }
}

fn worked(
    employee: &Employee,
    (basic, hra): (Paise, Paise),
    process: Process,
    (from, to): (Date, Date),
) -> Outcome<PayWorking> {
    let ee = PayHeadType::EmployeeStatutoryDeductions;
    let er = PayHeadType::EmployerStatutoryContributions;
    let list: Vec<(PayHead, Option<Paise>)> = vec![
        (
            head(BASIC, PayHeadType::Earnings, Calculation::FlatRate),
            Some(basic),
        ),
        (
            head(HRA, PayHeadType::Earnings, Calculation::FlatRate),
            Some(hra),
        ),
        (
            statutory(PF_EE, ee, StatutoryType::PfAccount, basic_only()),
            None,
        ),
        (
            statutory(
                ESI_EE,
                ee,
                StatutoryType::EmployeeStateInsurance,
                ComputeOn::CurrentEarningsTotal,
            ),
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
    ];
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
        statutory: &StatutoryContext {
            pf_rate: Some(pct(12, 0)),
            tax_to_date: TaxToDate::default(),
            esi_covered_earlier: None,
        },
        process,
    })
    .unwrap()
}

fn ravi() -> Employee {
    let mut e = employee(1, "Ravi Patil", date!(2026 - 04 - 01));
    e.date_of_birth = Some(date!(1990 - 06 - 15));
    e.pf.joined = Some(date!(2026 - 04 - 01));
    e.pf.eps_joined = Some(date!(2026 - 04 - 01));
    "3100123456".clone_into(&mut e.esi.esi_number);
    e
}

#[test]
fn the_employers_heads_on_pf_gross_split_september_2026_once() {
    // provenance: observed: EPFO FAQ Q7 scenario C on 20,000: EPS 1,443.87 and EPF 636.13, to the
    // rupee 1,444 and 636. Worked on the wages already split (17,333.33) the month was split
    // again: 8,000 + 8,088.89 = 16,088.89, EPS 1,340.
    let w = value(worked(
        &ravi(),
        (rs(20_000), Paise::ZERO),
        Process::PfContribution,
        (date!(2026 - 09 - 01), date!(2026 - 09 - 30)),
    ));
    assert_eq!(w.amount_of(PF_EE), Some(rs(2_080)));
    assert_eq!(w.amount_of(EPS_ER), Some(rs(1_444)));
    assert_eq!(w.amount_of(EPF_ER), Some(rs(636)));
}

#[test]
fn pay_with_allowances_that_exceeds_half_is_refused_below_the_pf_ceiling() {
    let november = (date!(2026 - 11 - 01), date!(2026 - 11 - 30));
    // Basic 8,000 of 18,000, employer's PF 960: outside the wages 10,960, half of all
    // remuneration (18,000 + 960) / 2 = 9,480; so 1,480 is added, which is not worked.
    let low = (rs(8_000), rs(10_000));
    match worked(&ravi(), low, Process::Salary, november) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("s.2(88)"), "{}", u.reason),
        Outcome::Value(w) => panic!("worked: {w:?}"),
    }
    assert!(worked(&ravi(), low, Process::PfContribution, november).is_unsupported());
    // provenance: derived: PF wages at the ceiling already: 25,000 x 12% = 3,000 whatever is
    // added. (ESI here is on the whole pay, 65,000; the employee has no ESI number.)
    let mut e = ravi();
    e.esi.esi_number.clear();
    let w = value(worked(
        &e,
        (rs(25_000), rs(40_000)),
        Process::Salary,
        november,
    ));
    assert_eq!(w.amount_of(PF_EE), Some(rs(3_000)));
}

#[test]
fn the_salary_exempts_a_low_flat_wage_from_the_employees_esi() {
    // provenance: derived: a flat 4,500 a month is 4,500 ÷ 26 = 173.08 a day: nil.
    let w = value(worked(
        &ravi(),
        (rs(4_500), Paise::ZERO),
        Process::Salary,
        (date!(2026 - 11 - 01), date!(2026 - 11 - 30)),
    ));
    assert_eq!(w.amount_of(ESI_EE), Some(Paise::ZERO));
}

#[test]
fn absence_neither_brings_an_employee_under_the_ceiling_nor_stops_the_salary() {
    // provenance: derived: Basic on attendance and HRA at half of it, 25 of December's 31 days.
    // Rate 16,000 + 8,000 = 24,000, above 21,000 since April: nil, though the month pays
    // 16,000 x 25 / 31 = 12,903 (12,903.23) and 6,451.50, to the rupee 6,452: 19,355.
    // At 10,000 (rate 15,000) with 10 days: Basic 3,226 (3,225.81), HRA 1,613: 4,839; the daily
    // wage is 15,000 / 26 = 576.92, not exempt: 4,839 x 0.75% = 36.2925, so 37.
    for (basic, days, share) in [(16_000, 25, Paise::ZERO), (10_000, 10, rs(37))] {
        let basic_head = head(
            BASIC,
            PayHeadType::Earnings,
            Calculation::OnAttendance {
                attendance: AttendanceTypeId(1),
                period: CalcPeriod::Months,
                per_day: PerDayBasis::CalendarPeriod,
            },
        );
        let hra = head(
            HRA,
            PayHeadType::Earnings,
            Calculation::Computed {
                compute: basic_only(),
                revisions: percent_slab(date!(2026 - 04 - 01), pct(50, 0)),
            },
        );
        let esi_head = statutory(
            ESI_EE,
            PayHeadType::EmployeeStatutoryDeductions,
            StatutoryType::EmployeeStateInsurance,
            ComputeOn::CurrentEarningsTotal,
        );
        let e = ravi();
        let details = SalaryDetails {
            owner: SalaryOwner::Employee(e.id),
            from: date!(2026 - 04 - 01),
            lines: [(BASIC, Some(rs(basic))), (HRA, None), (ESI_EE, None)]
                .into_iter()
                .map(|(pay_head, rate)| SalaryLine { pay_head, rate })
                .collect(),
        };
        let heads: BTreeMap<LedgerId, PayHead> = [basic_head, hra, esi_head]
            .into_iter()
            .map(|h| (h.ledger, h))
            .collect();
        let present = AttendanceType {
            id: AttendanceTypeId(1),
            name: "Present".to_owned(),
            under: None,
            kind: AttendanceKind::AttendanceWithPay,
            unit: "Days".to_owned(),
        };
        let w = value(
            compute_pay(&PayInput {
                employee: &e,
                heads: &heads,
                attendance_types: &BTreeMap::from([(AttendanceTypeId(1), present)]),
                details: &details,
                from: date!(2026 - 12 - 01),
                to: date!(2026 - 12 - 31),
                attendance: &BTreeMap::from([(AttendanceTypeId(1), Decimal::from(days))]),
                user_values: &BTreeMap::new(),
                statutory: &StatutoryContext {
                    pf_rate: Some(pct(12, 0)),
                    tax_to_date: TaxToDate::default(),
                    esi_covered_earlier: None,
                },
                process: Process::Salary,
            })
            .unwrap(),
        );
        assert_eq!(w.amount_of(ESI_EE), Some(share), "{basic}");
    }
}
