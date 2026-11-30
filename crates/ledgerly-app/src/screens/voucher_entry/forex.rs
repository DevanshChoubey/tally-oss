//! Amounts in a foreign currency typed on a voucher line (round s26): `$500 @ 82`.
//!
//! From the currency FAQ
//! (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
//! 2026-11-30): the amount is typed "along with the foreign currency symbol", then the rate of
//! exchange against the base currency, and the base amount is the amount times the rate (its
//! worked figures read "$602.34 @ INR 74.16" = INR 44,669.53). A ledger may be kept in a currency;
//! bill-wise details stay on base-currency ledgers with the bill amounts in the foreign currency.
//!
//! No page read says which rate a voucher fills in by itself, so the rate is always typed: `$500`
//! alone is not valued. The base amount is [`ledgerly_model::base_value`], the engine's own rule.

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_model::{ForexAmount, ForexTarget, LedgerLine, LineForex, Masters};

use super::amount::AmountError;
use super::draft::{DraftError, DraftRow};

/// An amount in a foreign currency as typed: the symbol, the amount and the rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForexText {
    /// The currency symbol as typed, for example `$`.
    pub symbol: String,
    /// The amount in the currency.
    pub amount: Decimal,
    /// The rate of exchange: rupees for one unit.
    pub rate: Rate,
}

impl ForexText {
    /// The rupee value: the amount times the rate, to the nearest paisa.
    ///
    /// # Errors
    /// [`AmountError::Forex`] when the value cannot be worked out.
    pub fn rupees(&self) -> Result<Paise, AmountError> {
        match ledgerly_model::base_value(self.amount, self.rate) {
            Outcome::Value(paise) => Ok(paise),
            Outcome::Unsupported(u) => Err(AmountError::Forex { reason: u.reason }),
        }
    }
}

/// Whether `text` is written as an amount in a foreign currency: it starts with a character
/// that is not part of a rupee amount, or it has an `@`.
fn looks_foreign(text: &str) -> bool {
    text.contains('@')
        || text
            .chars()
            .next()
            .is_some_and(|c| !(c.is_ascii_digit() || matches!(c, '.' | '(' | '-' | '+' | ' ')))
}

/// Reads `$500 @ 82` (spaces optional, the amount may have commas). `None` when the text is not
/// written as an amount in a foreign currency, so it is a rupee amount.
///
/// # Errors
/// [`AmountError::Forex`] when it is written as one but is not complete.
pub fn parse_forex(text: &str) -> Option<Result<ForexText, AmountError>> {
    let text = text.trim();
    if !looks_foreign(text) {
        return None;
    }
    Some(parse_parts(text))
}

fn forex_error(reason: impl Into<String>) -> AmountError {
    AmountError::Forex {
        reason: reason.into(),
    }
}

fn parse_parts(text: &str) -> Result<ForexText, AmountError> {
    let (left, rate) = match text.split_once('@') {
        Some((left, rate)) => (left.trim(), rate.trim()),
        None => {
            return Err(forex_error(format!(
                "type the rate of exchange after the amount, for example {text} @ 82"
            )));
        }
    };
    let digits_at = left
        .find(|c: char| c.is_ascii_digit() || c == '.')
        .ok_or_else(|| forex_error(format!("'{left}' has no amount before the @")))?;
    let (symbol, number) = left.split_at(digits_at);
    let symbol = symbol.trim();
    if symbol.is_empty() {
        return Err(forex_error(format!(
            "type the currency symbol before the amount, for example ${left} @ {rate}"
        )));
    }
    let amount = number
        .trim()
        .replace(',', "")
        .parse::<Decimal>()
        .map_err(|_| forex_error(format!("'{}' is not an amount", number.trim())))?;
    let rate = rate
        .parse::<Decimal>()
        .map_err(|_| forex_error(format!("'{rate}' is not a rate of exchange")))?;
    if amount <= Decimal::ZERO || rate <= Decimal::ZERO {
        return Err(forex_error(
            "a foreign amount and its rate are more than zero",
        ));
    }
    Ok(ForexText {
        symbol: symbol.to_owned(),
        amount,
        rate: Rate(rate),
    })
}

