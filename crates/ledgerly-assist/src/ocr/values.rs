//! Parsing the values printed on a bill: amounts, rates and dates. Part of card A3 (`ocr.rs`).
//! Every parser rejects what it cannot read exactly; none rounds or guesses.

use std::str::FromStr;

use ledgerly_core::{Date, Decimal, Paise};
use time::Month;
use time::macros::date;

/// A figure whose thousands commas an OCR engine returned as full stops (`17.700.00`), with the
/// commas put back; anything else as it is. No digit is changed, and the text can stand for no
/// other figure: two or more marks, the groups between them those of a figure in rupees, and
/// exactly two digits after the last. One mark (`17.700`, `1700.00`) is left alone. It is used
/// only on text that waits for the person whatever is read from it.
pub(super) fn commas_for_points(text: &str) -> String {
    let word = |word: &str| -> String {
        let is_mark = |c: char| matches!(c, '.' | ',');
        let start = word.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
        let (lead, rest) = word.split_at_checked(start).unwrap_or(("", word));
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || is_mark(c)))
            .unwrap_or(rest.len());
        let (figure, tail) = rest.split_at_checked(end).unwrap_or((rest, ""));
        let mut groups: Vec<&str> = figure.split(is_mark).collect();
        let Some(paise) = groups.pop() else {
            return word.to_owned();
        };
        let points = figure.ends_with(&format!(".{paise}"));
        let whole = groups.len() >= 2
            && paise.len() == 2
            && points
            && groups.iter().all(|g| all_digits(g))
            && grouping_is_valid(&groups);
        if whole {
            format!("{lead}{}.{paise}{tail}", groups.join(","))
        } else {
            word.to_owned()
        }
    };
    text.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// What the rupee sign comes back as: `?` from an OCR engine, the replacement character from a PDF
/// whose font does not say what the sign is.
pub(super) const LOST_SIGNS: [&str; 2] = ["?", "\u{fffd}"];

/// A text without a lone one of [`LOST_SIGNS`] before an amount in rupees and paise. A `1` in that place may be a digit of the figure and stays. Used only on text that
/// waits for the person whatever is read from it.
pub(super) fn without_rupee_marks(text: &str) -> String {
    let paise = |word: &str| {
        let figure = word.strip_suffix("/-").unwrap_or(word);
        figure.rsplit_once('.').is_some_and(|(_, p)| p.len() == 2) && parse_amount(word).is_ok()
    };
    let mut words = text.split(' ').peekable();
    let mut kept = Vec::new();
    while let Some(word) = words.next() {
        if !(LOST_SIGNS.contains(&word) && words.peek().is_some_and(|next| paise(next))) {
            kept.push(word);
        }
    }
    kept.join(" ")
}

/// Tokens that may precede an amount and carry no information. A lone `-` is not one: a minus
/// sign is never dropped, so a separate dash token reaches `parse_amount` and is rejected.
fn is_filler(token: &str) -> bool {
    matches!(
        token.to_ascii_lowercase().as_str(),
        "@" | ":"
            | "rs"
            | "rs."
            | "inr"
            | "\u{20b9}"
            | "(rs)"
            | "(rs.)"
            | "(inr)"
            | "(\u{20b9})"
            | "\u{930}\u{941}."
            | "(\u{930}\u{941}.)"
    )
}

/// `9 %` as `9%`: a bill set in columns often prints the sign apart.
fn close_percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for token in text.split_whitespace() {
        let after_digit = out.ends_with(|c: char| c.is_ascii_digit());
        if !(out.is_empty() || after_digit && token.starts_with('%')) {
            out.push(' ');
        }
        out.push_str(token);
    }
    out
}

/// A rate token such as `9%`, `@9%` or `(2.5%)`.
fn parse_rate_token(token: &str) -> Option<Decimal> {
    let inner = token
        .trim_matches(|c: char| matches!(c, '@' | '(' | ')' | ':'))
        .strip_suffix('%')?;
    if inner.is_empty() || !inner.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    Decimal::from_str(inner).ok()
}

