//! What a voucher screen says around a save (round s29, UX review F-08, F-10 and F-23).
//!
//! * [`Api::save_check`]: a draft voucher's running totals (the engine's
//!   [`ledgerly_engine::vouchers::draft_totals`]) and whether saving it now would be taken. The
//!   verdict comes from [`Api::plan`], the same path [`Api::execute`] runs, so a screen that
//!   enables Save on [`SaveVerdict::Saveable`] never offers a save the engine refuses, and never
//!   decides that itself.
//! * [`Api::saved_voucher`]: what the notice after a save shows: the type, the number the engine
//!   gave, the day book's amount ([`ledgerly_reports::registers::voucher_amount`]), and whether
//!   the voucher can now be cancelled or deleted.
//!
//! # Cancel and delete, not undo
//!
//! Tally keeps no undo of a saved voucher. Its documented routes are Cancel (Alt+X), which keeps
//! the voucher number ("the voucher number gets retained",
//! <https://help.tallysolutions.com/tally-prime/accounting-financial-reports/day-book-tally/>, read
//! 2026-12-01), and Delete (Alt+D), both listed on the keyboard shortcut page
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-01). The
//! notice offers those two, as the engine allows them: a sales-side voucher is never deleted
//! (spec section 5, invariant 7), and a voucher whose bill another voucher settles is neither
//! cancelled nor deleted.

use ledgerly_core::{Outcome, Paise, Unsupported, VoucherId};
use ledgerly_engine::vouchers::{DraftTotals, draft_totals};
use ledgerly_model::Voucher;
use ledgerly_store::Event;

use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;

/// Whether a voucher would be taken if it were saved now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveVerdict {
    /// The engine takes it as it stands.
    Saveable,
    /// The engine refuses it, and says why.
    Refused(String),
    /// The engine does not compute it yet.
    Unsupported(Unsupported),
}

/// A draft voucher's running totals and whether it can be saved now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveCheck {
    /// The totals of the lines the draft holds.
    pub totals: DraftTotals,
    /// Whether saving it now would be taken.
    pub verdict: SaveVerdict,
}

/// Whether one action on a saved voucher (cancel or delete) is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoucherAction {
    /// The engine would take it now.
    Allowed,
    /// The engine would refuse it, and says why.
    Refused(String),
}

/// What the notice after a save shows about the voucher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedVoucher {
    /// The voucher.
    pub id: VoucherId,
    /// Its voucher type's name ("Sales", "Payment", ...).
    pub type_name: String,
    /// The number the engine gave it; `None` for a type that numbers nothing.
    pub number: Option<String>,
    /// The party ledger's name, for a voucher that has one.
    pub party: Option<String>,
    /// The day book's amount of it.
    pub amount: Outcome<Paise>,
    /// Cancel (Alt+X): it keeps its number and loses its amounts.
    pub cancel: VoucherAction,
    /// Delete (Alt+D): it leaves the books.
    pub delete: VoucherAction,
}

impl Api {
    /// The totals of `voucher`'s lines and whether posting it (or, for a stored voucher's id,
    /// altering it) would be taken now. Nothing is written.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when a total overflows; [`ApiError::Store`] or [`ApiError::Stale`]
    /// when the books cannot be read. A refusal of the voucher itself is
    /// [`SaveVerdict::Refused`], not an error.
    pub fn save_check(&self, voucher: &Voucher) -> Result<SaveCheck, ApiError> {
        let totals = draft_totals(&voucher.ledger_lines)?;
        let stored = match self.cached_books()? {
            Outcome::Value(books) => books.vouchers.contains_key(&voucher.id),
            Outcome::Unsupported(u) => {
                return Ok(SaveCheck {
                    totals,
                    verdict: SaveVerdict::Unsupported(u),
                });
            }
        };
        let cmd = if stored {
            Command::AlterVoucher(voucher.clone())
        } else {
            Command::PostVoucher(voucher.clone())
        };
        let verdict = match self.verdict(cmd)? {
            Outcome::Value(Ok(())) => SaveVerdict::Saveable,
            Outcome::Value(Err(reason)) => SaveVerdict::Refused(reason),
            Outcome::Unsupported(u) => SaveVerdict::Unsupported(u),
        };
        Ok(SaveCheck { totals, verdict })
    }

