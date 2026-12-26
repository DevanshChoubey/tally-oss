//! Amounts in a foreign currency on a voucher (round s26).
//!
//! From the currency FAQ
//! (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
//! 2026-11-30):
//!
//! - an amount in a foreign currency is entered with its rate of exchange, and its base-currency
//!   value is the amount times the rate; the stored base amount must be that value, rounded to the
//!   nearest paisa as the FAQ's worked figures are ([`base_value`]);
//! - bill-wise details stay on base-currency ledgers, with the bill amounts in the foreign
//!   currency, so a line in a foreign currency gives each of its bills an amount in that currency,
//!   and those amounts add up to the line's;
//! - bills whose rounded base values do not add up to the line's base value cannot be set off in
//!   one voucher (the FAQ's 602.34 and 603.34 at 74.16), unless the user makes the line's base
//!   value the bills' together. That is the FAQ's own fourth solution: "In the Payment Voucher,
//!   alter the values manually after applying rate of exchanging" (read again 2026-12-25). It is
//!   taken for a line with two or more bills, all at the line's rate and each worth its own amount
//!   at that rate, so the line differs from its amount times the rate by the bills' rounding only.
//!   Any other base value is refused: no page says what it would mean.
//!
//! A ledger kept in a foreign currency carries its amount in that currency on every line. A forex
//! gain or loss adjustment ([`ForexAmount::is_adjustment`], the adjustment journal of
//! <https://help.tallysolutions.com/account-for-forex-gain-or-loss/>) moves a base amount only.
//! That bills settle by their foreign amounts is checked in [`crate::bills`].

use std::collections::BTreeSet;

use ledgerly_core::{CurrencyId, Date, Decimal, LedgerId, Outcome, Paise};
use ledgerly_model::{Books, Currency, ForexAmount, ForexTarget, LedgerLine, Voucher, base_value};

use crate::EngineError;
use crate::currency::check_amount;

const FIELD: &str = "forex amount";

fn invalid(reason: impl Into<String>) -> EngineError {
    EngineError::Invalid {
        field: FIELD.to_owned(),
        reason: reason.into(),
    }
}

fn index(i: usize) -> Result<u32, EngineError> {
    u32::try_from(i).map_err(|_| invalid("a voucher has too many lines to number"))
}

fn currency_of<'a>(books: &'a Books, f: &ForexAmount) -> Result<&'a Currency, EngineError> {
    books
        .masters
        .currencies
        .get(&f.currency)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("currency {}", f.currency.0),
        })
}

/// The base amount `target` stands for, or an error when the voucher has no such line or bill.
fn target_amount(v: &Voucher, target: ForexTarget) -> Result<Paise, EngineError> {
    let missing = || {
        invalid(format!(
            "the voucher has no {target:?} for a foreign amount"
        ))
    };
    match target {
        ForexTarget::Line(i) => v
            .ledger_lines
            .get(i as usize)
            .map(|l| l.amount.amount)
            .ok_or_else(missing),
        ForexTarget::Bill(i, j) => v
            .ledger_lines
            .get(i as usize)
            .and_then(|l| l.bills.get(j as usize))
            .map(|b| b.amount.amount)
            .ok_or_else(missing),
        ForexTarget::Item(i) => v
            .inventory_lines
            .get(i as usize)
            .map(|l| l.amount)
            .ok_or_else(missing),
    }
}

/// Checks one recorded amount: its target exists, its currency exists, and the target's base
/// amount is the amount times the rate.
fn check_entry(
    v: &Voucher,
    target: ForexTarget,
    f: &ForexAmount,
    books: &Books,
) -> Result<Outcome<()>, EngineError> {
    let base = target_amount(v, target)?;
    let currency = currency_of(books, f)?;
    if f.is_adjustment() {
        return match target {
            ForexTarget::Line(_) | ForexTarget::Bill(..) => Ok(Outcome::Value(())),
            ForexTarget::Item(_) => Err(invalid(
                "a forex gain or loss adjustment is made on a ledger, not on a stock item",
            )),
        };
    }
    check_amount(FIELD, f, currency)?;
    match base_value(f.amount, f.rate) {
        Outcome::Value(p) if p == base || is_its_bills_worth(v, target, f) => {
            Ok(Outcome::Value(()))
        }
        Outcome::Value(p) => Err(invalid(format!(
            "{} {} at {} is {} in the company's currency, not {}",
            currency.symbol,
            f.amount,
            f.rate.0,
            p.to_rupees(),
            base.to_rupees()
        ))),
        Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
    }
}

