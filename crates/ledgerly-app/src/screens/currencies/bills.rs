//! The opening bills form of the currencies screen (Alt+B): a bill-wise party ledger's opening
//! balance broken into bills, each in a foreign currency at its own rate or in rupees.
//!
//! The currency FAQ (`help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/`,
//! read 2026-11-30, Q2) gives the bill-wise details of a party's opening balance in a foreign
//! currency "with the Rate of Exchange", broken into several bills "at different Foreign Exchange
//! Rates". The mock state is `currencies.bills` (design/mock-v2/index.html).
//!
//! The bills are typed one a line: name, date, amount, Dr or Cr, for example
//! `EXP/101, 10-02-2026, $1000 @ 74.16, Dr`. The amount may itself hold commas (`1,000.50` or
//! `$1,000 @ 74.16`), so the name and date are the first two parts and the side the last, or the
//! last but one when a due date follows it. A name with a comma stands in double quotes, a quote
//! inside it written twice, as in a CSV file (round s111): `"Rent, March", 10-02-2026, 500, Dr`.
//!
//! The due date is optional (round s110) and may be given as credit days, as the product asks for
//! it on each bill of an opening balance: "give the credit period or the date when the bill is due
//! for Due date (or credit days)"
//! (<https://help.tallysolutions.com/docs/te9rel65/Creating_Masters/Accounts_Info/Creating_a_Party_Ledger.htm>,
//! read 2026-12-21). Days count from the bill's date, as in a voucher. "By default, the credit
//! period is specified in days. You can also use w, m, or y to indicate weeks, months, or years"
//! (<https://help.tallysolutions.com/set-up-receivables-and-payables-tracking-in-tallyprime/>, read
//! 2026-12-25), so `2 w`, `3 m` and `1 y` are read too (round s111). A month or year is a calendar
//! one: the same day of the later month. No page says which day a bill of the 31st is due in a
//! month without one, so that is refused and the due date is asked for. With nothing typed a bill keeps the due date held for its name, and `-`
//! takes that away. Naming a ledger that has opening bills fills the empty box with them.
//!
//! The bills saved replace the ledger's opening bills, and the engine sets its opening balance to
//! their total; with no line the opening bills are removed and the opening balance is kept.

use std::str::FromStr;

use egui::{RichText, Ui};
use ledgerly_api::{Api, Command, CurrencyCommand};
use ledgerly_core::{
    Decimal, DrCr, FinancialYear, Outcome, Paise, RoundingRule, SignedAmount, round_rupees_to_paise,
};
use ledgerly_model::{ForexAmount, OpeningBill};
use time::Date;

use crate::i18n::{t, tf};
use crate::screens::home::draw::title;
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date, parse_forex};
use crate::theme::{TEXT_INPUT, TEXT_META};
use crate::ui::{a11y, tokens};

use super::{currency_by_symbol, field, refusal};

/// The opening bills form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BillsForm {
    /// The bill-wise party ledger, by name.
    pub ledger: String,
    /// The bills, one a line: name, date, amount, Dr or Cr.
    pub bills: String,
    /// The ledger whose held bills were put in the box, and their text.
    filled: Option<(String, String)>,
}

impl BillsForm {
    /// Puts the opening bills held for the ledger named into the empty box, once, and takes them
    /// out again when another ledger is named and they were not changed. `held` has each ledger
    /// with opening bills and their lines.
    pub(super) fn fill(&mut self, held: &[(String, String)]) {
        let named = self.ledger.trim();
        if let Some((ledger, text)) = &self.filled {
            if ledger == named {
                return;
            }
            if self.bills == *text {
                self.bills.clear();
            }
            self.filled = None;
        }
        if self.bills.trim().is_empty()
            && let Some((ledger, text)) = held.iter().find(|(ledger, _)| ledger == named)
        {
            self.bills.clone_from(text);
            self.filled = Some((ledger.clone(), text.clone()));
        }
    }
}

