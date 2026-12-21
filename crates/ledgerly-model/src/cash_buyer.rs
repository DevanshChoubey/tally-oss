//! A sale taken in Cash or a bank whose source names a registered buyer (round s110).
//!
//! A sale can have Cash or a bank as its party and the buyer in the voucher's own party details.
//! The books keep the party ledger, and the import keeps the buyer's GSTIN with the voucher's other
//! unmodelled tags ([`crate::voucher_rare::RareFields::extra`]). Such a sale is not one to an
//! unregistered person, so GSTR-1 Tables 5 and 7 and GSTR-3B table 3.2 must not take it; Table 4
//! needs a party ledger with that GSTIN, which nobody has made. The import and the returns say
//! what to do in the same words.
//!
//! The voucher's `PartyGSTIN` is a string of the Voucher object in
//! <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/> (row 139, page of 27
//! November 2023, read 2026-12-21); its tag is the name in capitals, as the other fields of that
//! list are read.

use ledgerly_core::LedgerId;

use crate::{BaseVoucherKind, Masters, ReservedGroup, Voucher};

/// The tag that holds the voucher's own party GSTIN.
pub const PARTY_GSTIN_TAG: &str = "PARTYGSTIN";

/// The text of a kept tag. One with attributes (`TYPE="String"`) is kept as the element itself.
fn text_of(kept: &str) -> &str {
    let kept = kept.trim();
    if !kept.starts_with('<') {
        return kept;
    }
    kept.split_once('>')
        .and_then(|(_, rest)| rest.split_once('<'))
        .map_or("", |(text, _)| text.trim())
}

/// Whether `party` is a cash or bank ledger with no GSTIN of its own.
fn is_money(masters: &Masters, party: LedgerId) -> bool {
    let Some(ledger) = masters.ledgers.get(&party) else {
        return false;
    };
    if ledger.party.as_ref().is_some_and(|p| p.gstin.is_some()) {
        return false;
    }
    let mut next = ledger.group;
    // A chain without a loop is no longer than the number of groups.
    for _ in 0..=masters.groups.len() {
        let Some(group) = next.and_then(|id| masters.groups.get(&id)) else {
            return false;
        };
        if matches!(
            group.reserved,
            Some(ReservedGroup::CashInHand | ReservedGroup::BankAccounts | ReservedGroup::BankOd)
        ) {
            return true;
        }
        next = group.parent;
    }
    false
}

/// What to do about `v`, a sale, a credit note or a debit note raised on a customer, whose party
/// is a cash or bank ledger with no GSTIN and whose kept tags hold the buyer's GSTIN. `None` for
/// any other voucher, and once the party is the buyer's own ledger.
#[must_use]
pub fn registered_buyer_note(
    masters: &Masters,
    base: BaseVoucherKind,
    v: &Voucher,
) -> Option<String> {
    let outward = base == BaseVoucherKind::Sales
        || base == BaseVoucherKind::CreditNote
        || (base == BaseVoucherKind::DebitNote && v.rare.customer_debit_note);
    let party = v.party?;
    let gstin = v
        .rare
        .extra
        .get(PARTY_GSTIN_TAG)
        .map(|t| text_of(t))
        .filter(|t| !t.is_empty())?;
    if !outward || !is_money(masters, party) {
        return None;
    }
    let name = masters.ledgers.get(&party).map(|l| l.name.as_str())?;
    Some(format!(
        "its party is '{name}', but the source gives the buyer's GSTIN {gstin}, so it is not a \
         sale to an unregistered buyer, and GSTR-1 holds it back. Create a ledger for the buyer \
         with this GSTIN and make it the party of the voucher"
    ))
}
