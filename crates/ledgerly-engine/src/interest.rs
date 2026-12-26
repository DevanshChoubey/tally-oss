//! Interest on a ledger's balance or on its bills (round s111).
//!
//! Sources, all read 2026-12-25:
//! - **P**: <https://help.tallysolutions.com/interest-calculation-tally/>
//! - **A**: <https://help.tallysolutions.com/docs/te9rel49/04_ADVANCED_FEATURES_IN_TALLY/01_Advanced_Accounting_Features_in_Tally/Interest_Calculations/Interest_Calculation_in_Advance_Mode.htm>
//! - **E**: <https://help.tallysolutions.com/docs/te9rel66/Advanced_Features/Advanced_Accounting_Features/Interest_Calculation_in_TallyERP.htm>
//! - **R**: <https://help.tallysolutions.com/view-interest-calculation-reports/>
//!
//! # The figure
//!
//! Interest is `balance x rate / 100 x days / days of the style`. **A** asks for the rate and then
//! for "the interest rate calculation period from the Interest Style list in the Per field": the
//! rate is for the period the style names. **P** gives each period its days: 30 for a 30-day month
//! and 365 for a 365-day year, "irrespective of the number of days" on the calendar; 30 or 31 for a
//! calendar month and "365 or 366 days, depending on the calendar year" for a calendar year. So a
//! day of a calendar year is counted over the days of the year it is in, and a stretch over the
//! turn of a year is worked out for each year.
//!
//! **Refused:** a February day in a calendar month. The page gives 30 or 31 days and says nothing
//! of a month that has 28 or 29.
//!
//! # The days
//!
//! Interest is counted day by day, up to and with the last day of the period. Which transactions
//! are in a day's balance is the user's setting, whose meaning **P** shows: with an invoice of
//! 50,000 and a receipt of 20,000 on one day, "you can include the invoice amount and exclude the
//! receipt for that day's interest calculation". So an amount whose own day is included is in that
//! day's balance, and one whose day is not is in the balance from the next day. With neither
//! included, from a bill of 1 January to its receipt on 31 January is 30 days: 2 to 31 January.
//!
//! # Bill by bill
//!
//! "Interest is calculated individually for each invoice based on its outstanding period" (**P**),
//! and "if part of the amount is settled, the interest is calculated on the remaining balance"
//! (**E**). A rate given by days past the due date starts on that day: "interest will be calculated
//! at 5% starting from 10th day after due date and at 10% starting from 60th day after due date"
//! (**E**), where the second rate takes the place of the first. A bill without a due date is
//! refused under such a rate.
//!
//! An amount on account belongs to no bill, and no page says what interest it bears when interest is
//! bill by bill. When it is on a side that bears interest it is refused, and with it the ledger's
//! total. On the other side it bears none and takes nothing off a bill's interest.
//!
//! # Rounding
//!
//! The user chooses a method (**A**: "rounded off normally or upward or downward") and the amount
//! to round to. It is applied to each line, a stretch of days at one balance and one rate, so that
//! the lines add up to the total (our choice, printed under the report: **E** gives each rate its
//! own rounding, and no page says more). With no rounding, a line that is not a whole number of
//! paise is refused.
//!
//! # Not worked out
//!
//! A ledger kept in a foreign currency and a bill in one (no page says in which currency the
//! interest is), interest on the bank's dates, and interest on interest.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, DrCr, LedgerId, MoneyError, Outcome, Paise, Period, Rate, SignedAmount, Unsupported,
};
use ledgerly_model::{
    Books, InterestBalances, InterestBasis, InterestRate, InterestRounding, InterestRoundingMethod,
    InterestStyle, InterestTerms, Ledger, Nature, Posting, RateStart, ReservedGroup,
};

use crate::EngineError;
use crate::bills::{BillHistory, BillIndex, BillMove};
use crate::credit_limit::{counts, takes_credit_terms};

/// What a refusal names.
const WHAT: &str = "interest";

/// A stretch of days at one balance and one rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterestLine {
    /// The first day counted.
    pub first: Date,
    /// The last day counted.
    pub last: Date,
    /// How many days, both counted.
    pub days: i64,
    /// The balance of those days.
    pub balance: SignedAmount,
    /// The percentage for the period of `style`.
    pub percent: Rate,
    /// The period the percentage is for.
    pub style: InterestStyle,
    /// The interest, on the side of the balance; or why it is not worked out.
    pub interest: Outcome<SignedAmount>,
}