    /// What the notice after saving voucher `id` shows: type, number, the day book's amount, and
    /// whether Cancel and Delete are open now.
    ///
    /// # Errors
    /// [`ApiError::Engine`] (not found) when no voucher has this id; [`ApiError::Report`] when the
    /// day book could not total it; [`ApiError::Store`] or [`ApiError::Stale`] when the books
    /// cannot be read.
    pub fn saved_voucher(&self, id: VoucherId) -> Result<Outcome<SavedVoucher>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let voucher = books.vouchers.get(&id).ok_or_else(|| {
            ApiError::Engine(ledgerly_engine::EngineError::NotFound {
                what: format!("voucher {}", id.0),
            })
        })?;
        let type_name = books
            .masters
            .voucher_types
            .get(&voucher.type_id)
            .map_or_else(
                || format!("voucher type {}", voucher.type_id.0),
                |t| t.name.clone(),
            );
        let party = voucher
            .party
            .and_then(|id| books.masters.ledgers.get(&id))
            .map(|ledger| ledger.name.clone());
        let amount = ledgerly_reports::registers::voucher_amount(books, voucher)?;
        let cancel = self.action(Command::CancelVoucher(id))?;
        let delete = self.action(Command::DeleteVoucher(id))?;
        Ok(Outcome::Value(SavedVoucher {
            id,
            type_name,
            number: voucher.number.as_deref().map(str::to_owned),
            party,
            amount,
            cancel,
            delete,
        }))
    }

    /// Whether `cmd` would be taken now, with the engine's or the security check's reason when
    /// it would not. `Err` only for a failure to read the books.
    fn verdict(&self, cmd: Command) -> Result<Outcome<Result<(), String>>, ApiError> {
        let planned = self.plan(cmd);
        let events: Vec<Event> = match planned {
            Ok(Outcome::Value(events)) => events,
            Ok(Outcome::Unsupported(u)) => return Ok(Outcome::Unsupported(u)),
            Err(e) if is_refusal(&e) => return Ok(Outcome::Value(Err(e.to_string()))),
            Err(e) => return Err(e),
        };
        match self
            .may_save()
            .and_then(|()| self.guard_change(&events, self.actor()))
        {
            Ok(()) => {
                let refused = match self.stock_refusal(&events)? {
                    Some(why) => Some(why),
                    None => self.credit_refusal(&events)?,
                };
                Ok(Outcome::Value(refused.map_or(Ok(()), Err)))
            }
            Err(e) if is_refusal(&e) => Ok(Outcome::Value(Err(e.to_string()))),
            Err(e) => Err(e),
        }
    }

    /// [`Api::verdict`] of a cancel or delete, as the notice shows it.
    fn action(&self, cmd: Command) -> Result<VoucherAction, ApiError> {
        Ok(match self.verdict(cmd)? {
            Outcome::Value(Ok(())) => VoucherAction::Allowed,
            Outcome::Value(Err(reason)) => VoucherAction::Refused(reason),
            Outcome::Unsupported(u) => {
                VoucherAction::Refused(format!("not supported yet: {} ({})", u.what, u.reason))
            }
        })
    }
}

/// An error that refuses the command (the engine's rules, a deleted ledger, the user's rights),
/// as opposed to a failure to read or write the company file.
fn is_refusal(e: &ApiError) -> bool {
    matches!(
        e,
        ApiError::Engine(_)
            | ApiError::DeletedLedger { .. }
            | ApiError::AccessDenied(_)
            | ApiError::ReadOnly(_)
            | ApiError::SignInRequired
            | ApiError::Gst(_)
            | ApiError::Tds(_)
            | ApiError::Payroll(_)
    )
}
