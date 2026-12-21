//! A bill-wise ledger's opening balance broken up bill by bill (round s26).
//!
//! The currency FAQ
//! (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
//! 2026-11-30): for a party whose invoices of the previous year were raised "at different Foreign
//! Exchange Rates", bill-wise details can be entered "in foreign currency for the Opening Balance
//! of party master", each "with the Rate of Exchange so that the Opening Balance reflects in the
//! base currency", and the total can be broken up "into multiple bills". Rules kept here:
//!
//! - only a bill-wise ledger in the company's own currency has opening bills (a ledger kept in a
//!   foreign currency keeps no bills, [`crate::currency::check_ledger_currency`]);
//! - each bill has a name of its own on the ledger, a date before the books begin (an invoice of
//!   the previous year) and an amount above zero with its side;
//! - a bill in a foreign currency is worth its amount at its own rate to the nearest paisa
//!   ([`ledgerly_model::base_value`]); each bill may have its own rate, and the rule that a
//!   ledger kept in a currency opens at the master's rate of the day before the books begin is
//!   not applied to bills, whose rates the FAQ says differ;
//! - the opening balance is what the bills make: saving the bills sets the ledger's opening
//!   balance to their total, so the two never disagree, and altering the ledger's opening balance
//!   or turning off its bill-wise tracking while it has opening bills is refused;
//! - a bill that vouchers settle keeps its name, side and enough of its amount (round s110):
//!   without it their references point at nothing and no report of the party's bills can be drawn,
//!   so the change is refused, naming the voucher.

use std::collections::BTreeSet;

