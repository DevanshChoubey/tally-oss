//! Faults found in the payroll engine in round s110: a member born on 29 February, a member who
//! joins the pension scheme after the month, the ESI exemption for pay that is not all at monthly
//! rates, pay heads that do not affect net salary, and slabs revised inside the month.
//!
//! Provenance: `derived` by hand; each value writes its working. Not run when written: the owner
//! runs the round's tests together.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Paise};
use ledgerly_payroll::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, CalcPeriod, Calculation, ComputeOn, Employee,
    IncomeType, PayHead, PayHeadType, PerDayBasis, SalaryDetails, SalaryLine, SalaryOwner,
    StatutoryType,
};
use ledgerly_payroll::pf::{PfInput, pf_shares};
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate};
use ledgerly_payroll::{PayInput, PayWorking, Process, compute_pay};
use time::macros::date;

const PRESENT: AttendanceTypeId = AttendanceTypeId(1);

fn member(born: Date, from: Date) -> PfInput {
    PfInput {
        wages: rs(20_000),
        from,
        rate: pct(12, 0),
        eps_member: true,
        eps_joined: Some(date!(2026 - 04 - 01)),
        outside_eps_confirmed: false,
        employed_from: date!(2026 - 04 - 01),
        employed_to: None,
        joined: Some(date!(2026 - 04 - 01)),
        relieved: None,
        date_of_birth: Some(born),
    }
}

