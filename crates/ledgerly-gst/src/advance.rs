//! The GST details of an advance received, kept on its receipt (round s97).
//!
//! A receipt that carries an Advance bill reference holds money for a supply not yet invoiced.
//! The tax on it depends on facts the receipt does not hold: whether the supply is of goods or of
//! services, its rate and its place of supply. They are entered on the receipt and kept in its
//! extra fields under [`ADVANCE_KEY`], as a short text that [`AdvanceDetails::parse`] reads back
//! (a text that does not parse makes the advance `Unsupported`, never a default).
//!
//! # Sources (read 2026-12-20)
//!
//! * The accounting product's help, "Advance receipts" (<https://help.tallysolutions.com/advances-received/>):
//!   the receipt's "Advance Receipt Details" screen takes the stock item (goods) or the ledger
//!   (services), and the "Advance Amount", "which includes GST"; the amount is split into central
//!   and state tax (or integrated tax) from the rate. The place of supply is asked in the
//!   liability journal of that help page; here it is asked on the receipt itself, because the
//!   return is drawn from the receipt and no journal is posted.
//! * Rule 50 of the CGST Rules, 2017 (<https://www.gstzen.in/a/receipt-voucher-cgst-rule-50.html>):
//!   a receipt voucher carries the rate, the tax and, for an inter-State supply, the place of
//!   supply; where the rate is not determinable at receipt "the tax shall be paid at the rate of
//!   eighteen per cent" (pack entry `advance.rate_not_known`).
//! * Notification No. 66/2017-Central Tax (15 November 2017,
//!   <https://taxguru.in/goods-and-service-tax/seeks-exempt-taxpayers-payment-tax-advances-received-case-supply-goods.html>):
//!   a registered person who did not opt for composition pays tax on goods at the time of supply
//!   under s.12(2)(a), so an advance for goods bears no tax (pack entry `advance.goods`).

use ledgerly_core::{Decimal, StateCode};

/// The extra field of a receipt that holds the GST details of its advance.
pub const ADVANCE_KEY: &str = "gst.advance";

/// How the rate of tax on an advance is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceRate {
    /// A rate in percent, which must be a rate of the rate pack on the date of receipt.
    Percent(Decimal),
    /// The rate cannot be determined at receipt: the rate of the pack entry
    /// `advance.rate_not_known` (Rule 50) applies.
    NotKnown,
}

/// The GST details of one advance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceDetails {
    /// An advance for goods: no tax on receipt (Notification 66/2017-CT).
    Goods,
    /// An advance for a supply that is exempt or not taxable: no tax, and it is in no table.
    NotTaxable,
    /// An advance for services: tax on receipt, at a rate and a place of supply.
    Services {
        /// The rate.
        rate: AdvanceRate,
        /// The place of supply, which gives intra-State or inter-State tax.
        place: StateCode,
    },
}

impl AdvanceDetails {
    /// The text kept in the receipt's extra field: `goods`, `none`, or
    /// `services;<rate>;<state code>` where the rate is a number or `unknown`.
    #[must_use]
    pub fn to_text(&self) -> String {
        match self {
            AdvanceDetails::Goods => "goods".to_owned(),
            AdvanceDetails::NotTaxable => "none".to_owned(),
            AdvanceDetails::Services { rate, place } => {
                let rate_text = match rate {
                    AdvanceRate::Percent(p) => p.normalize().to_string(),
                    AdvanceRate::NotKnown => "unknown".to_owned(),
                };
                format!("services;{rate_text};{}", place.get())
            }
        }
    }

    /// Reads the text [`AdvanceDetails::to_text`] wrote.
    ///
    /// # Errors
    /// A plain sentence when the text is not one of the forms, the rate is not a number between 0
    /// and 100, or the state code is not in the table.
    pub fn parse(text: &str) -> Result<AdvanceDetails, String> {
        let parts: Vec<&str> = text.split(';').collect();
        match parts.as_slice() {
            ["goods"] => Ok(AdvanceDetails::Goods),
            ["none"] => Ok(AdvanceDetails::NotTaxable),
            ["services", rate, place] => {
                let rate = parse_rate(rate)?;
                let code = place
                    .trim()
                    .parse::<u8>()
                    .map_err(|_| format!("`{place}` is not a state code"))?;
                let place = StateCode::new(code).map_err(|e| e.to_string())?;
                Ok(AdvanceDetails::Services { rate, place })
            }
            _ => Err(format!("`{text}` is not the GST details of an advance")),
        }
    }
}

fn parse_rate(text: &str) -> Result<AdvanceRate, String> {
    match text.trim() {
        "unknown" => Ok(AdvanceRate::NotKnown),
        number => {
            let percent = number
                .parse::<Decimal>()
                .map_err(|_| format!("`{number}` is not a rate"))?;
            if percent > Decimal::ZERO && percent < Decimal::ONE_HUNDRED {
                Ok(AdvanceRate::Percent(percent))
            } else {
                Err(format!("the rate {number} is not between 0 and 100"))
            }
        }
    }
}
