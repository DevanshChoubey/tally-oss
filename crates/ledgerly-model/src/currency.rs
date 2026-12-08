//! Currencies, rates of exchange and amounts in a foreign currency (round s26).
//!
//! Sources, read 2026-11-30:
//!
//! - Currency creation: <https://help.tallysolutions.com/create-alter-or-delete-currencies/>. The
//!   fields, in the page's order: Symbol (unique), Formal name (unique), ISO Currency Code (three
//!   letters), Number of decimal places, Show amounts in millions, Suffix symbol to amount, Add
//!   space between amount and symbol, Word representing amount after decimal, and No. of decimal
//!   places for amounts in words ("equal to or lesser than" the Number of decimal places). A
//!   currency used in a transaction, a master or an opening balance cannot be deleted.
//! - Rates of exchange: <https://help.tallysolutions.com/set-up-forex-rates/>. For each date "at
//!   which the rate of exchange is applicable": the standard rate, the selling rate and the buying
//!   rate; the rates can be altered "multiple times in a day". The Tally.ERP 9 page
//!   (<https://help.tallysolutions.com/docs/te9rel62/Advanced_Features/Advanced_Accounting_Features/Defining_Rates_of_Exchange.htm>):
//!   the selling rate is used when foreign exchange is received, the buying rate when it is paid,
//!   and the Last Voucher Rate is shown for reference, not entered.
//! - The rate is base currency per unit of the foreign currency: the forex FAQ
//!   (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>) writes
//!   "$10,000 at Rs. 74.16/$" and "(Rs. 76 – Rs. 74.16) X $10,000".

use ledgerly_core::{CurrencyId, Date, LedgerId, Outcome, Paise, Rate, TallyRef};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// A currency master. The company's own (base) currency is not a master: it is the rupee every
/// stored [`Paise`] amount is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Currency {
    /// Identifier.
    pub id: CurrencyId,
    /// Symbol, unique among the currencies; "used in your transactions" (for example `$`).
    pub symbol: String,
    /// Formal name, unique: "the name of the currency accepted globally" (for example `USD`).
    pub formal_name: String,
    /// ISO currency code: three letters, or empty when not given.
    pub iso_code: String,
    /// Number of decimal places of an amount in this currency.
    pub decimal_places: u8,
    /// Show amounts in millions.
    pub show_in_millions: bool,
    /// Suffix the symbol to the amount (`100 $` rather than `$ 100`).
    pub suffix_symbol: bool,
    /// Add a space between the amount and the symbol.
    pub space_between: bool,
    /// The word for the amount after the decimal, in amounts in words (for example `Cent`).
    pub word_after_decimal: String,
    /// Number of decimal places for amounts in words; never more than `decimal_places`.
    pub words_decimal_places: u8,
    /// Rates of exchange by date, sorted by date, at most one entry per date.
    pub rates: Vec<RateOfExchange>,
    /// Identity in the other program, when imported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tally: Option<TallyRef>,
}

impl Currency {
    /// The rate entry in force on `date`: the one with the latest date on or before it.
    #[must_use]
    pub fn rates_on(&self, date: Date) -> Option<&RateOfExchange> {
        self.rates.iter().rev().find(|r| r.date <= date)
    }
}

/// The rates of exchange entered for one date. Each rate is base currency per unit of the foreign
/// currency. A rate left blank is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateOfExchange {
    /// The date from which the rates apply.
    pub date: Date,
    /// Standard rate ("Std Rate"), the rate gains and losses on open bills are worked at.
    pub standard: Option<Rate>,
    /// Selling rate (the selling Specified Rate): used when foreign currency is received.
    pub selling: Option<Rate>,
    /// Buying rate (the buying Specified Rate): used when foreign currency is paid.
    pub buying: Option<Rate>,
    /// The State Bank of India's telegraphic transfer buying rate for the date (round s50), which
    /// TDS on income payable in this currency is worked at (Income-tax Rules, rule 207(1) and
    /// (3)(b), incometaxindia.gov.in/w/rule-207-1, read 2026-12-07). Ledgerly's own field: none of
    /// the product's three rates is said to be it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tt_buying: Option<Rate>,
}

/// An amount in a foreign currency, with the rate it was taken into the books at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForexAmount {
    /// The currency.
    pub currency: CurrencyId,
    /// The amount in that currency, never negative; the side is the line's.
    pub amount: Decimal,
    /// Base currency per unit of `currency`. Zero only on a forex adjustment, where `amount` is
    /// zero too (see [`ForexAmount::is_adjustment`]).
    pub rate: Rate,
}

