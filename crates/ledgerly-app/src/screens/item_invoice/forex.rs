//! A stock line priced in a foreign currency (round s26): `$10 @ 82` in the rate cell.
//!
//! The help's "How to Create Sales Invoice with Foreign Currency"
//! (<https://help.tallysolutions.com/create-sales-voucher-with-foreign-currency-and-print-invoice-in-tallyprime/>,
//! read 2026-11-30) enters "the Rate of the item in the foreign currency by adding the currency
//! symbol along with the rate", then the Forex Rate of Exchange; the currency FAQ
//! (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
//! 2026-11-30) says the same of "$10 in the Rate field". The rate cell takes both as one text, as
//! the voucher screen takes a foreign amount (`crate::screens::voucher_entry::parse_forex`).
//!
//! The line's foreign amount is quantity x rate less the discount; its value in rupees is that
//! amount at the rate of exchange, by the engine's own rule ([`ledgerly_model::base_value`]); the
//! rupee rate kept on the line is the foreign rate x the rate of exchange. Nothing is rounded
//! here: an amount with more decimal places than the currency has, or a value of exactly half a
//! paisa, is refused with the reason.

use ledgerly_core::{Decimal, Outcome, Paise};
use ledgerly_model::{ForexAmount, Masters, base_value};

use super::{InvoiceError, parse_decimal};
use crate::screens::voucher_entry::{ForexText, parse_forex};

/// A rate cell as typed: rupees, or an amount in a foreign currency with its rate of exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RateText {
    /// A rate in rupees.
    Rupees(Decimal),
    /// A rate in a foreign currency, `$10 @ 82`.
    Foreign(ForexText),
}

/// Why a rupee value typed after the rate is not taken on an invoice.
const NO_ALTERED: &str = "a rupee value typed after the rate is taken only on a payment, receipt or \
                          journal that settles several bills";

/// Reads a rate cell.
///
/// # Errors
/// The reason, when the text is neither a rupee rate nor a complete foreign one.
pub(super) fn parse_rate(text: &str) -> Result<RateText, String> {
    match parse_forex(text) {
        None => parse_decimal(text).map(RateText::Rupees),
        Some(Ok(t)) if t.altered.is_some() => Err(NO_ALTERED.to_owned()),
        Some(Ok(t)) => Ok(RateText::Foreign(t)),
        Some(Err(e)) => Err(e.to_string()),
    }
}

/// A line priced in a foreign currency, worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ForeignLine {
    /// The line's value in rupees.
    pub amount: Paise,
    /// The rupee rate kept on the line: the foreign rate times the rate of exchange.
    pub rupee_rate: Decimal,
    /// The line's amount in the currency, with the rate of exchange.
    pub forex: ForexAmount,
}

/// Works out line `line` of `qty` at `rate` less `discount` per cent.
///
/// # Errors
/// [`InvoiceError::Line`] for an unknown symbol, an amount with more decimal places than the
/// currency has, or a value the engine's rule does not give in whole paise.
pub(super) fn foreign_line(
    masters: &Masters,
    rate: &ForexText,
    qty: Decimal,
    discount: Decimal,
    line: usize,
) -> Result<ForeignLine, InvoiceError> {
    let bad = |reason: String| InvoiceError::Line { line, reason };
    let currency = masters
        .currencies
        .values()
        .find(|c| c.symbol == rate.symbol)
        .ok_or_else(|| {
            bad(format!(
                "no currency has the symbol {}; create it under Currencies first",
                rate.symbol
            ))
        })?;
    let overflow = || bad("the line is too large to work out".to_owned());
    let amount = Decimal::ONE_HUNDRED
        .checked_sub(discount)
        .and_then(|factor| qty.checked_mul(rate.amount)?.checked_mul(factor))
        .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))
        .ok_or_else(overflow)?
        .normalize();
    if amount.scale() > u32::from(currency.decimal_places) {
        return Err(bad(format!(
            "the line comes to {} {amount}, more decimal places than {} has ({}); change the \
             quantity, rate or discount",
            currency.symbol, currency.formal_name, currency.decimal_places
        )));
    }
    let rupees = match base_value(amount, rate.rate) {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => return Err(bad(u.reason)),
    };
    let rupee_rate = rate.amount.checked_mul(rate.rate.0).ok_or_else(overflow)?;
    Ok(ForeignLine {
        amount: rupees,
        rupee_rate,
        forex: ForexAmount {
            currency: currency.id,
            amount,
            rate: rate.rate,
        },
    })
}

/// A bill reference's amount typed in a foreign currency, `$60 @ 82`: its value in rupees and its
/// amount in the currency. `None` when the text is a rupee amount. The bill's value is the amount
/// at the rate by the engine's rule; nothing is rounded here.
///
/// # Errors
/// [`InvoiceError::Bill`] for an incomplete text, an unknown symbol, more decimal places than the
/// currency has, or a value the engine's rule does not give in whole paise.
pub(super) fn bill_forex(
    masters: &Masters,
    text: &str,
    line: usize,
) -> Option<Result<(Paise, ForexAmount), InvoiceError>> {
    let bad = |reason: String| InvoiceError::Bill {
        line,
        reason: format!("amount: {reason}"),
    };
    let typed = match parse_forex(text)? {
        Ok(t) if t.altered.is_some() => return Some(Err(bad(NO_ALTERED.to_owned()))),
        Ok(t) => t,
        Err(e) => return Some(Err(bad(e.to_string()))),
    };
    let Some(currency) = masters
        .currencies
        .values()
        .find(|c| c.symbol == typed.symbol)
    else {
        return Some(Err(bad(format!(
            "no currency has the symbol {}; create it under Currencies first",
            typed.symbol
        ))));
    };
    let amount = typed.amount.normalize();
    if amount.scale() > u32::from(currency.decimal_places) {
        return Some(Err(bad(format!(
            "{} {amount} has more decimal places than {} has ({})",
            currency.symbol, currency.formal_name, currency.decimal_places
        ))));
    }
    Some(match base_value(amount, typed.rate) {
        Outcome::Value(rupees) => Ok((
            rupees,
            ForexAmount {
                currency: currency.id,
                amount,
                rate: typed.rate,
            },
        )),
        Outcome::Unsupported(u) => Err(bad(u.reason)),
    })
}
