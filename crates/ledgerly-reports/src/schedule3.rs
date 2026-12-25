//! The Balance Sheet and the Statement of Profit and Loss in the form of Schedule III to the
//! Companies Act, 2013, Division I (round s111).
//!
//! **The form.** Read on 2026-12-25 in India Code's copy of the Act, headed "As on the 1st
//! September, 2026" (`A2013-18.pdf`, item 123456789/496128 of <https://indiacode.gov.in>, the
//! site <https://www.indiacode.nic.in> sends to): Schedule III, Division I, Part I (Balance Sheet)
//! and Part II (Statement of Profit and Loss) with their General Instructions, pages 279 to 299.
//! That copy has the changes of G.S.R. 207(E) of 24 March 2021 in force from 1 April 2021
//! ("Property, Plant and Equipment" for "Tangible assets", "Total Income" for "Total Revenue",
//! "shall" for "may" in the rounding instruction); the notification itself was read there too
//! (item 123456789/508878).
//!
//! **The mapping.** Which line a group or ledger belongs to is the company's to say, since it
//! turns on facts the books do not hold (whether a loan is due within twelve months, whether a
//! deposit is an investment). Nothing is mapped until the user maps it
//! (<https://help.tallysolutions.com/prepare-fs-for-schedule-iii-for-division-i/>, read
//! 2026-12-25: a ledger without a head is "Unmapped", and a balance can be divided between
//! Current and Non-Current for each year). While anything with a balance is unmapped the report
//! lists it by name and amount and shows no line of the statement at all, so no figure can be
//! taken for a complete one.
//!
//! **What the Schedule itself settles**, and so is not asked: the balance of profit and loss is
//! the "Surplus" under Reserves and surplus, negative when it is a loss (Part I, instruction 6 B
//! (i)(h) and (iii)), and stock is Inventories (instruction 6 O).
//!
//! **The figures** are those of our own Balance Sheet and Profit & Loss A/c, taken from the rows
//! of those reports; the two totals must agree and the profit must be the Profit & Loss A/c's, or
//! the report is an error.
//!
//! **Line XI.** The Schedule prints "Profit (Loss) for the period from continuing operations
//! (VII-VIII)". VII less VIII is line IX, the profit before tax, and with it line XV would leave
//! the tax of line X out of the profit for the period and out of the Surplus in the Balance Sheet.
//! It is worked here as IX less X, and the report says so in a note.
//!
//! **What is not given**: earnings per share (the number of shares is not in the books), the notes
//! to accounts, and the rounding instruction 4 asks for (figures are in rupees and paise).

mod heads;

use std::collections::BTreeMap;

use ledgerly_core::{Date, LedgerId, Outcome, Paise, Period, SignedAmount, StockGroupId};
use ledgerly_model::{Books, EnterpriseClass, MsmeHistory, ReservedLedger};
use ledgerly_stock::StockValuation;

use crate::analysis::AnalysisKind;
use crate::balance_sheet::{PROFIT_LABEL, STOCK_LABEL, under_stock_in_hand};
use crate::{
    Cell, ColumnHeader, ColumnSpec, Detail, DrillKey, Report, ReportError, ReportFilter,
    ReportKind, ReportParams, ReportRow, RowKind,
};

pub use heads::{Head, Mapping, Part, Statement, Target, refusal, statement_of};

/// Title of the Balance Sheet.
pub const SHEET_TITLE: &str = "Schedule III Balance Sheet";
/// Title of the Statement of Profit and Loss.
pub const PROFIT_TITLE: &str = "Schedule III Statement of Profit and Loss";
/// What the cell of a statement that is not shown names.
pub const NOT_SHOWN: &str = "Schedule III statement";
/// The cell of a line whose facts are not in the books.
const NOT_GIVEN: &str = "Not given";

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

/// What the user has told the books for these statements.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    /// The heads chosen.
    pub mapping: &'a Mapping,
    /// The enterprise class of each supplier, for the two lines of trade payables.
    pub suppliers: &'a BTreeMap<LedgerId, MsmeHistory>,
}

/// The Profit & Loss A/c of a period, detailed, with the stock it was worked out from.
#[derive(Debug, Clone, Copy)]
pub struct Account<'a> {
    /// The report, down to its ledgers.
    pub report: &'a Report,
    /// The stock items' values on the day before the period.
    pub opening: &'a [StockValuation],
    /// Their values on its last day.
    pub closing: &'a [StockValuation],
}

/// The previous reporting period's figures, or why the statement goes without them.
#[derive(Debug, Clone)]
pub enum Previous<T> {
    /// The figures, and the date or period they are of.
    Given(T),
    /// The reason they are not shown.
    NotShown(String),
}

/// The balance sheet at the end of the previous reporting period.
#[derive(Debug, Clone, Copy)]
pub enum EarlierSheet<'a> {
    /// Our Balance Sheet of that date, detailed.
    Sheet(&'a Report),
    /// The books begin the day after, so it is the opening balances.
    Openings,
}

