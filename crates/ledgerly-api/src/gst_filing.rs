//! The company's GST return frequency (round S9).
//!
//! Kept in the company file as a `SettingChanged` event under [`GST_FILING_KEY`]; the last such
//! event in sequence order is the frequency in force. `None` means none was ever chosen.
//!
//! A company with several GSTINs chooses it for each (round s110): each registration is a distinct
//! person (CGST Act s.25(4)) and files its own returns. It is kept under the key with the GSTIN
//! after it, and the company's own choice is not taken for any of them. When it is left with one
//! again (a GSTIN added by mistake was removed), the last choice made for that one is in force,
//! under whichever key.

use ledgerly_core::{Gstin, Outcome};
use ledgerly_model::Company;
use ledgerly_store::Event;

use crate::error::ApiError;
use crate::facade::Api;

/// The setting key under which the filing frequency is stored.
pub(crate) const GST_FILING_KEY: &str = "gst.filing";

/// How often the company files its GST returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GstFiling {
    /// A return every month.
    Monthly,
    /// A return every quarter (the quarterly scheme for small taxpayers).
    Quarterly,
}

impl GstFiling {
    /// The word the frequency is stored as in the company file.
    #[must_use]
    pub fn stored(self) -> &'static str {
        match self {
            GstFiling::Monthly => "monthly",
            GstFiling::Quarterly => "quarterly",
        }
    }

    /// The frequency a stored word names, or `None` for a word this build does not know.
    #[must_use]
    pub fn from_stored(word: &str) -> Option<Self> {
        match word {
            "monthly" => Some(GstFiling::Monthly),
            "quarterly" => Some(GstFiling::Quarterly),
            _ => None,
        }
    }

    /// The word the screen shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            GstFiling::Monthly => "Monthly",
            GstFiling::Quarterly => "Quarterly",
        }
    }
}

/// The setting key of the frequency chosen for `gstin` among several.
fn key_of(gstin: &Gstin) -> String {
    format!("{GST_FILING_KEY}.{gstin}")
}

/// The setting keys that hold the frequency of `gstin`.
fn filing_keys(company: &Company, gstin: &Gstin) -> Vec<String> {
    let mut keys = vec![key_of(gstin)];
    if company.registrations.len() < 2 {
        keys.push(GST_FILING_KEY.to_owned());
    }
    keys
}

impl Api {
    /// The filing frequency stored in the company file, or `None` when none was chosen.
    ///
    /// # Errors
    /// - [`ApiError::Store`] when the log cannot be read.
    /// - [`ApiError::UnknownGstFiling`] when the stored word is not one this build knows.
    pub fn gst_filing(&self) -> Result<Option<GstFiling>, ApiError> {
        self.filing_under(&[GST_FILING_KEY.to_owned()])
    }

    /// The filing frequency of the registration `gstin`: the company's own when it holds one
    /// GSTIN, and the one chosen for `gstin` when it holds several.
    ///
    /// # Errors
    /// As [`Api::gst_filing`], and [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn gst_filing_of(&self, gstin: &Gstin) -> Result<Option<GstFiling>, ApiError> {
        match self.cached_books()? {
            Outcome::Value(books) => self.filing_under(&filing_keys(&books.company, gstin)),
            Outcome::Unsupported(_) => self.gst_filing(),
        }
    }

    fn filing_under(&self, wanted: &[String]) -> Result<Option<GstFiling>, ApiError> {
        let records = self.journal()?;
        let last = records.iter().rev().find_map(|record| match &record.event {
            Event::SettingChanged { key, after, .. } if wanted.contains(key) => Some(after),
            Event::SettingChanged { .. }
            | Event::MasterCreated(_)
            | Event::MasterAltered { .. }
            | Event::MasterDeleted(_)
            | Event::VoucherPosted(_)
            | Event::VoucherAltered { .. }
            | Event::VoucherCancelled { .. }
            | Event::VoucherDeleted { .. }
            | Event::PeriodLocked { .. }
            | Event::StatementImported(_)
            | Event::MatchConfirmed(_)
            | Event::MatchRemoved(_)
            | Event::AiProposalRecorded(_)
            | Event::BankStatementStored { .. }
            | Event::Gstr2bImported { .. }
            | Event::ImsActionRecorded { .. }
            | Event::Gstr3bFiled { .. }
            | Event::DuplicateDismissed { .. }
            | Event::AiActivityRecorded(_)
            | Event::EDocRecorded(_) => None,
        });
        match last {
            None => Ok(None),
            Some(word) => {
                GstFiling::from_stored(word)
                    .map(Some)
                    .ok_or_else(|| ApiError::UnknownGstFiling {
                        value: word.clone(),
                    })
            }
        }
    }

    /// Stores `filing` for the company as an audited setting change. Choosing the frequency
    /// already stored writes nothing.
    ///
    /// # Errors
    /// - [`ApiError::Store`] when the log cannot be read or the change cannot be committed.
    /// - [`ApiError::UnknownGstFiling`] when the stored word is not one this build knows.
    pub fn set_gst_filing(&mut self, filing: GstFiling) -> Result<Outcome<()>, ApiError> {
        let key = GST_FILING_KEY.to_owned();
        self.set_filing_under(key.clone(), &[key], filing)
    }

    /// Stores `filing` for the registration `gstin`, where [`Api::gst_filing_of`] reads it.
    ///
    /// # Errors
    /// As [`Api::set_gst_filing`], and [`ApiError::Stale`] after a saved change whose reload
    /// failed.
    pub fn set_gst_filing_of(
        &mut self,
        gstin: &Gstin,
        filing: GstFiling,
    ) -> Result<Outcome<()>, ApiError> {
        let keys = match self.cached_books()? {
            Outcome::Value(books) => filing_keys(&books.company, gstin),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        // One that was chosen for among several keeps its own key, which it is read under if there
        // are several again.
        let own = key_of(gstin);
        let key = if keys.len() == 1 || self.setting(&own)?.is_some() {
            own
        } else {
            GST_FILING_KEY.to_owned()
        };
        self.set_filing_under(key, &keys, filing)
    }

    fn set_filing_under(
        &mut self,
        key: String,
        read_under: &[String],
        filing: GstFiling,
    ) -> Result<Outcome<()>, ApiError> {
        let before = self.filing_under(read_under)?;
        if before == Some(filing) {
            return Ok(Outcome::Value(()));
        }
        let event = Event::SettingChanged {
            key,
            before: before.map_or("", GstFiling::stored).to_owned(),
            after: filing.stored().to_owned(),
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }
}
