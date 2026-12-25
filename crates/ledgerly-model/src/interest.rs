//! The interest a ledger bears (round s111): what the user states of a ledger so that interest can
//! be worked out on its balance or on its bills. The engine that works it out is
//! `ledgerly_engine::interest`.
//!
//! The settings are those of the product's Interest Parameters screen, read 2026-12-25 on
//! <https://help.tallysolutions.com/interest-calculation-tally/> and
//! <https://help.tallysolutions.com/docs/te9rel49/04_ADVANCED_FEATURES_IN_TALLY/01_Advanced_Accounting_Features_in_Tally/Interest_Calculations/Interest_Calculation_in_Advance_Mode.htm>:
//!
//! - **Transaction by transaction** or on the total balance ([`InterestBasis`]);
//! - **Include transaction date**, "For amounts added and/or For amounts deducted"
//!   ([`InterestTerms::count_day_added`], [`InterestTerms::count_day_deducted`]);
//! - the **rate**, and "the interest rate calculation period from the Interest Style list in the
//!   Per field" ([`InterestStyle`]): the rate is per that period, a month or a year;
//! - the **interest balances**: all, debit only, credit only ([`InterestBalances`]);
//! - several rates, each with its Applicable From date, or a number of days past the due date
//!   ([`RateStart`]);
//! - the **rounding method**: "rounded off normally or upward or downward", or not applicable
//!   ([`InterestRounding`]).

use ledgerly_core::{Date, Paise, Rate};
use serde::{Deserialize, Serialize};

/// What interest is worked out on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterestBasis {
    /// The ledger's balance, day by day.
    #[default]
    Balance,
    /// Each bill on its own, for the time it is outstanding.
    Bills,
}

/// Which balances bear interest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterestBalances {
    /// Debit and credit balances.
    #[default]
    All,
    /// Debit balances only.
    Debit,
    /// Credit balances only.
    Credit,
}

/// The period a rate is for, and the days it is counted over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterestStyle {
    /// A rate for 30 days, whatever the month has.
    ThirtyDayMonth,
    /// A rate for a calendar month, of the days that month has.
    CalendarMonth,
    /// A rate for 365 days, whatever the year has.
    Year365,
    /// A rate for a calendar year, of the 365 or 366 days that year has.
    CalendarYear,
}

impl InterestStyle {
    /// Every style, in the order the help lists them.
    pub const ALL: [InterestStyle; 4] = [
        InterestStyle::ThirtyDayMonth,
        InterestStyle::CalendarMonth,
        InterestStyle::Year365,
        InterestStyle::CalendarYear,
    ];

    /// The style's name, as the reports show it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            InterestStyle::ThirtyDayMonth => "30-day month",
            InterestStyle::CalendarMonth => "Calendar month",
            InterestStyle::Year365 => "365-day year",
            InterestStyle::CalendarYear => "Calendar year",
        }
    }
}

/// From when a rate applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateStart {
    /// From the start.
    Always,
    /// From this day, on every bill or balance.
    On(Date),
    /// On this day after the bill's due date and later; day 1 is the day after the due date.
    PastDue(u32),
}

/// One rate, in force until the next one starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterestRate {
    /// From when it applies.
    pub start: RateStart,
    /// The percentage for the period of `style`. Zero stops interest from `start`.
    pub percent: Rate,
    /// The period the percentage is for.
    pub style: InterestStyle,
}

/// How an amount of interest is rounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterestRoundingMethod {
    /// To the nearest multiple of the limit, a half upward.
    Normal,
    /// To the next multiple of the limit.
    Upward,
    /// To the multiple of the limit below.
    Downward,
}

/// A rounding method and the amount it rounds to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterestRounding {
    /// The method.
    pub method: InterestRoundingMethod,
    /// The amount interest is made a multiple of, such as Re 1 or 1 paisa.
    pub limit: Paise,
}

/// The interest a ledger bears.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterestTerms {
    /// What interest is worked out on.
    pub basis: InterestBasis,
    /// Whether an amount added to the balance or bill counts on its own day.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub count_day_added: bool,
    /// Whether an amount deducted from the balance or bill counts on its own day.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub count_day_deducted: bool,
    /// Which balances bear interest.
    #[serde(default)]
    pub balances: InterestBalances,
    /// The rates, in the order they start.
    pub rates: Vec<InterestRate>,
    /// How each line's interest is rounded; `None` for no rounding, when interest that is not a
    /// whole number of paise is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounding: Option<InterestRounding>,
    /// Bills that bear no interest, such as one that is itself interest charged earlier.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub free_bills: Vec<String>,
}

impl InterestTerms {
    /// The terms with the rates put in the order they start and the names of the bills without
    /// interest trimmed.
    ///
    /// # Errors
    /// The reason, in words, when there is no rate, a rate is negative, two rates start together,
    /// rates by date and rates by days past due are mixed, days past due are given for a balance
    /// or as day 0, bills are named for a balance, or the rounding limit is not above zero.
    pub fn checked(mut self) -> Result<Self, String> {
        self.rates.sort_by_key(|r| match r.start {
            RateStart::Always => (0, None, 0),
            RateStart::On(day) => (1, Some(day), 0),
            RateStart::PastDue(days) => (1, None, days),
        });
        for name in &mut self.free_bills {
            *name = name.trim().to_owned();
        }
        self.free_bills.retain(|name| !name.is_empty());
        self.check()?;
        Ok(self)
    }

    fn check(&self) -> Result<(), String> {
        if self.rates.is_empty() {
            return Err("give a rate of interest".to_owned());
        }
        if self.rates.iter().any(|r| r.percent.0.is_sign_negative()) {
            return Err("a rate of interest cannot be below zero".to_owned());
        }
        let past_due = |r: &InterestRate| matches!(r.start, RateStart::PastDue(_));
        if self.rates.iter().any(past_due) {
            if !self.rates.iter().all(past_due) {
                return Err(
                    "rates by days past the due date and other rates cannot be mixed; give every \
                     rate its days past the due date"
                        .to_owned(),
                );
            }
            if self.basis == InterestBasis::Balance {
                return Err(
                    "a balance has no due date; days past the due date need interest bill by bill"
                        .to_owned(),
                );
            }
            if self.rates.iter().any(|r| r.start == RateStart::PastDue(0)) {
                return Err(
                    "days past the due date start at 1, the day after the due date".to_owned(),
                );
            }
        }
        for pair in self.rates.windows(2) {
            if let [a, b] = pair
                && a.start == b.start
            {
                return Err("two rates start on the same day; keep one of them".to_owned());
            }
        }
        if self.basis == InterestBasis::Balance && !self.free_bills.is_empty() {
            return Err("bills without interest need interest bill by bill".to_owned());
        }
        if self.rounding.is_some_and(|r| r.limit.get() <= 0) {
            return Err("the rounding amount must be above zero, such as 1 or 0.01".to_owned());
        }
        Ok(())
    }
}