/// The interest of one bill, or of the balance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterestPart {
    /// The bill; `None` for the balance or the amounts on account.
    pub bill: Option<String>,
    /// Its lines, in date order; or why it has none.
    pub lines: Outcome<Vec<InterestLine>>,
}

/// The interest of one ledger over a period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerInterest {
    /// The ledger.
    pub ledger: LedgerId,
    /// Its name.
    pub name: String,
    /// Its balance at the end of the period.
    pub closing: SignedAmount,
    /// What bears interest: the balance, or the bills by date and then the amounts on account.
    pub parts: Vec<InterestPart>,
    /// The interest on debit balances, which the ledger owes the company.
    pub receivable: Outcome<Paise>,
    /// The interest on credit balances, which the company owes.
    pub payable: Outcome<Paise>,
}

fn refused(reason: impl Into<String>) -> Unsupported {
    Unsupported {
        what: WHAT.to_owned(),
        reason: reason.into(),
    }
}

/// The reserved groups `ledger` sits under and the nature of its primary group.
fn place(books: &Books, ledger: &Ledger) -> (Vec<ReservedGroup>, Option<Nature>) {
    let mut above = Vec::new();
    let mut nature = None;
    let mut current = ledger.group;
    // The hop bound stops a cyclic chart.
    for _ in 0..=books.masters.groups.len() {
        let Some(group) = current.and_then(|id| books.masters.groups.get(&id)) else {
            break;
        };
        above.extend(group.reserved);
        nature = group.nature.or(nature);
        current = group.parent;
    }
    (above, nature)
}

/// Whether `ledger` has a balance that can bear interest: "any ledger account" (**E**) that
/// carries one from year to year, so not an income or expense, the stock in hand or the Profit &
/// Loss A/c.
#[must_use]
pub fn takes_interest(books: &Books, ledger: &Ledger) -> bool {
    let (above, nature) = place(books, ledger);
    matches!(nature, Some(Nature::Asset | Nature::Liability))
        && !above.contains(&ReservedGroup::StockInHand)
}

/// The side that adds to the balance of `ledger`, where its group tells: a debit for a customer,
/// a loan given or a deposit, a credit for a supplier or a loan taken.
fn adding_side(books: &Books, ledger: &Ledger) -> Option<DrCr> {
    let (above, _) = place(books, ledger);
    let under = |groups: &[ReservedGroup]| above.iter().any(|g| groups.contains(g));
    if under(&[
        ReservedGroup::SundryDebtors,
        ReservedGroup::LoansAndAdvancesAsset,
        ReservedGroup::Deposits,
    ]) {
        return Some(DrCr::Dr);
    }
    // A bank overdraft sits under Loans too, but money is paid in and out of it as in a bank.
    (under(&[ReservedGroup::SundryCreditors, ReservedGroup::Loans])
        && !under(&[ReservedGroup::BankOd]))
    .then_some(DrCr::Cr)
}

/// `terms` in order ([`InterestTerms::checked`]), once it is known that they can be used on
/// `ledger`.
///
/// # Errors
/// [`EngineError::Invalid`] naming the ledger, with the reason.
pub fn check_terms(
    books: &Books,
    ledger: &Ledger,
    terms: &InterestTerms,
) -> Result<InterestTerms, EngineError> {
    let invalid = |reason: &str| {
        Err(EngineError::Invalid {
            field: format!("interest of '{}'", ledger.name),
            reason: reason.to_owned(),
        })
    };
    let terms = match terms.clone().checked() {
        Ok(terms) => terms,
        Err(reason) => return invalid(&reason),
    };
    if !takes_interest(books, ledger) {
        return invalid(
            "only a ledger under assets or liabilities, other than stock, bears interest",
        );
    }
    if books.masters.ledger_currencies.contains_key(&ledger.id) {
        return invalid(
            "the ledger is kept in a foreign currency, and no page read says in which currency its \
             interest is",
        );
    }
    match terms.basis {
        InterestBasis::Bills => {
            if !takes_credit_terms(books, ledger) || ledger.bill_wise.is_none() {
                return invalid(
                    "interest bill by bill needs a ledger under Sundry Debtors or Sundry Creditors \
                     that keeps balances bill by bill",
                );
            }
        }
        InterestBasis::Balance => {
            if terms.count_day_added != terms.count_day_deducted
                && adding_side(books, ledger).is_none()
            {
                return invalid(
                    "for this ledger's group it is not known which side adds to the balance; \
                     include the transaction date for both amounts added and deducted, or for \
                     neither",
                );
            }
        }
    }
    Ok(terms)
}

