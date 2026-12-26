//! The Schedule III, Division I statements (round s111): the heads the user chooses, kept in the
//! company file, and the runs of our own statements the engine
//! ([`ledgerly_reports::schedule3`], which has the source of the form) works from.
//!
//! Each choice is one audited setting, empty when taken back:
//!
//! - `schedule3.group.<id>`, `schedule3.stock.<id>`: `<head>|<name of the group>`. An id of a
//!   deleted group can go to a new one, so a choice counts only while the group has the name it
//!   had when it was made; a renamed group is unmapped until its head is chosen again.
//! - `schedule3.ledger.<id>`, `schedule3.stock.all`: `<head>`. A ledger's id is never used again.
//! - `schedule3.part.<ledger id>.<date>`: `<head>|<paise>`, the part of the ledger's balance on
//!   that date that stands under another head.

use std::str::FromStr;

use ledgerly_core::{
    Date, FinancialYear, GroupId, LedgerId, Outcome, Paise, Period, PeriodError, StockGroupId,
};
use ledgerly_model::Books;
use ledgerly_reports::balance_sheet::balance_sheet as our_balance_sheet;
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::schedule3::{
    Account, EarlierSheet, Facts, Head, Mapping, Part, Previous, Statement, Target, refusal,
    refused, schedule3_profit, schedule3_sheet, statement_of,
};
use ledgerly_reports::{Detail, Report, ReportKind, ReportParams};
use ledgerly_stock::StockValuation;
use ledgerly_store::Event;

use crate::analysis::statement;
use crate::error::ApiError;
use crate::facade::Api;
use crate::report::{opening_valuations, valuations_at};

/// The start of every key of this module.
const PREFIX: &str = "schedule3.";

/// What a refusal of a choice names.
const HEADS: &str = "the Schedule III head";

