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
//!   the salary slabs from 1-10-2026. It could not be opened on 2026-12-21
//!   (comtax.wb.gov.in and finance.wb.gov.in reset every connection; not found on India Code),
//!   so later months are refused.
//!
//! Read 2026-12-01:
//! * Karnataka: Commercial Taxes Department's Professional Tax FAQ
//!   (ptax.karnataka.gov.in/ptemployer/FAQ): below Rs 25,000 a month exempt from 01/04/2023;
//!   Feb-2026 is deducted at Rs 300 instead of Rs 200.
//! * Telangana: First Schedule entry 1, "as amended upto date" (tgct.gov.in APPTSchedule.aspx),
//!   the same slabs as the Act below.
//!
//! Read 2026-12-21 on India Code, the documents themselves:
//! * Karnataka: the Act of 1976 as amended up to Act 22 of 2026, with the amending Acts
//!   (<https://indiacode.gov.in/handle/123456789/563827>, file `22_of_2026_(e).pdf`). Act 14 of
//!   2023 s.7, from 1-4-2023, Schedule serial 1: a salary or wage for a month of Rs 25,000 and
//!   above, Rs 200 a month. Act 33 of 2025 s.2, from 1-4-2025: Rs 200 a month "except for the
//!   month of February", Rs 300 "for the month of February". Act 22 of 2026 leaves it unchanged.
//! * Telangana: Act 22 of 1987 (<https://indiacode.gov.in/handle/123456789/598961>), First
//!   Schedule entry 1, "substituted by Act No.12 of 2013": up to Rs 15,000 nil; Rs 15,001 to
//!   Rs 20,000 Rs 150 a month; above Rs 20,000 Rs 200 a month. Its note 1 adapts the Act "in force
//!   in the combined State, as on 02.06.2014", so it is worked from June 2014. The commencement of
//!   Act 12 of 2013 was not read.
//! * Andhra Pradesh: Act 22 of 1987 (<https://indiacode.gov.in/handle/123456789/492886>), First
//!   Schedule entry 1, the same slabs. The copy was entered on 15-2-2021 and dates the entry no
//!   earlier, so it is worked from March 2021.
//! * Nagaland: the 4th Amendment Act, 2012 (Act 5 of 2012, gazetted 9-1-2013;
//!   <https://indiacode.gov.in/handle/123456789/585695>, p.429), Schedule serial 1: less than
//!   Rs 4,000 nil; Rs 4,000 or more Rs 35; Rs 5,000 or more Rs 75; Rs 7,000 or more Rs 110;
//!   Rs 12,000 or more Rs 208, each a month. For Rs 9,000 or more but less than Rs 12,000 it
//!   prints "1870 per mensem", plainly a misprint, so that slab is refused. Worked from February
//!   2013, the first whole month after it was gazetted.
//!
//! Read 2026-12-01:
//! * Assam: the tax department's rate page (<https://tax.assam.gov.in/content/professional_tax.html>),
//!   slabs from 15-10-2014: up to Rs 10,000 nil; to Rs 15,000 Rs 150; to Rs 25,000 Rs 180;
//!   Rs 25,000 and more Rs 208, each a month. The reading recorded does not say which slab holds
//!   exactly Rs 15,000, so that wage is refused. A revision from 1-4-2025 (eCF No. 169350/124) is
//!   reported but was not read, so April 2025 and later are refused.
//!
//! Read 2026-12-21, States that levy none in 2026-27. PRS Legislative Research, from the State's
//! budget documents, gives the State's estimated own tax revenue and its heads, in Rs crore; the
//! heads add up to the whole, which leaves no head for a tax on employment:
//! * Delhi (<https://prsindia.org/budgets/states/delhi-budget-analysis-2026-27>, Table 7): 74,000 =
//!   State GST 43,500 + stamps and registration 11,000 + sales tax 8,500 + excise 7,200 + vehicles
//!   3,800.
//! * Uttar Pradesh (<https://prsindia.org/budgets/states/uttar-pradesh-budget-analysis-2026-27>,
//!   Table 8): 3,34,491 = State GST 1,49,956 + excise 71,278 + sales tax 48,115 + stamps and
//!   registration 43,802 + vehicles 15,808 + electricity 4,715 + land revenue 817.
//!
//! The same table for Haryana, Rajasthan, Uttarakhand, Himachal Pradesh, Goa and Jammu and
//! Kashmir leaves a part of the whole unnamed, so it settles nothing for them.
//!
//! Not built (Unsupported): every other state (`not_built` gives each reason); months before those
//! above; a Gujarat employee for part of a month; a Maharashtra employee whose gender is not
//! recorded as male or female.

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
/// Andhra Pradesh's state code.
pub const ANDHRA_PRADESH: u8 = 37;
/// Nagaland's state code.
pub const NAGALAND: u8 = 13;
/// Assam's state code.
pub const ASSAM: u8 = 18;
/// Delhi's state code.
pub const DELHI: u8 = 7;
/// Uttar Pradesh's state code.
pub const UTTAR_PRADESH: u8 = 9;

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
        ANDHRA_PRADESH => andhra_pradesh(input),
        NAGALAND => nagaland(input),
        ASSAM => assam(input),
        DELHI | UTTAR_PRADESH => none_levied(input, state),
        _ => Outcome::unsupported(what, not_built(state)),
    }
}

