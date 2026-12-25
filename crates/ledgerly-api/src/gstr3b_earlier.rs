//! What earlier returns recorded as filed do to the GSTR-3B of a period, and the GSTR-1A of a
//! period whose GSTR-1 is recorded (round s111). The rules and sources are in
//! [`ledgerly_gst::gstr3b_amend`] and [`ledgerly_gst::gstr1a_tables`].

use ledgerly_core::{Gstin, Outcome, Period};
use ledgerly_gst::gstr1_amend::{AmendmentRequest, AmendmentTables, amendment_tables};
use ledgerly_gst::gstr1a_tables::gstr1a_tables;
use ledgerly_gst::gstr3b::Gstr3bWorking;
use ledgerly_gst::gstr3b_amend::{EarlierReturns, earlier_returns, outward_value_of_period};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::{Gstr1Return, bundled_pack};
use crate::gstr1_sections::TaxableAgreement;

impl Api {
    /// The amendments and late documents of earlier returns that the GSTR-1 of `gstin` for `period`
    /// carries, as [`Api::gstr3b`] adds them to table 3.1. When that GSTR-1 is itself recorded as
    /// filed they are the ones filed in it, else what the books now differ by. Empty for a company
    /// that records no filed return. The time limit of CGST Act s.37(3) is tested on the first day
    /// after `period`; [`Api::gstr1_amendments`] tests it on the day the return is filed.
    ///
    /// # Errors
    /// As [`Api::gstr1_amendments`].
    pub fn earlier_returns(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<EarlierReturns, ApiError> {
        let mut filed = self.all_gstr1_filed()?;
        filed.retain(|f| f.gstin == *gstin);
        if let Some(own) = filed.iter().find(|f| f.period == period) {
            return Ok(earlier_returns(&own.amendments, &[])?);
        }
        // Nothing is recorded before this period, or a later return already is: its own
        // amendments are not known, and the later ones are compared from there.
        if filed.is_empty() || filed.iter().any(|f| f.period.to() >= period.from()) {
            return Ok(EarlierReturns::default());
        }
        let annual = self.annual_returns_filed(gstin)?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(EarlierReturns::not_compared(u.reason)),
        };
        let ask = AmendmentRequest {
            gstin,
            period,
            // The time limit is tested on the first day after the period, when its return can first be
            // filed; the clock says nothing of the day an old period's return was filed.
            on: period.to(),
            filed: &filed,
            annual: &annual,
        };
        Ok(match amendment_tables(books, &bundled_pack()?, ask)? {
            Outcome::Value(t) => earlier_returns(&t.amendments, &t.issues)?,
            Outcome::Unsupported(u) => EarlierReturns::not_compared(u.reason),
        })
    }

    /// The tables of a GSTR-1A of `gstin` for `period`: what the books now differ by from its
    /// GSTR-1 recorded as filed. `Unsupported` when that is not recorded, or GSTR-3B of the period is
    /// recorded as filed.
    ///
    /// # Errors
    /// As [`Api::gstr1_filed`] and [`Api::gstr1`].
    pub fn gstr1a_tables(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<Outcome<AmendmentTables>, ApiError> {
        let filed = self.gstr1_filed(gstin)?;
        let Some(of) = filed.iter().find(|f| f.period == period) else {
            return Ok(Outcome::unsupported(
                "GSTR-1A",
                "GSTR-1 of the period is not recorded as filed, so there is nothing to compare the books with; record it when it is filed",
            ));
        };
        let facts = self.return_facts(gstin)?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let closed = facts.gstr3b_filed.get(&period.from()).copied();
        Ok(gstr1a_tables(books, &bundled_pack()?, of, closed)?)
    }
}

impl Gstr1Return {
    /// As [`Gstr1Return::taxable_vs_gstr3b`], leaving out of GSTR-3B what `earlier` returns added to
    /// it: this return's own tables hold the documents of its period only.
    ///
    /// # Errors
    /// As [`Gstr1Return::taxable_vs_gstr3b`], and [`ApiError::Gst`] on overflow.
    pub fn taxable_vs_gstr3b_of_period(
        &self,
        working: &Gstr3bWorking,
        earlier: &EarlierReturns,
    ) -> Result<Outcome<TaxableAgreement>, ApiError> {
        let mut own = working.clone();
        own.outward_taxable_value = outward_value_of_period(working, earlier)?;
        Ok(self
            .taxable_vs_gstr3b(&own)
            .map_err(ledgerly_gst::GstError::from)?)
    }
}
