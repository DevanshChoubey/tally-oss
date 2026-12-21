//! What the company records about the returns of a GSTIN (round s110): the day the annual return
//! of a financial year was furnished, and whether the company pays tax as an e-commerce operator
//! under CGST Act s.9(5). Each is an audited `SettingChanged` event per GSTIN, so a file written
//! before this reads as having recorded nothing. What follows from them is in
//! [`ledgerly_gst::return_facts`].

use std::collections::BTreeMap;

use ledgerly_core::{Date, FinancialYear, Gstin, Outcome};
use ledgerly_gst::GstError;
use ledgerly_gst::return_facts::{ReturnFacts, annual_return_fault};
use ledgerly_store::Event;

use crate::error::ApiError;
use crate::facade::Api;
use crate::recon::same_gstin;

/// The setting that holds the annual returns of `gstin`: the day by the year's first calendar year.
fn annual_key(gstin: &Gstin) -> String {
    format!("gst.annual_returns.{}", gstin.as_str())
}

/// The setting that says whether `gstin` pays tax as an operator under s.9(5).
fn operator_key(gstin: &Gstin) -> String {
    format!("gst.pays_as_operator.{}", gstin.as_str())
}

impl Api {
    /// The day the annual return was furnished, by the calendar year its financial year starts in
    /// (2025 for 2025-26); empty when none is recorded.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] when the stored
    /// text cannot be read.
    pub fn annual_returns(&self, gstin: &Gstin) -> Result<BTreeMap<i32, Date>, ApiError> {
        Ok(self.read_answer(&annual_key(gstin))?.unwrap_or_default())
    }

    /// Records the day the annual return of `year` was furnished for `gstin`, or takes the record
    /// away with `None`, as an audited setting change.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when the GSTIN is not the company's, or for a day the return cannot have
    /// been furnished on (within the year, or after today); [`ApiError::Store`] when the change
    /// cannot be committed; [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn set_annual_return(
        &mut self,
        gstin: &Gstin,
        year: FinancialYear,
        furnished: Option<Date>,
    ) -> Result<Outcome<()>, ApiError> {
        if let Outcome::Unsupported(u) = self.check_own_gstin(gstin)? {
            return Ok(Outcome::Unsupported(u));
        }
        let mut all = self.annual_returns(gstin)?;
        match furnished {
            Some(day) => {
                if let Some(reason) = annual_return_fault(year, day, self.clock_date()) {
                    return Err(ApiError::from(GstError::Invalid {
                        field: "annual return".to_owned(),
                        reason,
                    }));
                }
                all.insert(year.start.year(), day);
            }
            None => {
                all.remove(&year.start.year());
            }
        }
        self.write_answer(&annual_key(gstin), (!all.is_empty()).then_some(&all))?;
        Ok(Outcome::Value(()))
    }

    /// Whether the company said it is an e-commerce operator that pays tax under s.9(5) for
    /// `gstin`; `None` when it never answered.
    ///
    /// # Errors
    /// As [`Api::annual_returns`].
    pub fn pays_as_operator(&self, gstin: &Gstin) -> Result<Option<bool>, ApiError> {
        self.read_answer(&operator_key(gstin))
    }

    /// Records that answer, or takes it away with `None`, as an audited setting change.
    ///
    /// # Errors
    /// As [`Api::set_annual_return`].
    pub fn set_pays_as_operator(
        &mut self,
        gstin: &Gstin,
        pays: Option<bool>,
    ) -> Result<Outcome<()>, ApiError> {
        if let Outcome::Unsupported(u) = self.check_own_gstin(gstin)? {
            return Ok(Outcome::Unsupported(u));
        }
        self.write_answer(&operator_key(gstin), pays.as_ref())?;
        Ok(Outcome::Value(()))
    }

    /// Everything recorded about the returns of `gstin`, with the filing frequency and the days
    /// GSTR-3B was marked filed.
    ///
    /// # Errors
    /// As [`Api::annual_returns`], and [`ApiError::UnknownGstFiling`] for a stored frequency this
    /// build does not know.
    pub(crate) fn return_facts(&self, gstin: &Gstin) -> Result<ReturnFacts, ApiError> {
        let mut gstr3b_filed = BTreeMap::new();
        for record in self.journal()?.iter() {
            if let Event::Gstr3bFiled {
                gstin: g,
                period_start,
                filed_on,
            } = &record.event
                && same_gstin(g, gstin.as_str())
            {
                gstr3b_filed.insert(*period_start, *filed_on);
            }
        }
        Ok(ReturnFacts {
            cycle: self.return_cycle()?,
            annual_returns: self.annual_returns(gstin)?,
            gstr3b_filed,
            pays_as_operator: self.pays_as_operator(gstin)?,
        })
    }

    fn check_own_gstin(&self, gstin: &Gstin) -> Result<Outcome<()>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if books
            .company
            .registrations
            .iter()
            .any(|r| r.gstin == *gstin)
        {
            Ok(Outcome::Value(()))
        } else {
            Err(ApiError::from(GstError::NotFound {
                what: format!("GSTIN {} among the company's", gstin.as_str()),
            }))
        }
    }
}
