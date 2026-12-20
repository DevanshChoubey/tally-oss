//! S87 tests: the State or Union territory tax of the composition levy outside Maharashtra.
//!
//! Provenance: `derived`, by hand from the rule 7 Tables read in these public texts (read on
//! 2026-12-20):
//! * Gujarat GST Rules "Amended as on the 1st January, 2022" (gstcouncil.gov.in): rule 7 Table
//!   substituted by notification GHN-58 dated 29 June 2020, No. 50/2020 (no effective date in the
//!   copy): sl.1 "half per cent. of turnover in the State or Union teritory" (manufacturer), sl.2
//!   "two and a half per cent." of it (Schedule II para 6(b)), sl.3 "half per cent. of turnover of
//!   taxable supplies of goods and services in the State or Union teritory", sl.4 (s.10(2A))
//!   "three per cent. of the turnover of supplies of goods and services in the State or Union
//!   teritory".
//! * "Updated TGST Rules, 2017" of Telangana (tgct.gov.in): the same Table, substituted by
//!   G.O.Ms No. 113 dated 21.10.2020 (Notification 50/2020-CT), "w.e.f. 01.04.2020".
//! * Notification 5/2017-Union Territory Tax para 2 (30 June 2017): the CGST Rules on composition
//!   levy apply "mutatis mutandis" to the Andaman and Nicobar Islands; UTGST Act s.21 applies the
//!   CGST Act's composition provisions to Union territory tax. Rule 7 of the CGST Rules is then
//!   its Table, from 1 April 2020 (Notification 50/2020-CT).
//! * Maharashtra, unchanged: rule 7 sl.4 is three per cent of the turnover of taxable supplies.
//!
//! The turnover used: 1,20,000.00 in the State (12,000,000 paise), of which 1,00,000.00 taxable.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Date, Outcome, Paise, StateCode};
use ledgerly_gst::composition::{
    CompositionCategory, CompositionTurnover, cmp08_state_tax_payable,
};
use time::macros::date;

const MAHARASHTRA: u8 = 27;
const GUJARAT: u8 = 24;
const KARNATAKA: u8 = 29;
const TELANGANA: u8 = 36;
const ANDAMAN_NICOBAR: u8 = 35;

/// The fourth quarter of FY 2025-26.
const QUARTER: Date = date!(2026 - 01 - 01);

fn turnover() -> CompositionTurnover {
    CompositionTurnover {
        in_state: Paise::new(12_000_000),
        taxable_in_state: Paise::new(10_000_000),
    }
}

fn tax_on(
    code: u8,
    category: CompositionCategory,
    t: CompositionTurnover,
    quarter: Date,
) -> Outcome<Paise> {
    let state = StateCode::new(code).unwrap();
    cmp08_state_tax_payable(state, category, t, quarter).unwrap()
}

fn tax(code: u8, category: CompositionCategory, quarter: Date) -> Outcome<Paise> {
    tax_on(code, category, turnover(), quarter)
}

fn reason(o: &Outcome<Paise>) -> String {
    match o {
        Outcome::Value(v) => panic!("a value, not a refusal: {v:?}"),
        Outcome::Unsupported(u) => format!("{}: {}", u.what, u.reason),
    }
}

#[test]
fn a_trader_manufacturer_and_restaurant_in_gujarat_pay_rule_7_rates() {
    // provenance: derived - Gujarat rule 7 sl.3: 0.5% of the taxable 1,00,000.00 = 500.00; sl.1:
    // 0.5% of 1,20,000.00 = 600.00; sl.2: 2.5% of 1,20,000.00 = 3,000.00.
    let cases = [
        (CompositionCategory::OtherSupplier, 50_000),
        (CompositionCategory::Manufacturer, 60_000),
        (CompositionCategory::ScheduleIIRestaurant, 300_000),
    ];
    for (category, paise) in cases {
        assert_eq!(
            tax(GUJARAT, category, QUARTER),
            Outcome::Value(Paise::new(paise))
        );
    }
}

#[test]
fn a_trader_manufacturer_and_restaurant_in_telangana_pay_rule_7_rates() {
    // provenance: derived - Telangana rule 7 sl.3 on 1,00,000.00 taxable = 500.00; sl.1 on
    // 1,20,000.00 = 600.00; sl.2 on 1,20,000.00 = 3,000.00.
    let cases = [
        (CompositionCategory::OtherSupplier, 50_000),
        (CompositionCategory::Manufacturer, 60_000),
        (CompositionCategory::ScheduleIIRestaurant, 300_000),
    ];
    for (category, paise) in cases {
        assert_eq!(
            tax(TELANGANA, category, QUARTER),
            Outcome::Value(Paise::new(paise))
        );
    }
}

