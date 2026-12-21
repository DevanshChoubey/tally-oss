//! The time the MSMED Act, 2006 gives a buyer to pay a micro or small supplier.
//!
//! # Sources
//!
//! The official copies (indiacode.nic.in, incometaxindia.gov.in, egazette.gov.in, msme.gov.in)
//! could not be opened, so the MSMED Act is read from a reproduction: ICAI, exposure draft of the
//! Guidance Note on Tax Audit under section 44AB (Revised 2025), paragraphs 42.1 to 42.31, which
//! sets out ss.2(b), 2(e), 2(n), 15, 16, 23 and 24
//! (<https://resource.cdn.icai.org/93172dtc-aps5776-exposure-draft.pdf>, read 2026-12-21).
//!
//! * s.15: the buyer pays "on or before the date agreed upon between him and the supplier in
//!   writing or, where there is no agreement in this behalf, before the appointed day", and the
//!   agreed period shall not "exceed forty-five days from the day of acceptance or the day of
//!   deemed acceptance".
//! * s.2(b): the appointed day is "the day following immediately after the expiry of the period of
//!   fifteen days from the day of acceptance or the day of deemed acceptance". Paying before it is
//!   paying by the fifteenth day after the day of acceptance. The day of acceptance is the day of
//!   actual delivery, or the day an objection made in writing within fifteen days of delivery was
//!   removed by the supplier.
//! * s.2(n): a "supplier" is a micro or small enterprise that has filed a memorandum: a medium
//!   enterprise is not one, and neither is one with no registration. A retail or wholesale trader
//!   is registered for priority sector lending only (paragraph 42.9, Ministry of MSME office
//!   memorandum of 1 September 2021).
//!
//! # Not settled
//!
//! The Micro, Small and Medium Enterprises Development (Amendment) Act, 2026 is reported to have
//! come into force in part on 15 October 2026, its sections touching ss.13 to 17 included. Its
//! text could not be opened, and news of it is no authority, so the last day to pay a bill
//! accepted after [`READ_TO`] is refused. When the text has been read, change that one date.

use ledgerly_core::{Date, Outcome};
use ledgerly_model::{EnterpriseClass, MsmeHistory};
use time::Duration;
use time::macros::date;

/// The longest period that can be agreed in writing, in days from acceptance (s.15 proviso).
pub const AGREED_CAP_DAYS: u32 = 45;

/// The days from acceptance after which the appointed day comes (s.2(b)).
pub const NO_AGREEMENT_DAYS: u32 = 15;

/// The last day of acceptance for which the Act was read: the day before the amending Act of 2026
/// is reported to have come into force.
pub const READ_TO: Date = date!(2026 - 10 - 14);

/// What the refusals of this module name.
const WHAT: &str = "the last day to pay under MSMED Act s.15";

/// The last day to pay a bill accepted on `accepted`, with `agreed` days agreed in writing.
#[must_use]
pub fn pay_by(accepted: Date, agreed: Option<u32>) -> Outcome<Date> {
    if accepted > READ_TO {
        return Outcome::unsupported(
            WHAT,
            format!(
                "it was accepted on {accepted}, and the text of the MSMED (Amendment) Act, 2026, \
                 in force from 15 October 2026, has not been read; work out the last day by hand"
            ),
        );
    }
    let days = agreed.map_or(NO_AGREEMENT_DAYS, |n| n.min(AGREED_CAP_DAYS));
    match accepted.checked_add(Duration::days(i64::from(days))) {
        Some(day) => Outcome::Value(day),
        None => Outcome::unsupported(WHAT, "the day is outside the supported calendar"),
    }
}

/// Whether s.15 covers a supplier on a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cover {
    /// A micro or small enterprise with a Udyam number that is not a trader, and the days agreed
    /// in writing.
    Covered(Option<u32>),
    /// Not a "supplier" under s.2(n): medium, not registered, or a trader.
    Not,
    /// A fact it depends on is not recorded; which one.
    Unknown(String),
}

/// Whether s.15 covers the supplier with `history` on `day`.
#[must_use]
pub fn cover(history: &MsmeHistory, day: Date) -> Cover {
    let Some(fact) = history.on(day) else {
        return Cover::Unknown(format!(
            "the supplier's MSME details are not recorded for {day}; add an entry that starts on \
             or before that day"
        ));
    };
    match fact.class {
        EnterpriseClass::Medium | EnterpriseClass::None => return Cover::Not,
        EnterpriseClass::Micro | EnterpriseClass::Small => {}
    }
    match fact.trader {
        Some(true) => Cover::Not,
        None => Cover::Unknown(
            "it is not recorded whether the supplier is a retail or wholesale trader, which \
             section 15 does not cover"
                .to_owned(),
        ),
        Some(false) if fact.udyam.is_none() => Cover::Unknown(
            "the supplier's Udyam number is not recorded, and section 15 covers only a registered \
             micro or small enterprise"
                .to_owned(),
        ),
        Some(false) => Cover::Covered(fact.agreed_days),
    }
}
