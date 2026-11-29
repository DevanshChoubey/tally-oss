//! Professional tax on salary, for the states whose slab Ledgerly has a primary source for.
//!
//! Sources, all read 2026-11-30:
//! * Maharashtra: "Rate Schedules under the Professions Tax Act, 1975", Schedule I entry 1, in
//!   force from 1-4-2023 (mahagst.gov.in). Men: up to Rs 7,500 nil; Rs 7,501 to Rs 10,000 Rs 175
//!   a month; above Rs 10,000 Rs 2,500 a year, paid as Rs 200 a month and Rs 300 in February.
//!   Women: up to Rs 25,000 nil; above, as men above Rs 10,000.
//! * Gujarat: "Rate of Profession Tax" entry 1, from 1-4-2022 (commercialtax.gujarat.gov.in
//!   `Rate_of_Profession_Tax.pdf`): up to Rs 12,000 nil; above, Rs 200 a month. Explanation II
//!   reduces the tax for part of a month.
//! * West Bengal: Schedule to the West Bengal State Tax on Professions, Trades, Callings and
//!   Employments Act, w.e.f. 1-4-2014, with Notification 682-L making Rs 8,501 to Rs 10,000 nil
//!   from 1-8-2016 (comtax.wb.gov.in Ptax-Schedule-New_(w.e.f._1-4-2014).pdf): up to Rs 10,000
//!   nil; to Rs 15,000 Rs 110; to Rs 25,000 Rs 130; to Rs 40,000 Rs 150; above Rs 200.
//!
//! Not built (Unsupported): every other state (Karnataka: ctax.kar.nic.in refused the
//! connection, gst.kar.nic.in did not resolve and indiacode.nic.in answered 403; Tamil Nadu and
//! the rest: no primary source reached); a Gujarat employee for part of a month; a Maharashtra
//! employee whose gender is not recorded as male or female.

use ledgerly_core::{Date, Outcome, Paise, StateCode};
use serde::{Deserialize, Serialize};
use time::Month;
use time::macros::date;

use crate::masters::Gender;

/// Maharashtra's state code.
pub const MAHARASHTRA: u8 = 27;
/// Gujarat's state code.
pub const GUJARAT: u8 = 24;
/// West Bengal's state code.
pub const WEST_BENGAL: u8 = 19;

/// One employee's professional tax for one month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PtAmount {
    /// The tax.
    pub tax: Paise,
    /// The slab, in words (for the PT computation report).
    pub slab: String,
}

/// What [`professional_tax`] needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtInput {
    /// The state.
    pub state: Option<StateCode>,
    /// The month's salary or wages.
    pub wages: Paise,
    /// First day of the month.
    pub from: Date,
    /// Whether the employee is employed for the whole month.
    pub whole_month: bool,
    /// Gender.
    pub gender: Option<Gender>,
}

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn value(tax: i64, slab: &str) -> Outcome<PtAmount> {
    Outcome::Value(PtAmount {
        tax: rs(tax),
        slab: slab.to_owned(),
    })
}

/// The month's professional tax.
pub fn professional_tax(input: &PtInput) -> Outcome<PtAmount> {
    let what = "Professional Tax";
    let Some(state) = input.state else {
        return Outcome::unsupported(
            what,
            "set the state whose professional tax applies to the employee",
        );
    };
    match state.get() {
        MAHARASHTRA => maharashtra(input),
        GUJARAT => gujarat(input),
        WEST_BENGAL => west_bengal(input),
        other => Outcome::unsupported(
            what,
            format!(
                "no primary source for the professional tax slabs of state {other:02} was reached; work it by hand"
            ),
        ),
    }
}

fn maharashtra(input: &PtInput) -> Outcome<PtAmount> {
    let what = "Professional Tax";
    let w = input.wages;
    if input.from < date!(2023 - 04 - 01) {
        return Outcome::unsupported(what, "Maharashtra slabs before 1-4-2023 were not read");
    }
    let february = input.from.month() == Month::February;
    let full = |label: &str| {
        if february {
            value(300, &format!("{label} (February)"))
        } else {
            value(200, label)
        }
    };
    match input.gender {
        Some(Gender::Male) => {
            if w <= rs(7_500) {
                value(0, "up to 7,500")
            } else if w <= rs(10_000) {
                value(175, "7,501 to 10,000")
            } else {
                full("above 10,000")
            }
        }
        Some(Gender::Female) => {
            if w <= rs(25_000) {
                value(0, "up to 25,000 (women)")
            } else {
                full("above 25,000 (women)")
            }
        }
        Some(Gender::Other) | None => Outcome::unsupported(
            what,
            "Maharashtra's schedule has slabs for men and for women; record the employee's gender as one of them or work the tax by hand",
        ),
    }
}

fn gujarat(input: &PtInput) -> Outcome<PtAmount> {
    let what = "Professional Tax";
    let w = input.wages;
    if input.from < date!(2022 - 04 - 01) {
        return Outcome::unsupported(what, "Gujarat slabs before 1-4-2022 were not read");
    }
    if !input.whole_month {
        return Outcome::unsupported(
            what,
            "Gujarat reduces the tax for part of a month (Explanation II); work it by hand",
        );
    }
    if w <= rs(12_000) {
        value(0, "up to 12,000")
    } else {
        value(200, "above 12,000")
    }
}

fn west_bengal(input: &PtInput) -> Outcome<PtAmount> {
    let what = "Professional Tax";
    let w = input.wages;
    if input.from < date!(2016 - 08 - 01) {
        return Outcome::unsupported(what, "West Bengal slabs before 1-8-2016 were not read");
    }
    if w <= rs(10_000) {
        value(0, "up to 10,000")
    } else if w <= rs(15_000) {
        value(110, "10,001 to 15,000")
    } else if w <= rs(25_000) {
        value(130, "15,001 to 25,000")
    } else if w <= rs(40_000) {
        value(150, "25,001 to 40,000")
    } else {
        value(200, "above 40,000")
    }
}