#[test]
fn a_trader_manufacturer_and_restaurant_in_the_andaman_and_nicobar_islands_pay_rule_7_rates() {
    // provenance: derived - the CGST Rules' rule 7 applies to the Union territory: sl.3 on
    // 1,00,000.00 taxable = 500.00; sl.1 on 1,20,000.00 = 600.00; sl.2 = 3,000.00.
    let cases = [
        (CompositionCategory::OtherSupplier, 50_000),
        (CompositionCategory::Manufacturer, 60_000),
        (CompositionCategory::ScheduleIIRestaurant, 300_000),
    ];
    for (category, paise) in cases {
        assert_eq!(
            tax(ANDAMAN_NICOBAR, category, QUARTER),
            Outcome::Value(Paise::new(paise))
        );
    }
}

#[test]
fn section_10_2a_is_three_per_cent_of_all_supplies_outside_maharashtra() {
    // provenance: derived - sl.4: 3% of the turnover of supplies 1,20,000.00 = 3,600.00 in
    // Gujarat, Telangana and the Union territory; Maharashtra's sl.4 reads "taxable supplies":
    // 3% of 1,00,000.00 = 3,000.00.
    for code in [GUJARAT, TELANGANA, ANDAMAN_NICOBAR] {
        assert_eq!(
            tax(code, CompositionCategory::Section10_2A, QUARTER),
            Outcome::Value(Paise::new(360_000))
        );
    }
    assert_eq!(
        tax(MAHARASHTRA, CompositionCategory::Section10_2A, QUARTER),
        Outcome::Value(Paise::new(300_000))
    );
}

#[test]
fn a_tax_that_is_not_a_whole_rupee_is_rounded_off() {
    // provenance: derived - s.170: 0.5% of 1,00,150.00 = 500.75, fifty paise or more, so 501.00;
    // 0.5% of 1,00,099.00 = 500.495, under fifty paise, so 500.00.
    for (paise, tax_paise) in [(10_015_000, 50_100), (10_009_900, 50_000)] {
        let t = CompositionTurnover {
            in_state: Paise::new(paise),
            taxable_in_state: Paise::new(paise),
        };
        let o = tax_on(TELANGANA, CompositionCategory::Manufacturer, t, QUARTER);
        assert_eq!(o, Outcome::Value(Paise::new(tax_paise)));
    }
}

#[test]
fn a_state_not_read_is_refused_by_name() {
    // provenance: derived - the Karnataka GST Rules' rule 7 in force was not read.
    let text = reason(&tax(KARNATAKA, CompositionCategory::Manufacturer, QUARTER));
    assert!(text.contains("Karnataka"), "{text}");
    assert!(text.contains("not in the program yet"), "{text}");
}

#[test]
fn gujarat_before_its_table_of_june_2020_is_refused() {
    // provenance: derived - the Gujarat Table was substituted by a notification dated 29 June
    // 2020 and the copy read gives no earlier effective date: the quarter from 1 April 2020 is
    // refused and the quarter from 1 July 2020 is worked out (0.5% of 1,20,000.00 = 600.00).
    let before = tax(
        GUJARAT,
        CompositionCategory::Manufacturer,
        date!(2020 - 04 - 01),
    );
    assert!(reason(&before).contains("Gujarat"));
    let after = tax(
        GUJARAT,
        CompositionCategory::Manufacturer,
        date!(2020 - 07 - 01),
    );
    assert_eq!(after, Outcome::Value(Paise::new(60_000)));
}

#[test]
fn telangana_and_the_union_territory_change_on_1_april_2020() {
    // provenance: derived - the Table is "w.e.f. 01.04.2020": the quarter from 1 January 2020 is
    // refused; the quarter from 1 April 2020 gives 0.5% of 1,20,000.00 = 600.00.
    for code in [TELANGANA, ANDAMAN_NICOBAR] {
        let before = tax(
            code,
            CompositionCategory::Manufacturer,
            date!(2020 - 01 - 01),
        );
        assert!(reason(&before).contains("not in the program yet"));
        let after = tax(
            code,
            CompositionCategory::Manufacturer,
            date!(2020 - 04 - 01),
        );
        assert_eq!(after, Outcome::Value(Paise::new(60_000)));
    }
}