/// A rate with the first day it is in force; `None` from the start.
type Dated = (Option<Date>, InterestRate);

fn plus_days(date: Date, days: u32) -> Result<Date, EngineError> {
    date.checked_add(time::Duration::days(i64::from(days)))
        .ok_or_else(|| EngineError::Invalid {
            field: WHAT.to_owned(),
            reason: format!("{days} days after {date} is outside the supported calendar"),
        })
}

/// The day an amount dated `date` is first in the balance.
fn effective(date: Date, own_day: bool) -> Result<Date, EngineError> {
    if own_day {
        Ok(date)
    } else {
        plus_days(date, 1)
    }
}

/// Sums amounts by the day they are first in the balance.
fn by_day(
    moves: impl IntoIterator<Item = Result<(Date, Paise), EngineError>>,
) -> Result<BTreeMap<Date, Paise>, EngineError> {
    let mut out: BTreeMap<Date, Paise> = BTreeMap::new();
    for one in moves {
        let (day, amount) = one?;
        let sum = out.entry(day).or_insert(Paise::ZERO);
        *sum = sum.checked_add(amount)?;
    }
    out.retain(|_, sum| !sum.is_zero());
    Ok(out)
}

/// How the lines are drawn: which balances bear interest, and the rounding.
#[derive(Clone, Copy)]
struct Rules {
    balances: InterestBalances,
    rounding: Option<InterestRounding>,
}

impl Rules {
    fn bears(self, side: DrCr) -> bool {
        match (self.balances, side) {
            (InterestBalances::All, DrCr::Dr | DrCr::Cr)
            | (InterestBalances::Debit, DrCr::Dr)
            | (InterestBalances::Credit, DrCr::Cr) => true,
            (InterestBalances::Debit, DrCr::Cr) | (InterestBalances::Credit, DrCr::Dr) => false,
        }
    }
}

/// The lines of a balance that starts at `opening` and changes as `changes` say, over `days`.
fn lines(
    opening: Paise,
    changes: &BTreeMap<Date, Paise>,
    rates: &[Dated],
    days: Period,
    rules: Rules,
) -> Result<Vec<InterestLine>, EngineError> {
    let mut starts = BTreeSet::from([days.from()]);
    starts.extend(changes.keys().copied().filter(|d| days.contains(*d)));
    starts.extend(
        rates
            .iter()
            .filter_map(|(d, _)| *d)
            .filter(|d| days.contains(*d)),
    );
    let starts: Vec<Date> = starts.into_iter().collect();
    let mut out = Vec::new();
    let mut changes = changes.iter().peekable();
    let mut balance = opening;
    for (at, first) in starts.iter().enumerate() {
        let last = match starts.get(at.saturating_add(1)) {
            Some(next) => next.previous_day().unwrap_or(*next),
            None => days.to(),
        };
        while let Some((_, change)) = changes.next_if(|(day, _)| *day <= first) {
            balance = balance.checked_add(*change)?;
        }
        let in_force = rates
            .iter()
            .rev()
            .find(|(start, _)| start.is_none_or(|start| start <= *first));
        let Some((_, rate)) = in_force else { continue };
        let balance = SignedAmount::from_signed(balance)?;
        if balance.amount.is_zero() || rate.percent.0.is_zero() || !rules.bears(balance.side) {
            continue;
        }
        let interest = match share(*first, last, rate.style) {
            Err(why) => Outcome::Unsupported(refused(why)),
            Ok(share) => {
                amount(balance.amount, rate.percent, share, rules.rounding)?.map(|amount| {
                    SignedAmount {
                        amount,
                        side: balance.side,
                    }
                })
            }
        };
        out.push(InterestLine {
            first: *first,
            last,
            days: day_count(*first, last),
            balance,
            percent: rate.percent,
            style: rate.style,
            interest,
        });
    }
    Ok(out)
}

/// The days from `first` to `last`, both counted.
fn day_count(first: Date, last: Date) -> i64 {
    (last - first).whole_days().saturating_add(1)
}