/// Whether `target` is a line of two or more bills in its currency and at its rate that is worth
/// what its bills are worth, each rounded by itself (see the module note). That the bills' foreign
/// amounts come to the line's is [`check_line_bills`]'s to check.
fn is_its_bills_worth(v: &Voucher, target: ForexTarget, f: &ForexAmount) -> bool {
    let ForexTarget::Line(i) = target else {
        return false;
    };
    let Some(line) = v.ledger_lines.get(i as usize) else {
        return false;
    };
    let mut worth = Paise::ZERO;
    for (j, bill) in line.bills.iter().enumerate() {
        let of_bill = u32::try_from(j)
            .ok()
            .and_then(|j| v.forex_for(ForexTarget::Bill(i, j)))
            .filter(|b| b.currency == f.currency && b.rate == f.rate);
        let Some(Outcome::Value(value)) = of_bill.map(|b| base_value(b.amount, b.rate)) else {
            return false;
        };
        let Ok(sum) = worth.checked_add(value) else {
            return false;
        };
        if value != bill.amount.amount || bill.amount.side != line.amount.side {
            return false;
        }
        worth = sum;
    }
    line.bills.len() > 1 && worth == line.amount.amount
}

/// Checks the bills of line `i` against the line's own foreign amount.
fn check_line_bills(v: &Voucher, i: u32, line: &LedgerLine) -> Result<(), EngineError> {
    let line_fx = v.forex_for(ForexTarget::Line(i));
    let mut sum = Decimal::ZERO;
    for (j, b) in line.bills.iter().enumerate() {
        let bill_fx = v.forex_for(ForexTarget::Bill(i, index(j)?));
        match (line_fx, bill_fx) {
            (None, None) => {}
            (None, Some(_)) => {
                return Err(invalid(format!(
                    "bill '{}' has a foreign amount but its line has none",
                    b.name
                )));
            }
            (Some(_), None) => {
                return Err(invalid(format!(
                    "the line is in a foreign currency, so bill '{}' needs its amount in it",
                    b.name
                )));
            }
            (Some(l), Some(bf)) => {
                if bf.currency != l.currency || bf.is_adjustment() != l.is_adjustment() {
                    return Err(invalid(format!(
                        "bill '{}' is not in the line's currency, or not an adjustment as the \
                         line is",
                        b.name
                    )));
                }
                sum = sum.checked_add(bf.signed(b.amount.side)).ok_or_else(|| {
                    invalid("the bills' amounts in the foreign currency are too large to add up")
                })?;
            }
        }
    }
    if let Some(l) = line_fx
        && !l.is_adjustment()
        && !line.bills.is_empty()
        && sum != l.signed(line.amount.side)
    {
        return Err(invalid(format!(
            "the bills come to {} in the foreign currency but the line is {}",
            sum.abs(),
            l.amount
        )));
    }
    Ok(())
}