/// The parameters these statements do not compute; `None` when they can run.
#[must_use]
pub fn refused(params: &ReportParams) -> Option<Outcome<Report>> {
    let why = if params.columns != ColumnSpec::Single {
        "the Schedule sets the columns: the current reporting period and the previous one"
    } else if params.filter != ReportFilter::default() || params.exceptions_only {
        "a filtered statement would not agree; clear the filter"
    } else {
        return None;
    };
    Some(Outcome::unsupported(NOT_SHOWN, why))
}

/// Why an amount has no line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Why {
    Unmapped,
    NoClass,
    ClassDisagrees,
    NoHead,
}

impl Why {
    const ALL: [Why; 4] = [
        Why::Unmapped,
        Why::NoClass,
        Why::ClassDisagrees,
        Why::NoHead,
    ];

    /// The heading its amounts are listed under.
    fn heading(self) -> &'static str {
        match self {
            Why::Unmapped => "Unmapped: no Schedule III head chosen",
            Why::NoClass => "Suppliers without an MSME entry on the date",
            Why::ClassDisagrees => "Suppliers whose MSME entry does not agree with the head chosen",
            Why::NoHead => "Differences in the books that no head takes",
        }
    }

    /// What the user does about them.
    fn remedy(self) -> &'static str {
        match self {
            Why::Unmapped => {
                "Choose a head for each unmapped group, ledger or stock group under Schedule III heads. The statement is shown when every amount has one."
            }
            Why::NoClass => {
                "Trade payables are divided by each supplier's MSME entry. Add the missing entries under MSME suppliers, or choose one of the two lines for the supplier under Schedule III heads."
            }
            Why::ClassDisagrees => {
                "A supplier recorded as micro or small is among the others, or the other way round. Correct its MSME entry or its head."
            }
            Why::NoHead => {
                "Correct the opening balances until they agree, and record the forex adjustment, before the statement is prepared."
            }
        }
    }
}

/// An amount of the books and the line it goes to, debit positive.
#[derive(Debug, Clone)]
struct Item {
    name: String,
    key: Option<DrillKey>,
    amount: Paise,
    to: Result<Head, Why>,
    provisional: bool,
}

/// One column of a statement.
#[derive(Debug, Default)]
struct Column {
    items: Vec<Item>,
    /// Why stock, and what rests on it, is provisional.
    provisional: Option<String>,
}

/// A figure, debit positive, and whether it rests on a provisional stock value.
#[derive(Debug, Clone, Copy, Default)]
struct Figure {
    amount: Paise,
    provisional: bool,
}

impl Figure {
    fn plus(self, other: Figure) -> Result<Figure, ReportError> {
        Ok(Figure {
            amount: self.amount.checked_add(other.amount)?,
            provisional: self.provisional || other.provisional,
        })
    }
}

impl Column {
    /// The figure of the line `head`.
    fn of(&self, head: Head) -> Result<Figure, ReportError> {
        self.sum(|h| h == head)
    }

    /// The figure of every line `wanted` takes.
    fn sum(&self, wanted: impl Fn(Head) -> bool) -> Result<Figure, ReportError> {
        let mut total = Figure::default();
        for item in self.items.iter().filter(|i| i.to.is_ok_and(&wanted)) {
            total = total.plus(Figure {
                amount: item.amount,
                provisional: item.provisional,
            })?;
        }
        Ok(total)
    }

    /// The cell of `figure`, stated as a debit or as a credit.
    fn cell(&self, figure: Figure, debit: bool) -> Result<Cell, ReportError> {
        Ok(match (&self.provisional, figure.provisional) {
            (Some(reason), true) => Cell::Provisional {
                amount: SignedAmount::from_signed(figure.amount)?,
                reason: reason.clone(),
            },
            (Some(_) | None, _) => Cell::Signed(if debit {
                figure.amount
            } else {
                figure.amount.checked_neg()?
            }),
        })
    }
}

/// The amount in a cell of the statements this module reads, debit positive, and its reason when
/// provisional. `None` for an empty cell.
fn amount_in(cell: &Cell) -> Result<Option<(Paise, Option<String>)>, ReportError> {
    Ok(match cell {
        Cell::Amount(a) => Some((a.to_signed()?, None)),
        // The profit, positive for a profit: a credit.
        Cell::Signed(p) => Some((p.checked_neg()?, None)),
        Cell::Provisional { amount, reason } => Some((amount.to_signed()?, Some(reason.clone()))),
        Cell::Empty => None,
        Cell::Qty(_) | Cell::Text(_) | Cell::Date(_) | Cell::Unsupported(_) => {
            return Err(ReportError::Invalid {
                field: "statement".to_owned(),
                reason: "a cell of the books' own statement is not an amount".to_owned(),
            });
        }
    })
}

