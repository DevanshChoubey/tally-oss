//! The address of delivery of a sale (round s111).
//!
//! Rule 46 of the CGST Rules asks a tax invoice for the address of delivery where it is another than
//! the buyer's, and for its State ([`ledgerly_api::DELIVERY_ADDRESS_KEY`] has the clauses). It is asked
//! in More details of a sales invoice (Ctrl+I), and left blank the goods go to the buyer's address.
//! Enter passes the fields by until something is typed in one.
//!
//! An e-invoice also asks who receives it, the place, the PIN code and the GSTIN there
//! ([`DeliveryPart`]). They may be left blank: the invoice prints without them, and its e-invoice is
//! refused with the missing one named.

use std::collections::BTreeMap;

use ledgerly_api::{
    DELIVERY_ADDRESS_KEY, DELIVERY_GSTIN_KEY, DELIVERY_NAME_KEY, DELIVERY_PIN_KEY,
    DELIVERY_PLACE_KEY, DELIVERY_STATE_KEY,
};
use ledgerly_core::StateCode;
use ledgerly_model::Voucher;

use super::Step;
use super::{
    Field, InvoiceDraft, InvoiceError, InvoiceKind, ItemInvoiceScreen, parse_place, place_label,
};

/// A particular of the address of delivery that an e-invoice asks for besides the address and State.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeliveryPart {
    /// The legal name of who receives the goods or services.
    Name,
    /// The city, town or village.
    Place,
    /// The PIN code.
    Pin,
    /// The GSTIN there, or `URP` for an unregistered person.
    Gstin,
}

impl DeliveryPart {
    /// The four, in Enter order.
    pub const ALL: [Self; 4] = [Self::Name, Self::Place, Self::Pin, Self::Gstin];

    /// The `Voucher::extra` key it is kept under.
    const fn key(self) -> &'static str {
        match self {
            Self::Name => DELIVERY_NAME_KEY,
            Self::Place => DELIVERY_PLACE_KEY,
            Self::Pin => DELIVERY_PIN_KEY,
            Self::Gstin => DELIVERY_GSTIN_KEY,
        }
    }

    /// Its caption and the words shown in it while it is empty.
    pub(super) const fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Name => ("Delivered to", "name as registered"),
            Self::Place => ("Place of delivery", "city, town or village"),
            Self::Pin => ("PIN code of delivery", "six digits"),
            Self::Gstin => ("GSTIN of delivery", "GSTIN, or URP"),
        }
    }
}

/// The fields as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeliveryDraft {
    /// The address, on one line.
    pub address: String,
    /// Its State, as a code or a name.
    pub state_text: String,
    /// Who receives it, by its legal name.
    pub name: String,
    /// The city, town or village.
    pub place: String,
    /// The PIN code.
    pub pin: String,
    /// The GSTIN there, or `URP`.
    pub gstin: String,
}

