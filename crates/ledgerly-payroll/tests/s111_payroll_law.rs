//! Round s111, payroll law: EPS from 17 September 2026 and past 58, admin charges before September
//! 2026, PF and ESI from December 2025, and professional tax for Tripura, the States that ended the
//! tax, and a Gujarat joiner.
//!
//! Provenance: `derived` from the texts cited in `pf.rs`, `esi.rs` and `pt.rs` (read 2026-12-25);
//! each value writes its working. Not run when written (the owner runs the round's tests together).
//! Against the code before the round every value below is a refusal, except where a test says so.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; paise grouped as rupees_paise"
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use ledgerly_core::{Date, LedgerId, Outcome, Paise, StateCode};
use ledgerly_payroll::esi::{EsiInput, EsiPay, EsiShares, esi_shares};
use ledgerly_payroll::masters::{
    Calculation, ComputeOn, Employee, Gender, PayHead, PayHeadType, SalaryDetails, SalaryLine,
    SalaryOwner, StatutoryType,
};
use ledgerly_payroll::pf::{PfInput, PfShares, pf_shares};
use ledgerly_payroll::pt::{PtInput, professional_tax};
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate};
use ledgerly_payroll::{PayInput, PayWorking, Process, compute_pay};
use time::macros::date;

fn value<T: std::fmt::Debug>(o: Outcome<T>) -> T {
    match o {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

const SEP: Date = date!(2026 - 09 - 01);
const THE_17TH: Option<Date> = Some(date!(2026 - 09 - 17));

/// A member of the fund and of EPS since 2020, born 15-6-1990.
fn member(wages: Paise, from: Date) -> PfInput {
    let since = Some(date!(2020 - 04 - 01));
    PfInput {
        wages,
        from,
        rate: pct(12, 0),
        eps_member: true,
        eps_joined: since,
        outside_eps_confirmed: false,
        employed_from: date!(2020 - 04 - 01),
        employed_to: None,
        joined: since,
        relieved: None,
        date_of_birth: Some(date!(1990 - 06 - 15)),
    }
}

fn pf(i: &PfInput) -> PfShares {
    value(pf_shares(i).unwrap())
}

/// The reason PF is refused for.
fn pf_refusal(i: &PfInput) -> String {
    match pf_shares(i).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(v) => panic!("worked: {v:?}"),
    }
}

fn whole(s: &PfShares) -> (Paise, Paise, Paise) {
    (s.employee, s.eps, s.employer_epf)
}

#[test]
fn a_member_brought_into_eps_on_17_september_2026() {
    // The fund's wages are split as for any member (FAQ Q7); the pension share is due on 14/30 of
    // the month alone.
    // 20,000: fund 15,000 x 16/30 + 20,000 x 14/30 = 8,000 + 9,333.33 = 17,333.33, 12% = 2,080;
    // EPS 9,333.33 x 8.33% = 777.47, so 777; EPF 2,080 - 777 = 1,303.
    // 25,000: 8,000 + 11,666.67 = 19,666.67, 12% = 2,360; EPS 11,666.67 x 8.33% = 971.83, so
    // 972; EPF 1,388.
    // 14,000: under both ceilings, 14,000 x 12% = 1,680; EPS 6,533.33 x 8.33% = 544.23, so 544;
    // EPF 1,136.
    for (wages, eps_wages, shares) in [
        (20_000, 9_333_33, (rs(2_080), rs(777), rs(1_303))),
        (25_000, 11_666_67, (rs(2_360), rs(972), rs(1_388))),
        (14_000, 6_533_33, (rs(1_680), rs(544), rs(1_136))),
    ] {
        let mut i = member(rs(wages), SEP);
        i.eps_joined = THE_17TH;
        let s = pf(&i);
        assert_eq!(whole(&s), shares, "{wages}");
        assert_eq!(s.eps_wages, Some(Paise::new(eps_wages)), "{wages}");
    }
    // A member of EPS all month is worked on the whole split wages, as before: 17,333.33 x
    // 8.33% = 1,443.87, so 1,444.
    let s = pf(&member(rs(20_000), SEP));
    assert_eq!((s.eps, s.eps_wages), (rs(1_444), Some(s.wages)));
}

#[test]
fn an_eps_joining_of_september_2026_that_the_rule_does_not_make_is_refused() {
    // Wages above 25,000 are not brought in by G.S.R. 847(E).
    let mut i = member(rs(25_001), SEP);
    i.eps_joined = THE_17TH;
    assert!(pf_refusal(&i).contains("847(E)"));
    // Nothing makes another day of the month a day of joining for one already employed.
    i.wages = rs(20_000);
    i.eps_joined = Some(date!(2026 - 09 - 20));
    pf_refusal(&i);
}

#[test]
fn an_employee_who_enters_the_fund_on_17_september_2026() {
    // Employed all month, excluded from the fund on 20,000 until the ceiling rose (EPF Scheme 2026
    // para 9(3)): 20,000 x 14/30 = 9,333.33. 12% = 1,120; EPS 777; EPF 343; EDLI and admin 0.5% =
    // 46.67.
    let mut i = member(rs(20_000), SEP);
    i.joined = THE_17TH;
    i.eps_joined = THE_17TH;
    let s = pf(&i);
    assert_eq!(s.wages, Paise::new(9_333_33));
    assert_eq!(whole(&s), (rs(1_120), rs(777), rs(343)));
    assert_eq!(
        (s.edli, s.admin),
        (Paise::new(46_67), Some(Paise::new(46_67)))
    );
    // On 30,000, by choice and outside EPS: 25,000 x 14/30 = 11,666.67; 12% = 1,400, all EPF.
    i.wages = rs(30_000);
    i.eps_member = false;
    i.eps_joined = None;
    assert_eq!(whole(&pf(&i)), (rs(1_400), Paise::ZERO, rs(1_400)));
    // Any other day, or one who leaves inside the month, is not in the FAQ's split.
    i.joined = Some(date!(2026 - 09 - 18));
    pf_refusal(&i);
    i.joined = THE_17TH;
    i.employed_to = Some(date!(2026 - 09 - 25));
    pf_refusal(&i);
    // A date of joining EPS before the fund's is a slip in the record.
    let mut slip = member(rs(20_000), SEP);
    slip.joined = THE_17TH;
    assert!(pf_refusal(&slip).contains("before the date of joining the fund"));
}

#[test]
fn past_58_the_employers_whole_share_is_epf() {
    // Born 20-8-1968: 58 on 20-8-2026. From September no pension share is due (EPS 2026 para 7,
    // Code s.2(82)), and no confirmation is asked. October, 20,000: 12% = 2,400, all EPF.
    let mut i = member(rs(20_000), date!(2026 - 10 - 01));
    i.date_of_birth = Some(date!(1968 - 08 - 20));
    i.eps_member = false;
    assert_eq!(whole(&pf(&i)), (rs(2_400), Paise::ZERO, rs(2_400)));
    // The month of the birthday has a part before 58.
    i.from = date!(2026 - 08 - 01);
    assert!(pf_refusal(&i).contains("reaches 58 inside this month"));
    // Still marked a member of EPS at 58: the mark may be old or a deferred pension, so it is asked.
    i.from = date!(2026 - 10 - 01);
    i.eps_member = true;
    assert!(pf_refusal(&i).contains("take the EPS membership off"));
    // Born 1-10-1968: past 58 for the whole of October.
    i.eps_member = false;
    i.date_of_birth = Some(date!(1968 - 10 - 01));
    assert_eq!(pf(&i).eps, Paise::ZERO);
    // Past 60 no contribution is allowed, whatever the mark (para 12(9)(b)(ii)): born 20-8-1966.
    i.eps_member = true;
    i.date_of_birth = Some(date!(1966 - 08 - 20));
    assert_eq!(whole(&pf(&i)), (rs(2_400), Paise::ZERO, rs(2_400)));
}

#[test]
fn the_month_of_58_or_60_is_refused_when_nothing_shows_the_person_was_outside_eps() {
    // Born 20-8-1968: 58 on 20-8-2026, so 1 to 19 August were pensionable for a member. The
    // membership is already taken off and no date of joining EPS was ever entered.
    let mut i = member(rs(20_000), date!(2026 - 08 - 01));
    i.eps_member = false;
    i.eps_joined = None;
    i.date_of_birth = Some(date!(1968 - 08 - 20));
    assert!(pf_refusal(&i).contains("reaches 58"));
    // Whatever the wages, and with a date of joining after the month.
    i.wages = rs(40_000);
    assert!(pf_refusal(&i).contains("reaches 58"));
    i.eps_joined = Some(date!(2026 - 09 - 17));
    assert!(pf_refusal(&i).contains("reaches 58"));
    // 60 on 20-8-2026: a pension may be deferred, with contributions, up to that day.
    i.eps_joined = None;
    i.date_of_birth = Some(date!(1966 - 08 - 20));
    assert!(pf_refusal(&i).contains("reaches 60"));
    // Confirmed outside EPS after 17-09-2026: that shows it for a birthday in a later month, not
    // for one in August or September. November, 20,000: 12% = 2,400, all EPF.
    i.outside_eps_confirmed = true;
    assert!(pf_refusal(&i).contains("reaches 60"));
    i.wages = rs(20_000);
    for born in [date!(1968 - 11 - 20), date!(1966 - 11 - 20)] {
        i.date_of_birth = Some(born);
        i.from = date!(2026 - 11 - 01);
        assert_eq!(whole(&pf(&i)), (rs(2_400), Paise::ZERO, rs(2_400)));
    }
    i.date_of_birth = Some(date!(1968 - 09 - 25));
    i.from = SEP;
    assert!(pf_refusal(&i).contains("reaches 58"));
}

#[test]
fn admin_charges_before_september_2026_and_pf_from_december_2025() {
    // 20,000 capped at 15,000: 12% = 1,800; EPS 1,249.50, so 1,250; EPF 550; EDLI 0.5% = 75; admin
    // 0.50% (S.O. 2011(E) of 21-5-2018) = 75.
    for from in [
        date!(2025 - 12 - 01),
        date!(2026 - 03 - 01),
        date!(2026 - 06 - 01),
        date!(2026 - 08 - 01),
    ] {
        let s = pf(&member(rs(20_000), from));
        assert_eq!(whole(&s), (rs(1_800), rs(1_250), rs(550)), "{from}");
        assert_eq!((s.edli, s.admin), (rs(75), Some(rs(75))), "{from}");
    }
    assert!(pf_refusal(&member(rs(20_000), date!(2025 - 11 - 01))).contains("December 2025"));
}

fn esi(wages: Paise, from: Date) -> Outcome<EsiShares> {
    esi_shares(&EsiInput {
        wages,
        full_wages: wages,
        from,
        days: from.month().length(from.year()),
        disabled: false,
        registered: true,
        pay: EsiPay::Monthly,
        rates_since: date!(2025 - 04 - 01),
        covered_earlier: None,
    })
    .unwrap()
}

#[test]
fn esi_from_december_2025_rounds_each_share_up() {
    // Rule 51 of the 1950 Rules, as rule 19 of 2026: 15,555 x 0.75% = 116.66, so 117; x 3.25% =
    // 505.54, so 506. 4,576 / 26 = 176 a day: the employee's share is exempt; 4,576 x 3.25% =
    // 148.72, so 149.
    for from in [
        date!(2025 - 12 - 01),
        date!(2026 - 04 - 01),
        date!(2026 - 05 - 01),
    ] {
        let s = value(esi(rs(15_555), from));
        assert_eq!((s.employee, s.employer), (rs(117), rs(506)), "{from}");
        let s = value(esi(rs(4_576), from));
        assert_eq!((s.employee, s.employer), (Paise::ZERO, rs(149)), "{from}");
    }
    assert!(esi(rs(15_555), date!(2025 - 11 - 01)).is_unsupported());
}

fn pt(state: u8, wages: Paise, from: Date, to_the_end: bool) -> Outcome<Paise> {
    professional_tax(&PtInput {
        state: StateCode::new(state).ok(),
        wages,
        from,
        whole_month: to_the_end,
        gender: Some(Gender::Female),
    })
    .map(|a| a.tax)
}

#[test]
fn tripura_professional_tax_from_november_2018_to_december_2023() {
    // Notification of 25-7-2018 with the corrigendum of 30-10-2018: up to 7,500 nil; 7,501 to
    // 15,000 150 a month; 15,001 and above 208.
    for from in [date!(2018 - 11 - 01), date!(2023 - 12 - 01)] {
        for (wages, tax) in [
            (7_500, 0),
            (7_501, 150),
            (15_000, 150),
            (15_001, 208),
            (90_000, 208),
        ] {
            assert_eq!(
                pt(16, rs(wages), from, true),
                Outcome::Value(rs(tax)),
                "{wages}"
            );
        }
    }
    assert!(pt(16, rs(20_000), date!(2018 - 10 - 01), true).is_unsupported());
    // The State's page links a notification of 2024 whose date and rates were not read, so no
    // amount, nil included, is given from January 2024.
    for from in [date!(2024 - 01 - 01), date!(2026 - 12 - 01)] {
        for wages in [5_000, 20_000] {
            match pt(16, rs(wages), from, true) {
                Outcome::Unsupported(u) => assert!(u.reason.contains("2024"), "{}", u.reason),
                Outcome::Value(v) => panic!("{from} {wages}: {v:?}"),
            }
        }
    }
}

#[test]
fn a_state_that_ended_the_tax_gives_nil_from_that_day() {
    // Himachal Pradesh repealed it from 1-11-2005, Haryana by Act 12 of 1977, Odisha from 1-4-2026;
    // Rajasthan rescinded its rates from 1-4-2004; Chhattisgarh exempted employees from 1-4-2008.
    for (state, first, before) in [
        (2, date!(2005 - 11 - 01), date!(2005 - 10 - 01)),
        (6, date!(1978 - 01 - 01), date!(1977 - 12 - 01)),
        (8, date!(2004 - 04 - 01), date!(2004 - 03 - 01)),
        (21, date!(2026 - 04 - 01), date!(2026 - 03 - 01)),
        (22, date!(2008 - 04 - 01), date!(2008 - 03 - 01)),
    ] {
        for from in [first, date!(2026 - 12 - 01)] {
            assert_eq!(
                pt(state, rs(90_000), from, true),
                Outcome::Value(Paise::ZERO),
                "{state} {from}"
            );
        }
        match pt(state, rs(90_000), before, true) {
            Outcome::Unsupported(u) => assert!(u.reason.ends_with("work it by hand"), "{state}"),
            Outcome::Value(v) => panic!("state {state} worked: {v:?}"),
        }
    }
}

#[test]
fn gujarat_reduces_the_tax_only_for_one_who_leaves() {
    // Explanation II: only a person who stops earning a salary before the month ends pays a
    // proportion, which is refused; a proportion of nil is nil.
    let nov = date!(2026 - 11 - 01);
    assert!(pt(24, rs(12_001), nov, false).is_unsupported());
    assert_eq!(pt(24, rs(12_000), nov, false), Outcome::Value(Paise::ZERO));

    let mut e = employee(1, "Ravi Patil", date!(2026 - 11 - 10));
    e.pt_state = StateCode::new(24).ok();
    // Joined on 10 November and paid 15,000 for the month: above 12,000, so 200.
    assert_eq!(value(salary(&e)).amount_of(PT), Some(rs(200)));
    // Leaving on the 20th.
    e.resigned = Some(date!(2026 - 11 - 20));
    assert!(salary(&e).is_unsupported());
}

/// November 2026 on a typed basic pay of 15,000 and professional tax.
fn salary(e: &Employee) -> Outcome<PayWorking> {
    let list: [(PayHead, Option<Paise>); 2] = [
        (
            head(BASIC, PayHeadType::Earnings, Calculation::UserDefined),
            None,
        ),
        (
            statutory(
                PT,
                PayHeadType::EmployeeStatutoryDeductions,
                StatutoryType::ProfessionalTax,
                ComputeOn::CurrentEarningsTotal,
            ),
            None,
        ),
    ];
    let heads: BTreeMap<LedgerId, PayHead> =
        list.iter().map(|(h, _)| (h.ledger, h.clone())).collect();
    let details = SalaryDetails {
        owner: SalaryOwner::Employee(e.id),
        from: e.joined,
        lines: list
            .iter()
            .map(|(h, rate)| SalaryLine {
                pay_head: h.ledger,
                rate: *rate,
            })
            .collect(),
    };
    compute_pay(&PayInput {
        employee: e,
        heads: &heads,
        attendance_types: &BTreeMap::new(),
        details: &details,
        from: date!(2026 - 11 - 01),
        to: date!(2026 - 11 - 30),
        attendance: &BTreeMap::new(),
        user_values: &BTreeMap::from([(BASIC, rs(15_000))]),
        statutory: &StatutoryContext {
            pf_rate: Some(pct(12, 0)),
            tax_to_date: TaxToDate::default(),
            esi_covered_earlier: None,
        },
        process: Process::Salary,
    })
    .unwrap()
}
