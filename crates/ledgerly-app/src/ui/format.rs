//! Number and date text for the screens: Indian digit grouping for amounts and quantities, the
//! one date format of the mock (`21 Nov 2026`), and the one glyph for an empty value (`—`).
//!
//! This is the presentation half of the table and number system of round s29 (UX review F-17,
//! F-36 to F-40): every screen that writes a figure, a quantity, a date or an empty cell goes
//! through these functions, so the rules live in one place:
//!
//! * an empty value, or a figure that is zero, is [`EMPTY`], an em dash, never `0.00 Dr` or
//!   `none` (F-36, F-37). A zero balance has no Dr or Cr side;
//! * quantities are grouped the Indian way like amounts, `1,060` (F-38);
//! * dates are shown as `1 Dec 2026` (F-40); typed dates in entry fields keep DD-MM-YYYY.
//!
//! The grouping logic is copied from `screens/voucher_entry.rs` (`group_indian` and
//! `format_amount`). Those private copies stay where they are for now. `ledgerly_core::format`
//! also has `format_inr`; once the screens move to the kit, the two should be merged.
//!
//! These functions only write a value that the engine has already computed. They never round,
//! convert or add.

use ledgerly_core::{Date, DrCr, Month, Paise, Qty, SignedAmount};
use time::Weekday;

use crate::i18n::Tr;

/// An amount in paise as rupees and paise with Indian grouping: `1,00,000.00`, `12,34,567.89`,
/// `-50.25`, `0.00`. The sign is a leading `-` for negative amounts.
#[must_use]
pub fn amount(p: Paise) -> String {
    let abs = p.get().unsigned_abs();
    let sign = if p.is_negative() { "-" } else { "" };
    format!("{sign}{}.{:02}", group_indian(abs / 100), abs % 100)
}

/// The one glyph for "no value": an empty cell, a zero balance, a figure not given (UX review
/// F-36, F-37). Screen readers read it as "none" ([`EMPTY_NAME`]).
pub const EMPTY: &str = "\u{2014}";

/// What a screen reader says for [`EMPTY`].
pub const EMPTY_NAME: &str = "none";

/// A balance with its side, `2,39,820.00 Cr`, or [`EMPTY`] when it is zero: a zero balance has
/// no side, so `0.00 Dr` is never shown (UX review F-36). The figure is the engine's.
#[must_use]
pub fn balance(amount: SignedAmount) -> String {
    if amount.amount.is_zero() {
        return EMPTY.to_owned();
    }
    let side = match amount.side {
        DrCr::Dr => "Dr",
        DrCr::Cr => "Cr",
    };
    format!("{} {side}", amount_abs(amount.amount))
}

/// `p` as rupees and paise with Indian grouping, without a sign.
fn amount_abs(p: Paise) -> String {
    let abs = p.get().unsigned_abs();
    format!("{}.{:02}", group_indian(abs / 100), abs % 100)
}