impl DeliveryDraft {
    /// `true` when nothing is typed.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        let parts = DeliveryPart::ALL;
        self.address.trim().is_empty()
            && self.state_text.trim().is_empty()
            && parts.iter().all(|p| self.part(*p).trim().is_empty())
    }

    /// One of the particulars, as typed.
    #[must_use]
    pub fn part(&self, part: DeliveryPart) -> &str {
        match part {
            DeliveryPart::Name => &self.name,
            DeliveryPart::Place => &self.place,
            DeliveryPart::Pin => &self.pin,
            DeliveryPart::Gstin => &self.gstin,
        }
    }

    /// The same, to change.
    pub fn part_mut(&mut self, part: DeliveryPart) -> &mut String {
        match part {
            DeliveryPart::Name => &mut self.name,
            DeliveryPart::Place => &mut self.place,
            DeliveryPart::Pin => &mut self.pin,
            DeliveryPart::Gstin => &mut self.gstin,
        }
    }

    /// `part` as it is kept, or `None` when nothing is typed in it.
    ///
    /// # Errors
    /// [`InvoiceError::Delivery`] for a PIN code that is not six digits, and for a GSTIN that is
    /// neither one nor `URP`.
    fn kept(&self, part: DeliveryPart) -> Result<Option<String>, InvoiceError> {
        let text = one_line(self.part(part));
        if text.is_empty() {
            return Ok(None);
        }
        let refused = |key: &str| InvoiceError::Delivery(crate::i18n::t(key));
        match part {
            DeliveryPart::Name | DeliveryPart::Place => Ok(Some(text)),
            DeliveryPart::Pin => ledgerly_api::delivery_pin(&text)
                .map(|pin| Some(pin.to_string()))
                .ok_or_else(|| refused("invoice.delivery.bad_pin")),
            DeliveryPart::Gstin => ledgerly_api::delivery_gstin(&text)
                .map(Some)
                .ok_or_else(|| refused("invoice.delivery.bad_gstin")),
        }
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
            name: get(DeliveryPart::Name.key()),
            place: get(DeliveryPart::Place.key()),
            pin: get(DeliveryPart::Pin.key()),
            gstin: get(DeliveryPart::Gstin.key()),
        }
    }

    /// The `Voucher::extra` keys of the sale: none when nothing is typed.
    ///
    /// # Errors
    /// [`InvoiceError::Delivery`] for an address without a State, another particular without an
    /// address, and a State, PIN code or GSTIN that is not one.
    pub(super) fn extra(&self) -> Result<BTreeMap<String, String>, InvoiceError> {
        if self.is_blank() {
            return Ok(BTreeMap::new());
        }
        let address = one_line(&self.address);
        if address.is_empty() {
            return Err(InvoiceError::Delivery(crate::i18n::t(
                "invoice.delivery.no_address",
            )));
        }
        let state = self.state()?;
        let mut extra = BTreeMap::from([
            (DELIVERY_ADDRESS_KEY.to_owned(), address),
            (DELIVERY_STATE_KEY.to_owned(), state.get().to_string()),
        ]);
        for part in DeliveryPart::ALL {
            if let Some(text) = self.kept(part)? {
                extra.insert(part.key().to_owned(), text);
            }
        }
        Ok(extra)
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

/// `text` on one line, its words one space apart.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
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
    /// The address of delivery and its particulars, to change as typing does.
    pub fn delivery_mut(&mut self) -> &mut DeliveryDraft {
        &mut self.draft.delivery
    }

    /// The fields in Enter order, when More details shows them and one is in use.
    pub(super) fn delivery_fields(&self) -> Vec<Field> {
        let here = matches!(
            self.focus,
            Field::DeliveryAddress | Field::DeliveryState | Field::Delivery(_)
        );
        let shown = self.more_open && self.draft.takes_delivery();
        if shown && (here || !self.draft.delivery.is_blank()) {
            let mut fields = vec![Field::DeliveryAddress, Field::DeliveryState];
            fields.extend(DeliveryPart::ALL.map(Field::Delivery));
            fields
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

    /// Enter on another particular of the address: what is typed is written out as it is kept.
    pub(super) fn submit_delivery_part(&mut self, part: DeliveryPart) -> Step {
        match self.draft.delivery.kept(part) {
            Ok(text) => {
                *self.draft.delivery.part_mut(part) = text.unwrap_or_default();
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
    use ledgerly_api::{DELIVERY_GSTIN_KEY, DELIVERY_PIN_KEY};

    fn typed(address: &str, state: &str) -> DeliveryDraft {
        DeliveryDraft {
            address: address.to_owned(),
            state_text: state.to_owned(),
            ..DeliveryDraft::default()
        }
    }

    // derived: FORM GST INV-1, A.1.0.7: the PIN code is a number of six digits. The particulars are
    // kept only with an address, and one left blank is not kept.
    #[test]
    fn the_other_particulars_are_checked_and_kept_with_the_address() {
        let mut d = typed("4 Dock Road", "27");
        assert_eq!(d.extra().unwrap().len(), 2);
        d.pin = "411001".to_owned();
        d.gstin = "urp".to_owned();
        let kept = d.extra().unwrap();
        assert_eq!(kept.len(), 4);
        assert_eq!(kept[DELIVERY_PIN_KEY], "411001");
        assert_eq!(kept[DELIVERY_GSTIN_KEY], "URP");
        d.pin = "41100".to_owned();
        assert!(d.extra().is_err());
        d.pin = String::new();
        d.gstin = "27ABC".to_owned();
        assert!(d.extra().is_err());
        let mut alone = typed("", "");
        alone.place = "Pune".to_owned();
        assert!(alone.extra().is_err());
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
