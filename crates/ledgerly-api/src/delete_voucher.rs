//! Deleting a voucher of a type that renumbers (round s104).
//!
//! The numbering page: under Renumber Vouchers the remaining vouchers are renumbered to close the
//! gap (deleting 2 from 1, 2, 3 leaves 1, 2); under Retain Original Voucher No. the existing
//! numbers stay and the gap stays (1, 3), and a deleted number stays unused
//! (<https://help.tallysolutions.com/use-voucher-numbering-methods/>, read 2026-12-20).
//!
//! A deletion that closes the gap changes the numbers of the later vouchers. Insertion
//! (round s102) already refuses to change a number that something outside the books holds; a
//! deletion asks the same questions through the same `Holds` ([`Api::deletion_preview`]). When a
//! later voucher is held the preview says so in `held`, and the user is asked to delete the
//! voucher and leave the later numbers as they are, or go back. The vouchers' numbers are never
//! moved behind a held one: the choice is the Retain behaviour for this one deletion.
//!
//! Saved deletions are replayed from their events, which name every voucher they alter, so this
//! check is made only where a new deletion is planned and an old file reads as it always did.
//!
//! The voucher being deleted is not looked at: nothing on the page says an e-invoice or e-way bill
//! record, or a filed month, stops its deletion, so what the books did before is kept (the number
//! of a deleted voucher leaves the sequence either way).

use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::Voucher;
use ledgerly_store::Event;

use crate::command::{Command, CommandResult};
use crate::error::ApiError;
use crate::facade::Api;

/// What a deletion would change, worked out and not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionPreview {
    /// How many other vouchers change number.
    pub moved: usize,
    /// The lowest number that changes, as (old, new).
    pub first: Option<(String, String)>,
    /// The highest number that changes, as (old, new).
    pub last: Option<(String, String)>,
    /// Why the later vouchers cannot change number (the voucher that stops it is named), when
    /// they cannot: nothing changes number then, and the user is asked to delete the voucher and
    /// leave the later numbers as they are, or go back.
    pub held: Option<String>,
}

fn number_text(v: &Voucher) -> String {
    v.number.as_deref().unwrap_or_default().to_owned()
}

/// A refusal's reason up to its first semicolon: what stops the numbers moving, without the
/// advice that follows it.
fn what_holds(reason: &str) -> String {
    reason
        .split_once("; ")
        .map_or(reason, |(first, _)| first)
        .to_owned()
}

impl Api {
    /// What deleting stored voucher `id` would do: how many other vouchers change number, with the
    /// first and last change. When a voucher that would change number cannot (locked, filed,
    /// e-invoiced, named by another voucher, or not written as its type writes numbers), nothing
    /// is said to move and `held` says why. Nothing is written.
    ///
    /// `Unsupported` is for a deletion that is refused whatever happens to the numbers (a matched
    /// voucher, an advance in use, a bill another voucher settles).
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the engine refuses the deletion (for example a sales-side voucher,
    /// which is cancelled instead); [`ApiError::Stale`] or [`ApiError::Store`] when the books
    /// cannot be read.
    pub fn deletion_preview(&self, id: VoucherId) -> Result<Outcome<DeletionPreview>, ApiError> {
        // The deletion that leaves the numbers alone is refused only for reasons that have
        // nothing to do with them, so whatever else refuses the closing one is about numbers.
        let kept = self.plan(Command::DeleteVoucherKeepingNumbers(id))?;
        if let Outcome::Unsupported(u) = kept {
            return Ok(Outcome::Unsupported(u));
        }
        match self.plan(Command::DeleteVoucher(id))? {
            Outcome::Unsupported(u) => Ok(Outcome::Value(DeletionPreview {
                moved: 0,
                first: None,
                last: None,
                held: Some(what_holds(&u.reason)),
            })),
            Outcome::Value(events) => {
                let mut changes: Vec<(String, String)> = Vec::new();
                for event in &events {
                    if let Event::VoucherAltered { before, after } = event {
                        changes.push((number_text(before), number_text(after)));
                    }
                }
                Ok(Outcome::Value(DeletionPreview {
                    moved: changes.len(),
                    first: changes.first().cloned(),
                    last: changes.last().cloned(),
                    held: None,
                }))
            }
        }
    }

    /// Deletes stored voucher `id`. With `keep_numbers` no other voucher changes number and the
    /// deleted number stays unused; without it the later vouchers close the gap when the type
    /// renumbers, and the deletion is refused (the held voucher named) when one of them is held.
    ///
    /// `expected` is what the user was shown ([`Api::deletion_preview`]); when it is given and the
    /// books now give another answer (somebody saved in between), nothing is saved and the outcome
    /// is `Unsupported`, so the user is never given other numbers than the ones asked about.
    ///
    /// # Errors
    /// As [`Api::execute`].
    pub fn delete_voucher(
        &mut self,
        id: VoucherId,
        keep_numbers: bool,
        expected: Option<&DeletionPreview>,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        if let Some(asked) = expected {
            match self.deletion_preview(id)? {
                Outcome::Value(now) if now == *asked => {}
                Outcome::Value(_) => {
                    return Ok(Outcome::unsupported(
                        "deleting a voucher",
                        "the numbers changed since you were asked; delete again to see which \
                         vouchers change now",
                    ));
                }
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        }
        if keep_numbers {
            self.execute(Command::DeleteVoucherKeepingNumbers(id))
        } else {
            self.execute(Command::DeleteVoucher(id))
        }
    }
}
