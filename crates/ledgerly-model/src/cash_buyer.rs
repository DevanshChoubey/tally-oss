//! A sale taken in Cash or a bank whose source names a registered buyer (round s110).
//!
//! A sale can have Cash or a bank as its party and the buyer in the voucher's own party details.
//! The books keep the party ledger, and the import keeps the buyer's GSTIN with the voucher's other
//! unmodelled tags ([`crate::voucher_rare::RareFields::extra`]). Such a sale is not one to an
//! unregistered person, so GSTR-1 Tables 5 and 7 and GSTR-3B table 3.2 must not take it; Table 4
//! needs a party ledger with that GSTIN, which nobody has made. The import and the returns say
//! what to do in the same words.
//!
//! The same tag on a sale to an ordinary customer can disagree with that customer's ledger
//! ([`customer_gstin_note`]). That is a thing to check and never holds the sale back. The ledger's
//! registration on the date of the sale is the one compared; a customer whose change was not
//! recorded on the ledger with its date, a ledger corrected here and a wrong ledger all look
//! alike, so the books cannot say which of the two is right. The import and the return name the
//! voucher, and the figures follow the ledger, as for every other sale.
//!
//! The voucher's `PartyGSTIN` is a string of the Voucher object in
//! <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/> (row 139, page of 27
//! November 2023, read 2026-12-21); its tag is the name in capitals, as the other fields of that
//! list are read.

use ledgerly_core::{Gstin, LedgerId, Uin};

use crate::{BaseVoucherKind, Masters, RegistrationType, ReservedGroup, Voucher};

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
#[must_use]
pub fn is_money(masters: &Masters, party: LedgerId) -> bool {
    let Some(ledger) = masters.ledgers.get(&party) else {
        return false;
    };
    if ledger
        .party
        .as_ref()
        .is_some_and(|p| p.gstins().next().is_some())
    {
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

/// The text of the tag `tag` of the source, when the import kept one on `v` that is not empty.
#[must_use]
pub fn kept_text<'a>(v: &'a Voucher, tag: &str) -> Option<&'a str> {
    v.rare
        .extra
        .get(tag)
        .map(|t| text_of(t))
        .filter(|t| !t.is_empty())
}

/// The party GSTIN the source gave on the voucher itself, when the import kept one.
fn kept_gstin(v: &Voucher) -> Option<&str> {
    kept_text(v, PARTY_GSTIN_TAG)
}

/// Whether `v`, of `base`, is a document to a customer.
fn is_outward(base: BaseVoucherKind, v: &Voucher) -> bool {
    base == BaseVoucherKind::Sales
        || base == BaseVoucherKind::CreditNote
        || (base == BaseVoucherKind::DebitNote && v.rare.customer_debit_note)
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
    let party = v.party?;
    let gstin = kept_gstin(v)?;
    if !is_outward(base, v) || !is_money(masters, party) {
        return None;
    }
    let name = masters.ledgers.get(&party).map(|l| l.name.as_str())?;
    Some(format!(
        "its party is '{name}', but the source gives the buyer's GSTIN {gstin}, so it is not a \
         sale to an unregistered buyer, and GSTR-1 holds it back. Create a ledger for the buyer \
         with this GSTIN and make it the party of the voucher"
    ))
}