/// The voucher's amounts in a foreign currency, for the built `lines` and the draft `rows` they
/// came from (`(row index, row)` in the same order).
///
/// A line typed in a currency carries it; so does each of its bill references, from its own
/// typed amount, or the line's when the line has one reference only. A ledger kept in a currency
/// takes every amount in it.
///
/// # Errors
/// [`DraftError::Forex`] naming the line, or [`DraftError::Amount`] for a bad bill amount.
pub(super) fn forex_of(
    masters: &Masters,
    rows: &[(usize, &DraftRow)],
    lines: &[LedgerLine],
) -> Result<Vec<LineForex>, DraftError> {
    let mut out = Vec::new();
    for (i, ((row_index, row), built)) in rows.iter().zip(lines).enumerate() {
        let line = row_index.saturating_add(1);
        let target_line = index(i, line)?;
        let typed = match parse_forex(&row.amount_text) {
            Some(parsed) => Some(parsed.map_err(|source| DraftError::Amount { line, source })?),
            None => None,
        };
        let kept = masters.ledger_currencies.get(&built.ledger);
        let amount = match typed {
            Some(t) => Some(resolve(masters, &t, line)?),
            None => None,
        };
        if let Some(kept) = kept {
            let name = masters.currencies.get(&kept.currency).map_or_else(
                || format!("currency {}", kept.currency.0),
                |c| c.formal_name.clone(),
            );
            if amount.as_ref().is_none_or(|a| a.currency != kept.currency) {
                return Err(DraftError::Forex {
                    line,
                    reason: format!("the ledger is kept in {name}; type its amount in {name}"),
                });
            }
        }
        let Some(amount) = amount else {
            continue;
        };
        out.push(LineForex {
            target: ForexTarget::Line(target_line),
            amount,
        });
        let texts = bill_texts(row);
        for (j, _) in built.bills.iter().enumerate() {
            let bill = index(j, line)?;
            let own = match texts.get(j).and_then(|t| parse_forex(t)) {
                Some(parsed) => {
                    let t = parsed.map_err(|source| DraftError::Amount { line, source })?;
                    Some(resolve(masters, &t, line)?)
                }
                None => None,
            };
            let bill_amount = match own {
                Some(a) => a,
                None if built.bills.len() == 1 => amount,
                None => {
                    return Err(DraftError::Forex {
                        line,
                        reason: format!(
                            "bill {} has no amount in the line's currency; type it as {} amount @ rate",
                            j.saturating_add(1),
                            symbol_of(masters, &amount)
                        ),
                    });
                }
            };
            out.push(LineForex {
                target: ForexTarget::Bill(target_line, bill),
                amount: bill_amount,
            });
        }
    }
    Ok(out)
}

/// The typed amounts of the bill references of `row`, in the order the draft builds them:
/// the open bills with an amount, then the references typed by hand.
fn bill_texts(row: &DraftRow) -> Vec<&str> {
    let mut texts: Vec<&str> = row
        .bills
        .iter()
        .filter(|b| !b.amount_text.trim().is_empty())
        .map(|b| b.amount_text.as_str())
        .collect();
    texts.extend(super::refs::typed_refs(row).map(|r| r.amount_text.as_str()));
    texts
}

fn symbol_of(masters: &Masters, amount: &ForexAmount) -> String {
    masters
        .currencies
        .get(&amount.currency)
        .map_or_else(String::new, |c| c.symbol.clone())
}

fn index(i: usize, line: usize) -> Result<u32, DraftError> {
    u32::try_from(i).map_err(|_| DraftError::Forex {
        line,
        reason: "the voucher has too many lines".to_owned(),
    })
}

/// The currency whose symbol was typed.
fn resolve(masters: &Masters, t: &ForexText, line: usize) -> Result<ForexAmount, DraftError> {
    let currency = masters
        .currencies
        .values()
        .find(|c| c.symbol == t.symbol)
        .ok_or_else(|| DraftError::Forex {
            line,
            reason: format!(
                "no currency has the symbol {}; create it under Currencies first",
                t.symbol
            ),
        })?;
    Ok(ForexAmount {
        currency: currency.id,
        amount: t.amount,
        rate: t.rate,
    })
}
