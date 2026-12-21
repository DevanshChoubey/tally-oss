//! S110 tests: the final working of a real-estate project's common credit (CGST Rules 42(3)-(6)
//! and 43(2)-(5)). Not run when written.
//!
//! Provenance: `derived`, by hand, from the sub-rules as put in by Notification 16/2019-CT (CBIC's
//! consolidated rules to 1 January 2022 and the notification, read 2026-12-21; the addresses are in
//! `ledgerly_gst::real_estate_credit`). Each test has its
//! arithmetic. Amounts are in paise, the same in the central and State heads.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Date, Decimal, Outcome, Paise};
use ledgerly_gst::GstError;
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_gst::itc_conditions::ReturnCycle;
use ledgerly_gst::real_estate_credit::{
    CommercialCreditInputs, FinalWorking, PartlyExemptApartments, ProjectCapitalGoods,
    ProjectCapitalInputs, ProjectCreditInputs, ProjectFacts, check_project_assignment,
    rule42_commercial_final, rule42_final_working, rule42_project_final, rule43_project_final,
};
use time::macros::date;

fn both(paise: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        central: Paise::new(paise),
        state_ut: Paise::new(paise),
        ..Gstr3bTaxAmounts::default()
    }
}

fn area(n: i64) -> Decimal {
    Decimal::from(n)
}