/// The part of the style's period the days from `first` to `last` are, as a numerator and a
/// denominator; or why it is not known.
fn share(first: Date, last: Date, style: InterestStyle) -> Result<(i64, i64), &'static str> {
    let days = day_count(first, last);
    match style {
        InterestStyle::ThirtyDayMonth => Ok((days, 30)),
        InterestStyle::Year365 => Ok((days, 365)),
        InterestStyle::CalendarYear => {
            // d1/365 + d2/366 = (d1 x 366 + d2 x 365) / (365 x 366).
            let mut top: i64 = 0;
            let mut from = first;
            while from <= last {
                let end = Date::from_calendar_date(from.year(), time::Month::December, 31)
                    .map_or(last, |end| end.min(last));
                let weight = if time::util::is_leap_year(from.year()) {
                    365
                } else {
                    366
                };
                top = top.saturating_add(day_count(from, end).saturating_mul(weight));
                let Some(next) = end.next_day() else { break };
                from = next;
            }
            Ok((top, 365 * 366))
        }
        InterestStyle::CalendarMonth => {
            // d1/30 + d2/31 = (d1 x 31 + d2 x 30) / (30 x 31).
            let mut top: i64 = 0;
            let mut from = first;
            while from <= last {
                let length = from.month().length(from.year());
                let weight = match length {
                    30 => 31,
                    31 => 30,
                    _ => {
                        return Err(
                            "these days are partly in February: a calendar month is 30 or 31 days \
                             in the help, and nothing read says how a month of 28 or 29 is \
                             counted; use the 30-day month or a year",
                        );
                    }
                };
                let end = from.replace_day(length).map_or(last, |end| end.min(last));
                top = top.saturating_add(day_count(from, end).saturating_mul(weight));
                let Some(next) = end.next_day() else { break };
                from = next;
            }
            Ok((top, 30 * 31))
        }
    }
}

/// `balance x percent / 100 x share`, rounded as `rounding` says; refused when it is not a whole
/// number of paise and there is no rounding.
fn amount(
    balance: Paise,
    percent: Rate,
    (top, bottom): (i64, i64),
    rounding: Option<InterestRounding>,
) -> Result<Outcome<Paise>, MoneyError> {
    let percent = percent.0.normalize();
    // Exact: percent = mantissa / 10^scale, so interest = numerator / denominator paise.
    let numerator = i128::from(balance.get())
        .checked_mul(percent.mantissa())
        .and_then(|n| n.checked_mul(i128::from(top)));
    let denominator = 10_i128
        .checked_pow(percent.scale())
        .and_then(|d| d.checked_mul(100))
        .and_then(|d| d.checked_mul(i128::from(bottom)));
    let (Some(numerator), Some(denominator)) = (numerator, denominator) else {
        return Err(MoneyError::Overflow);
    };
    let step = i128::from(rounding.map_or(1, |r| r.limit.get()));
    let unit = denominator.checked_mul(step).ok_or(MoneyError::Overflow)?;
    let whole = numerator.checked_div(unit).ok_or(MoneyError::Overflow)?;
    let rest = numerator.checked_rem(unit).ok_or(MoneyError::Overflow)?;
    let more = match rounding.map(|r| r.method) {
        _ if rest == 0 => 0,
        None => {
            return Ok(Outcome::Unsupported(refused(
                "it is not a whole number of paise, and the ledger has no rounding; choose how its \
                 interest is rounded",
            )));
        }
        Some(InterestRoundingMethod::Downward) => 0,
        Some(InterestRoundingMethod::Upward) => 1,
        Some(InterestRoundingMethod::Normal) => {
            // Half or more goes up: rest >= unit - rest, without doubling.
            i128::from(rest >= unit.saturating_sub(rest))
        }
    };
    let paise = whole
        .checked_add(more)
        .and_then(|steps| steps.checked_mul(step))
        .and_then(|paise| i64::try_from(paise).ok())
        .ok_or(MoneyError::Overflow)?;
    Ok(Outcome::Value(Paise::new(paise)))
}

/// The rates of a balance, or of a bill due on `due`; `None` when they need a due date it lacks.
fn dated(rates: &[InterestRate], due: Option<Date>) -> Result<Option<Vec<Dated>>, EngineError> {
    let mut out = Vec::with_capacity(rates.len());
    for rate in rates {
        let start = match rate.start {
            RateStart::Always => None,
            RateStart::On(day) => Some(day),
            RateStart::PastDue(days) => match due {
                Some(due) => Some(plus_days(due, days)?),
                None => return Ok(None),
            },
        };
        out.push((start, *rate));
    }
    Ok(Some(out))
}