/// What to check about `v`, a sale, a credit note or a debit note raised on a customer, whose kept
/// tags hold a GSTIN or UIN that its customer's ledger does not have: the ledger says the customer
/// is not registered, or has another number. `None` when they agree, when the tag is no GSTIN or
/// UIN, for a sale on Cash or a bank ([`registered_buyer_note`]), and for a ledger with no
/// registration or a registered one with no number, which GSTR-1 holds back by name.
#[must_use]
pub fn customer_gstin_note(
    masters: &Masters,
    base: BaseVoucherKind,
    v: &Voucher,
) -> Option<String> {
    let ledger = masters.ledgers.get(&v.party?)?;
    let details = ledger.party_on(v.date)?;
    let given = kept_gstin(v)?.to_ascii_uppercase();
    if !is_outward(base, v) || (Gstin::parse(&given).is_err() && Uin::parse(&given).is_err()) {
        return None;
    }
    let name = &ledger.name;
    let own = match (&details.gstin, &details.uin) {
        (Some(g), _) => Some(g.as_str()),
        (None, Some(u)) => Some(u.as_str()),
        (None, None) => None,
    };
    if let Some(own) = own {
        return (own != given).then(|| {
            format!(
                "the source gives the buyer's GSTIN {given}, but the ledger '{name}' has {own}, \
                 and GSTR-1 uses the ledger's. If {given} was the customer's own number on \
                 that date, add it to the ledger as a registration change from its day; if the \
                 sale was to another customer, make that one the party of the voucher; if the ledger is right, there \
                 is nothing to do"
            )
        });
    }
    let marked = match details.registration {
        RegistrationType::Unregistered => "an unregistered buyer",
        RegistrationType::Consumer => "a consumer",
        RegistrationType::Overseas => "a buyer outside India",
        RegistrationType::Regular
        | RegistrationType::Composition
        | RegistrationType::Sez
        | RegistrationType::Uin => return None,
    };
    Some(format!(
        "the source gives the buyer's GSTIN {given}, but the ledger '{name}' is marked as \
         {marked}, and GSTR-1 reports the sale so. If the buyer was registered on that date, add \
         a registration change with the GSTIN to the ledger, from the day it was registered; if the ledger is right, there is nothing to do"
    ))
}

/// What to check about `v`, a purchase or a purchase return, whose kept tags hold a GSTIN that its
/// party ledger does not have. The purchase is imported and posted as any other; what the
/// difference spoils is the GSTR-2B reconciliation, which looks a supplier's documents up by the
/// party ledger's GSTIN. `None` when they agree and when the tag is no GSTIN.
///
/// Unlike a sale, a purchase taken in Cash or from a ledger with no registration is told too: its
/// row in GSTR-2B stays unmatched for the same reason.
#[must_use]
pub fn supplier_gstin_note(
    masters: &Masters,
    base: BaseVoucherKind,
    v: &Voucher,
) -> Option<String> {
    let inward = base == BaseVoucherKind::Purchase
        || (base == BaseVoucherKind::DebitNote && !v.rare.customer_debit_note);
    if !inward {
        return None;
    }
    let ledger = masters.ledgers.get(&v.party?)?;
    let given = kept_gstin(v)?.to_ascii_uppercase();
    if Gstin::parse(&given).is_err() {
        return None;
    }
    // The registration the reconciliation reads: the one of the day of the supplier's document.
    let party = masters.party_of_supply(v);
    let own = party.as_ref().and_then(|p| p.gstin.as_ref());
    if own.is_some_and(|g| g.as_str() == given) {
        return None;
    }
    let has = own.map_or_else(|| "no GSTIN".to_owned(), |g| g.as_str().to_owned());
    Some(format!(
        "the source gives the supplier's GSTIN {given}, but its party ledger '{}' has {has}, and \
         the GSTR-2B reconciliation looks for the document under the ledger's, so the supplier's \
         row can stay unmatched. If {given} was the supplier's own number on that date, set it on \
         the ledger, or add it as a registration change from its day; if the purchase was from \
         another supplier, make that one the party of the voucher; if the ledger is right, there \
         is nothing to do",
        ledger.name
    ))
}

/// Everything the kept GSTIN of `v` says that its party does not: [`registered_buyer_note`], which
/// holds the sale back, or else [`customer_gstin_note`] or [`supplier_gstin_note`], which are only
/// to be checked.
#[must_use]
pub fn kept_gstin_note(masters: &Masters, base: BaseVoucherKind, v: &Voucher) -> Option<String> {
    registered_buyer_note(masters, base, v)
        .or_else(|| customer_gstin_note(masters, base, v))
        .or_else(|| supplier_gstin_note(masters, base, v))
}
