//! Currency masters and their rates of exchange (round s26).
//!
//! Rules, from the currency creation page
//! (<https://help.tallysolutions.com/create-alter-or-delete-currencies/>, read 2026-11-30):
//!
//! - the Symbol "must be unique" and the Formal name allows no duplicates; the company's own
//!   currency (`₹`, `INR`) holds one of each, so a foreign currency cannot take them;
//! - the ISO Currency Code is "a three-letter alphabetic identifier";
//! - the No. of decimal places for amounts in words is "equal to or lesser than" the Number of
//!   decimal places;
//! - a currency used in transactions, in a master or in a ledger's opening balance cannot be
//!   deleted.
//!
//! Rates of exchange (<https://help.tallysolutions.com/set-up-forex-rates/>, read 2026-11-30) are
//! given per date, and may be altered "multiple times in a day": one entry per date is kept, and
//! saving rates for a date replaces that date's entry.

use ledgerly_core::{CurrencyId, Date, Outcome, Rate};
use ledgerly_model::{
    Books, Currency, ForexAmount, LedgerCurrency, MasterSnapshot, RateOfExchange, Voucher,
    base_value,
};
use ledgerly_store::Event;

use crate::EngineError;

/// The symbol of the company's own currency, which no foreign currency may take.
pub const BASE_SYMBOL: &str = "₹";
/// The formal name of the company's own currency, which no foreign currency may take.
pub const BASE_FORMAL_NAME: &str = "INR";
/// Largest number of decimal places an amount can carry (the scale limit of `Decimal`).
const MAX_DECIMALS: u8 = 28;

fn invalid(field: &str, reason: impl Into<String>) -> EngineError {
    EngineError::Invalid {
        field: field.to_owned(),
        reason: reason.into(),
    }
}

fn key(s: &str) -> String {
    s.trim().to_lowercase()
}

fn check_rate(field: &str, rate: Option<Rate>, date: Date) -> Result<(), EngineError> {
    match rate {
        Some(r) if r.0 <= ledgerly_core::Decimal::ZERO => Err(invalid(
            field,
            format!("the rate for {date} is not above zero; enter a rate or leave it blank"),
        )),
        Some(_) | None => Ok(()),
    }
}

fn check_rates(rates: &[RateOfExchange]) -> Result<(), EngineError> {
    for pair in rates.windows(2) {
        if let [a, b] = pair
            && a.date >= b.date
        {
            return Err(invalid(
                "rates of exchange",
                format!(
                    "the rates must be in date order with one entry per date ({} then {})",
                    a.date, b.date
                ),
            ));
        }
    }
    for r in rates {
        if r.standard.is_none()
            && r.selling.is_none()
            && r.buying.is_none()
            && r.tt_buying.is_none()
        {
            return Err(invalid(
                "rates of exchange",
                format!(
                    "the entry for {} has no rate; enter one or remove the date",
                    r.date
                ),
            ));
        }
        check_rate("standard rate", r.standard, r.date)?;
        check_rate("selling rate", r.selling, r.date)?;
        check_rate("buying rate", r.buying, r.date)?;
        check_rate("TT buying rate", r.tt_buying, r.date)?;
    }
    Ok(())
}

fn check_currency(c: &Currency, books: &Books) -> Result<(), EngineError> {
    let symbol = c.symbol.trim();
    if symbol.is_empty() {
        return Err(invalid("symbol", "the symbol is empty; enter one"));
    }
    if c.formal_name.trim().is_empty() {
        return Err(invalid(
            "formal name",
            "the formal name is empty; enter one",
        ));
    }
    if symbol == BASE_SYMBOL {
        return Err(EngineError::Duplicate {
            what: format!("symbol '{symbol}' (the company's own currency)"),
        });
    }
    if key(&c.formal_name) == key(BASE_FORMAL_NAME) {
        return Err(EngineError::Duplicate {
            what: format!(
                "formal name '{}' (the company's own currency)",
                c.formal_name.trim()
            ),
        });
    }
    let iso = c.iso_code.trim();
    if !iso.is_empty() && (iso.len() != 3 || !iso.chars().all(|ch| ch.is_ascii_alphabetic())) {
        return Err(invalid(
            "ISO currency code",
            format!("'{iso}' is not three letters; enter a code such as USD, or leave it blank"),
        ));
    }
    if c.decimal_places > MAX_DECIMALS {
        return Err(invalid(
            "number of decimal places",
            format!("{} is more than {MAX_DECIMALS}", c.decimal_places),
        ));
    }
    if c.words_decimal_places > c.decimal_places {
        return Err(invalid(
            "decimal places for amounts in words",
            format!(
                "{} is more than the number of decimal places ({}); it must be equal or less",
                c.words_decimal_places, c.decimal_places
            ),
        ));
    }
    for other in books.masters.currencies.values().filter(|o| o.id != c.id) {
        if other.symbol.trim() == symbol {
            return Err(EngineError::Duplicate {
                what: format!("currency symbol '{symbol}'"),
            });
        }
        if key(&other.formal_name) == key(&c.formal_name) {
            return Err(EngineError::Duplicate {
                what: format!("currency '{}'", c.formal_name.trim()),
            });
        }
    }
    check_rates(&c.rates)
}

