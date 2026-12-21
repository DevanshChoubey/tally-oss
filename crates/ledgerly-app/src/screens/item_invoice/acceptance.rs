//! The day the goods or services of a purchase bill were accepted (round s110).
//!
//! MSMED Act, 2006 s.15 counts a micro or small supplier's time from "the day of acceptance",
//! which s.2(b) makes the day of actual delivery, or the day the supplier removed an objection
//! made in writing within fifteen days of it. The books take it to be the invoice date unless the
//! user states another day here, in More details of a purchase.

use ledgerly_core::{Date, FinancialYear};

use super::{InvoiceDraft, InvoiceError, InvoiceKind};
use crate::screens::voucher_entry::parse_entry_date;

impl InvoiceDraft {
    /// Whether the invoice asks for the day of acceptance: a purchase does.
    #[must_use]
    pub fn takes_acceptance(&self) -> bool {
        match self.kind {
            InvoiceKind::Purchase => true,
            InvoiceKind::Sales | InvoiceKind::CreditNote | InvoiceKind::DebitNote => false,
        }
    }

    /// The typed day of acceptance: `None` when nothing is typed or the invoice asks for none.
    ///
    /// # Errors
    /// [`InvoiceError::AcceptanceDate`] when the text is not a date.
    pub fn acceptance_date(&self, fy: FinancialYear) -> Result<Option<Date>, InvoiceError> {
        if !self.takes_acceptance() || self.acceptance_text.trim().is_empty() {
            return Ok(None);
        }
        parse_entry_date(&self.acceptance_text, fy)
            .map(Some)
            .map_err(|e| InvoiceError::AcceptanceDate(e.to_string()))
    }
}