#[test]
fn a_member_born_on_29_february_is_not_taken_for_58() {
    // provenance: derived: born 29-2-1980, 58 in February 2038. November 2026, wages 20,000:
    // EPS 8.33% = 1,666; employer 12% = 2,400, less EPS = 734.
    let i = member(date!(1980 - 02 - 29), date!(2026 - 11 - 01));
    match pf_shares(&i).unwrap() {
        Outcome::Value(s) => assert_eq!((s.eps, s.employer_epf), (rs(1_666), rs(734))),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    // Born 29-2-1968, 58 in February 2026: refused, as for any member past 58.
    let past = member(date!(1968 - 02 - 29), date!(2026 - 11 - 01));
    assert!(pf_shares(&past).unwrap().is_unsupported());
}

#[test]
fn a_month_before_the_member_joined_eps_has_no_pension_contribution() {
    // provenance: derived: in August 2026 a member who joins EPS on 17-9-2026 is outside it: the
    // employer's 12% of 15,000 (the ceiling then) is all EPF, 1,800.
    let mut i = member(date!(1990 - 06 - 15), date!(2026 - 08 - 01));
    i.eps_joined = Some(date!(2026 - 09 - 17));
    match pf_shares(&i).unwrap() {
        Outcome::Value(s) => assert_eq!((s.eps, s.employer_epf), (Paise::ZERO, rs(1_800))),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn covered() -> Employee {
    let mut e = employee(1, "Ravi Patil", date!(2026 - 04 - 01));
    "3100123456".clone_into(&mut e.esi.esi_number);
    e
}

fn on_days(ledger: LedgerId, period: CalcPeriod) -> PayHead {
    head(
        ledger,
        PayHeadType::Earnings,
        Calculation::OnAttendance {
            attendance: PRESENT,
            period,
            per_day: PerDayBasis::CalendarPeriod,
        },
    )
}

fn esi_head() -> PayHead {
    statutory(
        ESI_EE,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::EmployeeStateInsurance,
        ComputeOn::CurrentEarningsTotal,
    )
}

/// November 2026 with `days` present and `typed` values.
fn november(
    list: &[(PayHead, Option<Paise>)],
    days: i64,
    typed: &[(LedgerId, Paise)],
) -> Outcome<PayWorking> {
    let e = covered();
    let heads: BTreeMap<LedgerId, PayHead> =
        list.iter().map(|(h, _)| (h.ledger, h.clone())).collect();
    let details = SalaryDetails {
        owner: SalaryOwner::Employee(e.id),
        from: date!(2026 - 04 - 01),
        lines: list
            .iter()
            .map(|(h, rate)| SalaryLine {
                pay_head: h.ledger,
                rate: *rate,
            })
            .collect(),
    };
    let present = AttendanceType {
        id: PRESENT,
        name: "Present".to_owned(),
        under: None,
        kind: AttendanceKind::AttendanceWithPay,
        unit: String::new(),
    };
    compute_pay(&PayInput {
        employee: &e,
        heads: &heads,
        attendance_types: &BTreeMap::from([(PRESENT, present)]),
        details: &details,
        from: date!(2026 - 11 - 01),
        to: date!(2026 - 11 - 30),
        attendance: &BTreeMap::from([(PRESENT, Decimal::from(days))]),
        user_values: &typed.iter().copied().collect(),
        statutory: &StatutoryContext {
            pf_rate: Some(pct(12, 0)),
            tax_to_date: TaxToDate::default(),
            esi_covered_earlier: None,
        },
        process: Process::Salary,
    })
    .unwrap()
}

fn worked(o: Outcome<PayWorking>) -> PayWorking {
    match o {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_typed_incentive_beside_low_attendance_does_not_stop_the_salary() {
    // provenance: derived: rule 2(h) of the 2026 Rules (`esi.rs`). 15,000 a month, 8 of 30 days:
    // 4,000, and an incentive of 100: 4,100, under 176 x 30 = 5,280. The daily wage is no less
    // than 15,000 / 30 = 500, over 176: 4,100 x 0.75% = 30.75, so 31.
    let mut incentive = head(OVERTIME, PayHeadType::Earnings, Calculation::UserDefined);
    incentive.income = IncomeType::Variable;
    let list = [
        (on_days(BASIC, CalcPeriod::Months), Some(rs(15_000))),
        (incentive, None),
        (esi_head(), None),
    ];
    let w = worked(november(&list, 8, &[(OVERTIME, rs(100))]));
    assert_eq!(w.amount_of(ESI_EE), Some(rs(31)));
}

#[test]
fn a_daily_rate_says_the_daily_wage() {
    // provenance: derived: rule 2(h)(ii), wages earned by the days worked. 500 a day for 8 days is
    // 4,000 at 500 a day: 4,000 x 0.75% = 30.
    let list = |rate| {
        [
            (on_days(BASIC, CalcPeriod::Days), Some(rs(rate))),
            (esi_head(), None),
        ]
    };
    let w = worked(november(&list(500), 8, &[]));
    assert_eq!(w.amount_of(ESI_EE), Some(rs(30)));
    // 170 a day is not shown to be over 176: still refused.
    assert!(november(&list(170), 8, &[]).is_unsupported());
    // 200 a day for overtime beside a low monthly wage says nothing of the whole: 3,000 a month
    // and 8 x 200 = 1,600 make 4,600 in 30 days.
    let mixed = [
        (
            head(HRA, PayHeadType::Earnings, Calculation::FlatRate),
            Some(rs(3_000)),
        ),
        (on_days(OVERTIME, CalcPeriod::Days), Some(rs(200))),
        (esi_head(), None),
    ];
    assert!(november(&mixed, 8, &[]).is_unsupported());
}

#[test]
fn an_earning_that_does_not_affect_net_salary_is_not_paid() {
    // provenance: derived from the pay head's own question, "Affect net salary": a perquisite of
    // 2,000 set to No beside Basic 30,000 is worked, and is neither in the gross nor in the net,
    // 30,000. The journal leaves it out, so counting it left the voucher 2,000 out of balance.
    let mut perquisite = head(CONVEYANCE, PayHeadType::Earnings, Calculation::FlatRate);
    perquisite.affects_net = false;
    let list = [
        (
            head(BASIC, PayHeadType::Earnings, Calculation::FlatRate),
            Some(rs(30_000)),
        ),
        (perquisite, Some(rs(2_000))),
    ];
    let w = worked(november(&list, 30, &[]));
    assert_eq!(w.amount_of(CONVEYANCE), Some(rs(2_000)));
    assert_eq!((w.earnings, w.net), (rs(30_000), rs(30_000)));
}

#[test]
fn slabs_revised_inside_the_month_are_refused() {
    // provenance: derived: HRA 10% of Basic 20,000, and 20% from 16 or from 1 November. From the
    // 16th neither 2,000 nor 4,000 is right; from the 1st it is 4,000.
    let hra = |revised: Date| {
        let mut revisions = percent_slab(date!(2026 - 04 - 01), pct(10, 0));
        revisions.extend(percent_slab(revised, pct(20, 0)));
        [
            (
                head(BASIC, PayHeadType::Earnings, Calculation::FlatRate),
                Some(rs(20_000)),
            ),
            (
                head(
                    HRA,
                    PayHeadType::Earnings,
                    Calculation::Computed {
                        compute: basic_only(),
                        revisions,
                    },
                ),
                None,
            ),
        ]
    };
    assert!(november(&hra(date!(2026 - 11 - 16)), 30, &[]).is_unsupported());
    let w = worked(november(&hra(date!(2026 - 11 - 01)), 30, &[]));
    assert_eq!(w.amount_of(HRA), Some(rs(4_000)));
}

#[test]
fn september_2026_on_20_000_gives_the_employers_heads_of_the_faq() {
    // provenance: derived from EPFO's FAQ Q7 split (`pf.rs`): 15,000 x 16/30 + 20,000 x 14/30 =
    // 17,333.33. EPS 8.33% = 1,443.87, 1,444; 12% = 2,080, less 1,444 = 636; EDLI 0.5% = 86.67,
    // the establishment's total to the rupee 87.
    let i = member(date!(1990 - 06 - 15), date!(2026 - 09 - 01));
    match pf_shares(&i).unwrap() {
        Outcome::Value(s) => {
            assert_eq!((s.eps, s.employer_epf), (rs(1_444), rs(636)));
            let edli = ledgerly_payroll::pf::establishment_total(&[s.edli], false).unwrap();
            assert_eq!(edli, rs(87));
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}
