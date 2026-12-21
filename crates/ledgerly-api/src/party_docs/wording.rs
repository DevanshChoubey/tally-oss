//! The wording of the letters, which each company can change: the text above the figures and the
//! text under them. The figures, the tables and the signature are not part of it.
//!
//! A wording is kept as JSON in a `SettingChanged` event under `party_docs.wording.<kind>` (the
//! last one is in force, empty for this module's own), so a change is in the edit log and a
//! company file from before this round reads its own wording as not set.
//!
//! `{name}` in a wording stands for a value of the letter ([`PartyDocWording::places`]); one the
//! letter does not have is refused when the wording is stored.

use ledgerly_core::Outcome;
use ledgerly_store::Event;
use serde::{Deserialize, Serialize};

use super::PartyDocKind;
use crate::error::ApiError;
use crate::facade::Api;

/// The most characters each of the two texts holds, so a letter's figures stay near its top.
const MAX_CHARS: usize = 4_000;

/// The two texts of a letter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyDocWording {
    /// Above the figures; empty for none.
    pub before: String,
    /// Under the figures; empty for none.
    pub after: String,
}

impl PartyDocWording {
    /// The wording a company that set none uses.
    #[must_use]
    pub fn standard(kind: PartyDocKind) -> Self {
        let (before, after) = match kind {
            PartyDocKind::Statement => (
                "Dear Sir or Madam,\n\nPlease find below your account in our books from {from} to {to}. Amounts are in rupees.",
                "If any entry does not agree with your books, please write to us with the details.",
            ),
            PartyDocKind::Reminder => (
                "Dear Sir or Madam,\n\nOur books show that the bills listed below were due on or before {as_on} and are not fully paid. Please arrange payment. Amounts are in rupees.",
                "If you have already paid, please send us the date and reference of the payment and the bills it is for. If any bill does not agree with your books, please write to us with the details.",
            ),
            PartyDocKind::Confirmation => (
                "Dear Sir or Madam,\n\nPlease confirm the balance of your account in our books as on {as_on}, shown below.",
                "Please sign and return the reply below. If the balance does not agree with your books, please send us a statement of our account in your books.",
            ),
        };
        Self {
            before: before.to_owned(),
            after: after.to_owned(),
        }
    }

    /// The names a wording of `kind` can use between braces.
    #[must_use]
    pub fn places(kind: PartyDocKind) -> &'static [&'static str] {
        match kind {
            PartyDocKind::Statement => &["party", "company", "from", "to", "balance"],
            PartyDocKind::Reminder => &["party", "company", "as_on", "overdue", "net"],
            PartyDocKind::Confirmation => &["party", "company", "as_on", "balance"],
        }
    }

    /// Why the wording cannot be used for `kind`, if it cannot.
    fn problem(&self, kind: PartyDocKind) -> Option<String> {
        for text in [&self.before, &self.after] {
            if text.chars().count() > MAX_CHARS {
                return Some(format!("a text is longer than {MAX_CHARS} characters"));
            }
            if let Err(why) = fill(text, &|name| {
                Self::places(kind).contains(&name).then(String::new)
            }) {
                let known: Vec<String> = Self::places(kind)
                    .iter()
                    .map(|p| format!("{{{p}}}"))
                    .collect();
                return Some(format!("{why}; this letter has {}", known.join(", ")));
            }
        }
        None
    }
}

/// `text` with each `{name}` replaced by its value. The text is read once, so a brace inside a
/// value (a party's name) stays as it is.
///
/// # Errors
/// What is wrong: a name without a value, or a brace that is not closed.
pub(super) fn fill(text: &str, value: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((plain, after)) = rest.split_once('{') {
        out.push_str(plain);
        let Some((name, tail)) = after.split_once('}') else {
            return Err("a { is not closed with }".to_owned());
        };
        match value(name) {
            Some(v) => out.push_str(&v),
            None => return Err(format!("{{{name}}} is not a value of this letter")),
        }
        rest = tail;
    }
    out.push_str(rest);
    Ok(out)
}

fn key(kind: PartyDocKind) -> String {
    let word = match kind {
        PartyDocKind::Statement => "statement",
        PartyDocKind::Reminder => "reminder",
        PartyDocKind::Confirmation => "confirmation",
    };
    format!("party_docs.wording.{word}")
}

impl Api {
    /// The text stored under `kind`'s key; empty when none is.
    fn stored_wording(&self, kind: PartyDocKind) -> Result<String, ApiError> {
        let key = key(kind);
        let records = self.journal()?;
        let last = records.iter().rev().find_map(|r| {
            if let Event::SettingChanged { key: k, after, .. } = &r.event
                && *k == key
            {
                Some(after.clone())
            } else {
                None
            }
        });
        Ok(last.unwrap_or_default())
    }

    /// The wording `kind` prints with: the company's own, or [`PartyDocWording::standard`].
    ///
    /// # Errors
    /// [`ApiError::BadSetting`] when the stored wording cannot be read or used, and
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn party_doc_wording(&self, kind: PartyDocKind) -> Result<PartyDocWording, ApiError> {
        let stored = self.stored_wording(kind)?;
        if stored.is_empty() {
            return Ok(PartyDocWording::standard(kind));
        }
        serde_json::from_str::<PartyDocWording>(&stored)
            .ok()
            .filter(|w| w.problem(kind).is_none())
            .ok_or_else(|| ApiError::BadSetting {
                key: key(kind),
                value: stored,
            })
    }

    /// Stores the company's own wording of `kind`, or, with `None`, goes back to
    /// [`PartyDocWording::standard`], as an audited setting change.
    ///
    /// `Unsupported` when a text is too long or names a value the letter does not have.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed, and the
    /// security errors of a settings change.
    pub fn set_party_doc_wording(
        &mut self,
        kind: PartyDocKind,
        wording: Option<&PartyDocWording>,
    ) -> Result<Outcome<()>, ApiError> {
        let what = format!("wording of the {}", kind.title().to_lowercase());
        let after = match wording {
            None => String::new(),
            Some(w) => {
                if let Some(why) = w.problem(kind) {
                    return Ok(Outcome::unsupported(what, why));
                }
                match serde_json::to_string(w) {
                    Ok(json) => json,
                    Err(e) => return Ok(Outcome::unsupported(what, e.to_string())),
                }
            }
        };
        let before = self.stored_wording(kind)?;
        if before == after {
            return Ok(Outcome::Value(()));
        }
        let event = Event::SettingChanged {
            key: key(kind),
            before,
            after,
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // provenance: derived: each name is replaced by its value; "{b}" inside the value of `a` is
    // the value's own text and is not read again.
    #[test]
    fn each_name_is_filled_once() {
        let value = |name: &str| match name {
            "a" => Some("x{b}".to_owned()),
            "b" => Some("y".to_owned()),
            _ => None,
        };
        assert_eq!(fill("1 {a} 2 {b}.", &value), Ok("1 x{b} 2 y.".to_owned()));
        assert!(fill("{c}", &value).is_err());
        assert!(fill("{a", &value).is_err());
    }

    // provenance: derived from the rule of this module: the built-in wordings use only names
    // their letter has.
    #[test]
    fn the_standard_wordings_can_be_used() {
        for kind in PartyDocKind::ALL {
            assert_eq!(PartyDocWording::standard(kind).problem(kind), None);
        }
    }
}
