//! Whether an imported debit note was raised on a customer's invoice (round s110).
//!
//! One voucher type holds two documents: a purchase return, and the note a seller raises when an
//! invoice was too low. The help page for the second says to select "the buyer" as the party and
//! "In the Ledger account, select the sales ledger"
//! (<https://help.tallysolutions.com/debit-note-post-sales-price-hike-gst/>, updated 2026-11-18,
//! read 2026-12-21); a purchase return is entered on the purchase ledger. No public page names a
//! tag that states which one a voucher is, so it is read from the ledgers the voucher posts to:
//!
//! - the party is debited and is under Sundry Debtors, a ledger under Sales Accounts is credited
//!   and none under Purchase Accounts is posted to: a customer's note, and the fact is set;
//! - only some of that holds: the fact is not set, and the import says so, naming the voucher;
//! - none of it holds: a purchase return, as before.

use ledgerly_core::{DrCr, GroupId, LedgerId};
use ledgerly_model::{BaseVoucherKind, Masters, ReservedGroup, Voucher};

/// What the ledgers of a voucher say about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoteSide {
    /// Not a debit note, or a debit note with nothing of a sale in it.
    NotCustomer,
    /// A debit note raised on a customer's invoice.
    Customer,
    /// It may be one: the note for the user, saying why it was not taken as one.
    Unsure(String),
}

/// Whether `group` is one of `wanted` or lies under one of them.
pub(crate) fn under(masters: &Masters, group: Option<GroupId>, wanted: &[ReservedGroup]) -> bool {
    let mut at = group;
    // Each step goes one level up; more steps than groups would be a cycle.
    for _ in 0..=masters.groups.len() {
        let Some(g) = at.and_then(|id| masters.groups.get(&id)) else {
            return false;
        };
        if g.reserved.is_some_and(|r| wanted.contains(&r)) {
            return true;
        }
        at = g.parent;
    }
    false
}

/// Reads the ledgers of `v`, a voucher of `base` (see the module docs).
pub(crate) fn judge(masters: &Masters, base: BaseVoucherKind, v: &Voucher) -> NoteSide {
    if base != BaseVoucherKind::DebitNote {
        return NoteSide::NotCustomer;
    }
    let in_group = |ledger: LedgerId, wanted: ReservedGroup| {
        let group = masters.ledgers.get(&ledger).and_then(|l| l.group);
        under(masters, group, &[wanted])
    };
    let Some(party) = v.party else {
        return NoteSide::NotCustomer;
    };
    let customer = in_group(party, ReservedGroup::SundryDebtors);
    let sales = v
        .ledger_lines
        .iter()
        .any(|l| l.amount.side == DrCr::Cr && in_group(l.ledger, ReservedGroup::SalesAccounts));
    let purchases = v
        .ledger_lines
        .iter()
        .any(|l| in_group(l.ledger, ReservedGroup::PurchaseAccounts));
    let party_debited = v
        .ledger_lines
        .iter()
        .any(|l| l.ledger == party && l.amount.side == DrCr::Dr);
    let moves_stock = v.inventory_lines.iter().any(|l| !l.qty.0.is_zero());
    let why = match (customer, sales) {
        (false, false) => return NoteSide::NotCustomer,
        (true, false) => "its party is under Sundry Debtors, but it credits no sales ledger",
        (false, true) => "it credits a sales ledger, but its party is not under Sundry Debtors",
        (true, true) if purchases => "it posts to both a sales and a purchase ledger",
        (true, true) if !party_debited => "it does not debit its party",
        (true, true) if moves_stock => "it moves stock, which a customer's debit note does not",
        (true, true) => return NoteSide::Customer,
    };
    NoteSide::Unsure(format!(
        "it may be a debit note raised on a customer's invoice: {why}. It is imported as a \
         purchase return, which GSTR-1 leaves out; if it was raised on a customer, open it and \
         set \"Raised on a customer\" (Alt+U)"
    ))
}