/// The amount at the end of a tail, and the rate before it when `allow_rate`. Anything else in
/// the tail rejects the line.
pub(super) fn parse_amount_tail(
    tail: &str,
    allow_rate: bool,
) -> Result<(Paise, Option<Decimal>), String> {
    let mut amount: Option<Paise> = None;
    let mut rate: Option<Decimal> = None;
    let tail = close_percent(tail);
    let mut tokens = tail.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        // `IGST at 18%`, `IGST - IN 18%`: a dash is dropped only before a rate, never before an
        // amount.
        let leads = match token {
            "at" => true,
            "-" | "IN" => tokens
                .clone()
                .find(|t| *t != "IN")
                .is_some_and(|t| parse_rate_token(t).is_some()),
            _ => false,
        };
        let joins = allow_rate && rate.is_none() && amount.is_none() && leads;
        if joins || is_filler(token) {
            continue;
        }
        if amount.is_some() {
            return Err(format!("unexpected text '{token}' after the amount"));
        }
        if allow_rate && let Some(r) = parse_rate_token(token) {
            // Tally prints the rate in the ledger's name and again beside it: one rate, said twice.
            if rate.replace(r).is_some_and(|before| before != r) {
                return Err("two rates before the amount".to_owned());
            }
            continue;
        }
        amount = Some(parse_amount(token)?);
    }
    amount
        .map(|a| (a, rate))
        .ok_or_else(|| "no amount follows the label".to_owned())
}

/// Parses rupees with at most two decimals. No rounding: a third decimal is rejected.
fn parse_amount(raw: &str) -> Result<Paise, String> {
    let bad = || format!("'{raw}' is not an amount in rupees and paise");
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix('\u{20b9}') {
        s = rest;
    } else {
        let lower = s.to_ascii_lowercase();
        for prefix in ["rs.", "rs", "inr"] {
            if lower.starts_with(prefix) {
                s = s.get(prefix.len()..).unwrap_or(s);
                break;
            }
        }
    }
    // The stroke and dash that close a figure in rupees (`17,700/-`).
    s = s.strip_suffix("/-").unwrap_or(s);
    let (int_part, frac) = match s.split_once('.') {
        Some((i, f)) if !f.is_empty() => (i, f),
        Some(_) => return Err(bad()),
        None => (s, ""),
    };
    let groups: Vec<&str> = int_part.split(',').collect();
    let digits_only = groups
        .iter()
        .all(|g| !g.is_empty() && g.chars().all(|c| c.is_ascii_digit()));
    if !digits_only
        || !grouping_is_valid(&groups)
        || frac.len() > 2
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return Err(bad());
    }
    let rupees: i64 = groups.concat().parse().map_err(|_| bad())?;
    // One decimal digit is tenths of a rupee: ".5" is 50 paise.
    let paise_part: i64 = match frac.len() {
        0 => 0,
        1 => frac
            .parse::<i64>()
            .map_err(|_| bad())?
            .checked_mul(10)
            .ok_or_else(bad)?,
        _ => frac.parse().map_err(|_| bad())?,
    };
    rupees
        .checked_mul(100)
        .and_then(|p| p.checked_add(paise_part))
        .map(Paise::new)
        .ok_or_else(|| format!("'{raw}' is too large"))
}

/// Commas only as Indian (`12,34,567`) or Western (`1,234,567`) thousands separators: a first
/// group of 1 to 3 digits, middle groups of 2 or 3, a last group of exactly 3.
fn grouping_is_valid(groups: &[&str]) -> bool {
    let Some((last, rest)) = groups.split_last() else {
        return false;
    };
    if rest.is_empty() {
        return true;
    }
    last.len() == 3
        && rest.iter().enumerate().all(|(i, g)| {
            if i == 0 {
                (1..=3).contains(&g.len())
            } else {
                g.len() == 2 || g.len() == 3
            }
        })
}

