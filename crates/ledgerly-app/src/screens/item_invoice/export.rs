//! The zero-rated choice and the export details of a sale to a party outside India or to an SEZ
//! (round s23).
//!
//! # Where the product puts them, and where this screen does
//!
//! The accounting product records an export or an SEZ supply under bond or LUT through the sales
//! ledger's nature of transaction ("Sales to SEZ – LUT/Bond", help.tallysolutions.com/supplies-to-sez-gst/,
//! read 2026-11-29), and takes the shipping bill number, its date and the port code with the
//! sale's export details, and the country from the party details
//! (help.tallysolutions.com/generate-e-invoices-for-export-transactions/, read 2026-11-29). The
//! ledgers here hold no nature of transaction, and the engine reads the supplier's IGST Act
//! s.16(3) choice from the voucher (`Voucher::extra[SUPPLY_OPTION_KEY]`), so the choice is a
//! field of the sale (DELIBERATE in `design/PARITY-GAPS.md`).
//!
//! # What is asked
//!
//! * A sale to an overseas party or an SEZ unit asks "Zero rated": with payment of IGST, or under
//!   LUT or bond. It is never defaulted: left empty, the engine says the choice is needed.
//! * A sale to an overseas party also asks the shipping bill number and date, the port code and
//!   the two-letter country code, each optional; the e-invoice takes the shipping bill details
//!   only all together, and says so when one is missing. Its place of supply is outside India
//!   and is not asked (IGST Act s.7(5): an export is inter-State whatever the place).
//!
//! The screen checks only what it must to write the keys: a choice it can read and a date. Every
//! other refusal is the engine's.

use std::collections::BTreeMap;

use ledgerly_api::{
    EXPORT_COUNTRY_CODE_KEY, EXPORT_PORT_CODE_KEY, EXPORT_SHIPPING_BILL_DATE_KEY,
    EXPORT_SHIPPING_BILL_NO_KEY, SUPPLY_OPTION_KEY,
};
use ledgerly_core::{FinancialYear, LedgerId};
use ledgerly_model::{Masters, RegistrationType};

use super::InvoiceError;
use crate::screens::voucher_entry::parse_entry_date;

/// One field of the export details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportField {
    /// With payment of IGST, or under LUT or bond.
    ZeroRated,
    /// The shipping bill number.
    ShippingBillNo,
    /// The shipping bill date.
    ShippingBillDate,
    /// The port code.
    PortCode,
    /// The destination country's two-letter code.
    Country,
}

/// Who the sale is to, where it changes what is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZeroRatedParty {
    /// A party outside India: an export.
    Overseas,
    /// An SEZ unit or developer.
    Sez,
}

/// The supplier's s.16(3) choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZeroRatedOption {
    /// IGST is paid and refunded later.
    WithPayment,
    /// Supplied under a bond or letter of undertaking, without IGST.
    UnderLut,
}

impl ZeroRatedOption {
    /// The words shown for the choice.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            ZeroRatedOption::WithPayment => "With payment of IGST",
            ZeroRatedOption::UnderLut => "Under LUT/bond",
        }
    }

    /// The value the engine reads under [`SUPPLY_OPTION_KEY`].
    #[must_use]
    pub fn key_value(self) -> &'static str {
        match self {
            ZeroRatedOption::WithPayment => "with_payment",
            ZeroRatedOption::UnderLut => "under_lut",
        }
    }

    /// Reads a typed choice: any start of either label, or "IGST", "LUT" or "bond", in any case.
    /// `None` when it is empty or names neither.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let t = text.trim().to_lowercase();
        if t.is_empty() {
            return None;
        }
        [ZeroRatedOption::WithPayment, ZeroRatedOption::UnderLut]
            .into_iter()
            .find(|o| {
                let words: &[&str] = match o {
                    ZeroRatedOption::WithPayment => &["igst", "payment"],
                    ZeroRatedOption::UnderLut => &["lut", "bond"],
                };
                o.label().to_lowercase().starts_with(&t) || words.iter().any(|w| w.starts_with(&t))
            })
    }
}

/// The export fields as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportDraft {
    /// The zero-rated choice as typed.
    pub zero_rated_text: String,
    /// The shipping bill number.
    pub shipping_bill_no: String,
    /// The shipping bill date, `dd-mm-yyyy` after Enter.
    pub shipping_bill_date_text: String,
    /// The port code.
    pub port_code: String,
    /// The two-letter country code.
    pub country_code: String,
}

impl ExportDraft {
    /// The text of `field`.
    pub(super) fn text_mut(&mut self, field: ExportField) -> &mut String {
        match field {
            ExportField::ZeroRated => &mut self.zero_rated_text,
            ExportField::ShippingBillNo => &mut self.shipping_bill_no,
            ExportField::ShippingBillDate => &mut self.shipping_bill_date_text,
            ExportField::PortCode => &mut self.port_code,
            ExportField::Country => &mut self.country_code,
        }
    }

    /// `true` when nothing is typed.
    pub(super) fn is_blank(&self) -> bool {
        self.zero_rated_text.trim().is_empty()
            && self.shipping_bill_no.trim().is_empty()
            && self.shipping_bill_date_text.trim().is_empty()
            && self.port_code.trim().is_empty()
            && self.country_code.trim().is_empty()
    }

    /// The `Voucher::extra` keys of a sale to `party`: none for any other party, so text left
    /// over from a party changed afterwards is not saved.
    ///
    /// # Errors
    /// [`InvoiceError::Export`] when the choice names neither option, and
    /// [`InvoiceError::Date`] when the shipping bill date is not a date.
    pub(super) fn extra(
        &self,
        party: Option<ZeroRatedParty>,
        fy: FinancialYear,
    ) -> Result<BTreeMap<String, String>, InvoiceError> {
        let mut out = BTreeMap::new();
        let Some(party) = party else {
            return Ok(out);
        };
        if !self.zero_rated_text.trim().is_empty() {
            let option = ZeroRatedOption::parse(&self.zero_rated_text).ok_or_else(|| {
                InvoiceError::Export(
                    "zero rated: type \"IGST\" for with payment of IGST or \"LUT\" for under LUT/bond"
                        .to_owned(),
                )
            })?;
            out.insert(SUPPLY_OPTION_KEY.to_owned(), option.key_value().to_owned());
        }
        match party {
            ZeroRatedParty::Sez => return Ok(out),
            ZeroRatedParty::Overseas => {}
        }
        let mut put = |key: &str, text: &str| {
            let t = text.trim();
            if !t.is_empty() {
                out.insert(key.to_owned(), t.to_owned());
            }
        };
        put(EXPORT_SHIPPING_BILL_NO_KEY, &self.shipping_bill_no);
        put(EXPORT_PORT_CODE_KEY, &self.port_code.to_uppercase());
        put(EXPORT_COUNTRY_CODE_KEY, &self.country_code.to_uppercase());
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

/// Whether `party` is a party the zero-rated choice is asked for.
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
        None => Vec::new(),
        Some(ZeroRatedParty::Sez) => vec![ExportField::ZeroRated],
        Some(ZeroRatedParty::Overseas) => vec![
            ExportField::ZeroRated,
            ExportField::ShippingBillNo,
            ExportField::ShippingBillDate,
            ExportField::PortCode,
            ExportField::Country,
        ],
    }
}
