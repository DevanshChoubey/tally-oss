//! The party's amount in a foreign currency on an item invoice priced in one (round s26).
//!
//! The help's "How to Create Sales Invoice with Foreign Currency"
//! (<https://help.tallysolutions.com/create-sales-voucher-with-foreign-currency-and-print-invoice-in-tallyprime/>,
//! read 2026-11-30) and the currency FAQ
//! (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, same day)
//! price an item in a foreign currency at a rate of exchange; the FAQ's sales invoice of $10,000
//! at 74.16 is then settled bill by bill in dollars. So the party line and its bill carry the
//! invoice's foreign amount: the sum of the stock lines', at their one rate.
//!
//! Neither page says what the party's foreign amount is when the invoice adds rupee tax or a
//! round-off to the stock lines, or when the lines are in different currencies or at different
//! rates, or partly in rupees: each of those is `Unsupported` here, never a guessed figure. Nor
//! when the rounded values do not add up (the FAQ's own 602.34 and 603.34 at 74.16 case).
//!
//! Several bills: the FAQ settles a party's bills one by one, each with its own amount typed "in
//! the foreign currency", and refuses to set bills off together when their separately rounded
//! rupee values do not add up. So with more than one bill reference each one carries the amount
//! typed for it in the invoice's currency at the invoice's rate (one left blank takes the rest),
//! and the foreign amounts must make the invoice's as the rupee values make its value. A bill
//! typed in rupees among several has no foreign amount the help gives, and is refused.

use ledgerly_core::{Decimal, LedgerId, Outcome, Paise};
use ledgerly_gst::GstError;
use ledgerly_model::{ForexAmount, ForexTarget, LedgerLine, LineForex, Voucher, base_value};

use crate::voucher_gst::PartyBill;

const WHAT: &str = "an invoice priced in a foreign currency";

fn refused<T>(reason: impl Into<String>) -> Outcome<T> {
    Outcome::unsupported(WHAT, reason)
}

fn target(i: usize) -> Option<u32> {
    u32::try_from(i).ok()
}

/// The amounts in a foreign currency the engine's `lines` of item invoice `v` carry: the party
/// line (`lines[0]`), its bills (from the `typed` references, in order, when there are several),
/// and each sales or purchase ledger line, from the stock lines' own amounts in `v.forex`. Empty
/// when no stock line is priced in a foreign currency.
///
/// # Errors
/// [`GstError`] on overflow.
pub(crate) fn party_forex(
    v: &Voucher,
    lines: &[LedgerLine],
    accounts: &[(LedgerId, Paise)],
    typed: &[PartyBill],
) -> Result<Outcome<Vec<LineForex>>, GstError> {
    let mut items: Vec<(Option<LedgerId>, ForexAmount)> = Vec::new();
    let mut rupee_lines = 0_usize;
    for (i, line) in v.inventory_lines.iter().enumerate() {
        match target(i).and_then(|i| v.forex_for(ForexTarget::Item(i))) {
            Some(f) => items.push((line.ledger, *f)),
            None => rupee_lines = rupee_lines.saturating_add(1),
        }
    }
    let Some((_, first)) = items.first().copied() else {
        if typed.iter().any(|b| b.forex.is_some()) {
            return Ok(refused(
                "a bill is typed in a foreign currency but the stock lines are priced in rupees; \
                 price the lines in the currency or type the bill in rupees",
            ));
        }
        return Ok(Outcome::Value(Vec::new()));
    };
    if rupee_lines > 0
        || items
            .iter()
            .any(|(_, f)| f.currency != first.currency || f.rate != first.rate)
    {
        return Ok(refused(
            "every stock line must be priced in the same foreign currency at one rate of \
             exchange: no help page says what the party owes in a foreign currency when the \
             lines are in rupees, in other currencies or at other rates",
        ));
    }
    if lines.len() != accounts.len().saturating_add(1) {
        return Ok(refused(
            "the invoice adds tax or a round-off in rupees to lines priced in a foreign \
             currency, and no help page says what the party then owes in that currency; enter \
             the rates in rupees",
        ));
    }
    let Some(party) = lines.first() else {
        return Ok(refused("the invoice has no party line"));
    };
    let mut out = Vec::new();
    let mut total = Decimal::ZERO;
    for (_, f) in &items {
        total = total
            .checked_add(f.amount)
            .ok_or(ledgerly_core::MoneyError::Overflow)?;
    }
    let whole = ForexAmount {
        amount: total,
        ..first
    };
    if !matches_base(whole, party.amount.amount) {
        return Ok(refused(format!(
            "the lines' values add up to Rs {}, but their foreign amount {} at {} is not worth \
             that in whole paise, so they cannot be one bill in the currency",
            party.amount.amount.to_rupees(),
            total,
            first.rate.0
        )));
    }
    out.push(LineForex {
        target: ForexTarget::Line(0),
        amount: whole,
    });
    match bill_forex(party, typed, whole)? {
        Outcome::Value(more) => out.extend(more),
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    }
    match ledger_forex(&items, lines, first)? {
        Outcome::Value(more) => out.extend(more),
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    }
    Ok(Outcome::Value(out))
}