fn month_from_name(name: &str) -> Option<Month> {
    match name.to_ascii_lowercase().as_str() {
        "jan" | "january" => Some(Month::January),
        "feb" | "february" => Some(Month::February),
        "mar" | "march" => Some(Month::March),
        "apr" | "april" => Some(Month::April),
        "may" => Some(Month::May),
        "jun" | "june" => Some(Month::June),
        "jul" | "july" => Some(Month::July),
        "aug" | "august" => Some(Month::August),
        "sep" | "sept" | "september" => Some(Month::September),
        "oct" | "october" => Some(Month::October),
        "nov" | "november" => Some(Month::November),
        "dec" | "december" => Some(Month::December),
        _ => None,
    }
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// The first day of GST: Notification 9/2017-Central Tax.
pub(super) const GST_BEGAN: Date = date!(2017 - 07 - 01);

/// A date as read, and whether its writing leaves a doubt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BillDate {
    pub day: Date,
    /// Both numbers could be the month, and they differ.
    pub swappable: bool,
    pub short_year: bool,
}

/// A date's text without the time printed after it (`29/07/2025 16:02:29`, `29-Jul-2025 4:02 PM`);
/// anything else as it is. The time is hours, minutes and seconds of a day of 24 hours, or hours
/// and minutes, with seconds or without, followed by AM or PM. `10:30` alone stays refused.
fn without_time(text: &str) -> &str {
    let text = text.trim();
    let Some((head, last)) = text.rsplit_once(char::is_whitespace) else {
        return text;
    };
    let last = last.to_ascii_lowercase();
    if last == "am" || last == "pm" {
        return match head.trim_end().rsplit_once(char::is_whitespace) {
            Some((date, clock)) if is_time(clock, true) => date,
            _ => text,
        };
    }
    let timed = match last.strip_suffix("am").or_else(|| last.strip_suffix("pm")) {
        Some(clock) => is_time(clock, true),
        None => is_time(&last, false),
    };
    if timed { head } else { text }
}

/// Whether a text is a time: of a 12 hour clock (`4:02`, `04:02:29`) or of a 24 hour one, which
/// must then give its seconds (`16:02:29`).
fn is_time(clock: &str, twelve: bool) -> bool {
    let parts: Vec<&str> = clock.split(':').collect();
    let Some((hour, rest)) = parts.split_first() else {
        return false;
    };
    let number = |part: &str| all_digits(part).then(|| part.parse::<u8>().ok()).flatten();
    let hour_fits = hour.len() <= 2
        && number(hour).is_some_and(|h| {
            if twelve {
                (1..=12).contains(&h)
            } else {
                h <= 23
            }
        });
    let enough = rest.len() == 2 || (twelve && rest.len() == 1);
    hour_fits
        && enough
        && rest
            .iter()
            .all(|p| p.len() == 2 && number(p).is_some_and(|n| n <= 59))
}

/// The parts of a text in which a month's name is run into the figures beside it (`Aug2025`,
/// `13Aug`, `13Aug2025`); any other text as one part.
fn split_at_month(part: &str) -> [&str; 3] {
    let whole = [part, "", ""];
    let Some(start) = part.find(|c: char| c.is_ascii_alphabetic()) else {
        return whole;
    };
    let (before, rest) = part.split_at_checked(start).unwrap_or((part, ""));
    let end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    let (name, after) = rest.split_at_checked(end).unwrap_or((rest, ""));
    let figures = |s: &str| s.is_empty() || all_digits(s);
    if month_from_name(name).is_some() && figures(before) && figures(after) {
        [before, name, after]
    } else {
        whole
    }
}

