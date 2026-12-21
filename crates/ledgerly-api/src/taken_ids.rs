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

use ledgerly_model::Books;
use ledgerly_store::Event;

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
        let last = books.vouchers.keys().next_back().map_or(0, |id| id.0);
        let highest = self.trail.highest_voucher().map_or(0, |id| id.0);
        if v.id.0 != 0 || highest <= last {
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