/// Whether a voucher uses `id`: a line or a bill allocation in that currency.
pub(crate) fn voucher_uses(v: &Voucher, id: CurrencyId) -> bool {
    v.rare.forex.iter().any(|f| f.amount.currency == id)
}

/// The first master that uses `id`, named for the user.
fn master_user(books: &Books, id: CurrencyId) -> Option<String> {
    let kept = books
        .masters
        .ledger_currencies
        .values()
        .find(|l| l.currency == id || l.opening.is_some_and(|f| f.currency == id))
        .map(|l| l.ledger);
    let billed = || {
        books
            .masters
            .opening_bills
            .values()
            .find(|o| {
                o.bills
                    .iter()
                    .any(|b| b.forex.is_some_and(|f| f.currency == id))
            })
            .map(|o| o.ledger)
    };
    kept.or_else(billed).map(|ledger| {
        books.masters.ledgers.get(&ledger).map_or_else(
            || format!("ledger id {}", ledger.0),
            |m| format!("ledger '{}'", m.name),
        )
    })
}

/// Create a currency.
///
/// # Errors
/// [`EngineError::Duplicate`] for a taken id, symbol or formal name (the company's own `₹` and
/// `INR` included); [`EngineError::Invalid`] for an empty symbol or name, an ISO code that is not
/// three letters, more decimal places in words than in amounts, or rates out of date order or
/// not above zero.
pub fn create_currency(c: Currency, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError> {
    if books.masters.currencies.contains_key(&c.id) {
        return Err(EngineError::Duplicate {
            what: format!("currency id {}", c.id.0),
        });
    }
    check_currency(&c, books)?;
    Ok(Outcome::Value(vec![Event::MasterCreated(
        MasterSnapshot::Currency(c),
    )]))
}

/// Alter a currency, its rates of exchange included.
///
/// # Errors
/// As [`create_currency`], plus [`EngineError::NotFound`] when it does not exist.
pub fn alter_currency(c: Currency, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError> {
    let before = books
        .masters
        .currencies
        .get(&c.id)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("currency id {}", c.id.0),
        })?;
    check_currency(&c, books)?;
    if *before == c {
        return Ok(Outcome::Value(Vec::new()));
    }
    Ok(Outcome::Value(vec![Event::MasterAltered {
        before: MasterSnapshot::Currency(before.clone()),
        after: MasterSnapshot::Currency(c),
    }]))
}

/// Delete a currency.
///
/// # Errors
/// [`EngineError::NotFound`] when it does not exist; [`EngineError::InUse`] when vouchers use it;
/// [`EngineError::InUseByMaster`] when a ledger is kept in it or has an opening balance in it.
pub fn delete_currency(id: CurrencyId, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError> {
    let c = books
        .masters
        .currencies
        .get(&id)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("currency id {}", id.0),
        })?;
    let vouchers = books
        .vouchers
        .values()
        .filter(|v| voucher_uses(v, id))
        .count();
    if vouchers > 0 {
        return Err(EngineError::InUse { vouchers });
    }
    if let Some(by) = master_user(books, id) {
        return Err(EngineError::InUseByMaster {
            what: format!("currency '{}'", c.formal_name),
            by,
        });
    }
    Ok(Outcome::Value(vec![Event::MasterDeleted(
        MasterSnapshot::Currency(c.clone()),
    )]))
}

/// The rates of one currency on one date, as the Rate of Exchange screen of all currencies
/// enters them (Std Rate, Selling Rate, Buying Rate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatedRates {
    /// The currency.
    pub currency: CurrencyId,
    /// Standard rate, or blank.
    pub standard: Option<Rate>,
    /// Selling rate, or blank.
    pub selling: Option<Rate>,
    /// Buying rate, or blank.
    pub buying: Option<Rate>,
    /// The State Bank of India's telegraphic transfer buying rate TDS is worked at (round s50;
    /// Income-tax Rules, rule 207), or blank.
    pub tt_buying: Option<Rate>,
}