/// Parses a day-first date: day, month (number or name) and a four-digit year. A two-digit year is
/// taken as 20xx only when `today` is known and the day falls between the start of GST and it.
pub(super) fn parse_date(text: &str, today: Option<Date>) -> Result<BillDate, String> {
    let bad = || format!("'{text}' is not a day-first date such as 15/03/2026");
    let parts: Vec<&str> = without_time(text)
        .split(|c: char| matches!(c, '/' | '-' | '.') || c.is_whitespace())
        .flat_map(split_at_month)
        .filter(|p| !p.is_empty())
        .collect();
    let (day, month, year) = match parts.as_slice() {
        // `Jul 01, 2026`: with the month in letters only one of the others can be the day.
        [month, day, year] if month_from_name(month).is_some() => {
            (day.trim_end_matches(','), *month, *year)
        }
        [day, month, year] => (*day, month.trim_end_matches(','), *year),
        _ => return Err(bad()),
    };
    let short_year = year.len() == 2 && today.is_some();
    if !all_digits(day) || day.len() > 2 || !all_digits(year) || !(year.len() == 4 || short_year) {
        return Err(bad());
    }
    let in_figures = all_digits(month) && month.len() <= 2;
    let month = if in_figures {
        let number: u8 = month.parse().map_err(|_| bad())?;
        Month::try_from(number).map_err(|e| format!("'{text}': {e}"))?
    } else {
        month_from_name(month).ok_or_else(bad)?
    };
    let day: u8 = day.parse().map_err(|_| bad())?;
    let year: i32 = year.parse().map_err(|_| bad())?;
    let year = if short_year { 2000 + year } else { year };
    let date = Date::from_calendar_date(year, month, day).map_err(|e| format!("'{text}': {e}"))?;
    if short_year && (date < GST_BEGAN || today.is_some_and(|t| date > t)) {
        return Err(format!(
            "'{text}' has a two-digit year, and as {date} it is before GST began or after today"
        ));
    }
    Ok(BillDate {
        day: date,
        swappable: in_figures && day <= 12 && day != u8::from(month),
        short_year,
    })
}

/// What the numbers of a date say of the order they are written in: `Some(true)` for one only a
/// day-first date can be (`15/03/2026`), `Some(false)` for one only a month-first can (`03/15/2026`).
pub(super) fn day_first(word: &str) -> Option<bool> {
    let word = word.trim_matches(|c: char| !c.is_ascii_digit());
    let mark = word.chars().find(|c| !c.is_ascii_digit())?;
    let parts: Vec<&str> = word.split(mark).collect();
    let [first, second, year] = parts.as_slice() else {
        return None;
    };
    let dated = matches!(mark, '/' | '-' | '.')
        && matches!(year.len(), 2 | 4)
        && [first, second].iter().all(|p| (1..=2).contains(&p.len()))
        && parts.iter().all(|p| all_digits(p));
    if !dated {
        return None;
    }
    let (first, second): (u8, u8) = (first.parse().ok()?, second.parse().ok()?);
    match ((1..=12).contains(&first), (1..=12).contains(&second)) {
        (false, true) => (first <= 31).then_some(true),
        (true, false) => (second <= 31).then_some(false),
        (true, true) | (false, false) => None,
    }
}

/// A figure in a table's cell: rupees, with nothing before or after it.
pub(super) fn parse_cell_amount(cell: &str) -> Result<Paise, String> {
    parse_amount_tail(cell, false).map(|(paise, _)| paise)
}

/// A number with commas only as thousands separators and at most `places` decimals.
fn parse_number(raw: &str, places: usize) -> Result<Decimal, String> {
    let bad = || format!("'{raw}' is not a number");
    let (whole, frac) = match raw.split_once('.') {
        Some((w, f)) if !f.is_empty() => (w, f),
        Some(_) => return Err(bad()),
        None => (raw, ""),
    };
    let groups: Vec<&str> = whole.split(',').collect();
    let digits = groups.iter().all(|g| all_digits(g));
    if !digits
        || !grouping_is_valid(&groups)
        || frac.len() > places
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return Err(bad());
    }
    let mut plain = groups.concat();
    if !frac.is_empty() {
        plain.push('.');
        plain.push_str(frac);
    }
    Decimal::from_str(&plain).map_err(|_| bad())
}