/// The one amount of a row: a balance sheet row has it in one of its two columns.
fn amount_of(row: &ReportRow) -> Result<Option<(Paise, Option<String>)>, ReportError> {
    for cell in &row.cells {
        if let Some(found) = amount_in(cell)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// The two lines of trade payables, by the class recorded for the supplier on `on`: "micro
/// enterprises and small enterprises", and every other creditor (Part I, Current liabilities (b)).
fn payable_line(suppliers: &Facts<'_>, ledger: LedgerId, on: Date) -> Option<Head> {
    let fact = suppliers.suppliers.get(&ledger)?.on(on)?;
    Some(match fact.class {
        EnterpriseClass::Micro | EnterpriseClass::Small => Head::TradePayablesMse,
        EnterpriseClass::Medium | EnterpriseClass::None => Head::TradePayablesOthers,
    })
}

/// The line the ledger's balance on `on` goes to.
fn sheet_line(books: &Books, facts: &Facts<'_>, ledger: LedgerId, on: Date) -> Result<Head, Why> {
    let head = facts
        .mapping
        .of_ledger(books, ledger)
        .filter(|h| h.statement() == Statement::BalanceSheet)
        .ok_or(Why::Unmapped)?;
    let recorded = payable_line(facts, ledger, on);
    match head {
        Head::TradePayablesByClass => recorded.ok_or(Why::NoClass),
        Head::TradePayablesMse | Head::TradePayablesOthers
            if recorded.is_some_and(|r| r != head) =>
        {
            Err(Why::ClassDisagrees)
        }
        other => Ok(other),
    }
}

/// Puts `ledger`'s balance on `on` in `column`, divided when a part of it stands under another
/// head on that date. The reason when the part is more than the balance.
fn add_ledger(
    books: &Books,
    facts: &Facts<'_>,
    column: &mut Column,
    (ledger, name): (LedgerId, &str),
    on: Date,
    balance: Paise,
) -> Result<Option<String>, ReportError> {
    let part = facts.mapping.parts.get(&(ledger, on)).copied();
    let stated = part.map_or(Paise::ZERO, |p| p.amount);
    if let Some(p) = part.filter(|_| stated > Paise::ZERO)
        && stated > balance.checked_abs()?
    {
        return Ok(Some(format!(
            "the part of {name} under {} on {on} is more than its balance; correct it under \
             Schedule III heads",
            p.head.label()
        )));
    }
    let moved = if balance.is_negative() {
        stated.checked_neg()?
    } else {
        stated
    };
    let mut add = |amount: Paise, to| {
        if !amount.is_zero() {
            column.items.push(Item {
                name: name.to_owned(),
                key: Some(DrillKey::Ledger(ledger)),
                amount,
                to,
                provisional: false,
            });
        }
    };
    add(
        balance.checked_sub(moved)?,
        sheet_line(books, facts, ledger, on),
    );
    if let Some(p) = part {
        add(moved, Ok(p.head));
    }
    Ok(None)
}

/// An amount that is on no ledger.
fn other(name: &str, amount: Paise, to: Result<Head, Why>, provisional: bool) -> Item {
    Item {
        name: name.to_owned(),
        key: None,
        amount,
        to,
        provisional,
    }
}

/// The column of our Balance Sheet `sheet`, which is detailed and of the date `on`.
fn sheet_column(
    books: &Books,
    facts: &Facts<'_>,
    sheet: &Report,
    on: Date,
) -> Result<Outcome<Column>, ReportError> {
    let mut column = Column::default();
    let mut seen = Vec::new();
    for row in &sheet.rows {
        if row.kind == RowKind::Group {
            continue;
        }
        let Some((amount, reason)) = amount_of(row)? else {
            continue;
        };
        let provisional = reason.is_some();
        column.provisional = column.provisional.take().or(reason);
        if let Some(DrillKey::Ledger(id)) = row.key {
            seen.push(id);
            if let Some(why) =
                add_ledger(books, facts, &mut column, (id, &row.label), on, amount)?
            {
                return Ok(Outcome::unsupported(NOT_SHOWN, why));
            }
        } else if row.label == STOCK_LABEL {
            let line = Ok(Head::Inventories);
            column.items.push(other(&row.label, amount, line, provisional));
        } else if row.label == PROFIT_LABEL {
            let line = Ok(Head::ReservesAndSurplus);
            column.items.push(other(&row.label, amount, line, provisional));
        } else {
            column
                .items
                .push(other(&row.label, amount, Err(Why::NoHead), provisional));
        }
    }
    // A part of a balance that is nil.
    for (id, date) in facts.mapping.parts.keys() {
        if *date == on
            && !seen.contains(id)
            && let Some(ledger) = books.masters.ledgers.get(id)
            && let Some(why) =
                add_ledger(books, facts, &mut column, (*id, &ledger.name), on, Paise::ZERO)?
        {
            return Ok(Outcome::unsupported(NOT_SHOWN, why));
        }
    }
    Ok(Outcome::Value(column))
}

/// The column of the opening balances: the balance sheet of the day before the books begin.
fn opening_column(
    books: &Books,
    facts: &Facts<'_>,
    on: Date,
) -> Result<Outcome<Column>, ReportError> {
    let mut column = Column::default();
    let mut net = Paise::ZERO;
    let mut stock = supported!(crate::opening_stock::items(books)?);
    for ledger in books.masters.ledgers.values() {
        let balance = ledger.opening.to_signed()?;
        if balance.is_zero() {
            continue;
        }
        if under_stock_in_hand(books, ledger.group) {
            stock = stock.checked_add(balance)?;
            continue;
        }
        net = net.checked_add(balance)?;
        if ledger.group.is_none() && ledger.reserved == Some(ReservedLedger::ProfitAndLoss) {
            let line = Ok(Head::ReservesAndSurplus);
            column
                .items
                .push(other(PROFIT_LABEL, balance, line, false));
        } else if statement_of(books, ledger.group) == Some(Statement::BalanceSheet) {
            let named = (ledger.id, ledger.name.as_str());
            if let Some(why) = add_ledger(books, facts, &mut column, named, on, balance)? {
                return Ok(Outcome::unsupported(NOT_SHOWN, why));
            }
        } else {
            // An income or expense brought in as an opening balance is not a balance of that day.
            column
                .items
                .push(other(&ledger.name, balance, Err(Why::NoHead), false));
        }
    }
    if !stock.is_zero() {
        let line = Ok(Head::Inventories);
        column.items.push(other(STOCK_LABEL, stock, line, false));
    }
    let difference = net.checked_add(stock)?.checked_neg()?;
    if !difference.is_zero() {
        column.items.push(other(
            crate::balance_sheet::DIFFERENCE_LABEL,
            difference,
            Err(Why::NoHead),
            false,
        ));
    }
    Ok(Outcome::Value(column))
}

/// The Schedule III Balance Sheet as of `params.as_of`, from our Balance Sheet of that date
/// (`now`, detailed) and that of the end of the previous reporting period.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is another report or the two sides do not agree;
/// [`ReportError::Money`] on overflow.
pub fn schedule3_sheet(
    books: &Books,
    params: &ReportParams,
    facts: &Facts<'_>,
    now: &Report,
    before: &Previous<(Date, EarlierSheet<'_>)>,
) -> Result<Outcome<Report>, ReportError> {
    check(params, &AnalysisKind::Schedule3BalanceSheet)?;
    if let Some(refused) = refused(params) {
        return Ok(refused);
    }
    let current = supported!(sheet_column(books, facts, now, params.as_of)?);
    let mut dated = vec![(params.as_of, current)];
    let mut notes = form_notes();
    match before {
        Previous::Given((on, EarlierSheet::Sheet(sheet))) => {
            dated.push((*on, supported!(sheet_column(books, facts, sheet, *on)?)));
        }
        Previous::Given((on, EarlierSheet::Openings)) => {
            dated.push((*on, supported!(opening_column(books, facts, *on)?)));
        }
        Previous::NotShown(why) => notes.push(not_shown_note(why)),
    }
    let headers = dated.iter().map(|(on, _)| ColumnHeader {
        label: format!("As at {}", crate::params::date_label(*on)),
        period: None,
    });
    let headers: Vec<ColumnHeader> = headers.collect();
    let columns: Vec<Column> = dated.into_iter().map(|(_, c)| c).collect();
    for column in &columns {
        let whole = ledgerly_core::money_ops::sum(column.items.iter().map(|i| i.amount))?;
        if !whole.is_zero() {
            return Err(disagree("the two sides of the Balance Sheet"));
        }
    }
    if let Some(list) = unplaced(SHEET_TITLE, params, &headers, &columns)? {
        return Ok(Outcome::Value(list));
    }
    let mut out = Rows::new(params, &columns);
    for (label, depth, line) in SHEET {
        match line {
            Line::Heading => out.heading(label, *depth),
            Line::Of(head) => out.head(label, *depth, *head)?,
            Line::Total { assets } => {
                out.total(label, *assets, |c| {
                    c.sum(|h| h.statement() == Statement::BalanceSheet && h.is_debit() == *assets)
                })?;
            }
        }
    }
    notes.extend(maturity_note(books, facts, params.as_of, &columns));
    finish(SHEET_TITLE, params, headers, out.rows, notes, &columns)
}

/// The Schedule III Statement of Profit and Loss for `params.period`, from our Profit & Loss A/c
/// of it and of the previous reporting period.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is another report, a stock value does not agree
/// with the account, or the profit is not the account's; [`ReportError::Money`] on overflow.
pub fn schedule3_profit(
    books: &Books,
    params: &ReportParams,
    facts: &Facts<'_>,
    now: Account<'_>,
    before: &Previous<(Period, Account<'_>)>,
) -> Result<Outcome<Report>, ReportError> {
    check(params, &AnalysisKind::Schedule3ProfitAndLoss)?;
    if let Some(refused) = refused(params) {
        return Ok(refused);
    }
    let mut dated = vec![(params.period, account_column(books, facts, now)?)];
    let mut notes = form_notes();
    match before {
        Previous::Given((period, account)) => {
            dated.push((*period, account_column(books, facts, *account)?));
        }
        Previous::NotShown(why) => notes.push(not_shown_note(why)),
    }
    if let Some((period, _)) = dated.last()
        && period.from() < books.company.books_begin
    {
        notes.push(format!(
            "The books begin on {}; nothing before that day is in these figures.",
            books.company.books_begin
        ));
    }
    let headers: Vec<ColumnHeader> = dated
        .iter()
        .map(|(period, _)| crate::params::period_column(*period))
        .collect();
    let columns: Vec<Column> = dated.into_iter().map(|(_, c)| c).collect();
    if let Some(list) = unplaced(PROFIT_TITLE, params, &headers, &columns)? {
        return Ok(Outcome::Value(list));
    }
    let mut out = Rows::new(params, &columns);
    profit_rows(&mut out)?;
    notes.push(
        "Line XI is IX less X. The Schedule prints (VII-VIII) beside it, which is line IX, the profit before tax."
            .to_owned(),
    );
    notes.push(
        "Earnings per equity share are not given: the number of equity shares is not in the books."
            .to_owned(),
    );
    finish(PROFIT_TITLE, params, headers, out.rows, notes, &columns)
}

/// The column of our Profit & Loss A/c, its stock put where each stock group's choice says.
fn account_column(
    books: &Books,
    facts: &Facts<'_>,
    account: Account<'_>,
) -> Result<Column, ReportError> {
    let mut column = Column::default();
    // Opening stock less closing stock, as the account states it.
    let mut stock = Paise::ZERO;
    for row in &account.report.rows {
        let Some((amount, reason)) = amount_of(row)? else {
            continue;
        };
        if let Some(DrillKey::Ledger(id)) = row.key {
            let to = facts
                .mapping
                .of_ledger(books, id)
                .filter(|h| h.statement() == Statement::ProfitAndLoss)
                .ok_or(Why::Unmapped);
            if !amount.is_zero() {
                column.items.push(Item {
                    name: row.label.clone(),
                    key: row.key.clone(),
                    amount,
                    to,
                    provisional: false,
                });
            }
        } else if row.key.is_none()
            && (row.label == crate::profit_loss::OPENING_STOCK || row.label == STOCK_LABEL)
        {
            stock = stock.checked_add(amount)?;
            column.provisional = column.provisional.take().or(reason);
        }
    }
    let provisional = column.provisional.is_some();
    let mut by_group: BTreeMap<Option<StockGroupId>, Paise> = BTreeMap::new();
    let opening = account.opening.iter().map(|v| Ok((v.item, v.value)));
    let closing = account
        .closing
        .iter()
        .map(|v| Ok((v.item, v.value.checked_neg()?)));
    let mut left = stock;
    for valued in opening.chain(closing) {
        let (item, value): (_, Paise) = valued.map_err(|e: ledgerly_core::MoneyError| e)?;
        let group = books.masters.stock_items.get(&item).and_then(|i| i.group);
        let sum = by_group.entry(group).or_default();
        *sum = sum.checked_add(value)?;
        left = left.checked_sub(value)?;
    }
    let mut add = |name: String, group, amount: Paise| {
        if !amount.is_zero() {
            let to = facts.mapping.of_stock(books, group).ok_or(Why::Unmapped);
            column.items.push(other(&name, amount, to, provisional));
        }
    };
    for (group, amount) in by_group {
        let name = group
            .and_then(|g| books.masters.stock_groups.get(&g))
            .map_or_else(
                || "Stock in no stock group".to_owned(),
                |g| format!("Stock of {}", g.name),
            );
        add(name, group, amount);
    }
    // What no item values is the stock kept by hand on Stock-in-Hand ledgers.
    add("Stock kept on ledgers".to_owned(), None, left);
    let profit = match account.report.totals.as_slice() {
        [cell] => amount_in(cell)?.map(|(amount, _)| amount),
        _ => None,
    };
    let whole = ledgerly_core::money_ops::sum(column.items.iter().map(|i| i.amount))?;
    if profit != Some(whole) {
        return Err(disagree("the statement and the Profit & Loss A/c"));
    }
    Ok(column)
}

fn disagree(what: &str) -> ReportError {
    ReportError::Invalid {
        field: "Schedule III".to_owned(),
        reason: format!("{what} do not agree"),
    }
}

fn check(params: &ReportParams, kind: &AnalysisKind) -> Result<(), ReportError> {
    if matches!(&params.kind, ReportKind::Analysis(k) if k == kind) {
        return Ok(());
    }
    Err(ReportError::Invalid {
        field: "kind".to_owned(),
        reason: format!("this is the {}", kind.title()),
    })
}

/// A line of the Balance Sheet's form.
#[derive(Debug, Clone, Copy)]
enum Line {
    Heading,
    Of(Head),
    Total { assets: bool },
}

/// Part I, line by line: words, indent, figure.
const SHEET: &[(&str, u8, Line)] = &[
    ("I. EQUITY AND LIABILITIES", 0, Line::Heading),
    ("(1) Shareholders' funds", 1, Line::Heading),
    ("(a) Share capital", 2, Line::Of(Head::ShareCapital)),
    (
        "(b) Reserves and surplus",
        2,
        Line::Of(Head::ReservesAndSurplus),
    ),
    (
        "(c) Money received against share warrants",
        2,
        Line::Of(Head::ShareWarrants),
    ),
    (
        "(2) Share application money pending allotment",
        1,
        Line::Of(Head::ShareApplicationMoney),
    ),
    ("(3) Non-current liabilities", 1, Line::Heading),
    (
        "(a) Long-term borrowings",
        2,
        Line::Of(Head::LongTermBorrowings),
    ),
    (
        "(b) Deferred tax liabilities (Net)",
        2,
        Line::Of(Head::DeferredTaxLiabilities),
    ),
    (
        "(c) Other Long-term liabilities",
        2,
        Line::Of(Head::OtherLongTermLiabilities),
    ),
    (
        "(d) Long-term provisions",
        2,
        Line::Of(Head::LongTermProvisions),
    ),
    ("(4) Current liabilities", 1, Line::Heading),
    (
        "(a) Short-term borrowings",
        2,
        Line::Of(Head::ShortTermBorrowings),
    ),
    ("(b) Trade payables", 2, Line::Heading),
    (
        "(A) total outstanding dues of micro enterprises and small enterprises; and",
        3,
        Line::Of(Head::TradePayablesMse),
    ),
    (
        "(B) total outstanding dues of creditors other than micro enterprises and small enterprises.",
        3,
        Line::Of(Head::TradePayablesOthers),
    ),
    (
        "(c) Other current liabilities",
        2,
        Line::Of(Head::OtherCurrentLiabilities),
    ),
    (
        "(d) Short-term provisions",
        2,
        Line::Of(Head::ShortTermProvisions),
    ),
    ("TOTAL", 0, Line::Total { assets: false }),
    ("II. ASSETS", 0, Line::Heading),
    ("(1) Non-current assets", 1, Line::Heading),
    (
        "(a) Property, Plant and Equipment and Intangible assets",
        2,
        Line::Heading,
    ),
    (
        "(i) Property, Plant and Equipment",
        3,
        Line::Of(Head::PropertyPlantEquipment),
    ),
    ("(ii) Intangible assets", 3, Line::Of(Head::IntangibleAssets)),
    (
        "(iii) Capital work-in-progress",
        3,
        Line::Of(Head::CapitalWorkInProgress),
    ),
    (
        "(iv) Intangible assets under development",
        3,
        Line::Of(Head::IntangiblesUnderDevelopment),
    ),
    (
        "(b) Non-current investments",
        2,
        Line::Of(Head::NonCurrentInvestments),
    ),
    (
        "(c) Deferred tax assets (net)",
        2,
        Line::Of(Head::DeferredTaxAssets),
    ),
    (
        "(d) Long-term loans and advances",
        2,
        Line::Of(Head::LongTermLoansAndAdvances),
    ),
    (
        "(e) Other non-current assets",
        2,
        Line::Of(Head::OtherNonCurrentAssets),
    ),
    ("(2) Current assets", 1, Line::Heading),
    (
        "(a) Current investments",
        2,
        Line::Of(Head::CurrentInvestments),
    ),
    ("(b) Inventories", 2, Line::Of(Head::Inventories)),
    ("(c) Trade receivables", 2, Line::Of(Head::TradeReceivables)),
    (
        "(d) Cash and cash equivalents",
        2,
        Line::Of(Head::CashAndCashEquivalents),
    ),
    (
        "(e) Short-term loans and advances",
        2,
        Line::Of(Head::ShortTermLoansAndAdvances),
    ),
    (
        "(f) Other current assets",
        2,
        Line::Of(Head::OtherCurrentAssets),
    ),
    ("TOTAL", 0, Line::Total { assets: true }),
];

/// The expenses of line IV, in the Schedule's order.
const EXPENSES: [Head; 7] = [
    Head::CostOfMaterialsConsumed,
    Head::PurchasesOfStockInTrade,
    Head::ChangesInInventories,
    Head::EmployeeBenefits,
    Head::FinanceCosts,
    Head::DepreciationAndAmortisation,
    Head::OtherExpenses,
];

/// Part II, line by line. Every figure is a credit but those the Schedule deducts, so the profit
/// after a line is the sum of the lines up to it.
fn profit_rows(out: &mut Rows<'_>) -> Result<(), ReportError> {
    let income = |h| matches!(h, Head::RevenueFromOperations | Head::OtherIncome);
    let expense = |h| EXPENSES.contains(&h);
    let before_exceptional = move |h| income(h) || expense(h);
    let before_extraordinary = move |h| before_exceptional(h) || h == Head::ExceptionalItems;
    let before_tax = move |h| before_extraordinary(h) || h == Head::ExtraordinaryItems;
    let continuing = move |h| before_tax(h) || matches!(h, Head::CurrentTax | Head::DeferredTax);
    let discontinuing = |h| {
        matches!(
            h,
            Head::DiscontinuingOperations | Head::TaxOfDiscontinuingOperations
        )
    };
    out.head("I. Revenue from operations", 0, Head::RevenueFromOperations)?;
    out.head("II. Other income", 0, Head::OtherIncome)?;
    out.total("III. Total Income (I + II)", false, |c| c.sum(income))?;
    out.heading("IV. Expenses:", 0);
    for head in EXPENSES {
        out.head(head.label(), 1, head)?;
    }
    out.total("Total expenses", true, |c| c.sum(expense))?;
    out.total(
        "V. Profit before exceptional and extraordinary items and tax (III - IV)",
        false,
        |c| c.sum(before_exceptional),
    )?;
    out.head("VI. Exceptional items", 0, Head::ExceptionalItems)?;
    out.total(
        "VII. Profit before extraordinary items and tax (V - VI)",
        false,
        |c| c.sum(before_extraordinary),
    )?;
    out.head("VIII. Extraordinary items", 0, Head::ExtraordinaryItems)?;
    out.total("IX. Profit before tax (VII - VIII)", false, |c| {
        c.sum(before_tax)
    })?;
    out.heading("X. Tax expense:", 0);
    out.head("(1) Current tax", 1, Head::CurrentTax)?;
    out.head("(2) Deferred tax", 1, Head::DeferredTax)?;
    out.total(
        "XI. Profit (Loss) for the period from continuing operations",
        false,
        |c| c.sum(continuing),
    )?;
    out.head(
        "XII. Profit/(loss) from discontinuing operations",
        0,
        Head::DiscontinuingOperations,
    )?;
    out.head(
        "XIII. Tax expense of discontinuing operations",
        0,
        Head::TaxOfDiscontinuingOperations,
    )?;
    out.total(
        "XIV. Profit/(loss) from Discontinuing operations (after tax) (XII - XIII)",
        false,
        |c| c.sum(discontinuing),
    )?;
    out.total("XV. Profit (Loss) for the period (XI + XIV)", false, |c| {
        c.sum(|h| continuing(h) || discontinuing(h))
    })?;
    out.heading("XVI. Earnings per equity share:", 0);
    out.not_given("(1) Basic", 1);
    out.not_given("(2) Diluted", 1);
    Ok(())
}

/// The rows of a statement being built.
struct Rows<'a> {
    columns: &'a [Column],
    detailed: bool,
    rows: Vec<ReportRow>,
}

impl<'a> Rows<'a> {
    fn new(params: &ReportParams, columns: &'a [Column]) -> Self {
        Rows {
            columns,
            detailed: match params.detail {
                Detail::Detailed => true,
                Detail::Condensed => false,
            },
            rows: Vec::new(),
        }
    }

    fn push(&mut self, label: &str, depth: u8, kind: RowKind, cells: Vec<Cell>) {
        self.rows.push(ReportRow {
            key: None,
            label: label.to_owned(),
            depth,
            kind,
            cells,
        });
    }

    fn heading(&mut self, label: &str, depth: u8) {
        let cells = vec![Cell::Empty; self.columns.len()];
        self.push(label, depth, RowKind::Text, cells);
    }

    fn not_given(&mut self, label: &str, depth: u8) {
        let cells = vec![Cell::Text(NOT_GIVEN.to_owned()); self.columns.len()];
        self.push(label, depth, RowKind::Item, cells);
    }

    fn cells(
        &self,
        debit: bool,
        figure: impl Fn(&Column) -> Result<Figure, ReportError>,
    ) -> Result<Vec<Cell>, ReportError> {
        let columns = self.columns.iter();
        columns.map(|c| c.cell(figure(c)?, debit)).collect()
    }

    fn total(
        &mut self,
        label: &str,
        debit: bool,
        figure: impl Fn(&Column) -> Result<Figure, ReportError>,
    ) -> Result<(), ReportError> {
        let cells = self.cells(debit, figure)?;
        self.push(label, 0, RowKind::Subtotal, cells);
        Ok(())
    }

    /// The line `head`, and when detailed the ledgers and stock it is made of.
    fn head(&mut self, label: &str, depth: u8, head: Head) -> Result<(), ReportError> {
        let debit = head.is_debit();
        let cells = self.cells(debit, |c| c.of(head))?;
        self.push(label, depth, RowKind::Item, cells);
        if !self.detailed {
            return Ok(());
        }
        for (name, key) in named(self.columns, |i| i.to == Ok(head)) {
            let cells = self.cells(debit, |c| {
                let mut sum = Figure::default();
                for item in c.items.iter().filter(|i| i.to == Ok(head)) {
                    if item.name == name && item.key == key {
                        sum = sum.plus(Figure {
                            amount: item.amount,
                            provisional: item.provisional,
                        })?;
                    }
                }
                Ok(sum)
            })?;
            self.rows.push(ReportRow {
                kind: if key.is_some() {
                    RowKind::Ledger
                } else {
                    RowKind::Item
                },
                key,
                label: name,
                depth: depth.saturating_add(1),
                cells,
            });
        }
        Ok(())
    }
}

/// The names and drills of the items `wanted` takes in any column, each once, in the order they
/// come.
fn named(columns: &[Column], wanted: impl Fn(&Item) -> bool) -> Vec<(String, Option<DrillKey>)> {
    let mut out: Vec<(String, Option<DrillKey>)> = Vec::new();
    for item in columns.iter().flat_map(|c| &c.items).filter(|i| wanted(i)) {
        if !out.iter().any(|(n, k)| *n == item.name && *k == item.key) {
            out.push((item.name.clone(), item.key.clone()));
        }
    }
    out
}

/// The list of the amounts without a line, in place of the statement; `None` when every amount
/// has one.
fn unplaced(
    title: &str,
    params: &ReportParams,
    headers: &[ColumnHeader],
    columns: &[Column],
) -> Result<Option<Report>, ReportError> {
    let mut rows = Vec::new();
    let mut notes = Vec::new();
    let mut count = 0_usize;
    for why in Why::ALL {
        let names = named(columns, |i| i.to == Err(why));
        if names.is_empty() {
            continue;
        }
        count = count.saturating_add(names.len());
        notes.push(why.remedy().to_owned());
        rows.push(ReportRow {
            key: None,
            label: why.heading().to_owned(),
            depth: 0,
            kind: RowKind::Text,
            cells: vec![Cell::Empty; columns.len()],
        });
        for (name, key) in names {
            let cells = columns.iter().map(|c| {
                let of = c.items.iter().filter(|i| i.to == Err(why));
                let of = of.filter(|i| i.name == name && i.key == key);
                let sum = ledgerly_core::money_ops::sum(of.map(|i| i.amount))?;
                Ok(if sum.is_zero() {
                    Cell::Empty
                } else {
                    Cell::Amount(SignedAmount::from_signed(sum)?)
                })
            });
            rows.push(ReportRow {
                cells: cells.collect::<Result<_, ReportError>>()?,
                kind: if key.is_some() {
                    RowKind::Ledger
                } else {
                    RowKind::Difference
                },
                key,
                label: name,
                depth: 1,
            });
        }
    }
    if rows.is_empty() {
        return Ok(None);
    }
    let gap = Cell::Unsupported(ledgerly_core::Unsupported {
        what: NOT_SHOWN.to_owned(),
        reason: format!("{count} amounts have no line in it"),
    });
    rows.push(ReportRow {
        key: None,
        label: "The statement is not shown".to_owned(),
        depth: 0,
        kind: RowKind::Subtotal,
        cells: vec![gap; columns.len()],
    });
    Ok(Some(Report {
        title: title.to_owned(),
        params: params.clone(),
        columns: headers.to_vec(),
        rows,
        totals: Vec::new(),
        notes,
    }))
}

fn finish(
    title: &str,
    params: &ReportParams,
    headers: Vec<ColumnHeader>,
    rows: Vec<ReportRow>,
    mut notes: Vec<String>,
    columns: &[Column],
) -> Result<Outcome<Report>, ReportError> {
    let turned = named(columns, |i| {
        i.key.is_some()
            && i.to
                .is_ok_and(|h| h.is_debit() == i.amount.is_negative())
    });
    if !turned.is_empty() {
        notes.push(format!(
            "Deducted from their head because the balance is on the other side: {}.",
            list(&turned)
        ));
    }
    if let Some(reason) = columns.iter().find_map(|c| c.provisional.as_ref()) {
        notes.push(format!(
            "The stock and what rests on it are provisional ({reason})."
        ));
    }
    Ok(Outcome::Value(Report {
        title: title.to_owned(),
        params: params.clone(),
        columns: headers,
        rows,
        totals: Vec::new(),
        notes,
    }))
}

fn list(names: &[(String, Option<DrillKey>)]) -> String {
    let names: Vec<&str> = names.iter().map(|(n, _)| n.as_str()).collect();
    names.join(", ")
}

/// The long-term borrowings on `on` for which nobody has said what part falls due within twelve
/// months: that part is a current liability, disclosed under Short-term borrowings (Part I,
/// instructions 3 and 6 F (v)).
fn maturity_note(
    books: &Books,
    facts: &Facts<'_>,
    on: Date,
    columns: &[Column],
) -> Option<String> {
    let names = named(columns.get(..1)?, |i| {
        i.to == Ok(Head::LongTermBorrowings)
            && matches!(&i.key, Some(DrillKey::Ledger(id))
                if facts.mapping.of_ledger(books, *id) == Some(Head::LongTermBorrowings)
                    && !facts.mapping.parts.contains_key(&(*id, on)))
    });
    (!names.is_empty()).then(|| {
        format!(
            "The part due within twelve months, which belongs under Short-term borrowings, has not been stated for: {}.",
            list(&names)
        )
    })
}

fn not_shown_note(why: &str) -> String {
    format!("The figures of the previous reporting period are not shown: {why}.")
}

fn form_notes() -> Vec<String> {
    [
        "Form: Schedule III to the Companies Act, 2013, Division I, as the Act stood on 1 September 2026.",
        "Figures are in rupees and paise. The Schedule asks for them rounded to hundreds, thousands, lakhs or millions (lakhs, millions or crores from a total income of one hundred crore rupees), which is not done here.",
        "The notes to accounts that the Schedule asks for are not prepared here.",
    ]
    .map(str::to_owned)
    .to_vec()
}
