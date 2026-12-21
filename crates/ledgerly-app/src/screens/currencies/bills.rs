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
//! `$1,000 @ 74.16`), so the name and date are the first two parts and the side the last. The
//! bills saved replace the ledger's opening bills, and the engine sets its opening balance to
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
use crate::screens::voucher_entry::{parse_entry_date, parse_forex};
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
}

/// One bill as read from its line, before its currency is looked up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TypedBill {
    name: String,
    date: Date,
    side: DrCr,
    amount: TypedAmount,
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
    let mut head = line.splitn(3, ',');
    let (Some(name), Some(date), Some(rest)) = (head.next(), head.next(), head.next()) else {
        return Err(t("currencies.err.bill_parts"));
    };
    let Some((amount, side)) = rest.rsplit_once(',') else {
        return Err(t("currencies.err.bill_parts"));
    };
    let name = name.trim();
    if name.is_empty() {
        return Err(t("currencies.err.bill_name"));
    }
    let date = parse_entry_date(date, fy).map_err(|e| e.to_string())?;
    let side = match side.trim().to_ascii_lowercase().as_str() {
        "dr" => DrCr::Dr,
        "cr" => DrCr::Cr,
        _other => return Err(t("currencies.err.side")),
    };
    let amount = match parse_forex(amount) {
        Some(parsed) => TypedAmount::Forex(parsed.map_err(|e| e.to_string())?),
        None => TypedAmount::Rupees(rupees(amount)?),
    };
    Ok(TypedBill {
        name: name.to_owned(),
        date,
        side,
        amount,
    })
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
        // The form has no due date, so a bill that has one (from an import) keeps it.
        let due_date = held
            .and_then(|h| h.bills.iter().find(|b| b.name == bill.name))
            .and_then(|b| b.due_date);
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
    fn a_bill_saved_again_keeps_the_due_date_the_form_does_not_show() {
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
    }
}
