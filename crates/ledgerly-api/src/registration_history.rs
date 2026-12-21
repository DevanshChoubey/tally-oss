//! The cancellations of a GSTIN and the orders that revoked them, kept in the company file (s166).
//!
//! Stored as an audited `SettingChanged` event per GSTIN, so a file written before this reads as
//! having none. They extend the time limit of input tax credit under CGST Act s.16(6)
//! ([`ledgerly_gst::revoked_cancellation`]).

use ledgerly_core::{Date, Gstin, Outcome};
use ledgerly_gst::GstError;
use ledgerly_gst::revoked_cancellation::{CreditLimit, credit_limit};
use ledgerly_model::RegistrationCancellation;
use ledgerly_model::registration_history::cancellation_fault;

use crate::error::ApiError;
use crate::facade::Api;

/// The setting that holds the cancellations of `gstin`.
fn key(gstin: &Gstin) -> String {
    format!("gst.cancellations.{}", gstin.as_str())
}

impl Api {
    /// The cancellations recorded for `gstin`, in date order; empty when none are.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] when the stored
    /// list cannot be read.
    pub fn registration_cancellations(
        &self,
        gstin: &Gstin,
    ) -> Result<Vec<RegistrationCancellation>, ApiError> {
        Ok(self.read_answer(&key(gstin))?.unwrap_or_default())
    }

    /// Records `history` as the whole list of cancellations of `gstin`, as an audited setting
    /// change. An empty list clears it. The order of the list does not matter.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when the GSTIN is not the company's or the dates contradict each other;
    /// [`ApiError::Store`] when the change cannot be committed; [`ApiError::Stale`] after a saved
    /// change whose reload failed.
    pub fn set_registration_cancellations(
        &mut self,
        gstin: &Gstin,
        history: &[RegistrationCancellation],
    ) -> Result<Outcome<()>, ApiError> {
        match self.cached_books()? {
            Outcome::Value(books) => {
                if !books
                    .company
                    .registrations
                    .iter()
                    .any(|r| r.gstin == *gstin)
                {
                    return Err(ApiError::from(GstError::NotFound {
                        what: format!("GSTIN {} among the company's", gstin.as_str()),
                    }));
                }
            }
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
        let mut sorted = history.to_vec();
        sorted.sort_by_key(|c| c.ordered_on);
        if let Some(reason) = cancellation_fault(&sorted) {
            return Err(ApiError::from(GstError::Invalid {
                field: "cancellation of registration".to_owned(),
                reason,
            }));
        }
        self.write_answer(&key(gstin), (!sorted.is_empty()).then_some(&sorted))?;
        Ok(Outcome::Value(()))
    }

    /// The time limit of the input tax credit of a document dated `document_date` received by
    /// `gstin` (CGST Act s.16(4) to (6)), with the cancellations recorded for it.
    /// `annual_return` is the day the annual return of the document's financial year was
    /// furnished; `None` takes the day recorded for that year ([`Api::annual_returns`]).
    ///
    /// # Errors
    /// As [`Api::registration_cancellations`].
    pub fn input_credit_limit(
        &self,
        gstin: &Gstin,
        document_date: Date,
        annual_return: Option<Date>,
    ) -> Result<Outcome<CreditLimit>, ApiError> {
        let facts = self.return_facts(gstin)?;
        Ok(credit_limit(
            document_date,
            annual_return.or_else(|| facts.annual_return_for(document_date)),
            &facts.cancellations,
        ))
    }
}