use ledgerly_core::{LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_model::{Books, Ledger, MasterSnapshot, OpeningBill, OpeningBills, base_value};
use ledgerly_store::Event;

use crate::EngineError;
use crate::currency::{check_amount, day_text};

fn invalid(field: impl Into<String>, reason: impl Into<String>) -> EngineError {
    EngineError::Invalid {
        field: field.into(),
        reason: reason.into(),
    }
}

/// Saves the bills `ledger`'s opening balance is made of and sets the opening balance to their
/// total, in one change. No bills removes the break-up and leaves the opening balance as it is.
///
/// # Errors
/// [`EngineError::NotFound`] for an unknown ledger or currency; [`EngineError::Invalid`] for a
/// ledger that is not bill-wise, a bill with no name, a name given twice, a date on or after the
/// day the books begin, a due date before the bill's, an amount of zero, or a foreign amount whose value is not the bill's
/// amount, or bills that no longer hold what vouchers settle on them; [`EngineError::Money`] on
/// overflow.
pub fn set_opening_bills(
    ledger: LedgerId,
    mut bills: Vec<OpeningBill>,
    books: &Books,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    for bill in &mut bills {
        // A voucher names the bill without the spaces typed round it.
        bill.name = bill.name.trim().to_owned();
    }
    let master = books
        .masters
        .ledgers
        .get(&ledger)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("ledger id {}", ledger.0),
        })?;
    let before = books.masters.opening_bills.get(&ledger);
    if bills.is_empty() {
        check_settled(master, None, Paise::ZERO, books)?;
        return Ok(Outcome::Value(
            before
                .map(|b| Event::MasterDeleted(MasterSnapshot::OpeningBills(b.clone())))
                .into_iter()
                .collect(),
        ));
    }
    if master.bill_wise.is_none() {
        return Err(invalid(
            format!("ledger '{}'", master.name),
            "only a ledger that keeps balances bill by bill has opening bills; turn bill-wise on \
             first",
        ));
    }
    let total = match check_bills(master, &bills, books)? {
        Outcome::Value(total) => total,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let after = OpeningBills { ledger, bills };
    check_settled(master, Some(&after), total, books)?;
    let mut events = Vec::new();
    let opening = SignedAmount::from_signed(total)?;
    if master.opening.to_signed()? != total {
        let mut altered = master.clone();
        altered.opening = opening;
        match crate::masters_accounts::alter_ledger(altered, books)? {
            Outcome::Value(e) => events.extend(e),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    }
    match before {
        None => events.push(Event::MasterCreated(MasterSnapshot::OpeningBills(after))),
        Some(b) if *b == after => {}
        Some(b) => events.push(Event::MasterAltered {
            before: MasterSnapshot::OpeningBills(b.clone()),
            after: MasterSnapshot::OpeningBills(after),
        }),
    }
    Ok(Outcome::Value(events))
}

/// Checks that every reference vouchers make to `master`'s bills still holds with `after` as its
/// opening bills and `total` as its opening balance. A party whose references are at fault already
/// is not held to it: entering its opening bills, a few at a time, is how they are put right.
fn check_settled(
    master: &Ledger,
    after: Option<&OpeningBills>,
    total: Paise,
    books: &Books,
) -> Result<(), EngineError> {
    if books.masters.opening_bills.get(&master.id) == after {
        return Ok(());
    }
    let mut changed = books.clone();
    match after {
        Some(bills) => changed
            .masters
            .opening_bills
            .insert(master.id, bills.clone()),
        None => changed.masters.opening_bills.remove(&master.id),
    };
    if let Some(l) = changed.masters.ledgers.get_mut(&master.id) {
        l.opening = SignedAmount::from_signed(total)?;
    }
    let before = crate::bills::bill_problems(books);
    let broken = crate::bills::bill_problems(&changed)
        .into_iter()
        .find(|p| !before.iter().any(|b| b.ledger == p.ledger));
    match broken {
        None => Ok(()),
        Some(p) => Err(invalid(
            format!("opening bills of '{}'", master.name),
            format!(
                "{} settles a bill these would no longer hold ({}); change that voucher first",
                p.object, p.reason
            ),
        )),
    }
}

/// Checks each bill and gives their total, Dr positive.
fn check_bills(
    master: &Ledger,
    bills: &[OpeningBill],
    books: &Books,
) -> Result<Outcome<Paise>, EngineError> {
    let begin = books.company.books_begin;
    let mut names = BTreeSet::new();
    let mut total = Paise::ZERO;
    for b in bills {
        let name = b.name.trim();
        let field = format!("opening bill '{name}' of '{}'", master.name);
        if name.is_empty() {
            return Err(invalid(
                format!("opening bills of '{}'", master.name),
                "a bill needs a name",
            ));
        }
        if !names.insert(name.to_owned()) {
            return Err(EngineError::Duplicate {
                what: format!("opening bill '{name}' on ledger '{}'", master.name),
            });
        }
        if b.date >= begin {
            return Err(invalid(
                field,
                format!(
                    "an opening bill is dated before the books begin on {}",
                    day_text(begin)
                ),
            ));
        }
        if let Some(due) = b.due_date.filter(|due| *due < b.date) {
            return Err(invalid(
                field,
                format!(
                    "the due date {} is before the bill's date {}",
                    day_text(due),
                    day_text(b.date)
                ),
            ));
        }
        if b.amount.amount.is_zero() || b.amount.amount.is_negative() {
            return Err(invalid(
                field,
                "the amount is not above zero; give it with its side, Dr or Cr",
            ));
        }
        if let Some(f) = &b.forex {
            if f.is_adjustment() {
                return Err(invalid(field, "a forex adjustment cannot open a bill"));
            }
            let currency =
                books
                    .masters
                    .currencies
                    .get(&f.currency)
                    .ok_or_else(|| EngineError::NotFound {
                        what: format!("currency id {}", f.currency.0),
                    })?;
            check_amount(&field, f, currency)?;
            let base = match base_value(f.amount, f.rate) {
                Outcome::Value(base) => base,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            if base != b.amount.amount {
                return Err(invalid(
                    field,
                    format!(
                        "{} {} at {} is {}, not {}",
                        currency.symbol,
                        f.amount,
                        f.rate.0,
                        base.to_rupees(),
                        b.amount.amount.to_rupees()
                    ),
                ));
            }
        }
        total = total.checked_add(b.amount.to_signed()?)?;
    }
    Ok(Outcome::Value(total))
}

/// Checks a ledger being altered against its opening bills, if it has any: it stays bill-wise
/// and its opening balance stays their total.
///
/// # Errors
/// [`EngineError::Invalid`] when bill-wise tracking is turned off or the opening balance is
/// changed while the ledger has opening bills; [`EngineError::Money`] on overflow.
pub fn check_ledger_opening(l: &Ledger, books: &Books) -> Result<(), EngineError> {
    let Some(entry) = books.masters.opening_bills.get(&l.id) else {
        return Ok(());
    };
    if l.bill_wise.is_none() {
        return Err(invalid(
            "bill-wise",
            format!(
                "'{}' has opening bills; remove them before turning bill-wise off",
                l.name
            ),
        ));
    }
    let mut total = Paise::ZERO;
    for b in &entry.bills {
        total = total.checked_add(b.amount.to_signed()?)?;
    }
    if l.opening.to_signed()? != total {
        return Err(invalid(
            "opening balance",
            format!(
                "the opening balance of '{}' is made of its opening bills; change the bills \
                 instead",
                l.name
            ),
        ));
    }
    Ok(())
}

/// Whether `ledger` is bill-wise with an opening balance that has no bill-by-bill break-up, so
/// its bills would be incomplete.
#[must_use]
pub fn opening_without_bills(books: &Books, ledger: &Ledger) -> bool {
    ledger.bill_wise.is_some()
        && !ledger.opening.amount.is_zero()
        && !books.masters.opening_bills.contains_key(&ledger.id)
}
