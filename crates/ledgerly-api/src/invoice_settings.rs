//! What the company chooses to print on its invoices (round s110).
//!
//! Each field is kept as a `SettingChanged` event under its own key (`print.terms`), empty for
//! none; the last one is in force. A company that never set one, or was stored before this round,
//! prints nothing for it: Ledgerly writes no terms of its own.

use ledgerly_core::Outcome;
use ledgerly_print::letterhead::{Letterhead, check_printable};
use ledgerly_store::Event;

use crate::error::ApiError;
use crate::facade::Api;

/// The setting key of the terms or declaration.
const TERMS_KEY: &str = "print.terms";

/// The most characters the terms take: about half an A4 page of body text, so the terms cannot
/// push a one-page invoice over many pages. Our limit; no source sets one.
pub const MAX_TERMS_CHARS: usize = 2_000;

/// What the company prints on its invoices. Every field is blank until somebody sets it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InvoiceSettings {
    /// The terms or declaration at the foot of a tax invoice and a proforma invoice, line breaks
    /// kept.
    pub terms: String,
}

/// `text` without spaces at the end of its lines or blank lines around it.
fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

/// Why `s` cannot be stored, or `None`.
fn refusal(s: &InvoiceSettings) -> Option<String> {
    let terms = s.terms.chars().count();
    if terms > MAX_TERMS_CHARS {
        return Some(format!(
            "the terms have {terms} characters; the most that print is {MAX_TERMS_CHARS}"
        ));
    }
    check_printable(&s.terms)
        .err()
        .map(|e| format!("the terms cannot be printed: {e}"))
}

impl Api {
    /// The last value set under `key`, or an empty text.
    fn print_setting(&self, key: &str) -> Result<String, ApiError> {
        let records = self.journal()?;
        Ok(records
            .iter()
            .rev()
            .find_map(|r| {
                if let Event::SettingChanged { key: k, after, .. } = &r.event
                    && k == key
                {
                    Some(after.clone())
                } else {
                    None
                }
            })
            .unwrap_or_default())
    }

    /// What the company prints on its invoices; blank fields where nothing was set.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn invoice_settings(&self) -> Result<InvoiceSettings, ApiError> {
        Ok(InvoiceSettings {
            terms: self.print_setting(TERMS_KEY)?,
        })
    }

    /// Replaces what the company prints on its invoices, as audited setting changes in one
    /// commit: a field left as it was writes nothing.
    ///
    /// `Unsupported`, with the reason and nothing stored, when a text is too long or holds a
    /// character no built-in font has.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed.
    pub fn set_invoice_settings(
        &mut self,
        settings: &InvoiceSettings,
    ) -> Result<Outcome<()>, ApiError> {
        let new = InvoiceSettings {
            terms: tidy(&settings.terms),
        };
        if let Some(reason) = refusal(&new) {
            return Ok(Outcome::unsupported("invoice printing", reason));
        }
        let old = self.invoice_settings()?;
        let events: Vec<Event> = [(TERMS_KEY, old.terms, new.terms)]
            .into_iter()
            .filter(|(_, before, after)| before != after)
            .map(|(key, before, after)| Event::SettingChanged {
                key: key.to_owned(),
                before,
                after,
            })
            .collect();
        let actor = self.actor().clone();
        self.commit_as(&events, &actor)?;
        Ok(Outcome::Value(()))
    }

    /// The company's own printed matter as the renderer takes it.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub(crate) fn letterhead(&self) -> Result<Letterhead, ApiError> {
        let s = self.invoice_settings()?;
        Ok(Letterhead { terms: s.terms })
    }
}
