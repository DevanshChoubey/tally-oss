//! The address the goods or services of a sale are delivered to, where it is not the buyer's (round
//! s111).
//!
//! Rule 46 of the CGST Rules asks a tax invoice for the "address of delivery where the same is
//! different from the place of supply" (clause (o)), and of an unregistered recipient for "the
//! address of delivery, along with the name of the State and its code" (clauses (e) and (f))
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-25). No
//! voucher recorded one before, so it is kept in the sale's extra fields.
//!
//! The place of supply stays what the sale says: which State it is for goods delivered elsewhere
//! depends on who directed the delivery (IGST Act s.10(1)(a) and (b)), and is the user's to enter.
//! An e-way bill for such a sale is refused: a bill to the buyer's own address would send the goods
//! to another place. The e-invoice's "Ship To Details" are optional (FORM GST INV-1, item 7.1,
//! <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-B-Forms.pdf>, read 2026-12-25), and its
//! JSON does not carry them.

use ledgerly_core::StateCode;
use ledgerly_model::Voucher;
use ledgerly_print::pdf::DeliveryAddress;

/// The extra field of a sale that holds the address of delivery, on one line.
pub const DELIVERY_ADDRESS_KEY: &str = "gst.delivery.address";

/// The extra field of a sale that holds the state code of the address of delivery.
pub const DELIVERY_STATE_KEY: &str = "gst.delivery.state";

/// Whether `v` records an address of delivery of its own.
pub(crate) fn is_recorded(v: &Voucher) -> bool {
    let extra = &v.rare.extra;
    extra.get(DELIVERY_ADDRESS_KEY).is_some() || extra.get(DELIVERY_STATE_KEY).is_some()
}

/// The address of delivery `v` records, for its print; `None` when it records none.
///
/// # Errors
/// What is missing or cannot be read of one that is recorded in part.
pub(crate) fn recorded(v: &Voucher) -> Result<Option<DeliveryAddress<'_>>, String> {
    if !is_recorded(v) {
        return Ok(None);
    }
    let address = v.rare.extra.get(DELIVERY_ADDRESS_KEY).map(|a| a.trim());
    let address = address.filter(|a| !a.is_empty()).ok_or(
        "the sale records the State of an address of delivery and not the address; open it and \
         enter the address in More details",
    )?;
    let state = v.rare.extra.get(DELIVERY_STATE_KEY);
    let state = state
        .and_then(|s| s.trim().parse::<u8>().ok())
        .and_then(|code| StateCode::new(code).ok())
        .ok_or(
            "the address of delivery has no State, and rule 46 of the CGST Rules asks for the State \
             and its code; open the sale and enter it in More details",
        )?;
    Ok(Some(DeliveryAddress { address, state }))
}
