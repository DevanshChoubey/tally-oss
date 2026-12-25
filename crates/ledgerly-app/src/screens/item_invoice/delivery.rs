//! The address of delivery of a sale (round s111).
//!
//! Rule 46 of the CGST Rules asks a tax invoice for the address of delivery where it is another than
//! the buyer's, and for its State ([`ledgerly_api::DELIVERY_ADDRESS_KEY`] has the clauses). It is asked
//! in More details of a sales invoice (Ctrl+I), and left blank the goods go to the buyer's address.
//! Enter passes the two fields by until something is typed in one.

use std::collections::BTreeMap;

use ledgerly_api::{DELIVERY_ADDRESS_KEY, DELIVERY_STATE_KEY};
use ledgerly_core::StateCode;
use ledgerly_model::Voucher;

use super::Step;
use super::{
    Field, InvoiceDraft, InvoiceError, InvoiceKind, ItemInvoiceScreen, parse_place, place_label,
};

/// The two fields as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeliveryDraft {
    /// The address, on one line.
    pub address: String,
    /// Its State, as a code or a name.
    pub state_text: String,
}

impl DeliveryDraft {
    /// `true` when nothing is typed.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.address.trim().is_empty() && self.state_text.trim().is_empty()
    }

    /// What stored sale `v` records, as typed.
    pub(super) fn of(v: &Voucher) -> Self {
        let get = |key: &str| v.rare.extra.get(key).cloned().unwrap_or_default();
        let state = get(DELIVERY_STATE_KEY);
        let code = state.trim().parse::<u8>().ok();
        Self {
            address: get(DELIVERY_ADDRESS_KEY),
            state_text: code
                .and_then(|c| StateCode::new(c).ok())
                .map_or(state, place_label),
        }
    }

    /// The `Voucher::extra` keys of the sale: none when nothing is typed.
    ///
    /// # Errors
    /// [`InvoiceError::Delivery`] for an address without a State, a State without an address, and a
    /// State that is not one.
    pub(super) fn extra(&self) -> Result<BTreeMap<String, String>, InvoiceError> {
        if self.is_blank() {
            return Ok(BTreeMap::new());
        }
        let address = self
            .address
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if address.is_empty() {
            return Err(InvoiceError::Delivery(crate::i18n::t(
                "invoice.delivery.no_address",
            )));
        }
        let state = self.state()?;
        Ok(BTreeMap::from([
            (DELIVERY_ADDRESS_KEY.to_owned(), address),
            (DELIVERY_STATE_KEY.to_owned(), state.get().to_string()),
        ]))
    }

    fn state(&self) -> Result<StateCode, InvoiceError> {
        if self.state_text.trim().is_empty() {
            return Err(InvoiceError::Delivery(crate::i18n::t(
                "invoice.delivery.no_state",
            )));
        }
        parse_place(&self.state_text).map_err(|e| {
            if let InvoiceError::Place(why) = e {
                InvoiceError::Delivery(why)
            } else {
                e
            }
        })
    }
}

impl InvoiceDraft {
    /// Whether the invoice asks for an address of delivery: a sale of a company with GST does.
    #[must_use]
    pub fn takes_delivery(&self) -> bool {
        match self.kind {
            InvoiceKind::Sales => self.gst_enabled,
            InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => false,
        }
    }
}

impl ItemInvoiceScreen {
    /// The address of delivery and its State, to change as typing does.
    pub fn delivery_mut(&mut self) -> &mut DeliveryDraft {
        &mut self.draft.delivery
    }

    /// The two fields in Enter order, when More details shows them and one is in use.
    pub(super) fn delivery_fields(&self) -> Vec<Field> {
        let here = matches!(self.focus, Field::DeliveryAddress | Field::DeliveryState);
        let shown = self.more_open && self.draft.takes_delivery();
        if shown && (here || !self.draft.delivery.is_blank()) {
            vec![Field::DeliveryAddress, Field::DeliveryState]
        } else {
            Vec::new()
        }
    }

    /// Enter on the State of delivery: empty goes on (the save says when the address needs it), and
    /// typed text must be a State, written out in full.
    pub(super) fn submit_delivery_state(&mut self) -> Step {
        if self.draft.delivery.state_text.trim().is_empty() {
            return Step::Next;
        }
        match self.draft.delivery.state() {
            Ok(state) => {
                self.draft.delivery.state_text = place_label(state);
                Step::Next
            }
            Err(e) => self.refuse(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "test code: rule B2 lets tests unwrap and panic"
    )]

    use super::{DELIVERY_ADDRESS_KEY, DELIVERY_STATE_KEY, DeliveryDraft};

    fn typed(address: &str, state: &str) -> DeliveryDraft {
        DeliveryDraft {
            address: address.to_owned(),
            state_text: state.to_owned(),
        }
    }

    // derived: CGST Rules rule 46(e): "the address of delivery, along with the name of the State and
    // its code", so neither is kept without the other. Maharashtra is State 27.
    #[test]
    fn an_address_of_delivery_is_kept_whole_or_not_at_all() {
        assert!(typed(" ", "").extra().unwrap().is_empty());
        let kept = typed("4  Dock Road,\nPune 411001", "maharashtra")
            .extra()
            .unwrap();
        assert_eq!(kept[DELIVERY_ADDRESS_KEY], "4 Dock Road, Pune 411001");
        assert_eq!(kept[DELIVERY_STATE_KEY], "27");
        assert!(typed("4 Dock Road", "").extra().is_err());
        assert!(typed("", "27").extra().is_err());
        assert!(typed("4 Dock Road", "Atlantis").extra().is_err());
    }
}