/// A quantity with Indian digit grouping, as amounts are grouped: `1060` becomes `1,060`,
/// `125000.5` becomes `1,25,000.5`, `-12` becomes `-12` (UX review F-38). The decimals are the
/// quantity's own, as typed in the books (`12.500` stays `12.500`); nothing is rounded.
#[must_use]
pub fn quantity(q: Qty) -> String {
    let text = q.0.to_string();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text.as_str()),
    };
    let (int, frac) = match digits.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (digits, None),
    };
    let grouped = int
        .parse::<u64>()
        .map_or_else(|_| int.to_owned(), group_indian);
    match frac {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

/// `text` with a capital first letter, for a message shown as a sentence.
#[must_use]
pub fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// A voucher as a sentence names it: "PY/0315", "voucher 12" when its number is digits alone, or
/// "a voucher with no number". The id of the company file is never a name: a voucher called by it
/// reads as voucher number 2 (engineering rule B3, round s110).
#[must_use]
pub fn voucher_name(number: Option<&str>) -> String {
    match number.map(str::trim) {
        Some(n) if n.chars().any(|c| !c.is_ascii_digit()) => n.to_owned(),
        Some(n) if !n.is_empty() => crate::i18n::tf("review.voucher", &[("number", n)]),
        Some(_) | None => crate::i18n::t("review.voucher_unnumbered"),
    }
}

/// What stands where a voucher's number would, when it has none. Never the id of the company file
/// (engineering rule B3).
#[must_use]
pub fn no_number() -> String {
    crate::i18n::t("s110.say.no_number")
}

/// `text` as a cell shows it: [`EMPTY`] for blank text, the text itself otherwise.
#[must_use]
pub fn or_empty(text: &str) -> String {
    if text.trim().is_empty() {
        EMPTY.to_owned()
    } else {
        text.to_owned()
    }
}

/// Digits of `rupees` grouped the Indian way: the last three digits, then pairs of two.
/// `1234567` becomes `12,34,567`.
fn group_indian(rupees: u64) -> String {
    let mut out: Vec<char> = Vec::new();
    for (i, digit) in rupees.to_string().chars().rev().enumerate() {
        if i == 3 || (i > 3 && i.saturating_sub(3) % 2 == 0) {
            out.push(',');
        }
        out.push(digit);
    }
    out.iter().rev().collect()
}

/// A typed rate as the mock shows a rate that is not being edited: the integer digits grouped the
/// Indian way and at least two decimals, `3850` becoming `3,850.00` and `12.345` becoming
/// `12.345`. Only text of digits with at most one point is changed; anything else, and the empty
/// text, gives `None` so the caller shows what was typed. The digits themselves are never
/// rounded or altered: this only inserts commas and pads zeros after the point.
#[must_use]
pub fn grouped_text(text: &str) -> Option<String> {
    let t = text.trim();
    let (int, frac) = match t.split_once('.') {
        Some((i, f)) => (i, f),
        None => (t, ""),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if t.is_empty() || !digits(int) || !digits(frac) || (int.is_empty() && frac.is_empty()) {
        return None;
    }
    let int = if int.is_empty() { "0" } else { int };
    let mut grouped: Vec<char> = Vec::new();
    for (i, digit) in int.chars().rev().enumerate() {
        if i == 3 || (i > 3 && i.saturating_sub(3) % 2 == 0) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let int: String = grouped.iter().rev().collect();
    Some(format!("{int}.{frac:0<2}"))
}

/// A date as the mock shows it: day without a leading zero, the month abbreviated, the year.
/// `2026-11-21` becomes `21 Nov 2026`, and `2026-11-05` becomes `5 Nov 2026`.
#[must_use]
pub fn date(d: Date) -> String {
    date_in(d, &crate::i18n::current())
}

/// `d` with its weekday in full, as the mock's Home line writes it: `Saturday 21 Nov 2026`.
#[must_use]
pub fn long_date(d: Date) -> String {
    long_date_in(d, &crate::i18n::current())
}

/// `d` in the words of `tr`: the day, the month's word from the translation file, the year.
/// The digits stay Latin.
#[must_use]
pub fn date_in(d: Date, tr: &Tr) -> String {
    format!("{} {} {}", d.day(), tr.t(month_key(d.month())), d.year())
}

/// A date kept as text in the form [`date`] writes ("21 Nov 2026"), in the words of `tr`; any
/// other text is looked up as a phrase of the app ("Not opened yet").
#[must_use]
pub fn stored_date_in(text: &str, tr: &Tr) -> String {
    let mut parts = text.split(' ');
    let found = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(day), Some(month), Some(year), None) => {
            let english = Tr::default();
            (1..=12u8)
                .filter_map(|m| Month::try_from(m).ok())
                .find(|m| english.t(month_key(*m)) == month)
                .and_then(|m| {
                    Date::from_calendar_date(year.parse().ok()?, m, day.parse().ok()?).ok()
                })
        }
        _ => None,
    };
    found.map_or_else(|| tr.lit(text), |d| date_in(d, tr))
}

/// `d` with its weekday in the words of `tr`, as [`long_date`] writes it in English.
#[must_use]
pub fn long_date_in(d: Date, tr: &Tr) -> String {
    format!("{} {}", tr.t(weekday_key(d.weekday())), date_in(d, tr))
}

/// The translation key of the weekday `w`.
fn weekday_key(w: Weekday) -> &'static str {
    match w {
        Weekday::Monday => "format.weekday.monday",
        Weekday::Tuesday => "format.weekday.tuesday",
        Weekday::Wednesday => "format.weekday.wednesday",
        Weekday::Thursday => "format.weekday.thursday",
        Weekday::Friday => "format.weekday.friday",
        Weekday::Saturday => "format.weekday.saturday",
        Weekday::Sunday => "format.weekday.sunday",
    }
}