/// Save the rates of exchange of several currencies for one date: each currency's entry for
/// `date` is replaced, and a currency given no rate at all loses its entry for that date. One
/// alteration per currency that changes; a refusal of any saves none.
///
/// # Errors
/// [`EngineError::NotFound`] for a currency that does not exist; [`EngineError::Duplicate`] when
/// a currency is listed twice; [`EngineError::Invalid`] for a rate not above zero.
pub fn set_rates_of_exchange(
    date: Date,
    rates: &[DatedRates],
    books: &Books,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    let mut events = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for r in rates {
        if !seen.insert(r.currency) {
            return Err(EngineError::Duplicate {
                what: format!("currency id {} in the rates for {date}", r.currency.0),
            });
        }
        let before =
            books
                .masters
                .currencies
                .get(&r.currency)
                .ok_or_else(|| EngineError::NotFound {
                    what: format!("currency id {}", r.currency.0),
                })?;
        let mut after = before.clone();
        after.rates.retain(|e| e.date != date);
        if r.standard.is_some()
            || r.selling.is_some()
            || r.buying.is_some()
            || r.tt_buying.is_some()
        {
            let at = after.rates.partition_point(|e| e.date < date);
            after.rates.insert(
                at,
                RateOfExchange {
                    date,
                    standard: r.standard,
                    selling: r.selling,
                    buying: r.buying,
                    tt_buying: r.tt_buying,
                },
            );
        }
        check_currency(&after, books)?;
        if after != *before {
            events.push(Event::MasterAltered {
                before: MasterSnapshot::Currency(before.clone()),
                after: MasterSnapshot::Currency(after),
            });
        }
    }
    Ok(Outcome::Value(events))
}

/// Checks a ledger against the currency it is kept in, if any: no bill-wise tracking (the forex
/// FAQ: "maintaining bill-wise details is available only for the base currency"), and an
/// opening balance given in that currency whose base value is the ledger's opening balance.
///
/// # Errors
/// [`EngineError::NotFound`] for a currency that does not exist; [`EngineError::Invalid`] for a
/// bill-wise ledger, a missing, negative or mismatched foreign opening balance, or more decimal
/// places than the currency has.
pub fn check_ledger_currency(
    l: &ledgerly_model::Ledger,
    entry: Option<&LedgerCurrency>,
    books: &Books,
) -> Result<Outcome<()>, EngineError> {
    let Some(entry) = entry else {
        return Ok(Outcome::Value(()));
    };
    let currency = books
        .masters
        .currencies
        .get(&entry.currency)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("currency id {}", entry.currency.0),
        })?;
    if entry.ledger != l.id {
        return Err(invalid("ledger currency", "the entry names another ledger"));
    }
    if l.bill_wise.is_some() {
        return Err(invalid(
            "bill-wise",
            format!(
                "'{}' is kept in {}; bill-by-bill balances are kept only for ledgers in the \
                 company's own currency",
                l.name, currency.formal_name
            ),
        ));
    }
    match (entry.opening, l.opening.amount.is_zero()) {
        (None, true) => Ok(Outcome::Value(())),
        (None, false) => Err(invalid(
            "opening balance",
            format!(
                "'{}' is kept in {}; enter its opening balance in {} with the rate",
                l.name, currency.formal_name, currency.symbol
            ),
        )),
        (Some(_), true) => Err(invalid(
            "opening balance",
            format!(
                "'{}' has no opening balance, so it has none in {}",
                l.name, currency.symbol
            ),
        )),
        (Some(f), false) => {
            check_amount("opening balance", &f, currency)?;
            let worth = base_value(f.amount, f.rate).and_then(|base| {
                if base == l.opening.amount {
                    Outcome::Value(())
                } else {
                    Outcome::unsupported(
                        "opening balance in a foreign currency",
                        format!(
                            "{} {} at {} is {} in the company's currency, not the opening \
                             balance {}",
                            currency.symbol,
                            f.amount,
                            f.rate.0,
                            base.to_rupees(),
                            l.opening.amount.to_rupees()
                        ),
                    )
                }
            });
            // The opening's worth is checked before its rate, so an opening that is not worth
            // the ledger's opening balance is named as that, whatever the master's rates.
            if let Outcome::Value(()) = worth {
                check_opening_rate(l, &f, currency, books)?;
            }
            Ok(worth)
        }
    }
}

