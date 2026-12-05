//! The cheque ranges of the company's bank accounts (round s25), read by the Cheque Register.
//!
//! A range is From Number, To Number and the Name of Cheque Book, as the cheque book set-up takes
//! it (`help.tallysolutions.com/cheque-payments-set-up/`, read
//! 2026-11-29). All ranges are kept as one JSON list in a `SettingChanged` event under
//! [`CHEQUE_RANGES_KEY`]; the last one is in force, and each change records the list before and
//! after it.

use ledgerly_core::{LedgerId, Outcome};
use ledgerly_model::{Books, ReservedGroup};
use ledgerly_reports::cheque_register::ChequeRange;
use ledgerly_store::{AuditRecord, Event};

use crate::error::ApiError;
use crate::facade::Api;

/// The setting key of the cheque ranges.
pub(crate) const CHEQUE_RANGES_KEY: &str = "cheque.ranges";

/// The ranges the last `SettingChanged` under [`CHEQUE_RANGES_KEY`] holds; none when there is no
/// such event.
///
/// # Errors
/// [`ApiError::BadSetting`] when the stored list cannot be read.
pub(crate) fn ranges_in(records: &[AuditRecord]) -> Result<Vec<ChequeRange>, ApiError> {
    let last = records.iter().rev().find_map(|r| {
        if let Event::SettingChanged { key, after, .. } = &r.event
            && key == CHEQUE_RANGES_KEY
        {
            Some(after.clone())
        } else {
            None
        }
    });
    match last {
        None => Ok(Vec::new()),
        Some(text) if text.is_empty() => Ok(Vec::new()),
        Some(text) => serde_json::from_str(&text).map_err(|_| ApiError::BadSetting {
            key: CHEQUE_RANGES_KEY.to_owned(),
            value: text,
        }),
    }
}

/// Why `ledger` cannot hold cheques, in words that name it (never its internal number).
pub(crate) fn not_a_bank(books: &Books, ledger: LedgerId) -> String {
    books.masters.ledgers.get(&ledger).map_or_else(
        || "the ledger is not in the books".to_owned(),
        |l| format!("{} is not a bank account", l.name),
    )
}

/// `true` when `ledger` is under Bank Accounts or Bank OD (at any depth).
fn is_bank(books: &Books, ledger: LedgerId) -> bool {
    let mut next = books.masters.ledgers.get(&ledger).and_then(|l| l.group);
    for _ in 0..=books.masters.groups.len() {
        let Some(group) = next.and_then(|g| books.masters.groups.get(&g)) else {
            return false;
        };
        match group.reserved {
            Some(ReservedGroup::BankAccounts | ReservedGroup::BankOd) => return true,
            Some(_) | None => next = group.parent,
        }
    }
    false
}

impl Api {
    /// The cheque ranges of every bank account, in the order they were added.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] when the stored
    /// list cannot be read.
    pub fn cheque_ranges(&self) -> Result<Vec<ChequeRange>, ApiError> {
        ranges_in(&self.journal()?)
    }

    /// Adds a cheque range, as an audited setting change.
    ///
    /// `Unsupported` when the ledger is not a bank account, or the range shares a leaf with a
    /// range already set for the same bank account.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed;
    /// [`ApiError::BadSetting`] when the stored list cannot be read.
    pub fn add_cheque_range(&mut self, range: ChequeRange) -> Result<Outcome<()>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let name = books
            .masters
            .ledgers
            .get(&range.bank)
            .map(|l| l.name.clone());
        let Some(name) = name.filter(|_| is_bank(&books, range.bank)) else {
            return Ok(Outcome::unsupported(
                "cheque range",
                not_a_bank(&books, range.bank),
            ));
        };
        let mut ranges = self.cheque_ranges()?;
        if let Some(clash) = ranges
            .iter()
            .find(|r| r.bank == range.bank && r.from <= range.to && range.from <= r.to)
        {
            return Ok(Outcome::unsupported(
                "cheque range",
                format!(
                    "{} to {} shares leaves with the range {} to {} already set for {name}",
                    range.from, range.to, clash.from, clash.to
                ),
            ));
        }
        ranges.push(range);
        self.store_ranges(&ranges)
    }

    /// Removes the cheque range of `bank` that starts at `from`, as an audited setting change.
    ///
    /// `Unsupported` when no such range is set.
    ///
    /// # Errors
    /// As [`Api::add_cheque_range`].
    pub fn remove_cheque_range(
        &mut self,
        bank: LedgerId,
        from: u64,
    ) -> Result<Outcome<()>, ApiError> {
        let mut ranges = self.cheque_ranges()?;
        let before = ranges.len();
        ranges.retain(|r| !(r.bank == bank && r.from == from));
        if ranges.len() == before {
            return Ok(Outcome::unsupported(
                "cheque range",
                format!(
                    "no cheque range starting at {from} is set for ledger {}",
                    bank.0
                ),
            ));
        }
        self.store_ranges(&ranges)
    }

    fn store_ranges(&mut self, ranges: &[ChequeRange]) -> Result<Outcome<()>, ApiError> {
        let records = self.journal()?;
        let before = records
            .iter()
            .rev()
            .find_map(|r| {
                if let Event::SettingChanged { key, after, .. } = &r.event
                    && key == CHEQUE_RANGES_KEY
                {
                    Some(after.clone())
                } else {
                    None
                }
            })
            .unwrap_or_default();
        let after = serde_json::to_string(ranges).map_err(|e| ApiError::BadSetting {
            key: CHEQUE_RANGES_KEY.to_owned(),
            value: e.to_string(),
        })?;
        let event = Event::SettingChanged {
            key: CHEQUE_RANGES_KEY.to_owned(),
            before,
            after,
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }
}