/// Each ledger with opening bills, by name, and the lines that read back as them.
pub(super) fn held_lines(books: &ledgerly_model::Books) -> Vec<(String, String)> {
    books
        .masters
        .opening_bills
        .values()
        .filter_map(|held| {
            let ledger = books.masters.ledgers.get(&held.ledger)?;
            let lines: Vec<String> = held.bills.iter().map(|b| line_of(books, b)).collect();
            Some((ledger.name.clone(), lines.join("\n")))
        })
        .collect()
}

/// The line `bill` is typed as.
fn line_of(books: &ledgerly_model::Books, bill: &OpeningBill) -> String {
    let amount = match &bill.forex {
        None => bill.amount.amount.to_rupees().to_string(),
        Some(f) => {
            let symbol = books
                .masters
                .currencies
                .get(&f.currency)
                .map_or("?", |c| c.symbol.as_str());
            format!("{symbol}{} @ {}", f.amount, f.rate.0)
        }
    };
    let side = match bill.amount.side {
        DrCr::Dr => "Dr",
        DrCr::Cr => "Cr",
    };
    let due = bill
        .due_date
        .map_or_else(String::new, |d| format!(", {}", format_entry_date(d)));
    format!(
        "{}, {}, {amount}, {side}{due}",
        shown_name(&bill.name),
        format_entry_date(bill.date)
    )
}

/// `name` as typed: in double quotes when it could not be read back without them.
fn shown_name(name: &str) -> String {
    if name.contains(',') || name.starts_with('"') {
        format!("\"{}\"", name.replace('"', "\"\""))
    } else {
        name.to_owned()
    }
}

/// The name in double quotes that `line` begins with, and the rest of the line after its comma;
/// `None` when the line does not begin so (a quote left open, or text after the closing one, is
/// part of a plain name).
fn quoted_name(line: &str) -> Option<(String, &str)> {
    let mut rest = line.trim_start().strip_prefix('"')?;
    let mut name = String::new();
    loop {
        let (part, after) = rest.split_once('"')?;
        name.push_str(part);
        if let Some(more) = after.strip_prefix('"') {
            name.push('"');
            rest = more;
        } else {
            return Some((name, after.trim_start().strip_prefix(',')?));
        }
    }
}

/// One bill as read from its line, before its currency is looked up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TypedBill {
    name: String,
    date: Date,
    side: DrCr,
    amount: TypedAmount,
    due: TypedDue,
}

/// A bill's due date as typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypedDue {
    /// Nothing typed: the bill keeps the one held for its name.
    Held,
    /// `-`: none.
    None,
    /// A due date, typed or counted from the credit days.
    On(Date),
}

/// A bill's amount as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TypedAmount {
    /// Rupees.
    Rupees(Paise),
    /// An amount in a foreign currency with its rate.
    Forex(crate::screens::voucher_entry::ForexText),
}

/// Reads the bills, one a non-empty line, in the financial year `fy` (a date with no year falls
/// in it, as on every entry form).
///
/// # Errors
/// The reason, naming the line, when a line is not name, date, amount, Dr or Cr.
pub(super) fn parse_bills(text: &str, fy: FinancialYear) -> Result<Vec<TypedBill>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(at, line)| {
            parse_line(line, fy).map_err(|why| {
                tf(
                    "currencies.err.bill_line",
                    &[("line", &(at + 1).to_string()), ("why", &why)],
                )
            })
        })
        .collect()
}