/// The currency FAQ ("How to Specify Opening Balance of ledger configured with foreign
/// currency?", <https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>,
/// read 2026-11-30): the rate of exchange in the currency master "as on the date previous to the
/// Books beginning from date" should be the rate of the ledger's opening balance. The page names
/// the master's rate without saying which of the three, so the opening's rate must be one of the
/// rates in force that day.
fn check_opening_rate(
    l: &ledgerly_model::Ledger,
    f: &ForexAmount,
    currency: &Currency,
    books: &Books,
) -> Result<(), EngineError> {
    let begin = books.company.books_begin;
    let day_before = begin.previous_day().ok_or_else(|| {
        invalid(
            "opening balance",
            "the books begin on the first day there is, so no rate can be set the day before",
        )
    })?;
    let shown = day_text(day_before);
    let Some(entry) = currency.rates_on(day_before) else {
        return Err(invalid(
            "opening balance",
            format!(
                "the opening balance of '{}' is at {}, but {} has no rate of exchange on {shown}, the day before the books begin; enter that rate under Rates of exchange first",
                l.name, f.rate.0, currency.formal_name
            ),
        ));
    };
    if [entry.standard, entry.selling, entry.buying].contains(&Some(f.rate)) {
        return Ok(());
    }
    Err(invalid(
        "opening balance",
        format!(
            "the opening balance of '{}' is at {}, but the rate of exchange of {} on {shown}, the day before the books begin, is not that; the two must be the same",
            l.name, f.rate.0, currency.formal_name
        ),
    ))
}

/// `31 Mar 2026`.
pub(crate) fn day_text(d: Date) -> String {
    let month = match d.month() {
        time::Month::January => "Jan",
        time::Month::February => "Feb",
        time::Month::March => "Mar",
        time::Month::April => "Apr",
        time::Month::May => "May",
        time::Month::June => "Jun",
        time::Month::July => "Jul",
        time::Month::August => "Aug",
        time::Month::September => "Sep",
        time::Month::October => "Oct",
        time::Month::November => "Nov",
        time::Month::December => "Dec",
    };
    format!("{} {month} {}", d.day(), d.year())
}

/// Checks a foreign amount against its currency: above zero, no more decimal places than the
/// currency has, and a rate above zero.
///
/// # Errors
/// [`EngineError::Invalid`] naming `field`.
pub fn check_amount(field: &str, f: &ForexAmount, currency: &Currency) -> Result<(), EngineError> {
    if f.currency != currency.id {
        return Err(invalid(
            field,
            format!("the amount is not in {}", currency.formal_name),
        ));
    }
    if f.amount <= ledgerly_core::Decimal::ZERO {
        return Err(invalid(
            field,
            format!("the amount in {} is not above zero", currency.symbol),
        ));
    }
    if f.amount.normalize().scale() > u32::from(currency.decimal_places) {
        return Err(invalid(
            field,
            format!(
                "{} {} has more than {} decimal places",
                currency.symbol, f.amount, currency.decimal_places
            ),
        ));
    }
    if f.rate.0 <= ledgerly_core::Decimal::ZERO {
        return Err(invalid(field, "the rate of exchange is not above zero"));
    }
    Ok(())
}

/// Whether a voucher has a line on `ledger`.
fn voucher_on_ledger(v: &Voucher, ledger: ledgerly_core::LedgerId) -> bool {
    v.party == Some(ledger) || v.ledger_lines.iter().any(|line| line.ledger == ledger)
}

/// Alter a ledger and set the currency it is kept in, in one change: `currency` `None` keeps it
/// in the company's own currency. The ledger's currency cannot change while vouchers post to it.
///
/// # Errors
/// As `masters_accounts::alter_ledger` and [`check_ledger_currency`], plus
/// [`EngineError::InUse`] when the currency changes on a ledger vouchers post to.
pub fn set_ledger_currency(
    ledger: ledgerly_model::Ledger,
    currency: Option<LedgerCurrency>,
    books: &Books,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    let before = books.masters.ledger_currencies.get(&ledger.id).copied();
    if before.map(|b| b.currency) != currency.map(|c| c.currency) {
        let vouchers = books
            .vouchers
            .values()
            .filter(|v| voucher_on_ledger(v, ledger.id))
            .count();
        if vouchers > 0 {
            return Err(EngineError::InUse { vouchers });
        }
    }
    crate::opening_bills::check_ledger_opening(&ledger, books)?;
    if let Outcome::Unsupported(u) = check_ledger_currency(&ledger, currency.as_ref(), books)? {
        return Ok(Outcome::Unsupported(u));
    }
    let mut events = match crate::masters_accounts::alter_ledger(ledger, books)? {
        Outcome::Value(events) => events,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    match (before, currency) {
        (None, None) => {}
        (None, Some(after)) => {
            events.push(Event::MasterCreated(MasterSnapshot::LedgerCurrency(after)));
        }
        (Some(before), None) => {
            events.push(Event::MasterDeleted(MasterSnapshot::LedgerCurrency(before)));
        }
        (Some(before), Some(after)) => {
            if before != after {
                events.push(Event::MasterAltered {
                    before: MasterSnapshot::LedgerCurrency(before),
                    after: MasterSnapshot::LedgerCurrency(after),
                });
            }
        }
    }
    Ok(Outcome::Value(events))
}
