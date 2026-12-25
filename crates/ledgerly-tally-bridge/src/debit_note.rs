//! Stock lines of an imported debit note (round s111).
//!
//! A purchase return is entered as a debit note with "the Name of Item" and "the Quantity and
//! Rate" of the goods sent back
//! (<https://help.tallysolutions.com/tally-prime/inventory/purchase-returns/>, read 2026-12-25),
//! so its stock goes out. The sample file's table of tags says of a stock line's
//! `ISDEEMEDPOSITIVE`: "This tag is set to NO for outward transactions"
//! (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-25), so a line is read as a sales
//! line is: the flag `No` and the amount positive, on the purchase ledger of its accounting
//! allocation. A line written the other way is refused, as on every other voucher.
//!
//! Two lines are not read:
//!
//! * goods on a sales ledger: the voucher is then a customer's debit note
//!   ([`crate::customer_note`]), and no page says that one moves stock out. A line there with no
//!   quantity only changes the price and is read;
//! * a line against a tracking number: its goods left with the Rejections Out it names, and the
//!   import does not keep tracking numbers, so they would be counted twice. No page read shows
//!   the tag; `TRACKINGNUMBER` is assumed, which can only refuse a voucher, never change one.

use ledgerly_model::{InventoryLine, Masters, ReservedGroup};
use ledgerly_tally_xml::vouchers::TInventoryEntry;

use crate::customer_note::under;
use crate::stock::clean;

/// The value a line without a tracking number carries.
const NO_TRACKING: &str = "Not Applicable";

/// Why the stock line `line`, read from `entry` of a debit note, is not imported; `None` when it
/// is.
pub(crate) fn refusal(
    m: &Masters,
    entry: &TInventoryEntry,
    line: &InventoryLine,
) -> Option<&'static str> {
    let on_sales = line
        .ledger
        .and_then(|id| m.ledgers.get(&id))
        .is_some_and(|l| under(m, l.group, &[ReservedGroup::SalesAccounts]));
    if on_sales && !line.qty.0.is_zero() {
        return Some(
            "goods on a sales ledger of a debit note: no public page says whether a debit note \
             raised on a customer moves stock",
        );
    }
    let tracked = entry
        .batches
        .iter()
        .flat_map(|b| b.extra.iter())
        .chain(entry.extra.iter())
        .filter(|n| n.name == "TRACKINGNUMBER")
        .map(|n| clean(&n.text))
        .any(|t| !t.is_empty() && !t.eq_ignore_ascii_case(NO_TRACKING));
    tracked.then_some(
        "its goods are tracked with a Rejections Out, and tracking numbers are not imported, so \
         they would leave the stock twice",
    )
}
