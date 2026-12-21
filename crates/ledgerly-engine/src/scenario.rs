//! Which postings a scenario includes. **Card E6** implements this module.
//!
//! Interface (plan card E6, changed by review fix round 2 to return an error and an
//! `Unsupported` outcome, because a silent exclusion is a wrong number; rule A1):
//!
//! ```text
//! pub fn effective_postings<'a>(books: &'a Books, scenario: &Scenario, as_of: Date)
//!     -> Result<Outcome<Vec<&'a Posting>>, EngineError>;
//! ```
//!
//! Spec section 5, invariant 3: optional, memorandum, reversing and future post-dated vouchers
//! never affect base balances; only a named scenario includes them.
//!
//! Rules applied, in order, to each posting of [`Books::postings`]:
//!
//! 1. A posting dated after `as_of` is out (every status, so balances are "as of" a date). Such a
//!    posting is not examined further, so its voucher type is not checked either.
//! 2. A posting whose voucher type is missing from the masters is an error
//!    ([`EngineError::NotFound`]). It is never silently dropped, because it might carry any
//!    amount under any type.
//! 3. A posting whose voucher type is `Memorandum` or `ReversingJournal`:
//!    - under [`Scenario::Actual`], or a named scenario that lists no statuses, it is out
//!      (invariant 3);
//!    - under a named scenario that lists statuses, no rule says how it would be included, so the
//!      whole result is [`Outcome::Unsupported`]. The same rule applies in the reports.
//!    - under a scenario naming voucher types it is in when its type is named, except that a
//!      reversing journal dated before `as_of` is [`Outcome::Unsupported`] (see below).
//! 4. By status: `Regular` is in; `PostDated` is in (it enters the books on its date, and rule 1
//!    already cut later ones); `Cancelled` is out (no amounts); `Optional` is in only when the
//!    scenario is [`Scenario::Including`] and lists [`VoucherStatus::Optional`], or names its
//!    voucher type.
//!
//! Sources for a scenario naming voucher types (round s110), pages read 2026-12-21:
//! - <https://help.tallysolutions.com/docs/te9rel53/Advanced_Features/Advanced_Accounting_Features/Creating_a_Scenario.htm>:
//!   "Set Include Actuals to Yes"; the Include list "picks up the Voucher Types created for this
//!   company. Provisional Vouchers and Regular vouchers that are marked Optional are permitted for
//!   selection"; Exclude takes out types "already included", so a list of the types wanted says
//!   the same.
//! - <https://help.tallysolutions.com/docs/te9rel65/Advanced_Features/Advanced_Accounting_Features/Scenario_Management_in_TallyERP.htm>:
//!   the vouchers used are "Optional Vouchers, Memorandum Vouchers, Reversing Journals", "without
//!   affecting the source data"; and <https://help.tallysolutions.com/scenarios/>: "both actual and
//!   scenario-based transactions are reflected".
//! - <https://help.tallysolutions.com/docs/te9rel66/Voucher_Entry/Optional_Non-Accounting_Vouchers/Reversing_Journals.htm>:
//!   "cannot be included in regular reports. They can only be seen using a scenario"; Applicable
//!   up to: "available for inclusion in a scenario report till this date", which may differ from
//!   the voucher's own. Ledgerly's voucher has no such date, so only a report drawn to the
//!   journal's own date can be given.
//!
//! The result keeps the order of [`Books::postings`] (sorted by `(date, voucher)`).

use ledgerly_core::{Date, Outcome, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Books, Posting, Scenario, VoucherStatus};

use crate::EngineError;

/// Why a scenario naming statuses cannot take a memorandum or reversing journal voucher.
const NO_STATUS_RULE: &str = "a scenario naming statuses does not say whether memorandum and \
     reversing journal vouchers are in it; use the actual scenario, or one naming voucher types";

/// Why a reversing journal cannot be placed on a later date than its own.
const NO_LAST_DATE: &str = "a reversing journal is in a scenario only up to its last applicable \
     date, which Ledgerly does not store, so it can be placed on its own date alone; run the \
     report to that date, or leave the type out of the scenario";

/// Whether a voucher counts under a scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inclusion {
    /// It counts.
    Include,
    /// It does not.
    Exclude,
    /// No rule says; the reason.
    Unsupported(&'static str),
}

/// Whether a voucher of type `type_id` (behaving as `base`), with `status` and dated `date`,
/// counts under `scenario` in figures drawn up to `cut`. The caller has left out every voucher
/// dated after `cut`. The rules are in the module documentation.
#[must_use]
pub fn inclusion(
    (type_id, base): (VoucherTypeId, BaseVoucherKind),
    status: VoucherStatus,
    date: Date,
    scenario: &Scenario,
    cut: Date,
) -> Inclusion {
    let named = |types: &[VoucherTypeId]| types.contains(&type_id);
    let of = |counts: bool| {
        if counts {
            Inclusion::Include
        } else {
            Inclusion::Exclude
        }
    };
    match base {
        BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal => match scenario {
            Scenario::Actual => Inclusion::Exclude,
            Scenario::Including(statuses) if statuses.is_empty() => Inclusion::Exclude,
            Scenario::Including(_) => Inclusion::Unsupported(NO_STATUS_RULE),
            Scenario::WithTypes(types) => {
                if !named(types) || status == VoucherStatus::Cancelled {
                    Inclusion::Exclude
                } else if base == BaseVoucherKind::ReversingJournal && date != cut {
                    Inclusion::Unsupported(NO_LAST_DATE)
                } else {
                    Inclusion::Include
                }
            }
        },
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => match status {
            VoucherStatus::Regular | VoucherStatus::PostDated => Inclusion::Include,
            VoucherStatus::Cancelled => Inclusion::Exclude,
            VoucherStatus::Optional => match scenario {
                Scenario::Actual => Inclusion::Exclude,
                Scenario::Including(statuses) => of(statuses.contains(&VoucherStatus::Optional)),
                Scenario::WithTypes(types) => of(named(types)),
            },
        },
    }
}

/// The postings of `books` that `scenario` includes as of `as_of`, in book order.
///
/// # Errors
///
/// Returns [`EngineError::NotFound`] when a posting dated on or before `as_of` names a voucher
/// type that is not in the masters.
pub fn effective_postings<'a>(
    books: &'a Books,
    scenario: &Scenario,
    as_of: Date,
) -> Result<Outcome<Vec<&'a Posting>>, EngineError> {
    let mut included = Vec::new();
    for posting in &books.postings {
        if posting.date > as_of {
            continue;
        }
        let Some(voucher_type) = books.masters.voucher_types.get(&posting.type_id) else {
            return Err(EngineError::NotFound {
                what: format!("voucher type {}", posting.type_id.0),
            });
        };
        let of_type = (voucher_type.id, voucher_type.base);
        match inclusion(of_type, posting.status, posting.date, scenario, as_of) {
            Inclusion::Include => included.push(posting),
            Inclusion::Exclude => {}
            Inclusion::Unsupported(reason) => {
                return Ok(Outcome::unsupported(
                    format!(
                        "voucher {} of type {:?} in a named scenario",
                        posting.voucher.0, voucher_type.base
                    ),
                    reason,
                ));
            }
        }
    }
    Ok(Outcome::Value(included))
}