/// The translation key of the month `m`.
fn month_key(m: Month) -> &'static str {
    match m {
        Month::January => "format.month.jan",
        Month::February => "format.month.feb",
        Month::March => "format.month.mar",
        Month::April => "format.month.apr",
        Month::May => "format.month.may",
        Month::June => "format.month.jun",
        Month::July => "format.month.jul",
        Month::August => "format.month.aug",
        Month::September => "format.month.sep",
        Month::October => "format.month.oct",
        Month::November => "format.month.nov",
        Month::December => "format.month.dec",
    }
}

/// The abbreviation of `m` in the words of `tr`.
#[must_use]
pub fn month_abbrev_in(m: Month, tr: &Tr) -> String {
    tr.t(month_key(m))
}

/// The month whose English abbreviation is `abbrev`, if it is one.
#[must_use]
pub fn month_from_abbrev(abbrev: &str) -> Option<Month> {
    [
        Month::January,
        Month::February,
        Month::March,
        Month::April,
        Month::May,
        Month::June,
        Month::July,
        Month::August,
        Month::September,
        Month::October,
        Month::November,
        Month::December,
    ]
    .into_iter()
    .find(|m| month_abbrev(*m) == abbrev)
}

/// The three-letter English abbreviation of `m`.
#[must_use]
pub fn month_abbrev(m: Month) -> &'static str {
    match m {
        Month::January => "Jan",
        Month::February => "Feb",
        Month::March => "Mar",
        Month::April => "Apr",
        Month::May => "May",
        Month::June => "Jun",
        Month::July => "Jul",
        Month::August => "Aug",
        Month::September => "Sep",
        Month::October => "Oct",
        Month::November => "Nov",
        Month::December => "Dec",
    }
}

/// The name of `m` in full in the words of `tr`.
#[must_use]
pub fn month_name_in(m: Month, tr: &Tr) -> String {
    let key = match m {
        Month::January => "format.month_full.jan",
        Month::February => "format.month_full.feb",
        Month::March => "format.month_full.mar",
        Month::April => "format.month_full.apr",
        Month::May => "format.month_full.may",
        Month::June => "format.month_full.jun",
        Month::July => "format.month_full.jul",
        Month::August => "format.month_full.aug",
        Month::September => "format.month_full.sep",
        Month::October => "format.month_full.oct",
        Month::November => "format.month_full.nov",
        Month::December => "format.month_full.dec",
    };
    tr.t(key)
}

/// The English name of `m` in full: `November`.
#[must_use]
pub fn month_name(m: Month) -> &'static str {
    match m {
        Month::January => "January",
        Month::February => "February",
        Month::March => "March",
        Month::April => "April",
        Month::May => "May",
        Month::June => "June",
        Month::July => "July",
        Month::August => "August",
        Month::September => "September",
        Month::October => "October",
        Month::November => "November",
        Month::December => "December",
    }
}

/// `text` with every ISO date in it (`2026-04-01`) written as [`date`] writes a date
/// (`1 Apr 2026`), for engine notes shown on a screen (UX review F-40). Anything that is not a
/// real calendar date is left as it is.
#[must_use]
pub fn dates_in_text(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if let Some(d) = iso_date_at(bytes, i) {
            out.push_str(&date(d));
            i += 10;
            continue;
        }
        let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&text[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// The calendar date written `YYYY-MM-DD` at `bytes[at..at + 10]`, when no digit runs on before
/// or after it and the day exists.
fn iso_date_at(bytes: &[u8], at: usize) -> Option<Date> {
    let window = bytes.get(at..at + 10)?;
    let digit = |i: usize| window.get(i).is_some_and(u8::is_ascii_digit);
    let shape = (0..4).all(digit)
        && window.get(4) == Some(&b'-')
        && (5..7).all(digit)
        && window.get(7) == Some(&b'-')
        && (8..10).all(digit);
    let before = at.checked_sub(1).and_then(|b| bytes.get(b));
    let after = bytes.get(at + 10);
    if !shape
        || before.is_some_and(u8::is_ascii_digit)
        || after.is_some_and(u8::is_ascii_alphanumeric)
    {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        std::str::from_utf8(window.get(r)?).ok()?.parse().ok()
    };
    let year = i32::try_from(num(0..4)?).ok()?;
    let month = Month::try_from(u8::try_from(num(5..7)?).ok()?).ok()?;
    let day = u8::try_from(num(8..10)?).ok()?;
    Date::from_calendar_date(year, month, day).ok()
}
