//! A cash sale whose source names a registered buyer (round s110).
//!
//! A sale can have Cash or a bank as its party and the buyer in the voucher's own party details.
//! The books keep the party ledger alone, so GSTR-1 takes such a sale as one to an unregistered
//! person (Table 7 or 5), while a sale to a registered buyer belongs in Table 4 under its GSTIN.
//! The voucher's `PartyGSTIN` is listed as a string of the Voucher object in
//! <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/> (row 139, page of 27
//! November 2023, read 2026-12-21); its tag is the name in capitals, as the other fields of that
//! list are read ([`crate::supply`]). The import cannot choose a ledger for the buyer, so it says
//! what to do, naming the voucher.

use ledgerly_core::LedgerId;
use ledgerly_model::{BaseVoucherKind, Masters, ReservedGroup};
use ledgerly_tally_xml::vouchers::RawNode;

use crate::customer_note::under;

/// The voucher's own party GSTIN.
pub(crate) const PARTY_GSTIN_TAG: &str = "PARTYGSTIN";

/// The warning for a sale or credit note of `base` on `party`, a cash or bank ledger with no GSTIN,
/// whose source elements `extra` hold a buyer's GSTIN; `None` for any other voucher.
pub(crate) fn note(
    masters: &Masters,
    base: BaseVoucherKind,
    party: Option<LedgerId>,
    extra: &[RawNode],
) -> Option<String> {
    if base != BaseVoucherKind::Sales && base != BaseVoucherKind::CreditNote {
        return None;
    }
    let ledger = masters.ledgers.get(&party?)?;
    let money = [
        ReservedGroup::CashInHand,
        ReservedGroup::BankAccounts,
        ReservedGroup::BankOd,
    ];
    let has_gstin = ledger.party.as_ref().is_some_and(|p| p.gstin.is_some());
    if has_gstin || !under(masters, ledger.group, &money) {
        return None;
    }
    let gstin = extra
        .iter()
        .find(|n| n.name == PARTY_GSTIN_TAG)
        .map(|n| n.text.trim())
        .filter(|t| !t.is_empty())?;
    Some(format!(
        "its party is '{}', but the source gives the buyer's GSTIN {gstin}. The books keep the \
         party ledger alone, so GSTR-1 would report it as made to an unregistered buyer. Create a \
         ledger for the buyer with this GSTIN and make it the party of the voucher",
        ledger.name
    ))
}
