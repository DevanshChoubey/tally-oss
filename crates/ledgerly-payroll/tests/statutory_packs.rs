//! The statutory rule packs on their own: PF, ESI and professional tax for one employee and one
//! month.
//!
//! Provenance (all sources read 2026-11-30; the citations are in each module's docs):
//! * PF: `observed` in EPFO's "FAQs on the revised EPF wage ceiling" (Q7 table, Q13 table),
//!   with the EPF Scheme para 29 rounding to the rupee `derived` on top where the FAQ shows
//!   paise (Q7 scenario C shows EPS 1,443.87 and EPF 636.13 on 17,333.33; rounded half up to
//!   the rupee these are 1,444 and 636).
//! * ESI: `derived` from Social Security (Central) Rules 2026 r.19 (0.75% and 3.25%, each to the
//!   next higher rupee) and the ESIC coverage page (ceiling 21,000).
//! * Professional tax: `derived` from each state's schedule, cited in `pt.rs`.
//!
//! Seen failing (round s26): written after the rule packs, so checked by breaking them: PF
//! rounded to the paisa, the 25,000 ceiling set to 15,000, the admin minimums removed and the
//! September 2026 refusal removed; ESI without the rounding up and without its refusals; PT
//! with February at 200, West Bengal's 110 at 100, Gujarat's nil slab at 10,000 and the part
//! month refusal removed: ten tests failed on their assertions. The wage ceiling test failed with
//! the new ceiling starting on 18-09-2026. The last test failed with the
//! unsourced-state and no-state refusals replaced by nil.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; paise grouped as rupees_paise"
)]

mod common;

use common::*;
use ledgerly_core::{Date, Outcome, Paise, StateCode};
use ledgerly_payroll::esi::{EsiInput, EsiShares, esi_shares};
use ledgerly_payroll::masters::Gender;
use ledgerly_payroll::pf::{PfInput, PfShares, establishment_total, pf_shares, wage_ceiling};
use ledgerly_payroll::pt::{PtInput, professional_tax};
use time::macros::date;

fn pf(wages: Paise, from: Date, eps_member: bool) -> Outcome<PfShares> {
    pf_shares(&PfInput {
        wages,
        from,
        rate: pct(12, 0),
        eps_member,
        joined: Some(date!(2026 - 04 - 01)),
        relieved: None,
        date_of_birth: Some(date!(1990 - 06 - 15)),
    })
    .unwrap()
}