impl ForexAmount {
    /// The foreign amount with debit positive and credit negative, for an amount on `side`.
    #[must_use]
    pub fn signed(&self, side: ledgerly_core::DrCr) -> Decimal {
        match side {
            ledgerly_core::DrCr::Dr => self.amount,
            ledgerly_core::DrCr::Cr => -self.amount,
        }
    }

    /// A forex gain or loss adjustment: a base-currency amount with no foreign amount (the
    /// adjustment journal of <https://help.tallysolutions.com/account-for-forex-gain-or-loss/>).
    #[must_use]
    pub fn is_adjustment(&self) -> bool {
        self.amount.is_zero() && self.rate.0.is_zero()
    }
}

/// The base-currency value of `amount` at `rate`, in paise.
///
/// The product is exact when it is a whole number of paise. Otherwise it is taken to the nearest
/// paisa, as the forex FAQ's worked figures show
/// (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
/// 2026-11-30: $602.34 x 74.16 = 44,669.5344 is shown as INR 44,669.53, $603.34 x 74.16 =
/// 44,743.6944 as INR 44,743.69 and $1,205.68 x 74.16 = 89,413.2288 as INR 89,413.23). No page
/// shows a product exactly halfway between two paise, so that case is `Unsupported`.
#[must_use]
pub fn base_value(amount: Decimal, rate: Rate) -> Outcome<Paise> {
    let Some(rupees) = amount.checked_mul(rate.0) else {
        return Outcome::unsupported(
            "foreign currency value",
            format!("{amount} at {} is too large to work out", rate.0),
        );
    };
    let Some(paise) = rupees.checked_mul(Decimal::ONE_HUNDRED) else {
        return Outcome::unsupported(
            "foreign currency value",
            format!("{amount} at {} is too large to work out", rate.0),
        );
    };
    let floor = paise.floor();
    let fraction = paise - floor;
    let half = Decimal::new(5, 1);
    let whole = if fraction.is_zero() {
        floor
    } else if fraction == half {
        return Outcome::unsupported(
            "foreign currency value",
            format!(
                "{amount} at {} is exactly half a paisa; the help pages do not say which way \
                 that is rounded, so enter a rate that gives whole paise",
                rate.0
            ),
        );
    } else if fraction > half {
        floor + Decimal::ONE
    } else {
        floor
    };
    match i64::try_from(whole) {
        Ok(p) => Outcome::Value(Paise::new(p)),
        Err(_) => Outcome::unsupported(
            "foreign currency value",
            format!("{amount} at {} is too large to work out", rate.0),
        ),
    }
}

/// The currency a ledger is kept in, when it is not the company's own (the ledger master's
/// Currency, <https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>,
/// read 2026-11-30: a Euro bank ledger is created "with Currency set to Euro"). Stored beside the
/// ledger rather than in it, so a ledger record written before round s26 keeps its bytes. A ledger
/// with no entry is kept in the company's own currency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerCurrency {
    /// The ledger.
    pub ledger: LedgerId,
    /// The currency it is kept in.
    pub currency: CurrencyId,
    /// The opening balance in that currency, with the rate it is taken in at. Its base value is
    /// the ledger's opening balance, on the same side. The FAQ: the rate "must match the currency
    /// master rate" on the day before the books begin.
    pub opening: Option<ForexAmount>,
}

/// What part of a voucher a foreign amount belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ForexTarget {
    /// A ledger line, by its position in `ledger_lines` (0-based).
    Line(u32),
    /// A bill allocation: the line's position, then the bill's position in its `bills`.
    Bill(u32, u32),
    /// An inventory line, by its position in `inventory_lines`: the item amount in the foreign
    /// currency (the item's rate entered "in the foreign currency by typing the currency symbol
    /// with the rate", <https://help.tallysolutions.com/create-and-print-a-sales-invoice-with-foreign-currency/>).
    Item(u32),
}

/// A foreign amount on one part of a voucher (round s26).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineForex {
    /// The part it belongs to.
    pub target: ForexTarget,
    /// The amount and rate; the base value is that part's stored amount.
    pub amount: ForexAmount,
}

impl crate::Voucher {
    /// The foreign currency amount recorded for `target`, if any.
    #[must_use]
    pub fn forex_for(&self, target: ForexTarget) -> Option<&ForexAmount> {
        self.rare
            .forex
            .iter()
            .find(|f| f.target == target)
            .map(|f| &f.amount)
    }
}
