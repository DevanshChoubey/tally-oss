//! The interest settings of a ledger (round s111). What each is for is in
//! [`ledgerly_model::InterestTerms`]; the interest is worked out by
//! [`ledgerly_engine::interest`] and shown by [`ledgerly_reports::interest`].
//!
//! A ledger's settings are one audited setting, `interest.ledger.<ledger id>`; an empty value
//! clears them.

use std::collections::BTreeMap;

use ledgerly_core::{LedgerId, Outcome};
use ledgerly_engine::EngineError;
use ledgerly_engine::interest::{check_terms, takes_interest};
use ledgerly_model::InterestTerms;

use crate::error::ApiError;
use crate::facade::Api;

/// Prefix of a ledger's interest setting (`interest.ledger.<ledger id>`).
pub const INTEREST_PREFIX: &str = "interest.ledger.";

/// What a refusal of the settings names.
const SETTINGS: &str = "the ledger's interest settings";

/// A ledger that can bear interest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterestLedger {
    /// The ledger.
    pub ledger: LedgerId,
    /// Its name.
    pub name: String,
    /// Its settings, when it has any.
    pub terms: Option<InterestTerms>,
}

impl Api {
    /// The interest settings of every ledger that has any, by ledger.
    ///
    /// # Errors
    /// [`ApiError::BadSetting`] for a stored value this build cannot read; [`ApiError::Store`]
    /// when the journal cannot be read.
    pub fn interest_terms(&self) -> Result<BTreeMap<LedgerId, InterestTerms>, ApiError> {
        let mut out = BTreeMap::new();
        for (ledger, key, value) in self.ledger_settings(INTEREST_PREFIX)? {
            if value.is_empty() {
                continue;
            }
            let terms: InterestTerms =
                serde_json::from_str(&value).map_err(|_| ApiError::BadSetting {
                    key: key.clone(),
                    value: value.clone(),
                })?;
            out.insert(ledger, terms);
        }
        Ok(out)
    }

    /// Every ledger that can bear interest, by name, with the settings of those that have any.
    ///
    /// # Errors
    /// As [`Api::interest_terms`].
    pub fn interest_ledgers(&self) -> Result<Outcome<Vec<InterestLedger>>, ApiError> {
        let mut terms = self.interest_terms()?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut out: Vec<InterestLedger> = books
            .masters
            .ledgers
            .values()
            .filter_map(|ledger| {
                let terms = terms.remove(&ledger.id);
                // Settings of a ledger moved elsewhere since stay listed, to be removed.
                (terms.is_some() || takes_interest(books, ledger)).then(|| InterestLedger {
                    ledger: ledger.id,
                    name: ledger.name.clone(),
                    terms,
                })
            })
            .collect();
        out.sort_by(|a, b| (&a.name, a.ledger).cmp(&(&b.name, b.ledger)));
        Ok(Outcome::Value(out))
    }

    /// Records the interest settings of `ledger`, replacing those it had; `None` clears them.
    /// `Unsupported` when the ledger is missing or cannot have these settings, with the reason.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be committed; [`ApiError::Stale`] when the books
    /// are not loaded.
    pub fn set_interest_terms(
        &mut self,
        ledger: LedgerId,
        terms: Option<&InterestTerms>,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(master) = books.masters.ledgers.get(&ledger) else {
            return Ok(Outcome::unsupported(
                SETTINGS,
                format!("there is no ledger with id {}", ledger.0),
            ));
        };
        let key = format!("{INTEREST_PREFIX}{}", ledger.0);
        let value = match terms {
            None => String::new(),
            Some(terms) => {
                let terms = match check_terms(books, master, terms) {
                    Ok(terms) => terms,
                    Err(EngineError::Invalid { reason, .. }) => {
                        return Ok(Outcome::unsupported(SETTINGS, reason));
                    }
                    Err(e) => return Err(e.into()),
                };
                serde_json::to_string(&terms).map_err(|e| ApiError::BadSetting {
                    key: key.clone(),
                    value: e.to_string(),
                })?
            }
        };
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }
}
