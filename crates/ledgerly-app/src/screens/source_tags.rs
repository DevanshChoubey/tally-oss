//! The details of an imported voucher that do not stop it being altered here (round s110).
//!
//! An import keeps every element and attribute it does not model on the voucher
//! (`Voucher::extra`), so nothing is dropped silently. Most of them carry a fact the screens do
//! not show (a consignee, a dispatch detail, an e-way bill), and a voucher with one of those is
//! still refused. The ones listed here carry none: they say how the entry was sent or viewed,
//! name it in the other program, or were read into the voucher itself. An alteration keeps them.
//!
//! Each is on a public page read 2026-12-21:
//! - `ACTION`, `VCHTYPE`, `OBJVIEW`, `PERSISTEDVIEW` and `ISINVOICE`: the sample voucher and the
//!   table that explains it, <https://help.tallysolutions.com/sample-xml/>;
//! - `REMOTEID` and `VCHKEY`, the voucher's ids: <https://help.tallysolutions.com/import-data-faq/>;
//! - `MASTERID`, "Identification of voucher can be achieved through Master ID": the sample page.
//!
//! `PARTYGSTIN`, the buyer's GSTIN on the voucher itself, is the party ledger's own, or, on a sale
//! taken in Cash, the reason GSTR-1 holds the sale back until its party is the buyer's ledger
//! (`ledgerly_model::cash_buyer`). Where it differs from a customer's ledger, the return names the
//! voucher to check. In each case the invoice must open, and the tag is kept.
//!
//! `CMPGSTIN`, the company's own GSTIN on the voucher, is kept only when it is not one of the
//! company's here (`ledgerly_tally_bridge::own_gstin`). The import said so, and the tag is kept.
//!
//! `ISCANCELLED`, `ISOPTIONAL` and `ISPOSTDATED` are the flags the import asks for and reads into
//! the voucher's status. `VOUCHERNUMBER` is kept by the import for a type that numbers its own
//! vouchers here.

/// Tags that never carry a fact the screens would lose, whatever they hold.
const NO_FACT: [&str; 11] = [
    "@ACTION",
    "@VCHTYPE",
    "@OBJVIEW",
    "@REMOTEID",
    "@VCHKEY",
    "OBJVIEW",
    "PERSISTEDVIEW",
    "MASTERID",
    "PARTYGSTIN",
    "CMPGSTIN",
    "VOUCHERNUMBER",
];

/// Yes or No flags the import read into the voucher's status and mode, which altering keeps.
const READ_FLAGS: [&str; 4] = ["ISINVOICE", "ISCANCELLED", "ISOPTIONAL", "ISPOSTDATED"];

/// Whether the kept detail `key` with `value` is one of those.
#[must_use]
pub(crate) fn is_harmless(key: &str, value: &str) -> bool {
    NO_FACT.contains(&key) || (READ_FLAGS.contains(&key) && matches!(value.trim(), "Yes" | "No"))
}

#[cfg(test)]
mod tests {
    use super::is_harmless;

    // derived: from the module's list; a consignee, a second copy of a tag and a flag that is
    // neither Yes nor No say something the list does not vouch for.
    #[test]
    fn only_the_listed_details_are_harmless() {
        for (key, value) in [("@ACTION", "Create"), ("ISINVOICE", "Yes"), ("OBJVIEW", "")] {
            assert!(is_harmless(key, value), "{key}");
        }
        for (key, value) in [
            ("CONSIGNEEGSTIN", "29ABCDE1234F1ZW"),
            ("PLACEOFSUPPLY", "Nowhere"),
            ("ISINVOICE#2", "Yes"),
            ("ISOPTIONAL", "Maybe"),
            ("EFFECTIVEDATE", "20260501"),
        ] {
            assert!(!is_harmless(key, value), "{key}");
        }
    }
}
