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

use ledgerly_core::{Gstin, Period};
use ledgerly_model::{Company, TypeOver};

/// The PAN in a GSTIN: its characters 3 to 12 (CGST Rules, rule 10 and FORM GST REG-06 number a
/// registration by State code, PAN, entity code and check character).
fn pan_of(gstin: &Gstin) -> Option<&str> {
    gstin.as_str().get(2..12)
}

/// Why `gstin` cannot be on composition over `period`: the company has another registration on the
/// same PAN, in force in the period, that is not on composition on all of its days in it. `None`
/// when every one is, and for a company with one GSTIN.
#[must_use]
pub fn not_all_opted(company: &Company, gstin: &Gstin, period: Period) -> Option<String> {
    let pan = pan_of(gstin);
    let regular = company.registrations.iter().find(|r| {
        if r.gstin == *gstin || pan_of(&r.gstin) != pan || r.effective_from > period.to() {
            return false;
        }
        let from = r.effective_from.max(period.from());
        match Period::new(from, period.to()).map(|days| r.type_over(days)) {
            Ok(TypeOver::Composition) => false,
            Ok(TypeOver::Regular | TypeOver::Changes { .. }) | Err(_) => true,
        }
    })?;
    Some(format!(
        "GSTIN {gstin} is on composition and GSTIN {}, on the same PAN, is not on every day from {} \
         to {}. A registered person may opt for composition only when all registrations on the PAN \
         do (CGST Act s.10(2), proviso; Rule 3(5) and Rule 6(7) of the CGST Rules); correct the \
         type of one of them on the screen GSTINs of the company",
        regular.gstin,
        period.from(),
        period.to()
    ))
}
