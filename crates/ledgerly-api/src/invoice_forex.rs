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

use ledgerly_core::{Decimal, LedgerId, Outcome, Paise};
use ledgerly_gst::GstError;
use ledgerly_model::{ForexAmount, ForexTarget, LedgerLine, LineForex, Voucher, base_value};

const WHAT: &str = "an invoice priced in a foreign currency";

fn refused<T>(reason: impl Into<String>) -> Outcome<T> {
    Outcome::unsupported(WHAT, reason)
}

fn target(i: usize) -> Option<u32> {
    u32::try_from(i).ok()
}

/// The amounts in a foreign currency the engine's `lines` of item invoice `v` carry: the party
/// line (`lines[0]`), its one bill, and each sales or purchase ledger line, from the stock lines'
/// own amounts in `v.forex`. Empty when no stock line is priced in a foreign currency.
///
/// # Errors
/// [`GstError`] on overflow.
pub(crate) fn party_forex(
    v: &Voucher,
    lines: &[LedgerLine],
    accounts: &[(LedgerId, Paise)],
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
    match party.bills.len() {
        0 => {}
        1 => out.push(LineForex {
            target: ForexTarget::Bill(0, 0),
            amount: whole,
        }),
        _ => {
            return Ok(refused(
                "an invoice priced in a foreign currency is one bill in that currency; several \
                 bill references would need each one's foreign amount, which this screen does \
                 not ask",
            ));
        }
    }
    match ledger_forex(&items, lines, first)? {
        Outcome::Value(more) => out.extend(more),
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    }
    Ok(Outcome::Value(out))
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
