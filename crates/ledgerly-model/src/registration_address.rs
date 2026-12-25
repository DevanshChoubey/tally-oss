//! The address of each GST registration of the company (round s111).
//!
//! A tax invoice shows the "name, address and Goods and Services Tax Identification Number of the
//! supplier" (CGST Rules, rule 46(a)) and a delivery challan those of the consigner (rule
//! 55(1)(ii)), <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>. FORM GST
//! INV-1 asks for the supplier's address, place, State code and PIN code (items 4.4 to 4.8), its
//! trade name being optional (4.2), and FORM GST EWB-01 for the PIN code of the place of dispatch
//! (note 5), <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-B-Forms.pdf>; both read
//! 2026-12-25. Each registration is a distinct person (CGST Act s.25(4)), so the address is that
//! of the registration the document is issued under.

use ledgerly_core::Gstin;
use thiserror::Error;

use crate::company::{Address, Company, GstRegistration};

/// The address of a GSTIN after the company's first is not entered.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error(
    "the address of GSTIN {gstin} is not recorded, and the document must show it; enter it on the \
     screen GSTINs of the company"
)]
pub struct AddressMissing {
    /// The GSTIN.
    pub gstin: Gstin,
}

/// Whether `own` is the company's first registration, whose address is the company's own.
#[must_use]
pub fn is_first_registration(company: &Company, own: &GstRegistration) -> bool {
    company
        .registrations
        .first()
        .is_none_or(|first| first.gstin == own.gstin)
}

/// The address the documents of `own` show: the company's own for its first registration, else the
/// one entered with the GSTIN. The first one's may be blank, which each document refuses in its own
/// words.
///
/// # Errors
/// [`AddressMissing`], naming the GSTIN, when a later one has no address line.
pub fn registration_address<'a>(
    company: &'a Company,
    own: &'a GstRegistration,
) -> Result<&'a Address, AddressMissing> {
    if is_first_registration(company, own) {
        return Ok(&company.address);
    }
    own.address
        .as_ref()
        .filter(|a| a.lines.iter().any(|l| !l.trim().is_empty()))
        .ok_or_else(|| AddressMissing {
            gstin: own.gstin.clone(),
        })
}
