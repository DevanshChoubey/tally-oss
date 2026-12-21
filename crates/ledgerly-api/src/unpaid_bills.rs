//! The 180-day rule (CGST Act s.16(2) second proviso, Rule 37) and the s.16(4) limit over the
//! open company file: purchase bills with claimable credit that are not paid in full. What is
//! worked out, and what is not, is in [`ledgerly_gst::unpaid_bills`].

use ledgerly_core::{Date, Gstin, Outcome};
use ledgerly_gst::itc_conditions::ReturnCycle;
use ledgerly_gst::unpaid_bills::{UnpaidBillsWorking, build_unpaid_bills_with_facts};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::bundled_pack;
use crate::gst_filing::GstFiling;

impl Api {
    /// The 180-day working of `gstin` on `today`, with the filing frequency stored in the company
    /// file (none recorded leaves the tax period of a reversal `Unsupported`). Bills paid after
    /// their 180th day are also in [`UnpaidBillsWorking::reavailed`] with the credit Rule 37(2)
    /// gives back for each such payment. The annual returns recorded ([`Api::annual_returns`]) end
    /// the time to take a bill's credit when they came first, and the cancellations recorded for
    /// the GSTIN ([`Api::registration_cancellations`]) give each bill's s.16(6) limit.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when the GSTIN is not the company's, or on a malformed master or
    /// overflow; [`ApiError::UnknownGstFiling`] for a stored frequency this build does not know;
    /// [`ApiError::BadSetting`] for stored cancellations that cannot be read; [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn unpaid_bills(
        &self,
        gstin: &Gstin,
        today: Date,
    ) -> Result<Outcome<UnpaidBillsWorking>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let facts = self.return_facts(gstin)?;
        let working = build_unpaid_bills_with_facts(books, gstin, today, &bundled_pack()?, &facts)?;
        Ok(working.map(|mut w| {
            w.apply_cancellations(&facts);
            w
        }))
    }
}

impl Api {
    /// The filing frequency stored for `gstin` ([`Api::gst_filing_of`]), as the engine's
    /// [`ReturnCycle`]; `None` when none is recorded.
    ///
    /// # Errors
    /// [`ApiError::UnknownGstFiling`] for a stored frequency this build does not know.
    pub(crate) fn return_cycle(&self, gstin: &Gstin) -> Result<Option<ReturnCycle>, ApiError> {
        Ok(self.gst_filing_of(gstin)?.map(|f| match f {
            GstFiling::Monthly => ReturnCycle::Monthly,
            GstFiling::Quarterly => ReturnCycle::Quarterly,
        }))
    }
}
