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
//!   Worked up to September 2026 only: Notification 1607-F.T. of 16-9-2026 is reported to replace
//!   the salary slabs from 1-10-2026. Neither it nor any official page could be opened on
//!   2026-12-21 (search summaries only), so later months are refused.
//!
//! Read 2026-12-01:
//! * Karnataka: Commercial Taxes Department's Professional Tax FAQ
//!   (ptax.karnataka.gov.in/ptemployer/FAQ). FAQ 1: a monthly gross income of less than
//!   Rs 25,000 is exempt with effect from 01/04/2023; FAQ 18: PT applies from Rs 25,000; the
//!   page's notice: Feb-2026 is deducted at Rs 300 per employee instead of Rs 200 (Notification
//!   DPAL 08 SHASANA 2025 of 15-04-2025). No other February's amount is given, and no month of
//!   Rs 200 is dated, so Rs 25,000 and above is worked from December 2026 (when it was read) and
//!   for February 2026.
//! * Telangana: First Schedule entry 1 of the Telangana Tax on Professions, Trades, Callings and
//!   Employments Act, 1987, "as amended upto date" (tgct.gov.in APPTSchedule.aspx): up to
//!   Rs 15,000 nil; Rs 15,001 to Rs 20,000 Rs 150 a month; above Rs 20,000 Rs 200 a month. The
//!   page gives no date from which the entry applies, so months before December 2026 (when it
//!   was read) are refused.
//!
//! * Assam: the tax department's rate page (<https://tax.assam.gov.in/content/professional_tax.html>),
//!   slabs from 15-10-2014: up to Rs 10,000 nil; to Rs 15,000 Rs 150; to Rs 25,000 Rs 180;
//!   Rs 25,000 and more Rs 208, each a month. The reading recorded does not say which slab holds
//!   exactly Rs 15,000, so that wage is refused. A revision from 1-4-2025 (eCF No. 169350/124) is
//!   reported but was not read, so April 2025 and later are refused.
//!
//! Not built (Unsupported): every other state (`not_built` gives each reason); Karnataka at
//! Rs 25,000 and above before December 2026 (except February 2026) or in a later February, and
//! before 1-4-2023; Telangana before December 2026; a Gujarat employee for part of a month; a
//! Maharashtra employee whose gender is not recorded as male or female.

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
/// Karnataka's state code.
pub const KARNATAKA: u8 = 29;
/// Telangana's state code.
pub const TELANGANA: u8 = 36;
/// Assam's state code.
pub const ASSAM: u8 = 18;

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
        KARNATAKA => karnataka(input),
        TELANGANA => telangana(input),
        ASSAM => assam(input),
        other => Outcome::unsupported(what, not_built(other)),
    }
}

/// Why a state's professional tax is not worked.
fn not_built(state: u8) -> String {
    let why = match state {
        3 => {
            "Punjab's tax depends on whether the year's taxable income passes the income tax limit, and its rules could not be read"
        }
        10 => {
            "Bihar's tax is set by the year's income, and its schedule and deduction rule could not be read"
        }
        11 => "Sikkim's official schedule could not be read",
        13 => "Nagaland's official schedule could not be read",
        14 => "Manipur's official schedule could not be read",
        15 => "Mizoram's official schedule could not be read",
        16 => "Tripura's notification of the salary slabs could not be read",
        17 => {
            "only one Meghalaya district council's schedule of 2012 was read, and the employee records only the state"
        }
        20 => {
            "Jharkhand's tax is a yearly amount on the year's salary, and the schedule read does not say how to split it over the months or estimate the salary"
        }
        21 => {
            "Odisha is reported to have repealed its tax from 1-4-2026, but the repeal could not be read; for earlier months its page does not say which month is the last or how to estimate the year's income"
        }
        23 => "Madhya Pradesh's schedule in force could not be read",
        32 | 33 => {
            "the tax is levied half-yearly by each local body, and the employee records only the state"
        }
        34 => "Puducherry's rules could not be read",
        37 => "Andhra Pradesh's official schedule could not be read",
        _ => {
            return format!(
                "the rule pack holds no professional tax slabs for state {state:02} (see PARITY-GAPS for the sources tried); work it by hand"
            );
        }
    };
    format!("{why}; work it by hand")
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
    if input.from >= date!(2026 - 10 - 01) {
        return Outcome::unsupported(
            what,
            "West Bengal is reported to have new salary slabs from 1-10-2026 (Notification 1607-F.T. of 16-9-2026), but the notification could not be read; the old slabs are not used from October 2026; work it by hand",
        );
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

fn karnataka(input: &PtInput) -> Outcome<PtAmount> {
    let what = "Professional Tax";
    if input.from < date!(2023 - 04 - 01) {
        return Outcome::unsupported(what, "Karnataka slabs before 1-4-2023 were not read");
    }
    if input.wages < rs(25_000) {
        return value(0, "below 25,000");
    }
    let february = input.from.month() == Month::February;
    if february && input.from.year() == 2026 {
        return value(300, "25,000 and above (February 2026)");
    }
    if february {
        return Outcome::unsupported(
            what,
            format!(
                "Karnataka's amount for February {} was not read (only February 2026's, Rs 300); work it by hand",
                input.from.year()
            ),
        );
    }
    if input.from < date!(2026 - 12 - 01) {
        return Outcome::unsupported(
            what,
            "Karnataka's FAQ dates no Rs 200 month; months before December 2026, when it was read, are not worked (except February 2026)",
        );
    }
    value(200, "25,000 and above")
}

fn telangana(input: &PtInput) -> Outcome<PtAmount> {
    let what = "Professional Tax";
    if input.from < date!(2026 - 12 - 01) {
        return Outcome::unsupported(
            what,
            "Telangana's schedule gives no date from which its slabs apply; months before December 2026, when it was read, are not worked",
        );
    }
    let w = input.wages;
    if w <= rs(15_000) {
        value(0, "up to 15,000")
    } else if w <= rs(20_000) {
        value(150, "15,001 to 20,000")
    } else {
        value(200, "above 20,000")
    }
}

fn assam(input: &PtInput) -> Outcome<PtAmount> {
    let what = "Professional Tax";
    if input.from < date!(2014 - 11 - 01) {
        return Outcome::unsupported(
            what,
            "Assam's slabs were read from 15-10-2014; October 2014 and earlier months are not worked",
        );
    }
    if input.from >= date!(2025 - 04 - 01) {
        return Outcome::unsupported(
            what,
            "Assam is reported to have revised its slabs from 1-4-2025 (eCF No. 169350/124), but the notification could not be read; work it by hand",
        );
    }
    let w = input.wages;
    if w <= rs(10_000) {
        value(0, "up to 10,000")
    } else if w < rs(15_000) {
        value(150, "above 10,000 and below 15,000")
    } else if w == rs(15_000) {
        Outcome::unsupported(
            what,
            "which of Assam's slabs holds exactly 15,000 was not recorded; work it by hand",
        )
    } else if w < rs(25_000) {
        value(180, "above 15,000 and below 25,000")
    } else {
        value(208, "25,000 and above")
    }
}
