//! The composition option of a person with several registrations (round s111).
//!
//! CGST Act s.10(2), proviso: "where more than one registered persons are having the same Permanent
//! Account Number ..., the registered person shall not be eligible to opt for the scheme under
//! sub-section (1) unless all such registered persons opt to pay tax under that sub-section"; the
//! proviso of s.10(2A) says the same of that sub-section
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-25). Rule 3(5) and
//! Rule 6(7) of the CGST Rules make an intimation or a withdrawal for one place of business that of
//! every other on the same PAN
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-25). So
//! a composition GSTIN beside a regular one on the same PAN is a state of affairs the Act does not
//! allow, and no composition tax is worked out from it.

//!
//! The proviso speaks of "registered persons": a GSTIN whose registration is cancelled (s.29) is none
//! from the day the cancellation takes effect. One revoked under s.30 is taken as never cancelled.
//! The cancellations are the caller's to pass, as the engine reads no settings.

use std::collections::BTreeMap;

use ledgerly_core::{Gstin, Period};
use ledgerly_model::{Company, GstRegistration, RegistrationCancellation, TypeOver};

/// The recorded cancellations of each GSTIN of a company; a GSTIN with none may be left out.
pub type Cancellations = BTreeMap<Gstin, Vec<RegistrationCancellation>>;

/// The PAN in a GSTIN: its characters 3 to 12 (CGST Rules, rule 10 and FORM GST REG-06 number a
/// registration by State code, PAN, entity code and check character).
fn pan_of(gstin: &Gstin) -> Option<&str> {
    gstin.as_str().get(2..12)
}

/// The days of `period` on which `registration` is in force: from its first day until the day before
/// a cancellation in `cancelled` that is not revoked takes effect. `None` when there is no such day.
#[must_use]
pub fn days_in_force(
    registration: &GstRegistration,
    cancelled: &Cancellations,
    period: Period,
) -> Option<Period> {
    let from = registration.effective_from.max(period.from());
    let standing = cancelled
        .get(&registration.gstin)
        .into_iter()
        .flatten()
        .filter(|c| c.revoked_on.is_none())
        .map(|c| c.effective_from)
        .min();
    let to = match standing {
        Some(day) if day <= period.to() => day.previous_day()?,
        Some(_) | None => period.to(),
    };
    if from > to {
        return None;
    }
    Period::new(from, to).ok()
}

/// Why `gstin` cannot be on composition over `period`: the company has another registration on the
/// same PAN, in force in the period ([`days_in_force`]), that is not on composition on all of its
/// days in it. `None` when every one is, and for a company with one GSTIN.
#[must_use]
pub fn not_all_opted(
    company: &Company,
    gstin: &Gstin,
    period: Period,
    cancelled: &Cancellations,
) -> Option<String> {
    let pan = pan_of(gstin);
    let regular = company.registrations.iter().find(|r| {
        if r.gstin == *gstin || pan_of(&r.gstin) != pan {
            return false;
        }
        match days_in_force(r, cancelled, period).map(|days| r.type_over(days)) {
            None | Some(TypeOver::Composition) => false,
            Some(TypeOver::Regular | TypeOver::Changes { .. }) => true,
        }
    })?;
    Some(format!(
        "GSTIN {gstin} is on composition and GSTIN {}, on the same PAN, is not on every day from {} \
         to {}. A registered person may opt for composition only when all registrations on the PAN \
         do (CGST Act s.10(2), proviso; Rule 3(5) and Rule 6(7) of the CGST Rules); correct the \
         type of one of them on the screen GSTINs of the company, or record the cancellation of a \
         registration that is cancelled (`ledgerly cancellation record`)",
        regular.gstin,
        period.from(),
        period.to()
    ))
}