fn parse_line(line: &str, fy: FinancialYear) -> Result<TypedBill, String> {
    let parts = || t("currencies.err.bill_parts");
    let (name, rest) = match quoted_name(line) {
        Some(quoted) => quoted,
        None => line
            .split_once(',')
            .map(|(name, rest)| (name.to_owned(), rest))
            .ok_or_else(parts)?,
    };
    let (date, rest) = rest.split_once(',').ok_or_else(parts)?;
    let Some((amount, last)) = rest.rsplit_once(',') else {
        return Err(t("currencies.err.bill_parts"));
    };
    // A due date stands after the side.
    let (amount, side, due) = match amount.rsplit_once(',') {
        Some((amount, side)) if side_of(last).is_none() && side_of(side).is_some() => {
            (amount, side, last)
        }
        Some(_) | None => (amount, last, ""),
    };
    let name = name.trim();
    if name.is_empty() {
        return Err(t("currencies.err.bill_name"));
    }
    let date = parse_entry_date(date, fy).map_err(|e| e.to_string())?;
    let side = side_of(side).ok_or_else(|| t("currencies.err.side"))?;
    let due = parse_due(due, date, fy)?;
    let amount = match parse_forex(amount) {
        Some(parsed) => TypedAmount::Forex(parsed.map_err(|e| e.to_string())?),
        None => TypedAmount::Rupees(rupees(amount)?),
    };
    Ok(TypedBill {
        name: name.to_owned(),
        date,
        side,
        amount,
        due,
    })
}

fn side_of(text: &str) -> Option<DrCr> {
    match text.trim().to_ascii_lowercase().as_str() {
        "dr" => Some(DrCr::Dr),
        "cr" => Some(DrCr::Cr),
        _other => None,
    }
}

/// The unit a credit period is given in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PeriodUnit {
    Days,
    Weeks,
    Months,
    Years,
}

/// Reads a credit period: a whole number alone or before `w`, `m`, `y` or the word for the unit,
/// in small or capital letters. `None` when `text` is not one.
fn credit_period(text: &str) -> Option<(u32, PeriodUnit)> {
    let split = text.find(|c: char| !c.is_ascii_digit());
    let (number, unit) = split.map_or((text, ""), |at| text.split_at(at));
    let unit = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "day" | "days" => PeriodUnit::Days,
        "w" | "week" | "weeks" => PeriodUnit::Weeks,
        "m" | "month" | "months" => PeriodUnit::Months,
        "y" | "year" | "years" => PeriodUnit::Years,
        _other => return None,
    };
    Some((number.parse().ok()?, unit))
}

/// The day a credit period of `count` `unit`s from `date` ends: `Ok(None)` when it is beyond the
/// calendar.
///
/// # Errors
/// The reason when the later month has no such day.
fn period_end(date: Date, count: u32, unit: PeriodUnit) -> Result<Option<Date>, String> {
    let count = i64::from(count);
    let months = match unit {
        PeriodUnit::Days => return Ok(date.checked_add(time::Duration::days(count))),
        PeriodUnit::Weeks => return Ok(date.checked_add(time::Duration::weeks(count))),
        PeriodUnit::Months => Some(count),
        PeriodUnit::Years => count.checked_mul(12),
    };
    let first = i64::from(date.year())
        .checked_mul(12)
        .and_then(|m| m.checked_add(i64::from(u8::from(date.month())) - 1))
        .zip(months)
        .and_then(|(from, more)| from.checked_add(more));
    let Some(at) = first else { return Ok(None) };
    let year = i32::try_from(at.div_euclid(12)).ok();
    let month = u8::try_from(at.rem_euclid(12) + 1)
        .ok()
        .and_then(|m| time::Month::try_from(m).ok());
    let (Some(year), Some(month)) = (year, month) else {
        return Ok(None);
    };
    if Date::from_calendar_date(year, month, 1).is_err() {
        return Ok(None);
    }
    Date::from_calendar_date(year, month, date.day())
        .map(Some)
        .map_err(|_| {
            tf(
                "currencies.err.bill_due_no_day",
                &[("day", &date.day().to_string())],
            )
        })
}