/// The interest of one bill; `None` when it bears none in `days`.
fn bill_part(
    bill: BillHistory,
    terms: &InterestTerms,
    days: Period,
    rules: Rules,
) -> Result<Option<InterestPart>, EngineError> {
    let opened = effective(bill.date, terms.count_day_added)?;
    let changes = by_day(bill.moves.iter().map(|m| {
        if m.opens {
            return Ok((effective(m.date, terms.count_day_added)?, m.amount));
        }
        let day = effective(m.date, terms.count_day_deducted)?;
        // A bill settled on its own day is never owed the other way for that day, whatever days
        // are included.
        let day = if m.date >= bill.date {
            day.max(opened)
        } else {
            day
        };
        Ok((day, m.amount))
    }))?;
    let rates = dated(&terms.rates, bill.due)?;
    let refusal = match &rates {
        None => Some(
            "the bill has no due date, and interest starts by days past it; give the bill a due \
             date",
        ),
        Some(_) if bill.in_forex => Some(
            "the bill is in a foreign currency, and no page read says in which currency its \
             interest is",
        ),
        Some(_) => None,
    };
    // Without a due date it is refused if any rate could fall on it.
    let rates = rates.unwrap_or_else(|| terms.rates.iter().map(|r| (None, *r)).collect());
    let lines = lines(Paise::ZERO, &changes, &rates, days, rules)?;
    if lines.is_empty() {
        return Ok(None);
    }
    Ok(Some(InterestPart {
        bill: Some(bill.name),
        lines: match refusal {
            Some(why) => Outcome::Unsupported(refused(why)),
            None => Outcome::Value(lines),
        },
    }))
}

/// The refusal of the amounts on account, when they stand on a side that bears interest.
fn on_account_part(
    moves: &[BillMove],
    terms: &InterestTerms,
    days: Period,
    rules: Rules,
) -> Result<Option<InterestPart>, EngineError> {
    let changes = by_day(moves.iter().map(|m| Ok((m.date, m.amount))))?;
    let rates: Vec<Dated> = terms.rates.iter().map(|r| (None, *r)).collect();
    if lines(Paise::ZERO, &changes, &rates, days, rules)?.is_empty() {
        return Ok(None);
    }
    Ok(Some(InterestPart {
        bill: None,
        lines: Outcome::Unsupported(refused(
            "amounts kept on account belong to no bill, and nothing read says what interest they \
             bear when interest is bill by bill; set them against bills",
        )),
    }))
}

/// The interest on the ledger's balance.
fn balance_part(
    books: &Books,
    own: &[&Posting],
    ledger: &Ledger,
    terms: &InterestTerms,
    days: Period,
    rules: Rules,
) -> Result<InterestPart, EngineError> {
    let adding = adding_side(books, ledger);
    let mut moves = Vec::new();
    for p in own {
        if counts(
            books,
            p.type_id,
            p.status,
            p.date,
            Some(days.to()),
            days.to(),
        )? {
            // Without a known side the two settings are the same (`check_terms`).
            let own_day = if adding.is_none_or(|side| p.amount.side == side) {
                terms.count_day_added
            } else {
                terms.count_day_deducted
            };
            moves.push(Ok((effective(p.date, own_day)?, p.amount.to_signed()?)));
        }
    }
    let rates = dated(&terms.rates, None)?.unwrap_or_default();
    Ok(InterestPart {
        bill: None,
        lines: Outcome::Value(lines(
            ledger.opening.to_signed()?,
            &by_day(moves)?,
            &rates,
            days,
            rules,
        )?),
    })
}

/// The interest of `parts` on `side`; the refusal of a bill refuses every side that bears interest,
/// since what is not worked out may be on either.
fn total(parts: &[InterestPart], side: DrCr, rules: Rules) -> Result<Outcome<Paise>, MoneyError> {
    if !rules.bears(side) {
        return Ok(Outcome::Value(Paise::ZERO));
    }
    let mut sum = Paise::ZERO;
    for part in parts {
        let lines = match &part.lines {
            Outcome::Value(lines) => lines,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
        };
        for line in lines.iter().filter(|l| l.balance.side == side) {
            match &line.interest {
                Outcome::Value(interest) => sum = sum.checked_add(interest.amount)?,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
            }
        }
    }
    Ok(Outcome::Value(sum))
}

