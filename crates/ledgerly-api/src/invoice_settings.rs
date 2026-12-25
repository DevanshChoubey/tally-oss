//! What the company chooses to print on its invoices (round s110).
//!
//! Each field is kept as a `SettingChanged` event under its own key (`print.terms`, `print.bank`,
//! `print.signatory`, `print.logo`), empty for none; the last one is in force. A company that
//! never set one, or was stored before this round, prints nothing for it: Ledgerly writes no words
//! of its own.
//!
//! The bank account is one of the company's bank ledgers, named by its id: the invoice prints what
//! that ledger holds on the day it prints, so an account number is kept in one place only.

use std::path::Path;

use ledgerly_core::{LedgerId, Outcome};
use ledgerly_model::{BankDetails, Books, Voucher};
use ledgerly_print::letterhead::{Letterhead, PayTo, check_printable};
use ledgerly_print::logo::{Logo, MAX_LOGO_BYTES};
use ledgerly_reports::audit::LOGO_KEY;
use ledgerly_store::Event;

use crate::error::ApiError;
use crate::facade::Api;

/// The setting key of the terms or declaration.
const TERMS_KEY: &str = "print.terms";
/// The setting key of the bank ledger whose details print, by its id.
const BANK_KEY: &str = "print.bank";
/// The setting key of the words under the space for a signature.
const SIGNATORY_KEY: &str = "print.signatory";

/// The setting key of the declaration of rule 46(s): `yes`, or empty.
const DECLARATION_KEY: &str = "print.rule46s";
/// What [`DECLARATION_KEY`] holds when the company chose the declaration.
const YES: &str = "yes";

/// The most characters the terms take: about half an A4 page of body text, so the terms cannot
/// push a one-page invoice over many pages. Our limit; no source sets one.
pub const MAX_TERMS_CHARS: usize = 2_000;

/// The most characters the signatory line takes: one line of an A4 page. Our limit.
pub const MAX_SIGNATORY_CHARS: usize = 80;

/// What the company prints on its invoices. Every field is blank until somebody sets it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InvoiceSettings {
    /// The terms or declaration at the foot of a tax invoice and a proforma invoice, line breaks
    /// kept.
    pub terms: String,
    /// The bank ledger whose account a tax invoice and a proforma invoice ask to be paid into.
    pub bank: Option<LedgerId>,
    /// The words under the space for a signature, such as "Authorised signatory" or a name.
    pub signatory: String,
    /// Prints rule 46(s)'s declaration on every tax invoice that is no e-invoice (round s111): the
    /// company says that its aggregate turnover is above the notified amount and that it is not
    /// required to prepare e-invoices, as a bank or an SEZ unit is not. It is not needed for a sale
    /// that e-invoicing does not cover when the company has set the date e-invoicing applies to it
    /// from: that sale carries the declaration by itself.
    pub declaration: bool,
}

/// `text` without spaces at the end of its lines or blank lines around it.
fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

/// Why `text`, the field called `what`, cannot be stored, or `None`.
fn refusal(what: &str, text: &str, most: usize) -> Option<String> {
    let chars = text.chars().count();
    if chars > most {
        return Some(format!(
            "{what} may have at most {most} characters, not {chars}"
        ));
    }
    check_printable(text)
        .err()
        .map(|e| format!("{what} cannot be printed: {e}"))
}

/// The details of a bank ledger someone could pay into: they have an account number and an IFSC.
fn payable(details: Option<&BankDetails>) -> Option<&BankDetails> {
    details.filter(|d| !d.account_number.trim().is_empty() && !d.ifsc.trim().is_empty())
}

/// The bank ledgers whose account can print on an invoice, by name: those with an account number
/// and an IFSC.
#[must_use]
pub fn invoice_banks(books: &Books) -> Vec<(LedgerId, String)> {
    let mut banks: Vec<(LedgerId, String)> = books
        .masters
        .ledgers
        .values()
        .filter(|l| payable(l.bank.as_ref()).is_some())
        .map(|l| (l.id, l.name.clone()))
        .collect();
    banks.sort_by(|a, b| a.1.cmp(&b.1));
    banks
}