/// Reads the due date of a bill dated `date`: a date, or a credit period (`30`, `30 days`, `2 w`,
/// `3 m`, `1 y`).
fn parse_due(text: &str, date: Date, fy: FinancialYear) -> Result<TypedDue, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(TypedDue::Held);
    }
    if text == "-" {
        return Ok(TypedDue::None);
    }
    let bad = || tf("currencies.err.bill_due", &[("text", text)]);
    let due = if let Some((count, unit)) = credit_period(text) {
        period_end(date, count, unit)?.ok_or_else(bad)?
    } else {
        parse_entry_date(text, fy).map_err(|_| bad())?
    };
    if due < date {
        return Err(t("currencies.err.bill_due_early"));
    }
    Ok(TypedDue::On(due))
}

/// Rupees with at most two decimals; commas are allowed.
fn rupees(text: &str) -> Result<Paise, String> {
    let bad = || tf("currencies.err.bill_amount", &[("text", text.trim())]);
    let value = Decimal::from_str(text.trim().replace(',', "").as_str()).map_err(|_| bad())?;
    if value.round_dp(2) != value {
        return Err(bad());
    }
    round_rupees_to_paise(value, RoundingRule::HalfUpToPaise).map_err(|_| bad())
}

/// Saves `typed` as the opening bills of the ledger named `name`; returns the opening balance
/// the ledger now has.
///
/// # Errors
/// The reason when the ledger or a currency is not found, or the engine refuses the bills.
pub(super) fn set_opening_bills(
    api: &mut Api,
    name: &str,
    typed: &[TypedBill],
) -> Result<SignedAmount, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let named: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.name == name)
        .map(|l| l.id)
        .collect();
    let ledger = match named.as_slice() {
        [one] => *one,
        [] => return Err(tf("currencies.err.no_ledger", &[("name", name)])),
        [_, _, ..] => {
            return Err(tf(
                "currencies.err.many_ledgers",
                &[("count", &named.len().to_string()), ("name", name)],
            ));
        }
    };
    let held = books.masters.opening_bills.get(&ledger);
    let mut bills = Vec::with_capacity(typed.len());
    for bill in typed {
        let due_date = match bill.due {
            TypedDue::On(due) => Some(due),
            TypedDue::None => None,
            TypedDue::Held => held
                .and_then(|h| h.bills.iter().find(|b| b.name == bill.name))
                .and_then(|b| b.due_date),
        };
        let (paise, forex) = match &bill.amount {
            TypedAmount::Rupees(paise) => (*paise, None),
            TypedAmount::Forex(text) => {
                let currency = currency_by_symbol(api, &text.symbol)?;
                let paise = text.rupees().map_err(|e| e.to_string())?;
                let forex = ForexAmount {
                    currency: currency.id,
                    amount: text.amount,
                    rate: text.rate,
                };
                (paise, Some(forex))
            }
        };
        bills.push(OpeningBill {
            name: bill.name.clone(),
            date: bill.date,
            due_date,
            amount: match bill.side {
                DrCr::Dr => SignedAmount::dr(paise),
                DrCr::Cr => SignedAmount::cr(paise),
            },
            forex,
        });
    }
    refusal(
        api.execute(Command::Currency(CurrencyCommand::SetOpeningBills {
            ledger,
            bills,
        })),
    )?;
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    books
        .masters
        .ledgers
        .get(&ledger)
        .map(|l| l.opening)
        .ok_or_else(|| tf("currencies.err.no_ledger", &[("name", name)]))
}

