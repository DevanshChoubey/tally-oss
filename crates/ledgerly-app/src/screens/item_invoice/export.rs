//! The export details of a sale to a party outside India (round s23).
//!
//! # Where they come from
//!
//! As in the accounting product, the supplier's IGST Act s.16(3) choice (with payment of IGST, or
//! under LUT or bond) is the sales ledger's nature of transaction, not a field of the sale
//! ("Exports Taxable", "Exports – LUT/Bond", "Sales to SEZ – Taxable", "Sales to SEZ – LUT/Bond";
//! help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/
//! and /supplies-to-sez-gst/, read 2026-11-29); voucher tax reads it from the ledger. The
//! destination country is the party's (its Country), as the product takes it from the party
//! details (help.tallysolutions.com/generate-e-invoices-for-export-transactions/, read
//! 2026-11-29). The shipping bill number and date and the port code are the sale's own: the
//! product takes them from the sales invoice's statutory details (the GSTR-1 e-return page above).
//!
//! # What is asked
//!
//! A sale to an overseas party asks the shipping bill number and date and the port code, each
//! optional; the e-invoice takes the shipping bill details only all together, and says so when one
//! is missing. Its place of supply is outside India and is not asked (IGST Act s.7(5): an export is
//! inter-State whatever the place). A sale to an SEZ unit asks nothing more.

use std::collections::BTreeMap;

use ledgerly_api::{
    EXPORT_PORT_CODE_KEY, EXPORT_SHIPPING_BILL_DATE_KEY, EXPORT_SHIPPING_BILL_NO_KEY,
    PORT_CODE_MAX_CHARS,
};
use ledgerly_core::{FinancialYear, LedgerId};
use ledgerly_model::{Masters, RegistrationType};

use super::InvoiceError;
use crate::screens::voucher_entry::parse_entry_date;

/// One field of the export details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportField {
    /// The shipping bill number.
    ShippingBillNo,
    /// The shipping bill date.
    ShippingBillDate,
    /// The port code.
    PortCode,
}

/// Who the sale is to, where it changes what is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZeroRatedParty {
    /// A party outside India: an export.
    Overseas,
    /// An SEZ unit or developer.
    Sez,
}

/// The export fields as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportDraft {
    /// The shipping bill number.
    pub shipping_bill_no: String,
    /// The shipping bill date, `dd-mm-yyyy` after Enter.
    pub shipping_bill_date_text: String,
    /// The port code.
    pub port_code: String,
}

impl ExportDraft {
    /// The text of `field`.
    pub(super) fn text_mut(&mut self, field: ExportField) -> &mut String {
        match field {
            ExportField::ShippingBillNo => &mut self.shipping_bill_no,
            ExportField::ShippingBillDate => &mut self.shipping_bill_date_text,
            ExportField::PortCode => &mut self.port_code,
        }
    }

    /// `true` when nothing is typed.
    pub(super) fn is_blank(&self) -> bool {
        self.shipping_bill_no.trim().is_empty()
            && self.shipping_bill_date_text.trim().is_empty()
            && self.port_code.trim().is_empty()
    }

    /// The port code as saved, trimmed and in capitals.
    ///
    /// # Errors
    /// [`InvoiceError::PortCode`] when it has more than [`PORT_CODE_MAX_CHARS`] characters: the
    /// GSTR-1 data capture page
    /// (help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/,
    /// read 2026-12-06) shows a port code "of 6 characters", and the offline tool gives a
    /// validation error for a longer one.
    pub(super) fn port_code(&self) -> Result<String, InvoiceError> {
        let code = self.port_code.trim().to_uppercase();
        let chars = code.chars().count();
        if chars > PORT_CODE_MAX_CHARS {
            return Err(InvoiceError::PortCode { code, chars });
        }
        Ok(code)
    }

    /// The `Voucher::extra` keys of a sale to `party`: none unless it is an export, so text left
    /// over from a party changed afterwards is not saved.
    ///
    /// # Errors
    /// [`InvoiceError::Date`] when the shipping bill date is not a date.
    pub(super) fn extra(
        &self,
        party: Option<ZeroRatedParty>,
        fy: FinancialYear,
    ) -> Result<BTreeMap<String, String>, InvoiceError> {
        let mut out = BTreeMap::new();
        match party {
            Some(ZeroRatedParty::Overseas) => {}
            Some(ZeroRatedParty::Sez) | None => return Ok(out),
        }
        let mut put = |key: &str, text: &str| {
            let t = text.trim();
            if !t.is_empty() {
                out.insert(key.to_owned(), t.to_owned());
            }
        };
        put(EXPORT_SHIPPING_BILL_NO_KEY, &self.shipping_bill_no);
        put(EXPORT_PORT_CODE_KEY, &self.port_code()?);
        if !self.shipping_bill_date_text.trim().is_empty() {
            let date = parse_entry_date(&self.shipping_bill_date_text, fy)?;
            out.insert(
                EXPORT_SHIPPING_BILL_DATE_KEY.to_owned(),
                format!(
                    "{:04}-{:02}-{:02}",
                    date.year(),
                    u8::from(date.month()),
                    date.day()
                ),
            );
        }
        Ok(out)
    }
}

/// Whether `party` is outside India or an SEZ unit (a zero-rated supply).
#[must_use]
pub fn zero_rated_party(masters: &Masters, party: Option<LedgerId>) -> Option<ZeroRatedParty> {
    let details = party
        .and_then(|id| masters.ledgers.get(&id))
        .and_then(|l| l.party.as_ref())?;
    match details.registration {
        RegistrationType::Overseas => Some(ZeroRatedParty::Overseas),
        RegistrationType::Sez => Some(ZeroRatedParty::Sez),
        RegistrationType::Regular
        | RegistrationType::Composition
        | RegistrationType::Unregistered
        | RegistrationType::Consumer
        | RegistrationType::Uin => None,
    }
}

/// The export fields asked for `party`, in Enter order.
#[must_use]
pub fn export_fields(party: Option<ZeroRatedParty>) -> Vec<ExportField> {
    match party {
        None | Some(ZeroRatedParty::Sez) => Vec::new(),
        Some(ZeroRatedParty::Overseas) => vec![
            ExportField::ShippingBillNo,
            ExportField::ShippingBillDate,
            ExportField::PortCode,
        ],
    }
}