/// The books read once for the interest of several ledgers, so that a report over every party does
/// not read all the postings and vouchers again for each (round s111).
#[derive(Debug)]
pub struct InterestBooks<'a> {
    books: &'a Books,
    /// The postings of each ledger, in book order.
    postings: BTreeMap<LedgerId, Vec<&'a Posting>>,
    /// The vouchers of the ledgers whose interest is bill by bill.
    bills: Option<BillIndex<'a>>,
}

impl<'a> InterestBooks<'a> {
    /// Reads `books` for `ledgers`, each with what its interest is worked out on.
    #[must_use]
    pub fn of(books: &'a Books, ledgers: &BTreeMap<LedgerId, InterestBasis>) -> Self {
        let mut postings: BTreeMap<LedgerId, Vec<&Posting>> =
            ledgers.keys().map(|id| (*id, Vec::new())).collect();
        for p in &books.postings {
            if let Some(own) = postings.get_mut(&p.ledger) {
                own.push(p);
            }
        }
        let by_bill: BTreeSet<LedgerId> = ledgers
            .iter()
            .filter(|(_, basis)| **basis == InterestBasis::Bills)
            .map(|(id, _)| *id)
            .collect();
        InterestBooks {
            books,
            postings,
            bills: (!by_bill.is_empty()).then(|| BillIndex::of(books, &by_bill)),
        }
    }

    /// The interest of `ledger`, one of those read, under `terms` over `period`: as
    /// [`ledger_interest`].
    ///
    /// # Errors
    /// As [`ledger_interest`]; [`EngineError::Invalid`] for a ledger, or a basis, that was not
    /// read.
    pub fn interest(
        &self,
        ledger: LedgerId,
        terms: &InterestTerms,
        period: Period,
    ) -> Result<LedgerInterest, EngineError> {
        let not_read = || EngineError::Invalid {
            field: WHAT.to_owned(),
            reason: format!("the books were not read for ledger id {}", ledger.0),
        };
        let books = self.books;
        let master = books
            .masters
            .ledgers
            .get(&ledger)
            .ok_or_else(|| EngineError::NotFound {
                what: format!("ledger id {}", ledger.0),
            })?;
        let terms = &check_terms(books, master, terms)?;
        let own = self.postings.get(&ledger).ok_or_else(not_read)?;
        let mut closing = master.opening.to_signed()?;
        for p in own {
            if counts(
                books,
                p.type_id,
                p.status,
                p.date,
                Some(period.to()),
                period.to(),
            )? {
                closing = closing.checked_add(p.amount.to_signed()?)?;
            }
        }
        let rules = Rules {
            balances: terms.balances,
            rounding: terms.rounding,
        };
        let mut parts = Vec::new();
        // A period that ends before the books begin has no day to count.
        if let Ok(days) = Period::new(period.from().max(books.company.books_begin), period.to()) {
            match terms.basis {
                InterestBasis::Balance => {
                    parts.push(balance_part(books, own, master, terms, days, rules)?);
                }
                InterestBasis::Bills => {
                    let index = self.bills.as_ref().ok_or_else(not_read)?;
                    let bills = index.histories(ledger, days.to())?;
                    for bill in bills.bills {
                        if !terms.free_bills.contains(&bill.name) {
                            parts.extend(bill_part(bill, terms, days, rules)?);
                        }
                    }
                    parts.extend(on_account_part(&bills.on_account, terms, days, rules)?);
                }
            }
        }
        Ok(LedgerInterest {
            ledger,
            name: master.name.clone(),
            closing: SignedAmount::from_signed(closing)?,
            receivable: total(&parts, DrCr::Dr, rules)?,
            payable: total(&parts, DrCr::Cr, rules)?,
            parts,
        })
    }
}

/// The interest of `ledger` under `terms` over `period`, from the day the books begin at the
/// earliest. See the module note for the rules.
///
/// # Errors
/// [`EngineError::NotFound`] when the ledger does not exist; [`EngineError::Invalid`] when the
/// terms cannot be used on it ([`check_terms`]) or its bills cannot be read
/// ([`crate::bills::open_bills`]); [`EngineError::Money`] on overflow.
pub fn ledger_interest(
    books: &Books,
    ledger: LedgerId,
    terms: &InterestTerms,
    period: Period,
) -> Result<LedgerInterest, EngineError> {
    InterestBooks::of(books, &BTreeMap::from([(ledger, terms.basis)]))
        .interest(ledger, terms, period)
}