/// A number followed by an optional unit word (`100 Nos`, `2.500 kg`, `100Nos`).
pub(super) fn parse_quantity(cell: &str) -> Result<(Decimal, Option<String>), String> {
    let cell = cell.trim();
    let end = cell
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, ',' | '.')))
        .unwrap_or(cell.len());
    let (number, unit) = cell.split_at_checked(end).unwrap_or((cell, ""));
    let unit = unit.trim();
    // A digit inside the unit means the number was cut or misread (`1O0 Nos`, `1 00`).
    if unit.chars().any(|c| c.is_ascii_digit()) || unit.starts_with(['-', '%', '/']) {
        return Err(format!("'{cell}' is not a quantity"));
    }
    let value = parse_number(number, 6)?;
    let unit = unit.trim_end_matches('.');
    // Letters that are misread digits and nothing else are no unit (`1OO` is not 1 "OO").
    let misread = |c: char| matches!(c, 'O' | 'o' | 'l' | 'I' | 'S' | 'B' | 'Z' | '|');
    // Nor are marks alone (`6.00)`), which may be a digit too.
    if !unit.is_empty() && unit.chars().all(|c| misread(c) || !c.is_alphanumeric()) {
        return Err(format!("'{cell}' is not a quantity"));
    }
    Ok((value, (!unit.is_empty()).then(|| unit.to_owned())))
}

/// A price per unit (`150.00`, `Rs. 150.00`, `150.00/Nos`).
pub(super) fn parse_price(cell: &str) -> Result<Decimal, String> {
    let mut parts = cell.split_whitespace().filter(|t| !is_filler(t));
    let (Some(one), None) = (parts.next(), parts.next()) else {
        return Err(format!("'{cell}' is not a price"));
    };
    let number = match one.split_once('/') {
        Some((n, unit)) if unit == "-" || unit.chars().all(char::is_alphabetic) => n,
        Some(_) => return Err(format!("'{cell}' is not a price")),
        None => one,
    };
    let number = number.trim_start_matches('\u{20b9}');
    parse_number(number, 6)
}

/// A percentage, with its sign unless `bare` allows a plain number (the heading says per cent).
pub(super) fn parse_percent(cell: &str, bare: bool) -> Result<Decimal, String> {
    let closed = close_percent(cell);
    let number = match closed.strip_suffix('%') {
        Some(n) => n,
        None if bare => closed.as_str(),
        None => return Err(format!("'{cell}' has no per cent sign")),
    };
    let value = parse_number(number, 3)?;
    if value > Decimal::ONE_HUNDRED {
        return Err(format!("'{cell}' is more than 100 per cent"));
    }
    Ok(value)
}

/// A round-off with the direction the bill prints: a minus before or after the figure, `(-)`,
/// brackets, a plus, or `less` said by the label. A figure that says neither is refused.
pub(super) fn parse_round_off(tail: &str, label_says_less: bool) -> Result<Paise, String> {
    let words: Vec<&str> = tail.split_whitespace().filter(|t| !is_filler(t)).collect();
    // Two figures are never run together: `(-) 0 40` is rupees and paise in columns of their own.
    let figures = words
        .iter()
        .filter(|w| w.chars().any(|c| c.is_ascii_digit()))
        .count();
    if figures > 1 {
        return Err(format!("'{tail}' holds more than one figure"));
    }
    let bare = words.concat();
    let signs = [("(-)", true), ("(+)", false), ("-", true), ("+", false)];
    let prefixed = signs
        .iter()
        .find_map(|(sign, less)| bare.strip_prefix(sign).map(|rest| (rest, *less)));
    let bracketed = bare
        .strip_prefix('(')
        .and_then(|r| r.strip_suffix(')'))
        .map(|rest| (rest, true));
    // `0.04-`. The dash of `0.04/-` closes a figure in rupees and says nothing.
    let trailing = bare
        .strip_suffix('-')
        .filter(|rest| !rest.ends_with('/'))
        .map(|rest| (rest, true));
    let (figure, less) = match (prefixed.or(bracketed).or(trailing), label_says_less) {
        (Some((rest, less)), _) => (rest, Some(less)),
        (None, true) => (bare.as_str(), Some(true)),
        (None, false) => (bare.as_str(), None),
    };
    let amount = parse_amount(figure)?;
    if amount.get() >= 100 {
        return Err(format!(
            "'{tail}' is a rupee or more, too much for a round-off"
        ));
    }
    match less {
        _ if amount == Paise::ZERO => Ok(amount),
        Some(true) => Ok(Paise::new(-amount.get())),
        Some(false) => Ok(amount),
        None => Err(format!(
            "'{tail}' does not say whether it is added or taken off"
        )),
    }
}