/// The opening bills form's fields: the ledger, then the bills in a box of several lines.
pub(super) fn draw_bills_fields(ui: &mut Ui, f: &mut BillsForm, focus: bool) {
    title(ui, &t("currencies.bills.title"));
    field(
        ui,
        &t("currencies.ledger.ledger"),
        &mut f.ledger,
        &t("currencies.hint.bills_ledger"),
        focus,
    );
    let tk = tokens(ui);
    let label = t("currencies.bills.bills");
    ui.label(RichText::new(&label).size(TEXT_META).color(tk.text_2));
    let edit = egui::TextEdit::multiline(&mut f.bills)
        .font(egui::FontId::proportional(TEXT_INPUT))
        .desired_rows(5)
        .desired_width(ui.available_width());
    a11y::text_edit(ui, &label, edit);
    ui.add(
        egui::Label::new(
            RichText::new(t("currencies.hint.bills"))
                .size(TEXT_META)
                .color(tk.text_3),
        )
        .wrap(),
    );
    ui.add_space(10.0);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

    use super::*;
    use time::macros::date;

    fn fy() -> FinancialYear {
        FinancialYear::april(2026).unwrap()
    }

    #[test]
    fn a_line_with_commas_in_its_amount_is_read_by_its_first_two_parts_and_its_last() {
        let bills = parse_bills(
            "EXP/101, 10-02-2026, $1,000 @ 74.16, Dr\n\n OB/1 ,15-03-2026, 1,000.50 ,cr ",
            fy(),
        )
        .unwrap();
        assert_eq!(bills.len(), 2);
        assert_eq!(bills[0].name, "EXP/101");
        assert_eq!(bills[0].date, date!(2026 - 02 - 10));
        let TypedAmount::Forex(fx) = &bills[0].amount else {
            panic!("not forex");
        };
        // provenance: derived. "$1,000" is a thousand dollars.
        assert_eq!(fx.amount, Decimal::from(1000));
        assert_eq!(bills[1].side, DrCr::Cr);
        // provenance: derived. 1,000.50 rupees is 1,00,050 paise.
        assert_eq!(bills[1].amount, TypedAmount::Rupees(Paise::new(100_050)));
    }

    #[test]
    fn a_rupee_amount_with_three_decimals_is_refused_not_rounded() {
        let error = parse_bills("OB/1, 15-03-2026, 10.005, Dr", fy()).unwrap_err();
        assert!(error.starts_with("line 1 "), "{error}");
    }

    #[test]
    fn a_due_date_or_credit_days_may_follow_the_side() {
        // derived: 15 March 2026 and 30 days is 14 April (16 days left in March, 14 in April).
        let due = |text: &str| parse_bills(text, fy()).map(|b| b[0].due);
        let on = |d| Ok(TypedDue::On(d));
        assert_eq!(due("OB/1, 15-03-2026, 1,000, Dr"), Ok(TypedDue::Held));
        assert_eq!(due("OB/1, 15-03-2026, 1,000, Dr, -"), Ok(TypedDue::None));
        let april = date!(2026 - 04 - 14);
        assert_eq!(due("OB/1, 15-03-2026, 1,000, Dr, 14-04-2026"), on(april));
        assert_eq!(due("OB/1, 15-03-2026, 1,000, Dr, 30"), on(april));
        assert_eq!(due("OB/1, 15-03-2026, $1,000 @ 80, Cr, 30 days"), on(april));
        assert_eq!(
            due("OB/1, 15-03-2026, 1,000, Dr, 15-03-2026"),
            on(date!(2026 - 03 - 15))
        );
        let early = due("OB/1, 15-03-2026, 1,000, Dr, 14-03-2026").unwrap_err();
        assert!(
            early.contains(&t("currencies.err.bill_due_early")),
            "{early}"
        );
        assert!(due("OB/1, 15-03-2026, 1,000, Dr, soon").is_err());
        // The amount keeps its commas.
        let bills = parse_bills("OB/1, 15-03-2026, 1,000.50, Dr, 30", fy()).unwrap();
        assert_eq!(bills[0].amount, TypedAmount::Rupees(Paise::new(100_050)));
    }

    #[test]
    fn a_credit_period_may_be_in_weeks_months_or_years() {
        let due = |day: &str, period: &str| {
            parse_bills(&format!("OB/1, {day}, 1,000, Dr, {period}"), fy()).map(|b| b[0].due)
        };
        let on = |d| Ok(TypedDue::On(d));
        // derived: 15 March 2026 and 5 weeks, 35 days, is 19 April (16 left in March, 19 more).
        for text in ["5 w", "5W", "5 Weeks", "35"] {
            assert_eq!(due("15-03-2026", text), on(date!(2026 - 04 - 19)), "{text}");
        }
        // derived: the same day 5 months on; 11 months on is in the next year.
        for text in ["5 M", "5m", "5 months"] {
            assert_eq!(due("15-03-2026", text), on(date!(2026 - 08 - 15)), "{text}");
        }
        assert_eq!(due("15-03-2026", "11 m"), on(date!(2027 - 02 - 15)));
        for text in ["1 y", "1 Year", "12 m"] {
            assert_eq!(due("15-03-2026", text), on(date!(2027 - 03 - 15)), "{text}");
        }
        // derived: February 2026 and April 2026 have no 31st, and 2025 no 29 February.
        for (day, text) in [
            ("31-01-2026", "1 m"),
            ("31-03-2026", "1 m"),
            ("29-02-2024", "1 y"),
        ] {
            let why = due(day, text).unwrap_err();
            assert!(why.contains(&day[..2]), "{why}");
        }
        assert_eq!(due("29-02-2024", "2 y"), due("29-02-2024", "24 m"));
        for text in ["5 q", "w", "2 w 3", "-2 w", "99999999 y", "4294967295 y"] {
            assert!(due("15-03-2026", text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_quote_that_is_not_round_the_whole_name_is_part_of_it() {
        // derived: read as they were before names could stand in quotes.
        for name in ["\"Old\" INV 1", "\"INV 1"] {
            let bills = parse_bills(&format!("{name}, 1-3-2026, 500, Dr"), fy()).unwrap();
            assert_eq!(bills[0].name, name);
        }
    }

    #[test]
    fn a_bill_whose_name_has_a_comma_is_shown_so_that_it_saves_again() {
        // derived: an import gives the names below as they are; the lines the form shows for
        // them must read back as the same three bills, not as other names, dates or amounts.
        let dir = tempfile::tempdir().unwrap();
        let clock = ledgerly_core::Clock::Fixed(time::OffsetDateTime::UNIX_EPOCH);
        let mut api =
            ledgerly_sample::forex::create_with_forex(&dir.path().join("f.ledgerly"), clock)
                .unwrap();
        let held = |api: &Api| {
            let Ok(Outcome::Value(books)) = api.books() else {
                panic!("no books");
            };
            let ledgers = &books.masters.ledgers;
            let party = ledgers.values().find(|l| l.name == "Gulf Agro Imports");
            let party = party.unwrap().id;
            let bills = books.masters.opening_bills.get(&party);
            let lines = held_lines(&books);
            let lines = lines.into_iter().find(|(l, _)| l == "Gulf Agro Imports");
            (
                party,
                bills.map(|b| b.bills.clone()),
                lines.map(|(_, text)| text),
            )
        };
        let bills: Vec<OpeningBill> = ["Rent, March", "\"Old\", 1-3-2026", "INV 7\""]
            .iter()
            .map(|name| OpeningBill {
                name: (*name).to_owned(),
                date: date!(2026 - 03 - 15),
                due_date: None,
                amount: SignedAmount::dr(Paise::new(100_050)),
                forex: None,
            })
            .collect();
        let ledger = held(&api).0;
        let saved = Command::Currency(CurrencyCommand::SetOpeningBills {
            ledger,
            bills: bills.clone(),
        });
        refusal(api.execute(saved)).unwrap();
        let shown = held(&api).2.unwrap();
        let typed = parse_bills(&shown, fy()).unwrap_or_else(|e| panic!("{e}\n{shown}"));
        set_opening_bills(&mut api, "Gulf Agro Imports", &typed).unwrap();
        assert_eq!(held(&api).1.unwrap(), bills, "{shown}");
    }

    #[test]
    fn naming_a_ledger_shows_its_bills_until_they_are_changed() {
        let held = vec![("Asha".to_owned(), "OB/1, 15-03-2026, 900, Dr".to_owned())];
        let mut form = BillsForm::default();
        "Asha".clone_into(&mut form.ledger);
        form.fill(&held);
        assert_eq!(form.bills, held[0].1);
        // Emptied on purpose, it stays empty.
        form.bills.clear();
        form.fill(&held);
        assert_eq!(form.bills, "");
        // Another name that only begins alike takes the untouched lines out again.
        let mut form = BillsForm::default();
        "Asha".clone_into(&mut form.ledger);
        form.fill(&held);
        "Asha Traders".clone_into(&mut form.ledger);
        form.fill(&held);
        assert_eq!(form.bills, "");
        // What was typed is never replaced.
        "X/1, 1-3-2026, 5, Dr".clone_into(&mut form.bills);
        "Asha".clone_into(&mut form.ledger);
        form.fill(&held);
        assert_eq!(form.bills, "X/1, 1-3-2026, 5, Dr");
    }

    #[test]
    fn a_bill_saved_again_keeps_its_due_date_and_is_shown_with_it() {
        // derived: OB/1 came with a due date of 30 April 2026 (an import gives one). Saving it
        // again with another amount, beside a new bill, must not lose the date its ageing needs.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("forex.ledgerly");
        let clock = ledgerly_core::Clock::Fixed(time::OffsetDateTime::UNIX_EPOCH);
        let mut api = ledgerly_sample::forex::create_with_forex(&path, clock).unwrap();
        let bills_of = |api: &Api| {
            let Ok(Outcome::Value(b)) = api.books() else {
                panic!("no books");
            };
            let party = b
                .masters
                .ledgers
                .values()
                .find(|l| l.name == "Gulf Agro Imports")
                .map(|l| l.id)
                .unwrap();
            let bills = b.masters.opening_bills.get(&party).cloned();
            (party, bills.map_or_else(Vec::new, |b| b.bills))
        };
        let (party, _) = bills_of(&api);
        let due = date!(2026 - 04 - 30);
        let imported = OpeningBill {
            name: "OB/1".to_owned(),
            date: date!(2026 - 03 - 15),
            due_date: Some(due),
            amount: SignedAmount::dr(Paise::new(100_000)),
            forex: None,
        };
        refusal(
            api.execute(Command::Currency(CurrencyCommand::SetOpeningBills {
                ledger: party,
                bills: vec![imported],
            })),
        )
        .unwrap();
        let year = FinancialYear::containing(date!(2026 - 04 - 01)).unwrap();
        let text = "OB/1, 15-03-2026, 900, Dr\nOB/2, 16-03-2026, 50, Dr";
        let typed = parse_bills(text, year).unwrap();
        set_opening_bills(&mut api, "Gulf Agro Imports", &typed).unwrap();
        let dates: Vec<_> = bills_of(&api).1.iter().map(|b| b.due_date).collect();
        assert_eq!(dates, [Some(due), None]);
        // The lines shown for the ledger have the date and read back as the same bills.
        let Ok(Outcome::Value(books)) = api.books() else {
            panic!("no books");
        };
        let shown = held_lines(&books);
        let (_, lines) = shown
            .iter()
            .find(|(l, _)| l == "Gulf Agro Imports")
            .unwrap();
        assert!(lines.starts_with("OB/1, 15-03-2026, 900"), "{lines}");
        assert!(lines.contains(", Dr, 30-04-2026"), "{lines}");
        let before = bills_of(&api).1;
        let typed = parse_bills(lines, year).unwrap();
        set_opening_bills(&mut api, "Gulf Agro Imports", &typed).unwrap();
        assert_eq!(bills_of(&api).1, before);
        // `-` takes the date away.
        let typed = parse_bills("OB/1, 15-03-2026, 900, Dr, -", year).unwrap();
        set_opening_bills(&mut api, "Gulf Agro Imports", &typed).unwrap();
        assert_eq!(bills_of(&api).1[0].due_date, None);
    }
}