fn value<T: std::fmt::Debug>(o: Outcome<T>) -> T {
    match o {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn refused<T>(o: &Outcome<T>) -> bool {
    matches!(o, Outcome::Unsupported(_))
}

/// Begun 10 June 2019, completion certificate 20 August 2022 (financial year 2022-23), first
/// occupied 1 November 2022.
fn new_project() -> ProjectFacts {
    ProjectFacts {
        commencement: date!(2019 - 06 - 10),
        completion_certificate: Some(date!(2022 - 08 - 20)),
        first_occupation: Some(date!(2022 - 11 - 01)),
        residential_rrep: false,
        credit_transition: false,
        cycle: ReturnCycle::Monthly,
    }
}

/// Begun before GST, moved to the new rates on 1 April 2019, first occupied 15 March 2021
/// (financial year 2020-21).
fn moved_project() -> ProjectFacts {
    ProjectFacts {
        commencement: date!(2016 - 01 - 05),
        completion_certificate: None,
        first_occupation: Some(date!(2021 - 03 - 15)),
        residential_rrep: false,
        credit_transition: true,
        cycle: ReturnCycle::Quarterly,
    }
}

/// T = 1,000,000; T1 = 20,000; T2 = 30,000; T3 = 150,000; T4 nil. C2 = C1 =
/// 800,000. E = 1,000.5 + 999.5 = 2,000 of F = 10,000, so E / F = 1 / 5.
fn whole(periods: i64) -> ProjectCreditInputs {
    ProjectCreditInputs {
        project: new_project(),
        total: both(1_000_000),
        non_business: both(20_000),
        exempt_only: both(30_000),
        blocked: both(150_000),
        common_partly_non_business: true,
        exempt_area: Decimal::new(10_005, 1),
        unbooked_taxable_area: Decimal::new(9_995, 1),
        total_area: area(10_000),
        periods_reversal: both(periods),
    }
}

#[test]
fn rule_42_3_reverses_the_excess_of_the_final_working() {
    // D1 = 800,000 / 5 = 160,000; D2 = 5% of 800,000 = 40,000; C3 = 600,000.
    // Final 200,000 against 150,000 in the periods: 50,000 to reverse.
    let r = value(rule42_project_final(&whole(150_000)).unwrap());
    assert_eq!(r.period.from(), date!(2019 - 06 - 10));
    assert_eq!(r.period.to(), date!(2022 - 08 - 20));
    assert_eq!(r.c2, both(800_000));
    assert_eq!(r.d1, both(160_000));
    assert_eq!(r.d2, both(40_000));
    assert_eq!(r.c3, both(600_000));
    assert_eq!(r.difference.to_reverse, both(50_000));
    assert_eq!(r.difference.to_claim, both(0));
    assert!(refused(&r.difference.interest));
    // Completed in 2022-23, which ends 31 March 2023: the return of September 2023, and interest
    // from 1 April 2023.
    let due = value(r.difference.due);
    assert_eq!(due.last_return_period.from(), date!(2023 - 09 - 01));
    assert_eq!(due.last_return_period.to(), date!(2023 - 09 - 30));
    assert_eq!(due.interest_from, date!(2023 - 04 - 01));
}

#[test]
fn rule_42_3_claims_back_when_the_periods_reversed_more() {
    // Final 200,000 against 260,000: 60,000 to claim, no interest.
    let r = value(rule42_project_final(&whole(260_000)).unwrap());
    assert_eq!(r.difference.to_reverse, both(0));
    assert_eq!(r.difference.to_claim, both(60_000));
    assert_eq!(value(r.difference.interest), both(0));
}

#[test]
fn rule_42_3_does_not_round_or_guess() {
    // 1/3 of 800,000 is not whole paise.
    let mut i = whole(0);
    i.exempt_area = area(1);
    i.unbooked_taxable_area = area(0);
    i.total_area = area(3);
    assert!(refused(&rule42_project_final(&i).unwrap()));

    // E = F: D1 = 800,000 and D2 = 40,000 are more than C2 = 800,000.
    let mut i = whole(0);
    i.exempt_area = area(10_000);
    i.unbooked_taxable_area = area(0);
    assert!(refused(&rule42_project_final(&i).unwrap()));

    // Not complete, and complete before 1 April 2019.
    let mut i = whole(0);
    i.project.completion_certificate = None;
    i.project.first_occupation = None;
    assert!(refused(&rule42_project_final(&i).unwrap()));
    let mut i = whole(0);
    i.project.commencement = date!(2016 - 01 - 05);
    i.project.completion_certificate = Some(date!(2019 - 03 - 31));
    assert!(refused(&rule42_project_final(&i).unwrap()));
}

#[test]
fn completion_and_occupation_in_two_years_leave_the_return_open() {
    // Certificate in 2022-23, occupation in 2023-24: the amounts stand, the last return does not.
    let mut i = whole(150_000);
    i.project.first_occupation = Some(date!(2023 - 04 - 02));
    let r = value(rule42_project_final(&i).unwrap());
    assert_eq!(r.difference.to_reverse, both(50_000));
    assert!(refused(&r.difference.due));
}

#[test]
fn areas_and_dates_that_do_not_fit_are_errors() {
    let mut i = whole(0);
    i.exempt_area = area(10_000); // with 999.5 unbooked, above F
    assert!(matches!(
        rule42_project_final(&i),
        Err(GstError::Invalid { .. })
    ));
    let mut i = whole(0);
    i.exempt_area = area(-1);
    assert!(matches!(
        rule42_project_final(&i),
        Err(GstError::Invalid { .. })
    ));
    let mut i = whole(0);
    i.project.completion_certificate = Some(date!(2019 - 06 - 09));
    assert!(matches!(
        rule42_project_final(&i),
        Err(GstError::Invalid { .. })
    ));
}

#[test]
fn the_sub_rule_follows_the_transition_and_the_kind_of_project() {
    let mut p = moved_project();
    assert_eq!(
        rule42_final_working(&p).unwrap(),
        FinalWorking::CommercialPortion
    );
    p.residential_rrep = true;
    assert_eq!(rule42_final_working(&p).unwrap(), FinalWorking::NotRequired);
    p.credit_transition = false;
    assert_eq!(
        rule42_final_working(&p).unwrap(),
        FinalWorking::WholeProject
    );
    // Nothing to move over in a project begun on 1 April 2019.
    p.credit_transition = true;
    p.commencement = date!(2019 - 04 - 01);
    assert!(matches!(
        rule42_final_working(&p),
        Err(GstError::Invalid { .. })
    ));

    // Rule 42(3) is not made for a project under Rule 42(4), nor the other way about.
    let mut i = whole(0);
    i.project = moved_project();
    assert!(refused(&rule42_project_final(&i).unwrap()));
    let mut c = commercial();
    c.project = new_project();
    assert!(refused(&rule42_commercial_final(&c).unwrap()));
    // Rule 42(5).
    let mut c = commercial();
    c.project.residential_rrep = true;
    assert!(refused(&rule42_commercial_final(&c).unwrap()));
}

/// C3 to 31 March 2019 = 500,000; from 1 April 2019 = 60,000; AC = 2,000, AT = 10,000;
/// commercial area not booked = 500.
fn commercial() -> CommercialCreditInputs {
    CommercialCreditInputs {
        project: moved_project(),
        c3_before_april_2019: both(500_000),
        c3_from_april_2019: both(60_000),
        commercial_area: area(2_000),
        total_area: area(10_000),
        unbooked_commercial_area: area(500),
    }
}

#[test]
fn rule_42_4_is_worked_out_as_it_is_written() {
    // C3aggregate_comm = 500,000 x 2,000 / 10,000 + 60,000 = 160,000.
    // C3final_comm = 160,000 x 500 / 2,000 = 40,000 (E is the area not booked).
    // Clause (c): 160,000 - 40,000 = 120,000 to reverse.
    let r = value(rule42_commercial_final(&commercial()).unwrap());
    assert_eq!(r.period.from(), date!(2017 - 07 - 01));
    assert_eq!(r.period.to(), date!(2021 - 03 - 15));
    assert_eq!(r.c3_aggregate, both(160_000));
    assert_eq!(r.c3_final_as_written, both(40_000));
    assert_eq!(r.difference_as_written.to_reverse, both(120_000));
    assert_eq!(r.difference_as_written.to_claim, both(0));
    assert!(refused(&r.difference_as_written.interest));
    // Occupied in 2020-21: September 2021, in the quarter July to September; 1 April 2021.
    let due = value(r.difference_as_written.due);
    assert_eq!(due.last_return_period.from(), date!(2021 - 07 - 01));
    assert_eq!(due.last_return_period.to(), date!(2021 - 09 - 30));
    assert_eq!(due.interest_from, date!(2021 - 04 - 01));
}

#[test]
fn commercial_area_of_fifteen_per_cent_makes_an_rrep() {
    // 1,500 of 10,000 is "not more than 15 per cent": Rule 42(5), not (4), so the facts conflict.
    let mut c = commercial();
    c.commercial_area = area(1_500);
    assert!(matches!(
        rule42_commercial_final(&c),
        Err(GstError::Invalid { .. })
    ));
    // 1,600 is more. 500,000 x 1,600 / 10,000 + 60,000 = 140,000; 400 of 1,600 not booked:
    // 35,000.
    c.commercial_area = area(1_600);
    c.unbooked_commercial_area = area(400);
    let r = value(rule42_commercial_final(&c).unwrap());
    assert_eq!(r.c3_aggregate, both(140_000));
    assert_eq!(r.c3_final_as_written, both(35_000));
}

fn capital(periods: i64) -> ProjectCapitalInputs {
    ProjectCapitalInputs {
        project: moved_project(),
        goods: vec![
            // 23 complete months and a part: 24. Afinal = 600,000 x 24 / 60 = 240,000.
            // Left: 36 months, 600,000 x 36 / 60 = 360,000.
            ProjectCapitalGoods {
                credit: both(600_000),
                earlier_months: 0,
                complete_months: 23,
                part_month: true,
            },
            // Ten months used elsewhere before, 20 here: Afinal = 180,000 x 20 / 60 = 60,000.
            // Left: 30 months, 180,000 x 30 / 60 = 90,000.
            ProjectCapitalGoods {
                credit: both(180_000),
                earlier_months: 10,
                complete_months: 20,
                part_month: false,
            },
        ],
        exempt_area: area(1_000),
        // E2 = 4,000 x 3,00,000 / (3,00,000 + 1,00,000) = 3,000.
        partly_exempt: Some(PartlyExemptApartments {
            area: area(4_000),
            exempt_value: Paise::new(30_000_000),
            taxable_value: Paise::new(10_000_000),
        }),
        unbooked_taxable_area: area(1_000),
        total_area: area(10_000),
        periods_te: both(periods),
    }
}

#[test]
fn rule_43_2_final_credit_on_capital_goods() {
    // Tcfinal = 240,000 + 60,000 = 300,000. E1 + E2 + E3 = 1,000 + 3,000 + 1,000 = 5,000 of
    // 10,000. Tefinal = 150,000. Against 110,000 in the periods: 40,000 to reverse.
    let r = value(rule43_project_final(&capital(110_000)).unwrap());
    assert_eq!(r.goods[0].months, 24);
    assert_eq!(value(r.goods[0].a_final.clone()), both(240_000));
    assert_eq!(r.goods[0].remaining_months, 36);
    assert_eq!(value(r.goods[0].remaining_credit.clone()), both(360_000));
    assert_eq!(value(r.goods[1].a_final.clone()), both(60_000));
    assert_eq!(r.goods[1].remaining_months, 30);
    assert_eq!(value(r.goods[1].remaining_credit.clone()), both(90_000));
    assert_eq!(value(r.tc_final), both(300_000));
    assert_eq!(r.te_final, both(150_000));
    assert_eq!(r.difference.to_reverse, both(40_000));
    assert!(refused(&r.difference.interest));

    // Against 170,000: 20,000 to claim.
    let r = value(rule43_project_final(&capital(170_000)).unwrap());
    assert_eq!(r.difference.to_reverse, both(0));
    assert_eq!(r.difference.to_claim, both(20_000));
}

#[test]
fn rule_43_2_keeps_the_exact_total_and_refuses_past_sixty_months() {
    // A = 90, one month: Afinal = 1.5 paise, not whole; E / F = 2 / 3, so Tefinal = 1 paisa.
    let mut i = capital(0);
    i.goods = vec![ProjectCapitalGoods {
        credit: both(90),
        earlier_months: 0,
        complete_months: 1,
        part_month: false,
    }];
    i.partly_exempt = None;
    i.exempt_area = area(2);
    i.unbooked_taxable_area = area(0);
    i.total_area = area(3);
    let r = value(rule43_project_final(&i).unwrap());
    assert!(refused(&r.goods[0].a_final));
    assert!(refused(&r.tc_final));
    assert_eq!(r.te_final, both(1));

    // 41 months elsewhere and 20 here: 61.
    let mut i = capital(0);
    i.goods[1].earlier_months = 41;
    assert!(refused(&rule43_project_final(&i).unwrap()));

    // July 2017 to March 2021 touches 6 + 12 + 12 + 12 + 3 = 45 months; 46 cannot be.
    let mut i = capital(0);
    i.goods[1].earlier_months = 0;
    i.goods[1].complete_months = 46;
    assert!(matches!(
        rule43_project_final(&i),
        Err(GstError::Invalid { .. })
    ));
}

#[test]
fn a_shared_credit_is_assigned_in_full() {
    // Rules 42(6) and 43(4): 70,000 + 30,000 = 100,000.
    assert!(check_project_assignment(both(100_000), &[both(70_000), both(30_000)]).is_ok());
    assert!(check_project_assignment(both(100_000), &[both(70_000), both(29_999)]).is_err());
    assert!(check_project_assignment(both(100_000), &[both(110_000), both(-10_000)]).is_err());
}

#[test]
fn the_period_does_not_begin_before_gst() {
    let start: Date = date!(2017 - 07 - 01);
    let r = value(rule43_project_final(&capital(0)).unwrap());
    assert_eq!(r.period.from(), start);
}