/// An HSN or SAC: 2, 4, 6 or 8 digits.
pub(super) fn parse_hsn(cell: &str) -> Result<String, String> {
    let cell = cell.trim();
    if all_digits(cell) && matches!(cell.len(), 2 | 4 | 6 | 8) {
        Ok(cell.to_owned())
    } else {
        Err(format!(
            "'{cell}' is not an HSN or SAC of 2, 4, 6 or 8 digits"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_two_digit_year_needs_today_and_a_day_between() {
        let today = Some(date!(2026 - 12 - 26));
        let read = |text: &str| parse_date(text, today).map(|d| (d.day, d.swappable));
        assert_eq!(read("15-03-26"), Ok((date!(2026 - 03 - 15), false)));
        assert_eq!(read("05/09/26"), Ok((date!(2026 - 09 - 05), true)));
        assert!(read("15-03-27").is_err(), "after today");
        assert!(read("15-03-16").is_err(), "before GST");
        assert!(parse_date("15-03-26", None).is_err());
        assert_eq!(day_first("15/03/26"), Some(true));
        assert_eq!(day_first("(03/15/2026)"), Some(false));
        assert_eq!(day_first("05/09/2026"), None);
        assert_eq!(day_first("15.000.00"), None);
    }

    #[test]
    fn a_round_off_needs_its_direction() {
        // Rupees x 100: 0.40 is 40 paise.
        assert_eq!(parse_round_off("-0.40", false), Ok(Paise::new(-40)));
        assert_eq!(parse_round_off("(-) 0.40", false), Ok(Paise::new(-40)));
        assert_eq!(parse_round_off("(0.40)", false), Ok(Paise::new(-40)));
        assert_eq!(parse_round_off("+0.40", false), Ok(Paise::new(40)));
        assert_eq!(parse_round_off("0.40", true), Ok(Paise::new(-40)));
        assert_eq!(parse_round_off("0.00", false), Ok(Paise::ZERO));
        assert!(parse_round_off("0.40", false).is_err());
        assert!(parse_round_off("(+/-) 0.40", false).is_err());
        assert!(parse_round_off("(-) 0 40", false).is_err());
        assert!(parse_round_off("(-) 40.00", false).is_err());
    }

    #[test]
    fn a_comma_read_as_a_point_is_put_back_only_where_nothing_else_fits() {
        assert_eq!(commas_for_points("17.700.00"), "17,700.00");
        assert_eq!(commas_for_points("Rs.1.23.456.50"), "Rs.1,23,456.50");
        assert_eq!(commas_for_points("CGST 1.350.00"), "CGST 1,350.00");
        // One mark, a date, a bad group, a lost point, a letter: left as they are.
        for text in [
            "17.700",
            "1700.00",
            "15.03.2026",
            "1.70.00",
            "17.700 00",
            "1.7O0.00",
            "1.2.3",
        ] {
            assert_eq!(commas_for_points(text), text);
        }
    }

    #[test]
    fn a_misread_letter_in_a_number_is_refused() {
        for cell in ["1O0 Nos", "l00", "1 00", "10,0", "", "1OO", "5 O"] {
            assert!(parse_quantity(cell).is_err(), "{cell}");
        }
        assert_eq!(
            parse_quantity("1,000 Nos."),
            Ok((Decimal::from(1000), Some("Nos".to_owned())))
        );
        assert!(parse_price("15O.00").is_err());
        assert!(parse_percent("18", false).is_err());
        assert_eq!(parse_percent("18", true), Ok(Decimal::from(18)));
        assert!(parse_hsn("48201").is_err());
    }
}
