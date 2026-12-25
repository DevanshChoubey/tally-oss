//! An expiry given as a period after the date of manufacture (round s111).
//!
//! The batches page (<https://help.tallysolutions.com/batches-setup/>, read 2026-12-25) has stock
//! items "with a limited shelf life (which have only a manufacturing date and a shelf-life
//! period)"; the older release's page on manufacturing and expiry dates
//! (<https://help.tallysolutions.com/docs/te9rel66/Voucher_Entry/Advanced_Voucher_Entry/Using_Mfg.htm>,
//! read 2026-12-25) says the date of manufacture "enables you to set the expiry date for the batch
//! as a period from the date of manufacture such as 'three months from the date of
//! manufacture'".
//!
//! A batch holds the date the period comes to, never the period, and the screens show that date
//! before the batch is saved.
//!
//! Neither page says how the period is counted, so it is counted in the one way that needs no rule:
//! a day is the next day, and a month or year ends on the same day of its month (three months from
//! 15 January is 15 April). Where that day does not exist (three months from 30 November, one
//! year from 29 February) the end is not chosen: the date has to be typed.

use ledgerly_core::Date;

/// What a period is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Span {
    Days(i64),
    Months(i32),
}

/// A period after the date of manufacture, such as three months.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShelfLife {
    span: Span,
}

/// Longest period taken, in days or months: past it the number is a slip of the hand.
const LONGEST: u16 = 9999;

impl ShelfLife {
    /// Reads `3 months`, `90 days`, `2 weeks` or `1 year` (either number of the word, any case).
    /// `None` for any other text, zero included.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        let digits = text.find(|c: char| !c.is_ascii_digit())?;
        let (number, word) = text.split_at(digits);
        let count: u16 = number.parse().ok().filter(|n| (1..=LONGEST).contains(n))?;
        let span = match word.trim() {
            "day" | "days" => Span::Days(i64::from(count)),
            "week" | "weeks" => Span::Days(i64::from(count).checked_mul(7)?),
            "month" | "months" => Span::Months(i32::from(count)),
            "year" | "years" => Span::Months(i32::from(count).checked_mul(12)?),
            _ => return None,
        };
        Some(Self { span })
    }

    /// The date the period from `mfg` comes to.
    ///
    /// # Errors
    /// A reason in words when the last month has no such day, or the date is out of range.
    pub fn expiry(self, mfg: Date) -> Result<Date, String> {
        match self.span {
            Span::Days(n) => mfg
                .checked_add(time::Duration::days(n))
                .ok_or_else(|| "the period is too long".to_owned()),
            Span::Months(n) => months_after(mfg, n),
        }
    }
}

fn months_after(mfg: Date, months: i32) -> Result<Date, String> {
    let long = || "the period is too long".to_owned();
    let from = mfg
        .year()
        .checked_mul(12)
        .and_then(|y| y.checked_add(i32::from(u8::from(mfg.month()))))
        .and_then(|m| m.checked_sub(1))
        .ok_or_else(long)?;
    let to = from.checked_add(months).ok_or_else(long)?;
    let month = u8::try_from(to.rem_euclid(12).saturating_add(1))
        .ok()
        .and_then(|m| time::Month::try_from(m).ok())
        .ok_or_else(long)?;
    let year = to.div_euclid(12);
    Date::from_calendar_date(year, month, mfg.day()).map_err(|_| {
        format!(
            "{month} {year} has no day {}; type the expiry date",
            mfg.day()
        )
    })
}