/// Unwraps an [`Outcome`] inside a function returning `Result<Outcome<_>, _>`, passing
/// `Unsupported` straight out.
macro_rules! supported {
    ($e:expr) => {
        match $e {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    };
}

fn key_of(target: Target) -> String {
    match target {
        Target::Group(id) => format!("{PREFIX}group.{}", id.0),
        Target::Ledger(id) => format!("{PREFIX}ledger.{}", id.0),
        Target::StockGroup(id) => format!("{PREFIX}stock.{}", id.0),
        Target::AllStock => format!("{PREFIX}stock.all"),
    }
}

/// The name a choice for `target` is tied to: a group's, whose id can be used again.
fn name_of(books: &Books, target: Target) -> Option<&str> {
    match target {
        Target::Group(id) => books.masters.groups.get(&id).map(|g| g.name.as_str()),
        Target::StockGroup(id) => books.masters.stock_groups.get(&id).map(|g| g.name.as_str()),
        Target::Ledger(_) | Target::AllStock => None,
    }
}

/// Whether `part` can be the part of a balance: not less than nil, and under one line of the
/// Balance Sheet.
fn can_be_part(part: Part) -> bool {
    !part.amount.is_negative()
        && part.head != Head::TradePayablesByClass
        && part.head.statement() == Statement::BalanceSheet
}

/// One stored setting read into `mapping`; `None` for a value this build cannot read, or that no
/// choice could have stored.
fn read(books: &Books, mapping: &mut Mapping, rest: &str, value: &str) -> Option<()> {
    let (kind, id) = rest.split_once('.')?;
    if kind == "part" {
        let (ledger, date) = id.split_once('.')?;
        let (head, paise) = value.split_once('|')?;
        let part = Part {
            head: Head::from_code(head)?,
            amount: Paise::new(paise.parse().ok()?),
        };
        let at = (LedgerId(ledger.parse().ok()?), iso_date(date)?);
        if !can_be_part(part) {
            return None;
        }
        mapping.parts.insert(at, part);
        return Some(());
    }
    let target = if kind == "ledger" {
        Target::Ledger(LedgerId(id.parse().ok()?))
    } else if kind == "group" {
        Target::Group(GroupId(id.parse().ok()?))
    } else if kind == "stock" && id == "all" {
        Target::AllStock
    } else if kind == "stock" {
        Target::StockGroup(StockGroupId(id.parse().ok()?))
    } else {
        return None;
    };
    let (code, name) = match value.split_once('|') {
        Some((code, name)) => (code, Some(name)),
        None => (value, None),
    };
    let head = Head::from_code(code)?;
    let of_stock = matches!(target, Target::StockGroup(_) | Target::AllStock);
    if of_stock && !Head::OF_STOCK.contains(&head) {
        return None;
    }
    if name_of(books, target) == name {
        mapping.heads.insert(target, head);
    }
    Some(())
}

/// A date written YYYY-MM-DD.
fn iso_date(text: &str) -> Option<Date> {
    let mut parts = text.splitn(3, '-');
    let year = i32::from_str(parts.next()?).ok()?;
    let month = u8::from_str(parts.next()?).ok()?;
    let day = u8::from_str(parts.next()?).ok()?;
    Date::from_calendar_date(year, ledgerly_core::Month::try_from(month).ok()?, day).ok()
}

impl Api {
    /// The heads chosen for the Schedule III statements. What has none is not in it.
    ///
    /// # Errors
    /// [`ApiError::BadSetting`] for a stored value this build cannot read; [`ApiError::Store`]
    /// when the journal cannot be read; [`ApiError::Stale`] when the books are not loaded.
    pub fn schedule3_heads(&self) -> Result<Outcome<Mapping>, ApiError> {
        let books = supported!(self.cached_books()?);
        self.schedule3_mapping(books).map(Outcome::Value)
    }

    fn schedule3_mapping(&self, books: &Books) -> Result<Mapping, ApiError> {
        let journal = self.journal()?;
        let mut latest: std::collections::BTreeMap<&str, &str> = std::collections::BTreeMap::new();
        for record in journal.iter() {
            if let Event::SettingChanged { key, after, .. } = &record.event
                && let Some(rest) = key.strip_prefix(PREFIX)
            {
                latest.insert(rest, after);
            }
        }
        let mut mapping = Mapping::default();
        for (rest, value) in latest {
            if !value.is_empty() && read(books, &mut mapping, rest, value).is_none() {
                return Err(ApiError::BadSetting {
                    key: format!("{PREFIX}{rest}"),
                    value: value.to_owned(),
                });
            }
        }
        Ok(mapping)
    }

    /// Chooses the head of `target`, or with `None` takes the choice back.
    ///
    /// `Unsupported`, with the reason and nothing stored, when the target is not in the books or
    /// the head is a line it cannot go to ([`refusal`]).
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be committed; [`ApiError::Stale`] when the
    /// books are not loaded.
    pub fn set_schedule3_head(
        &mut self,
        target: Target,
        head: Option<Head>,
    ) -> Result<Outcome<()>, ApiError> {
        let books = supported!(self.cached_books()?);
        let value = match head {
            None => String::new(),
            Some(head) => {
                if let Some(why) = refusal(books, target, head) {
                    return Ok(Outcome::unsupported(HEADS, why));
                }
                match name_of(books, target) {
                    Some(name) => format!("{}|{name}", head.code()),
                    None => head.code().to_owned(),
                }
            }
        };
        self.change_setting(&key_of(target), &value)?;
        Ok(Outcome::Value(()))
    }

    /// Says what part of `ledger`'s balance on `on` stands under another head, such as the part of
    /// a term loan due within twelve months; a nil part says there is none, and `None` takes the
    /// statement back.
    ///
    /// `Unsupported`, with the reason and nothing stored, when the ledger has no head of its own
    /// yet, is not a balance sheet ledger, or the head or amount cannot be used. That the part is
    /// not more than the balance is checked when the statement is made.
    ///
    /// # Errors
    /// As [`Api::set_schedule3_head`].
    pub fn set_schedule3_part(
        &mut self,
        ledger: LedgerId,
        on: Date,
        part: Option<Part>,
    ) -> Result<Outcome<()>, ApiError> {
        let books = supported!(self.cached_books()?);
        let value = match part {
            None => String::new(),
            Some(part) => {
                let mapping = self.schedule3_mapping(books)?;
                let whole = mapping.of_ledger(books, ledger);
                let why = if part.amount.is_negative() {
                    Some("the part is an amount of the balance, not less than nil".to_owned())
                } else if part.head == Head::TradePayablesByClass {
                    Some("choose one of the two lines of trade payables for the part".to_owned())
                } else if whole.is_none() {
                    Some("choose the head of the ledger or its group first".to_owned())
                } else if whole == Some(part.head) {
                    Some("the part is under the same head as the rest of the balance".to_owned())
                } else {
                    refusal(books, Target::Ledger(ledger), part.head).or_else(|| {
                        let group = books.masters.ledgers.get(&ledger).and_then(|l| l.group);
                        (statement_of(books, group) != Some(Statement::BalanceSheet)).then(|| {
                            "only a balance of the Balance Sheet can be divided by date".to_owned()
                        })
                    })
                };
                if let Some(why) = why {
                    return Ok(Outcome::unsupported(HEADS, why));
                }
                format!("{}|{}", part.head.code(), part.amount.get())
            }
        };
        self.change_setting(&format!("{PREFIX}part.{}.{on}", ledger.0), &value)?;
        Ok(Outcome::Value(()))
    }
}

/// The previous reporting period of `p`: the twelve months before it, when it starts a financial
/// year and the books reach back. The Schedule asks for the figures of the "immediately preceding
/// reporting period" (General Instruction 5).
fn previous_period(p: &ReportParams) -> Result<Previous<Period>, PeriodError> {
    let from = p.period.from();
    if from != FinancialYear::containing(from)?.period()?.from() {
        return Ok(Previous::NotShown(
            "this period does not start with a financial year".to_owned(),
        ));
    }
    let last = from.previous_day().ok_or(PeriodError::OutOfRange)?;
    let year = FinancialYear::containing(last)?.period()?;
    Ok(Previous::Given(year))
}

/// The books' own balance sheet as of `on`, down to its ledgers.
fn sheet_on(books: &Books, p: &ReportParams, on: Date) -> Result<Outcome<Report>, ApiError> {
    let params = ReportParams {
        as_of: on,
        ..statement(p, ReportKind::BalanceSheet, Detail::Detailed)
    };
    Ok(our_balance_sheet(
        books,
        &params,
        &valuations_at(books, on),
    )?)
}

/// Runs the Schedule III Balance Sheet.
pub(crate) fn balance_sheet(
    api: &Api,
    books: &Books,
    p: &ReportParams,
) -> Result<Outcome<Report>, ApiError> {
    if let Some(refused) = refused(p) {
        return Ok(refused);
    }
    let mapping = api.schedule3_mapping(books)?;
    let suppliers = api.msme_suppliers()?;
    let facts = Facts {
        mapping: &mapping,
        suppliers: &suppliers,
    };
    let now = supported!(sheet_on(books, p, p.as_of)?);
    let begin = books.company.books_begin;
    let day_before = begin.previous_day();
    let earlier;
    let before = match previous_period(p).map_err(ledgerly_reports::ReportError::from)? {
        Previous::NotShown(why) => Previous::NotShown(why),
        Previous::Given(year) if Some(year.to()) == day_before => {
            Previous::Given((year.to(), EarlierSheet::Openings))
        }
        Previous::Given(year) if year.to() < begin => {
            Previous::NotShown(format!("the books begin on {begin}"))
        }
        Previous::Given(year) => {
            // Books that cannot state last year can still state this one.
            match sheet_on(books, p, year.to())? {
                Outcome::Value(sheet) => {
                    earlier = sheet;
                    Previous::Given((year.to(), EarlierSheet::Sheet(&earlier)))
                }
                Outcome::Unsupported(u) => Previous::NotShown(u.reason),
            }
        }
    };
    Ok(schedule3_sheet(books, p, &facts, &now, &before)?)
}

/// The books' own Profit & Loss A/c of `period`, down to its ledgers, with its stock values.
struct OurAccount {
    report: Report,
    opening: Vec<StockValuation>,
    closing: Vec<StockValuation>,
}

impl OurAccount {
    fn of(books: &Books, p: &ReportParams, period: Period) -> Result<Outcome<Self>, ApiError> {
        let params = ReportParams {
            period,
            as_of: period.to().min(p.as_of.max(period.from())),
            ..statement(p, ReportKind::ProfitAndLoss, Detail::Detailed)
        };
        let opening = opening_valuations(books, period.from());
        let closing = valuations_at(books, period.to());
        let report = supported!(profit_loss(books, &params, &opening, &closing)?);
        Ok(Outcome::Value(OurAccount {
            report,
            opening: supported!(opening),
            closing: supported!(closing),
        }))
    }

    fn view(&self) -> Account<'_> {
        Account {
            report: &self.report,
            opening: &self.opening,
            closing: &self.closing,
        }
    }
}

/// Runs the Schedule III Statement of Profit and Loss.
pub(crate) fn profit_and_loss(
    api: &Api,
    books: &Books,
    p: &ReportParams,
) -> Result<Outcome<Report>, ApiError> {
    if let Some(refused) = refused(p) {
        return Ok(refused);
    }
    let mapping = api.schedule3_mapping(books)?;
    let suppliers = api.msme_suppliers()?;
    let facts = Facts {
        mapping: &mapping,
        suppliers: &suppliers,
    };
    let now = supported!(OurAccount::of(books, p, p.period)?);
    let begin = books.company.books_begin;
    let earlier;
    let before = match previous_period(p).map_err(ledgerly_reports::ReportError::from)? {
        Previous::NotShown(why) => Previous::NotShown(why),
        Previous::Given(year) if year.to() < begin => {
            Previous::NotShown(format!("the books begin on {begin}"))
        }
        Previous::Given(year) => match OurAccount::of(books, p, year)? {
            Outcome::Value(account) => {
                earlier = account;
                Previous::Given((year, earlier.view()))
            }
            Outcome::Unsupported(u) => Previous::NotShown(u.reason),
        },
    };
    Ok(schedule3_profit(books, p, &facts, now.view(), &before)?)
}