fn shares(o: Outcome<PfShares>) -> PfShares {
    match o {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

#[test]
fn pf_on_the_faq_q13_wages_from_october_2026() {
    // provenance: observed — EPFO FAQ Q13 table (wages, employee, EPS, employer EPF, EDLI,
    // admin): 10,000 → 1,200 / 833 / 367 / 50 / 50; 15,000 → 1,800 / 1,250 / 550 / 75 / 75;
    // 20,000 → 2,400 / 1,666 / 734 / 100 / 100; 25,000 → 3,000 / 2,083 / 917 / 125 / 125.
    for (wages, ee, eps, er, edli) in [
        (10_000, 1_200, 833, 367, 50),
        (15_000, 1_800, 1_250, 550, 75),
        (20_000, 2_400, 1_666, 734, 100),
        (25_000, 3_000, 2_083, 917, 125),
    ] {
        let s = shares(pf(rs(wages), date!(2026 - 10 - 01), true));
        assert_eq!(s.employee, rs(ee), "{wages}");
        assert_eq!(s.eps, rs(eps), "{wages}");
        assert_eq!(s.employer_epf, rs(er), "{wages}");
        assert_eq!(s.edli, rs(edli), "{wages}");
        assert_eq!(s.admin, Some(rs(edli)), "{wages}");
    }
}

#[test]
fn pf_above_the_ceiling_for_a_member_outside_the_pension_scheme() {
    // provenance: observed — FAQ Q13, 35,000 (above the cap): employee 3,000, EPS 0, employer
    // EPF 3,000 (12%), EDLI 125, admin 125.
    let s = shares(pf(rs(35_000), date!(2026 - 10 - 01), false));
    assert_eq!(s.wages, rs(25_000));
    assert_eq!(s.employee, rs(3_000));
    assert_eq!(s.eps, Paise::ZERO);
    assert_eq!(s.employer_epf, rs(3_000));
    assert_eq!(s.edli, rs(125));
}

#[test]
fn pf_in_september_2026_splits_the_month_at_the_new_ceiling() {
    // provenance: observed — FAQ Q7 scenario C, wages 20,000: EPF wages 8,000 (15,000 × 16/30)
    // + 9,333.33 (20,000 × 14/30) = 17,333.33; employee 2,080; EDLI and admin 86.67 each.
    // derived — para 29 rounding of the FAQ's EPS 1,443.87 and EPF 636.13 gives 1,444 and 636.
    let s = shares(pf(rs(20_000), date!(2026 - 09 - 01), true));
    assert_eq!(s.wages, Paise::new(17_333_33));
    assert_eq!(s.employee, rs(2_080));
    assert_eq!(s.eps, rs(1_444));
    assert_eq!(s.employer_epf, rs(636));
    assert_eq!(s.edli, Paise::new(86_67));
    assert_eq!(s.admin, Some(Paise::new(86_67)));
}

#[test]
fn pf_before_the_new_ceiling_caps_at_15000_and_has_no_admin_rate() {
    // provenance: derived — S.O. 5109(E): 15,000 until 16-09-2026; 20,000 in August is capped
    // at 15,000: employee 1,800, EPS 1,249.50 → 1,250, EPF 550. No admin rate was read before
    // September 2026.
    let s = shares(pf(rs(20_000), date!(2026 - 08 - 01), true));
    assert_eq!(s.wages, rs(15_000));
    assert_eq!(s.employee, rs(1_800));
    assert_eq!(s.eps, rs(1_250));
    assert_eq!(s.employer_epf, rs(550));
    assert_eq!(s.admin, None);
}

#[test]
fn the_wage_ceiling_changes_on_the_day_the_gazette_was_published() {
    // provenance: derived — S.O. 5109(E) raises the ceiling from Rs 15,000 to Rs 25,000 "with
    // effect from the date of publication of this notification in the Official Gazette"; the
    // Gazette (Extraordinary No. 4918) is dated 17 September 2026. Circulated by EPFO circular
    // E-1345653 (Wage Ceiling Circular 28.09.2026), read 2026-11-30.
    assert_eq!(wage_ceiling(date!(2026 - 09 - 16)), rs(15_000));
    assert_eq!(wage_ceiling(date!(2026 - 09 - 17)), rs(25_000));
}

#[test]
fn pf_cases_without_a_source_are_refused() {
    assert!(pf(rs(20_000), date!(2026 - 03 - 01), true).is_unsupported());
    let mut no_dob = PfInput {
        wages: rs(20_000),
        from: date!(2026 - 10 - 01),
        rate: pct(12, 0),
        eps_member: true,
        joined: Some(date!(2026 - 04 - 01)),
        relieved: None,
        date_of_birth: None,
    };
    assert!(pf_shares(&no_dob).unwrap().is_unsupported());
    no_dob.date_of_birth = Some(date!(1968 - 10 - 20));
    // 58 on 20-10-2026, inside the month.
    assert!(pf_shares(&no_dob).unwrap().is_unsupported());
    let mid_september = PfInput {
        from: date!(2026 - 09 - 01),
        joined: Some(date!(2026 - 09 - 17)),
        date_of_birth: Some(date!(1990 - 06 - 15)),
        ..no_dob
    };
    assert!(pf_shares(&mid_september).unwrap().is_unsupported());
}

#[test]
fn edli_and_admin_are_rounded_for_the_establishment_with_the_admin_minimum() {
    // provenance: derived — FAQ Q13: admin at least 500 a month with a contributing member,
    // 75 for an establishment with no contributing member that month.
    // Members 86.67 + 100 + 125 = 311.67 → 312 for EDLI; admin 312 is under 500 → 500.
    let members = [Paise::new(86_67), rs(100), rs(125)];
    assert_eq!(establishment_total(&members, false).unwrap(), rs(312));
    assert_eq!(establishment_total(&members, true).unwrap(), rs(500));
    // Above the minimum the rounded total stands: 120 members × 125 = 15,000.
    let many = vec![rs(125); 120];
    assert_eq!(establishment_total(&many, true).unwrap(), rs(15_000));
    // Members, none contributing this month: 75.
    assert_eq!(
        establishment_total(&[Paise::ZERO, Paise::ZERO], true).unwrap(),
        rs(75)
    );
}

fn esi(wages: Paise, from: Date, registered: bool) -> Outcome<EsiShares> {
    esi_shares(&EsiInput {
        wages,
        from,
        days: from.month().length(from.year()),
        disabled: false,
        registered,
    })
    .unwrap()
}

#[test]
fn esi_is_each_share_rounded_up_to_the_rupee() {
    // provenance: derived — r.19: 18,000 × 0.75% = 135, × 3.25% = 585; 15,555 × 0.75% =
    // 116.6625 → 117, × 3.25% = 505.5375 → 506.
    for (wages, ee, er) in [(18_000, 135, 585), (15_555, 117, 506)] {
        match esi(rs(wages), date!(2026 - 11 - 01), true) {
            Outcome::Value(s) => {
                assert!(s.covered);
                assert_eq!(s.employee, rs(ee), "{wages}");
                assert_eq!(s.employer, rs(er), "{wages}");
            }
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    }
}

#[test]
fn esi_above_the_ceiling_is_nil_for_an_employee_not_covered() {
    // provenance: derived — ceiling 21,000; 22,000 is above it.
    match esi(rs(22_000), date!(2026 - 11 - 01), false) {
        Outcome::Value(s) => {
            assert!(!s.covered);
            assert_eq!(s.employee, Paise::ZERO);
            assert_eq!(s.employer, Paise::ZERO);
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    // Registered above the ceiling, a low daily wage and a month before June 2026 are refused.
    assert!(esi(rs(22_000), date!(2026 - 11 - 01), true).is_unsupported());
    assert!(esi(rs(5_000), date!(2026 - 11 - 01), true).is_unsupported());
    assert!(esi(rs(18_000), date!(2026 - 05 - 01), true).is_unsupported());
}

fn pt(
    state: u8,
    wages: i64,
    from: Date,
    gender: Option<Gender>,
    whole_month: bool,
) -> Outcome<Paise> {
    professional_tax(&PtInput {
        state: StateCode::new(state).ok(),
        wages: rs(wages),
        from,
        whole_month,
        gender,
    })
    .map(|a| a.tax)
}

#[test]
fn maharashtra_professional_tax_by_gender_and_february() {
    // provenance: derived — Schedule I entry 1 from 1-4-2023: men up to 7,500 nil, 7,501 to
    // 10,000 175, above 10,000 200 (300 in February); women up to 25,000 nil, above 200.
    let nov = date!(2026 - 11 - 01);
    let feb = date!(2027 - 02 - 01);
    let male = Some(Gender::Male);
    let female = Some(Gender::Female);
    assert_eq!(pt(27, 7_500, nov, male, true), Outcome::Value(Paise::ZERO));
    assert_eq!(pt(27, 9_000, nov, male, true), Outcome::Value(rs(175)));
    assert_eq!(pt(27, 12_000, nov, male, true), Outcome::Value(rs(200)));
    assert_eq!(pt(27, 12_000, feb, male, true), Outcome::Value(rs(300)));
    assert_eq!(
        pt(27, 20_000, nov, female, true),
        Outcome::Value(Paise::ZERO)
    );
    assert_eq!(pt(27, 30_000, nov, female, true), Outcome::Value(rs(200)));
    assert!(pt(27, 30_000, nov, Some(Gender::Other), true).is_unsupported());
    assert!(pt(27, 30_000, nov, None, true).is_unsupported());
}

#[test]
fn gujarat_and_west_bengal_professional_tax_slabs() {
    // provenance: derived — Gujarat from 1-4-2022: up to 12,000 nil, above 200. West Bengal,
    // 1-8-2016 to 30-9-2026: up to 10,000 nil; 10,001–15,000 110; 15,001–25,000 130; 25,001–40,000 150; above 200.
    let nov = date!(2026 - 11 - 01);
    let sep = date!(2026 - 09 - 01);
    let m = Some(Gender::Male);
    assert_eq!(pt(24, 12_000, nov, m, true), Outcome::Value(Paise::ZERO));
    assert_eq!(pt(24, 12_001, nov, m, true), Outcome::Value(rs(200)));
    assert!(pt(24, 20_000, nov, m, false).is_unsupported());
    for (wages, tax) in [
        (10_000, 0),
        (15_000, 110),
        (15_001, 130),
        (25_000, 130),
        (40_000, 150),
        (40_001, 200),
    ] {
        assert_eq!(
            pt(19, wages, sep, m, true),
            Outcome::Value(rs(tax)),
            "{wages}"
        );
    }
    // Notification 1607-F.T. of 16-9-2026 is reported to replace these slabs from 1-10-2026 and
    // was not read, so no amount, nil included, is given from October 2026.
    for wages in [10_000, 18_000, 45_000, 1_20_000] {
        assert!(pt(19, wages, date!(2026 - 10 - 01), m, true).is_unsupported());
        assert!(pt(19, wages, nov, m, true).is_unsupported());
    }
}

#[test]
fn karnataka_professional_tax_from_25000_and_february_2026() {
    // provenance: derived — Commercial Taxes Department, Government of Karnataka, Professional
    // Tax FAQ (https://ptax.karnataka.gov.in/ptemployer/FAQ, read 2026-12-01): FAQ 1, salaried
    // individuals with a monthly gross income of less than Rs 25,000 are exempt with effect from
    // 01/04/2023; FAQ 18, PT is applicable if the salary is Rs 25,000 and above; the page's
    // notice, PT for Feb-2026 to be deducted at Rs 300 per employee instead of Rs 200
    // (Notification DPAL 08 SHASANA 2025 of 15-04-2025). The page dates no Rs 200 month, so it is
    // worked from the month the page was read; no February after 2026 is given.
    let m = Some(Gender::Male);
    let dec = date!(2026 - 12 - 01);
    assert_eq!(pt(29, 24_999, dec, m, true), Outcome::Value(Paise::ZERO));
    assert_eq!(pt(29, 25_000, dec, m, true), Outcome::Value(rs(200)));
    assert_eq!(pt(29, 1_00_000, dec, m, true), Outcome::Value(rs(200)));
    let feb_2026 = date!(2026 - 02 - 01);
    assert_eq!(pt(29, 25_000, feb_2026, m, true), Outcome::Value(rs(300)));
    assert_eq!(
        pt(29, 24_999, feb_2026, m, true),
        Outcome::Value(Paise::ZERO)
    );
    // Exempt below Rs 25,000 from 1-4-2023.
    assert_eq!(
        pt(29, 24_999, date!(2023 - 04 - 01), m, true),
        Outcome::Value(Paise::ZERO)
    );
    // Not on the page: Rs 25,000 and above in a month other than February 2026 before December
    // 2026, a February after 2026, and any month before 1-4-2023.
    assert!(pt(29, 30_000, date!(2026 - 11 - 01), m, true).is_unsupported());
    assert!(pt(29, 30_000, date!(2027 - 02 - 01), m, true).is_unsupported());
    assert!(pt(29, 30_000, date!(2025 - 02 - 01), m, true).is_unsupported());
    assert!(pt(29, 20_000, date!(2023 - 03 - 01), m, true).is_unsupported());
}

#[test]
fn telangana_professional_tax_slabs_from_the_date_read() {
    // provenance: derived — Telangana Tax on Professions, Trades, Callings and Employments Act,
    // 1987, First Schedule entry 1 "as amended upto date" (Commercial Taxes Department,
    // https://www.tgct.gov.in/tgportal/AllActs/APPT/APPTSchedule.aspx, read 2026-12-01): monthly
    // salaries or wages up to 15,000 nil; 15,001 to 20,000 Rs 150 a month; above 20,000 Rs 200 a
    // month. The page gives no date from which the entry applies, so only months from the
    // month it was read are worked.
    let m = Some(Gender::Male);
    let dec = date!(2026 - 12 - 01);
    for (wages, tax) in [(15_000, 0), (15_001, 150), (20_000, 150), (20_001, 200)] {
        assert_eq!(
            pt(36, wages, dec, m, true),
            Outcome::Value(rs(tax)),
            "{wages}"
        );
    }
    assert!(pt(36, 30_000, date!(2026 - 11 - 01), m, true).is_unsupported());
}

#[test]
fn assam_professional_tax_up_to_march_2025() {
    // provenance: derived — the tax department's rate page
    // (https://tax.assam.gov.in/content/professional_tax.html, read 2026-12-01), from 15-10-2014:
    // up to 10,000 nil; to 15,000 150; to 25,000 180; 25,000 and more 208. A revision reported
    // from 1-4-2025 was not read, so April 2025 on is refused, as is October 2014 (part month).
    let m = Some(Gender::Male);
    let mar = date!(2025 - 03 - 01);
    for (wages, tax) in [
        (10_000, 0),
        (10_001, 150),
        (14_999, 150),
        (15_001, 180),
        (24_999, 180),
        (25_000, 208),
    ] {
        assert_eq!(
            pt(18, wages, mar, m, true),
            Outcome::Value(rs(tax)),
            "{wages}"
        );
    }
    assert!(pt(18, 15_000, mar, m, true).is_unsupported());
    assert!(pt(18, 30_000, date!(2014 - 10 - 01), m, true).is_unsupported());
    assert_eq!(
        pt(18, 30_000, date!(2014 - 11 - 01), m, true),
        Outcome::Value(rs(208))
    );
    assert!(pt(18, 30_000, date!(2025 - 04 - 01), m, true).is_unsupported());
}

#[test]
fn professional_tax_without_a_primary_source_is_refused() {
    // No official text settles these states (the reasons are in `pt::not_built`); Rajasthan (08)
    // has no reason of its own. Assam (18) is refused from the unread revision of April 2025.
    let nov = date!(2026 - 11 - 01);
    for state in [
        3, 8, 10, 11, 13, 14, 15, 16, 17, 18, 20, 21, 23, 32, 33, 34, 37,
    ] {
        match pt(state, 30_000, nov, Some(Gender::Male), true) {
            Outcome::Unsupported(u) => assert!(
                u.reason.ends_with("work it by hand"),
                "state {state}: {}",
                u.reason
            ),
            Outcome::Value(v) => panic!("state {state} worked: {v:?}"),
        }
    }
    let none = professional_tax(&PtInput {
        state: None,
        wages: rs(30_000),
        from: nov,
        whole_month: true,
        gender: Some(Gender::Male),
    });
    assert!(none.is_unsupported());
}
