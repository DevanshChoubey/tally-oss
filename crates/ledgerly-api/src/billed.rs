//! The quantities of an electronic document's item whose line is billed for another quantity than its
//! actual one (round s111, `ledgerly_model::billed`).
//!
//! The e-invoice is settled by its form: `FORM GST INV-1` of the CGST Rules
//! (<https://cbic-gst.gov.in/pdf/18052021-CGST-Rules-2017-Part-B-Forms.pdf>, pages 387 and 388, read
//! 2026-12-25), item details A.1.2.7 to A.1.2.11: Quantity is "the quantity of items to be mentioned
//! in the invoice"; `Free_Qty` "quantity of item(s), if any, given free of charge (FOC)"; the gross
//! amount "the gross price of an item (cost multiplied by quantity ...)". The gross amount is the
//! rate times the billed quantity, so Quantity is the billed one and the rest of the goods that moved
//! are the free quantity. For more billed than moved the form has no field: refused.
//!
//! No source read says which of the two the quantity of an e-way bill is, so that is refused.

use ledgerly_core::Decimal;
use ledgerly_model::InventoryLine;

/// `Qty` and `FreeQty` of `line`, whose item is called `name`.
///
/// # Errors
/// Why the form cannot hold them.
pub(crate) fn einvoice_quantities(
    line: &InventoryLine,
    name: &str,
) -> Result<(Decimal, Option<Decimal>), String> {
    let (actual, billed) = (line.qty.0, line.billed_qty().0);
    if billed == actual {
        return Ok((actual, None));
    }
    if billed > actual {
        return Err(format!(
            "item {name} is billed for {} and {} moved; the e-invoice form has no field for goods \
             billed and not supplied",
            billed.normalize(),
            actual.normalize()
        ));
    }
    let free = actual
        .checked_sub(billed)
        .ok_or_else(|| format!("item {name}: the free quantity is too large"))?;
    Ok((billed, Some(free)))
}

/// Why an e-way bill cannot give the quantity of the item called `name`.
pub(crate) fn no_eway_quantity(name: &str) -> String {
    format!(
        "item {name} is billed for another quantity than its actual one, and no official source read \
         says which of the two an e-way bill gives; make this e-way bill on the portal"
    )
}