/// The account of bank ledger `id` as an invoice prints it, or why it cannot.
fn pay_to(books: &Books, id: LedgerId) -> Result<PayTo, String> {
    let ledger = books.masters.ledgers.get(&id).ok_or_else(|| {
        "the bank account chosen for invoices is not in the books; choose another under Invoice \
         printing"
            .to_owned()
    })?;
    let details = payable(ledger.bank.as_ref()).ok_or_else(|| {
        format!(
            "the bank account chosen for invoices, {}, has no account number and IFSC on its \
             ledger",
            ledger.name
        )
    })?;
    Ok(PayTo {
        bank: details.bank_name.clone(),
        branch: details.branch.clone(),
        account_number: details.account_number.clone(),
        ifsc: details.ifsc.clone(),
    })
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
            bank: self.print_setting(BANK_KEY)?.parse().ok().map(LedgerId),
            signatory: self.print_setting(SIGNATORY_KEY)?,
            declaration: self.print_setting(DECLARATION_KEY)? == YES,
        })
    }

    /// Whether tax invoice `v`, which has no IRN, carries the declaration of rule 46(s) of the CGST
    /// Rules ([`ledgerly_print::pdf::RULE_46S_DECLARATION`]): the company's turnover is above the
    /// notified amount, and the invoice need not be an e-invoice.
    ///
    /// The date e-invoicing applies to the company from says the first. On or after it a sale that
    /// e-invoicing covers must be an e-invoice, so the declaration would be false and is never
    /// printed, whatever was chosen; one it does not cover carries it. With no such date, or before
    /// it, the company's own choice decides.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read, and [`ApiError::BadSetting`].
    pub(crate) fn carries_declaration(&self, books: &Books, v: &Voucher) -> Result<bool, ApiError> {
        if self
            .einvoice_applicable_from()?
            .is_some_and(|from| v.date >= from)
        {
            return Ok(!crate::einvoice_report::in_einvoice_scope(books, v));
        }
        Ok(self.print_setting(DECLARATION_KEY)? == YES)
    }

    /// Replaces what the company prints on its invoices, as audited setting changes in one
    /// commit: a field left as it was writes nothing. The logo is set on its own
    /// ([`Api::set_invoice_logo`]).
    ///
    /// `Unsupported`, with the reason and nothing stored, when a text is too long or holds a
    /// character no built-in font has, or the bank ledger has no account number or IFSC.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed.
    pub fn set_invoice_settings(
        &mut self,
        settings: &InvoiceSettings,
    ) -> Result<Outcome<()>, ApiError> {
        let new = InvoiceSettings {
            terms: tidy(&settings.terms),
            bank: settings.bank,
            signatory: settings
                .signatory
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            declaration: settings.declaration,
        };
        let old = self.invoice_settings()?;
        let mut why = refusal("the terms", &new.terms, MAX_TERMS_CHARS)
            .or_else(|| refusal("the signatory line", &new.signatory, MAX_SIGNATORY_CHARS));
        if let (None, Some(bank)) = (&why, new.bank.filter(|b| Some(*b) != old.bank)) {
            why = match self.cached_books()? {
                Outcome::Value(books) => pay_to(books, bank)
                    .and_then(|p| {
                        [&p.bank, &p.branch, &p.account_number, &p.ifsc]
                            .into_iter()
                            .try_for_each(|t| check_printable(t).map_err(|e| e.to_string()))
                    })
                    .err(),
                Outcome::Unsupported(u) => Some(u.reason),
            };
        }
        if let Some(reason) = why {
            return Ok(Outcome::unsupported("invoice printing", reason));
        }
        let id = |bank: Option<LedgerId>| bank.map_or_else(String::new, |b| b.0.to_string());
        let word = |on: bool| (if on { YES } else { "" }).to_owned();
        self.change_print_settings([
            (
                DECLARATION_KEY,
                word(old.declaration),
                word(new.declaration),
            ),
            (TERMS_KEY, old.terms, new.terms),
            (BANK_KEY, id(old.bank), id(new.bank)),
            (SIGNATORY_KEY, old.signatory, new.signatory),
        ])?;
        Ok(Outcome::Value(()))
    }

    /// Stores the settings that changed, in one commit.
    fn change_print_settings(
        &mut self,
        changes: impl IntoIterator<Item = (&'static str, String, String)>,
    ) -> Result<(), ApiError> {
        let events: Vec<Event> = changes
            .into_iter()
            .filter(|(_, before, after)| before != after)
            .map(|(key, before, after)| Event::SettingChanged {
                key: key.to_owned(),
                before,
                after,
            })
            .collect();
        if events.is_empty() {
            return Ok(());
        }
        let actor = self.actor().clone();
        self.commit_as(&events, &actor)?;
        Ok(())
    }

    /// The company's logo; `None` when none is set. `Unsupported` when the stored one cannot be
    /// read.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn invoice_logo(&self) -> Result<Outcome<Option<Logo>>, ApiError> {
        let stored = self.print_setting(LOGO_KEY)?;
        if stored.is_empty() {
            return Ok(Outcome::Value(None));
        }
        let read = hex::decode(&stored)
            .map_err(|_| "the stored logo cannot be read; choose it again".to_owned())
            .and_then(|png| Logo::from_png(&png).map_err(|e| e.to_string()));
        Ok(match read {
            Ok(logo) => Outcome::Value(Some(logo)),
            Err(reason) => Outcome::unsupported("invoice printing", reason),
        })
    }

    /// Stores `png`, the bytes of a PNG file, as the company's logo, or takes the logo away with
    /// `None`; one audited setting change. The image is kept in the company file.
    ///
    /// `Unsupported`, with the reason and nothing stored, when it is not a PNG image or is larger
    /// than [`MAX_LOGO_BYTES`] or [`ledgerly_print::logo::MAX_LOGO_SIDE`].
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed.
    pub fn set_invoice_logo(&mut self, png: Option<&[u8]>) -> Result<Outcome<()>, ApiError> {
        if let Some(Err(e)) = png.map(Logo::from_png) {
            return Ok(Outcome::unsupported("invoice printing", e.to_string()));
        }
        let before = self.print_setting(LOGO_KEY)?;
        self.change_print_settings([(LOGO_KEY, before, png.map_or_default(hex::encode))])?;
        Ok(Outcome::Value(()))
    }

    /// [`Api::set_invoice_logo`] with the file at `path`. A file too large is refused before it is
    /// read.
    ///
    /// # Errors
    /// As [`Api::set_invoice_logo`].
    pub fn set_invoice_logo_file(&mut self, path: &Path) -> Result<Outcome<()>, ApiError> {
        let refuse = |why: String| Ok(Outcome::unsupported("invoice printing", why));
        let size = match std::fs::metadata(path) {
            Ok(m) => m.len(),
            Err(e) => return refuse(format!("the logo file cannot be read: {e}")),
        };
        if usize::try_from(size).map_or(true, |s| s > MAX_LOGO_BYTES) {
            return refuse(format!(
                "the logo cannot be used: the file has {size} bytes; the most taken is \
                 {MAX_LOGO_BYTES}"
            ));
        }
        match std::fs::read(path) {
            Ok(png) => self.set_invoice_logo(Some(&png)),
            Err(e) => refuse(format!("the logo file cannot be read: {e}")),
        }
    }

    /// The company's own printed matter as the renderer takes it, or why it cannot be printed.
    /// `asks_payment` is off for a document that does not print the bank account, so an account
    /// missing from the books does not stop it.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub(crate) fn letterhead(
        &self,
        books: &Books,
        asks_payment: bool,
    ) -> Result<Result<Letterhead, String>, ApiError> {
        let s = self.invoice_settings()?;
        let logo = match self.invoice_logo()? {
            Outcome::Value(logo) => logo,
            Outcome::Unsupported(u) => return Ok(Err(u.reason)),
        };
        let bank = s.bank.filter(|_| asks_payment);
        Ok(bank
            .map(|id| pay_to(books, id))
            .transpose()
            .map(|pay_to| Letterhead {
                logo,
                pay_to,
                terms: s.terms,
                signatory: s.signatory,
            }))
    }
}