/// Checks the amounts in a foreign currency on `v` against `books` (see the module note).
///
/// # Errors
/// - [`EngineError::Invalid`] (field `forex amount`) for an amount on no line or bill, two
///   amounts on one, a base amount that is not the amount times the rate, too many decimal
///   places, bills that do not add up to their line, or a line on a ledger kept in a foreign
///   currency with no amount in it.
/// - [`EngineError::NotFound`] for an unknown currency.
///
/// Returns `Unsupported` when a base value is exactly half a paisa or too large.
pub fn check_voucher_forex(v: &Voucher, books: &Books) -> Result<Outcome<()>, EngineError> {
    let mut seen = BTreeSet::new();
    for entry in &v.rare.forex {
        if !seen.insert(entry.target) {
            return Err(invalid(format!(
                "{:?} has two foreign amounts",
                entry.target
            )));
        }
        if let Outcome::Unsupported(u) = check_entry(v, entry.target, &entry.amount, books)? {
            return Ok(Outcome::Unsupported(u));
        }
    }
    for (i, line) in v.ledger_lines.iter().enumerate() {
        let i = index(i)?;
        if let Some(kept) = books.masters.ledger_currencies.get(&line.ledger) {
            match v.forex_for(ForexTarget::Line(i)) {
                Some(f) if f.currency == kept.currency => {}
                Some(_) | None => {
                    let name = books
                        .masters
                        .ledgers
                        .get(&line.ledger)
                        .map_or_else(|| format!("{}", line.ledger.0), |l| l.name.clone());
                    let symbol = books
                        .masters
                        .currencies
                        .get(&kept.currency)
                        .map_or("?", |c| c.symbol.as_str());
                    return Err(invalid(format!(
                        "ledger '{name}' is kept in {symbol}, so its line needs its amount in {symbol}"
                    )));
                }
            }
        }
        check_line_bills(v, i, line)?;
    }
    Ok(Outcome::Value(()))
}

/// The balance of a ledger kept in a foreign currency as of a date (round s26).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForexLedgerBalance {
    /// The ledger.
    pub ledger: LedgerId,
    /// The currency it is kept in.
    pub currency: CurrencyId,
    /// Its balance in that currency, debit positive.
    pub forex: Decimal,
    /// Its balance in the company's currency, debit positive.
    pub base: Paise,
}

/// The balance of `ledger` in the currency it is kept in, and in the company's currency, as of
/// `as_of`; `None` for a ledger kept in the company's currency. The opening balance and every
/// voucher that counts in the books by then (the vouchers bills are projected from) are added
/// up, each line in the currency by its amount there; an adjustment adds nothing in the currency.
///
/// # Errors
/// - [`EngineError::NotFound`] when the ledger does not exist.
/// - [`EngineError::Invalid`] when a line on the ledger has no amount in its currency, or one in
///   another currency, or the opening balance has no amount in its currency.
/// - [`EngineError::Money`] on overflow.
pub fn forex_ledger_balance(
    books: &Books,
    ledger: LedgerId,
    as_of: Date,
) -> Result<Option<ForexLedgerBalance>, EngineError> {
    let master = books
        .masters
        .ledgers
        .get(&ledger)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("ledger {}", ledger.0),
        })?;
    let Some(kept) = books.masters.ledger_currencies.get(&ledger) else {
        return Ok(None);
    };
    let mut base = master.opening.to_signed()?;
    let mut forex = match kept.opening {
        Some(f) if f.currency == kept.currency => f.signed(master.opening.side),
        None if base.is_zero() => Decimal::ZERO,
        Some(_) | None => {
            return Err(invalid(format!(
                "the opening balance of '{}' has no amount in the currency it is kept in",
                master.name
            )));
        }
    };
    for v in books.vouchers.values() {
        if !crate::bills::counts_as_of(books, v, as_of)? {
            continue;
        }
        for (i, line) in v.ledger_lines.iter().enumerate() {
            if line.ledger != ledger {
                continue;
            }
            let f = v
                .forex_for(ForexTarget::Line(index(i)?))
                .filter(|f| f.currency == kept.currency)
                .ok_or_else(|| {
                    invalid(format!(
                        "{} has a line on '{}' without its amount in the currency the ledger is \
                         kept in",
                        crate::bills::voucher_label(books, v),
                        master.name
                    ))
                })?;
            base = base.checked_add(line.amount.to_signed()?)?;
            forex = forex
                .checked_add(f.signed(line.amount.side))
                .ok_or_else(|| {
                    invalid(format!(
                        "the balance of '{}' in its currency is too large",
                        master.name
                    ))
                })?;
        }
    }
    Ok(Some(ForexLedgerBalance {
        ledger,
        currency: kept.currency,
        forex,
        base,
    }))
}