/// The party line's bills in the currency. One bill is the whole invoice; with several, each
/// takes the foreign amount typed for it (`typed[j]` is `party.bills[j]`), and one typed without
/// an amount takes what the others leave.
fn bill_forex(
    party: &LedgerLine,
    typed: &[PartyBill],
    whole: ForexAmount,
) -> Result<Outcome<Vec<LineForex>>, GstError> {
    if party.bills.len() <= 1 {
        if let Some(f) = typed.first().and_then(|b| b.forex)
            && f != whole
        {
            return Ok(refused(format!(
                "the one bill is typed as {} at {}, but the invoice is {} at {}",
                f.amount, f.rate.0, whole.amount, whole.rate.0
            )));
        }
        return Ok(Outcome::Value(
            party
                .bills
                .first()
                .map(|_| LineForex {
                    target: ForexTarget::Bill(0, 0),
                    amount: whole,
                })
                .into_iter()
                .collect(),
        ));
    }
    if typed.len() != party.bills.len() {
        return Ok(refused(
            "the party line's bills are not the references typed for it",
        ));
    }
    let (amounts, known) = match typed_amounts(typed, whole)? {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let rest = whole
        .amount
        .checked_sub(known)
        .ok_or(ledgerly_core::MoneyError::Overflow)?;
    let blanks = amounts.iter().filter(|a| a.is_none()).count();
    if (blanks == 0 && !rest.is_zero()) || (blanks == 1 && rest <= Decimal::ZERO) {
        return Ok(refused(format!(
            "the bills' foreign amounts total {known}, but the invoice is {}; they must add up \
             exactly",
            whole.amount
        )));
    }
    let mut out = Vec::with_capacity(amounts.len());
    for (j, (amount, bill)) in amounts.iter().zip(&party.bills).enumerate() {
        let f = ForexAmount {
            amount: amount.unwrap_or(rest),
            ..whole
        };
        if !matches_base(f, bill.amount.amount) {
            return Ok(refused(format!(
                "bill {} is {} at {}, which is not worth its Rs {} in whole paise; change the \
                 amounts",
                j.saturating_add(1),
                f.amount,
                f.rate.0,
                bill.amount.amount.to_rupees()
            )));
        }
        let (Some(i), Some(j)) = (target(0), target(j)) else {
            return Ok(refused("the invoice has too many bills"));
        };
        out.push(LineForex {
            target: ForexTarget::Bill(i, j),
            amount: f,
        });
    }
    Ok(Outcome::Value(out))
}

/// Each typed bill's foreign amount (`None` for the one that takes the rest), and their total.
type TypedAmounts = (Vec<Option<Decimal>>, Decimal);

/// Each typed bill's foreign amount (`None` for the one that takes the rest) and their total;
/// refused for a bill in another currency or rate, or one typed in rupees.
fn typed_amounts(
    typed: &[PartyBill],
    whole: ForexAmount,
) -> Result<Outcome<TypedAmounts>, GstError> {
    let mut amounts: Vec<Option<Decimal>> = Vec::with_capacity(typed.len());
    let mut known = Decimal::ZERO;
    for (j, b) in typed.iter().enumerate() {
        let n = j.saturating_add(1);
        match (b.forex, b.amount) {
            (Some(f), _) => {
                if f.currency != whole.currency || f.rate != whole.rate {
                    return Ok(refused(format!(
                        "bill {n} is typed in another currency or at another rate than the \
                         invoice's {} at {}; one invoice's bills are in its own currency and rate",
                        whole.amount, whole.rate.0
                    )));
                }
                known = known
                    .checked_add(f.amount)
                    .ok_or(ledgerly_core::MoneyError::Overflow)?;
                amounts.push(Some(f.amount));
            }
            (None, None) => amounts.push(None),
            (None, Some(_)) => {
                return Ok(refused(format!(
                    "bill {n} is typed in rupees, but with several bills on an invoice priced in a \
                     foreign currency each bill needs its amount in that currency; type it with \
                     the currency symbol and the rate {}, as the lines are",
                    whole.rate.0
                )));
            }
        }
    }
    Ok(Outcome::Value((amounts, known)))
}

/// The sales or purchase ledger lines' amounts in the currency: each the sum of its stock lines'.
fn ledger_forex(
    items: &[(Option<LedgerId>, ForexAmount)],
    lines: &[LedgerLine],
    first: ForexAmount,
) -> Result<Outcome<Vec<LineForex>>, GstError> {
    let mut out = Vec::new();
    for (k, line) in lines.iter().enumerate().skip(1) {
        let mut sum = Decimal::ZERO;
        for (ledger, f) in items {
            if *ledger == Some(line.ledger) {
                sum = sum
                    .checked_add(f.amount)
                    .ok_or(ledgerly_core::MoneyError::Overflow)?;
            }
        }
        let amount = ForexAmount {
            amount: sum,
            ..first
        };
        if !matches_base(amount, line.amount.amount) {
            return Ok(refused(
                "a ledger's lines priced in a foreign currency do not add up to its value in \
                 whole paise at the rate of exchange",
            ));
        }
        let Some(at) = target(k) else {
            return Ok(refused("the invoice has too many lines"));
        };
        out.push(LineForex {
            target: ForexTarget::Line(at),
            amount,
        });
    }
    Ok(Outcome::Value(out))
}

/// Whether `f` is worth exactly `base` by the engine's rule.
fn matches_base(f: ForexAmount, base: Paise) -> bool {
    matches!(base_value(f.amount, f.rate), Outcome::Value(p) if p == base)
}
