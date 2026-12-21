//! Which documents e-invoicing covers, by date (round s23).
//!
//! Notification 13/2020-Central Tax, first paragraph as amended by 61/2020-Central Tax, has
//! e-invoicing apply "in respect of supply of goods or services or both to a registered person or
//! for exports". Notification 04/2026-Central Tax of 26 October 2026 (G.S.R. 918(E), Gazette of
//! India CG-DL-E-27102026-277451, F. No. CBIC-20001/1/2026-GST; read 2026-11-27 at
//! <https://www.staffnews.in/wp-content/uploads/2026/10/277451.pdf>) substitutes that paragraph
//! from 1 January 2027 so it applies in respect of (i) supply to a registered person, (ii) supply
//! for exports, (iii) supply received from an unregistered person where tax is payable on reverse
//! charge by the recipient, and (iv) import of services. Checked again on 2026-12-21 against the
//! copy on the GST portal's own site,
//! <https://tutorial.gst.gov.in/einvoice/files/Notification_No._04_2026.pdf>.
//!
//! Whether the company itself must issue e-invoices (its aggregate turnover, and the classes of
//! person the notification exempts) is not decided here: the company records the date it became
//! liable ("e-invoicing applicable from"), as the accounting product asks for it.

use time::{Date, Month};

/// The kind of document, as the notification distinguishes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EInvoiceCase {
    /// A supply to a registered person (including an SEZ unit or developer).
    SupplyToRegistered,
    /// A supply for export.
    Export,
    /// A supply to an unregistered person (business to consumer).
    SupplyToUnregistered,
    /// A supply received from an unregistered person, the recipient paying tax on reverse
    /// charge.
    ReverseChargeFromUnregistered,
    /// An import of services.
    ImportOfServices,
}

/// The day Notification 04/2026-Central Tax comes into force.
pub const NOTIFICATION_04_2026_FROM: Date = match Date::from_calendar_date(2027, Month::January, 1)
{
    Ok(d) => d,
    Err(_) => Date::MIN,
};

/// Whether a document of kind `case` dated `date` is one e-invoicing covers; `Err` says why not.
///
/// # Errors
/// The reason, naming the notification, when the document is not covered on that date.
pub fn in_scope(case: EInvoiceCase, date: Date) -> Result<(), String> {
    let new_scope = date >= NOTIFICATION_04_2026_FROM;
    match case {
        EInvoiceCase::SupplyToRegistered | EInvoiceCase::Export => Ok(()),
        EInvoiceCase::SupplyToUnregistered => Err(
            "a supply to an unregistered person is not covered by e-invoicing (Notification \
             13/2020-Central Tax as amended)"
                .to_owned(),
        ),
        EInvoiceCase::ReverseChargeFromUnregistered | EInvoiceCase::ImportOfServices
            if new_scope =>
        {
            Ok(())
        }
        EInvoiceCase::ReverseChargeFromUnregistered | EInvoiceCase::ImportOfServices => {
            Err(format!(
                "e-invoicing covers this only from {NOTIFICATION_04_2026_FROM} (Notification \
                 04/2026-Central Tax)"
            ))
        }
    }
}