/// Why a state's professional tax is not worked.
fn not_built(state: StateCode) -> String {
    let why = match state.get() {
        3 => {
            "Punjab's tax depends on whether the year's taxable income passes the income tax limit, and its rules could not be read"
        }
        10 => {
            "Bihar's tax is set by the year's income, and its schedule and deduction rule could not be read"
        }
        11 => "Sikkim's official schedule could not be read",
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
        _ => {
            return format!(
                "Ledgerly has read neither professional tax slabs for {} nor an official text that says it levies none; if it levies none, take the Professional Tax pay head out of the salary details, else work it by hand",
                state.name()
            );
        }
    };
    format!("{why}; work it by hand")
}

/// Nil in 2026-27, for a State whose budget holds no such tax.
fn none_levied(input: &PtInput, state: StateCode) -> Outcome<PtAmount> {
    if input.from < date!(2026 - 04 - 01) || input.from > date!(2027 - 03 - 31) {
        return Outcome::unsupported(
            "Professional Tax",
            format!(
                "that {} levies no professional tax was read for 2026-27 only; work it by hand",
                state.name()
            ),
        );
    }
    value(0, &format!("none levied in {}", state.name()))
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
    if input.from >= date!(2025 - 04 - 01) && input.from.month() == Month::February {
        value(300, "25,000 and above (February)")
    } else {
        value(200, "25,000 and above")
    }
}

fn telangana(input: &PtInput) -> Outcome<PtAmount> {
    if input.from < date!(2014 - 06 - 01) {
        return Outcome::unsupported(
            "Professional Tax",
            "Telangana's slabs were read as in force from 2-6-2014; months before June 2014 are not worked",
        );
    }
    act_22_of_1987(input.wages)
}

fn andhra_pradesh(input: &PtInput) -> Outcome<PtAmount> {
    if input.from < date!(2021 - 03 - 01) {
        return Outcome::unsupported(
            "Professional Tax",
            "the copy of Andhra Pradesh's Act read is of February 2021; months before March 2021 are not worked",
        );
    }
    act_22_of_1987(input.wages)
}

/// First Schedule entry 1 of Act 22 of 1987, the same in Telangana and Andhra Pradesh.
fn act_22_of_1987(w: Paise) -> Outcome<PtAmount> {
    if w <= rs(15_000) {
        value(0, "up to 15,000")
    } else if w <= rs(20_000) {
        value(150, "15,001 to 20,000")
    } else {
        value(200, "above 20,000")
    }
}

fn nagaland(input: &PtInput) -> Outcome<PtAmount> {
    let what = "Professional Tax";
    if input.from < date!(2013 - 02 - 01) {
        return Outcome::unsupported(
            what,
            "Nagaland's slabs were read as gazetted on 9-1-2013; January 2013 and earlier months are not worked",
        );
    }
    let w = input.wages;
    if w < rs(4_000) {
        value(0, "below 4,000")
    } else if w < rs(5_000) {
        value(35, "4,000 and below 5,000")
    } else if w < rs(7_000) {
        value(75, "5,000 and below 7,000")
    } else if w < rs(9_000) {
        value(110, "7,000 and below 9,000")
    } else if w < rs(12_000) {
        Outcome::unsupported(
            what,
            "Nagaland's Act misprints the tax on wages of 9,000 and below 12,000 (it says 1870 a month); work it by hand",
        )
    } else {
        value(208, "12,000 and above")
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
