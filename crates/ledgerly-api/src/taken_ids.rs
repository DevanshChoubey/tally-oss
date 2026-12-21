//! Ids that a deleted ledger or voucher had and that a new one must not take (round s110).
//!
//! Some facts are kept beside the books under the id of what they are about: a supplier's MSME
//! details, a contractor's transporter declaration, a ledger's nature of payment, the document
//! issued for a reverse-charge purchase, an e-way bill. Deleting the ledger or voucher leaves them
//! in the audit log. A new one with the next id above those still in the books took the id of the
//! one deleted last, and its facts with it: a new contractor was paid without tax on another's
//! declaration.
//!
//! * A new ledger never takes the id of a deleted one.
//! * A new voucher takes the next free id, which can be a deleted one's, unless an e-invoice or
//!   e-way bill record, a reverse-charge document or a dismissed duplicate names it. (Sales, and the
//!   credit and debit notes of a GST company, are never deleted, so a filed GSTR-1 names none.)

use ledgerly_core::Outcome;
use ledgerly_model::Books;
use ledgerly_store::Event;
use ledgerly_tally_bridge::mapping::UsedIds;

use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;

/// The start of the settings that hold what was issued for a reverse-charge purchase:
/// `rcm.<kind>.<purchase>`, `rcm.<kind>.<purchase>.<payment>` and the like.
const RCM_DOCUMENTS: &str = "rcm.";

impl Api {
    /// The highest id that what `cmd` creates must stay above besides those in `books`, or
    /// `None` when there is none (see the module docs).
    ///
    /// # Errors
    /// As [`Api::journal`].
    pub(crate) fn taken_id(&self, cmd: &Command, books: &Books) -> Result<Option<u64>, ApiError> {
        if let Command::CreateLedger(l) = cmd
            && l.id.0 == 0
        {
            return Ok(self.trail.highest_deleted_ledger().map(|id| id.0));
        }
        let (Command::PostVoucher(v) | Command::InsertVoucher { voucher: v, .. }) = cmd else {
            return Ok(None);
        };
        if v.id.0 != 0 {
            return Ok(None);
        }
        self.taken_voucher(books)
    }

    /// What an import, which numbers its ledgers and vouchers itself, must stay above besides the
    /// ids in `books`.
    ///
    /// # Errors
    /// As [`Api::journal`].
    pub(crate) fn used_ids(&self, books: &Books) -> Result<UsedIds, ApiError> {
        Ok(UsedIds {
            ledger: self.trail.highest_deleted_ledger().map_or(0, |id| id.0),
            voucher: self.taken_voucher(books)?.unwrap_or(0),
        })
    }

    /// [`Api::used_ids`] for the books as they are now; none when they cannot be read, which the
    /// import then refuses.
    ///
    /// # Errors
    /// As [`Api::journal`], and [`ApiError::Stale`].
    pub(crate) fn used_ids_now(&self) -> Result<UsedIds, ApiError> {
        match self.cached_books()? {
            Outcome::Value(books) => self.used_ids(books),
            Outcome::Unsupported(_) => Ok(UsedIds::default()),
        }
    }

    /// The highest id above those of the vouchers in `books` that a deleted voucher had and
    /// something still names.
    ///
    /// # Errors
    /// As [`Api::journal`].
    pub(crate) fn taken_voucher(&self, books: &Books) -> Result<Option<u64>, ApiError> {
        let last = books.vouchers.keys().next_back().map_or(0, |id| id.0);
        let highest = self.trail.highest_voucher().map_or(0, |id| id.0);
        if highest <= last {
            return Ok(None);
        }
        // Only an id a voucher has had: a year in a key is a number too.
        let had = |id: &u64| *id > last && *id <= highest;
        let journal = self.journal()?;
        let named = journal.iter().flat_map(|r| named_by(&r.event));
        Ok(named.filter(had).max())
    }
}

/// The ids of the vouchers that `event`, a record that is not about a master or a voucher itself,
/// names.
fn named_by(event: &Event) -> Vec<u64> {
    if let Event::EDocRecorded(e) = event {
        vec![e.voucher().0]
    } else if let Event::DuplicateDismissed { first, second } = event {
        vec![first.0, second.0]
    } else if let Event::SettingChanged { key, .. } = event
        && let Some(rest) = key.strip_prefix(RCM_DOCUMENTS)
    {
        rest.split('.')
            .filter_map(|part| part.parse().ok())
            .collect()
    } else {
        Vec::new()
    }
}
