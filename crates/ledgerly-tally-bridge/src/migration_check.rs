//! The migration check: the books against the other program's own figures, year by year.
//!
//! After a pull, [`fetch_figures`] asks the other program, for one period, for three documented
//! things and keeps each raw answer in the capture folder before reading it:
//!
//! * its **Trial Balance** report, in the layout of the help's "Gathering Reports" sample
//!   (`DSPACCNAME` / `DSPACCINFO`, a debit written negative;
//!   <https://help.tallysolutions.com/sample-xml/>, read 2026-11-28);
//! * the **closing balance of every ledger**, a collection of Ledger objects fetching
//!   `ClosingBalance` (the help's own "Simple Trial Balance" sample sets a field to
//!   `$ClosingBalance` over a Ledger collection; the same page, and the TDL reference appendix,
//!   <https://help.tallysolutions.com/developer-reference/tally-definition-language/appendix/>,
//!   read 2026-11-28). The amount is read as a master amount is, negative for a debit, as the
//!   pull reads `OPENINGBALANCE`;
//! * the **closing quantity of every stock item**, a collection of Stock Item objects fetching
//!   `ClosingBalance`, "Closing Balance in Quantity" in the appendix, read as `ACTUALQTY` is, and
//!   its closing value, `ClosingValue` (round s111, `stock_value`).
//!
//! [`check_period`] then compares those figures with ours for the same period:
//!
//! * the trial balance, row by row ([`crate::reconcile`] does the matching, by GUID then name);
//! * every ledger's closing balance, listed in the section of its primary group's nature:
//!   balance sheet (assets and liabilities) or profit and loss (income and expenses); the ledgers
//!   under Sundry Debtors and Sundry Creditors are listed again as party balances;
//! * every stock item's closing quantity in its base unit, from our stock positions, and its
//!   closing value when the answer has one ([`PeriodCheck::with_stock_values`]).
//!
//! Every line is listed with both figures, matching or not. Our side is never made zero to fill a
//! gap: when our trial balance or our stock positions cannot be produced the section says so and
//! lists nothing.
//!
//! # Not compared
//!
//! The check also works out two figures from our own reports and compares them with the
//! other program's ledger closings: the net profit (when no stock is held) and each bill-wise
//! party's open bills in total. What cannot be worked out for a period is listed in
//! [`PeriodCheck::not_compared`] with the reason, and a party that could not be compared as a
//! line of its own; either way the period says it is not complete and the check is not green.
//!
//! [`NOT_COMPARED`] lists what this check leaves out, with the reason, and the report prints it:
//! the closing stock value when the answer has none (then it is left out of the list,
//! [`MigrationCheck::not_compared`]), bills one by one (the help lists a bill's name and date,
//! <https://help.tallysolutions.com/symbols-and-prefixes-in-tdl/>, read 2026-12-25, but no
//! closing balance of a bill, and no layout of the Bills reports is documented) and GSTR-1
//! (pulled ledgers and vouchers carry no tax classification, and the other program exports
//! GSTR-1 as the portal's JSON, not as XML).

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use ledgerly_core::format::format_inr;
use ledgerly_core::{
    CancelToken, Date, Decimal, FinancialYear, GroupId, Period, StockItemId, Unsupported,
};
use ledgerly_model::{Books, Nature, ReservedGroup, UnitKind};
use ledgerly_stock::positions::positions;
use ledgerly_tally_xml::TallyXmlError;
use ledgerly_tally_xml::masters::{MasterRecord, MastersError, TallyMaster, parse_masters_text};
use ledgerly_tally_xml::reports::{
    TReportAmount, TReportRow, TallyReportKind, parse_report_xml, report_request,
};
use ledgerly_tally_xml::request::{ClosingObject, closing_balances_request};
use ledgerly_tally_xml::vouchers::{parse_amount, parse_quantity};
use thiserror::Error;

use crate::pull::{PullError, check_envelope, write_atomic};
use crate::reconcile::{
    LineStatus, ReconAmount, ReconLine, SectionReport, SectionStatus, compare_rows,
};
use crate::seam::TallyTransport;

mod figures;
mod file;
mod stock_value;

pub use figures::{BILL_WISE, NET_PROFIT, REST_PROFIT};
pub use file::{FILE_NOT_COMPARED, FileCheck, check_masters_file};
pub use stock_value::{OurStockValues, STOCK_VALUE};

/// Deepest group nesting followed when walking from a ledger to its primary group.
const MAX_GROUP_DEPTH: usize = 256;

/// What the check leaves out, and why. Printed with every report.
pub const NOT_COMPARED: [(&str, &str); 3] = [
    (
        STOCK_VALUE,
        "the other program's answer has no closing value of a stock item; stock quantities are \
         compared instead",
    ),
    (
        "Bills one by one",
        "no public source documents a bill with a closing balance to fetch, only its name and \
         date and a ledger's opening bills, nor the layout of the other program's Bills Receivable and \
         Bills Payable exports; each party's open bills are compared in total with its closing \
         balance instead",
    ),
    (
        "GSTR-1",
        "ledgers and vouchers pulled from the other program carry no tax classification, and the \
         other program exports GSTR-1 as the GST portal's JSON, not as XML",
    ),
];

/// Why the other program's figures could not be fetched or read. Nothing is compared.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CheckError {
    /// The request did not go through, the answer is not the other program's XML or it refused,
    /// a capture file could not be written, or the check was cancelled.
    #[error(transparent)]
    Pull(#[from] PullError),
    /// A request could not be built (a company name XML cannot carry, or a reversed period).
    #[error("cannot ask for {what}: {error}")]
    Request {
        /// What was being asked for.
        what: String,
        /// Why.
        error: TallyXmlError,
    },
    /// The trial balance answer is not in the documented layout.
    #[error("cannot read the trial balance in {file}: {error}")]
    Report {
        /// Capture file holding the raw answer.
        file: String,
        /// Why.
        error: TallyXmlError,
    },
    /// A closing-balance answer could not be read as a collection of masters.
    #[error("cannot read the closing balances in {file}: {error}")]
    Closing {
        /// Capture file holding the raw answer.
        file: String,
        /// Why.
        error: MastersError,
    },
    /// A masters file to check against cannot be read.
    #[error("cannot read the masters file: {reason}")]
    File {
        /// Why.
        reason: String,
    },
    /// The check against a masters file was cancelled.
    #[error("the check was cancelled; nothing was changed")]
    Cancelled,
    /// The periods to check cannot be formed from the books' dates.
    #[error("the periods to check cannot be formed from {from} to {to}")]
    DateRange {
        /// Start of the books.
        from: Date,
        /// End of the last year.
        to: Date,
    },
}

/// One stock item's closing quantity as the other program shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemClosing {
    /// The item's name.
    pub name: String,
    /// The item's GUID, when the answer carried one.
    pub guid: Option<String>,
    /// The quantity and its unit as written, or why it cannot be read.
    pub qty: Result<(Decimal, String), String>,
    /// The closing value, a debit for stock held, or why it cannot be read; `None` when the
    /// answer has no such field for the item.
    pub value: Option<Result<ReconAmount, String>>,
}

/// The other program's figures for one period.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TheirFigures {
    /// The Trial Balance report rows.
    pub trial_balance: Vec<TReportRow>,
    /// Every ledger's closing balance, as debit and credit columns.
    pub ledgers: Vec<TReportRow>,
    /// Every stock item's closing quantity.
    pub items: Vec<ItemClosing>,
    /// What the parsers set aside while reading, with the capture file.
    pub warnings: Vec<String>,
}

/// How one stock item came out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StockStatus {
    /// Both quantities agree.
    Match,
    /// They differ by ours minus theirs.
    Differs {
        /// Our quantity minus theirs.
        difference: Decimal,
    },
    /// The other program lists an item none of ours matches.
    NotInOurBooks,
    /// We hold a quantity of an item the other program does not list.
    OnlyInOurs,
    /// The item cannot be matched to exactly one of ours, or is listed twice.
    Ambiguous {
        /// Why.
        reason: String,
    },
    /// A quantity cannot be read or is in another unit.
    Unreadable {
        /// Why.
        reason: String,
    },
}

/// One listed stock item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockLine {
    /// The other program's name for it, or ours for an item only we have.
    pub label: String,
    /// Our base unit's symbol, when the item is ours.
    pub unit: Option<String>,
    /// Our closing quantity in the base unit.
    pub ours: Option<Decimal>,
    /// The other program's closing quantity, when it could be read in our base unit.
    pub theirs: Option<Decimal>,
    /// The outcome.
    pub status: StockStatus,
}

impl StockLine {
    /// `true` when both quantities agree.
    pub fn matches(&self) -> bool {
        self.status == StockStatus::Match
    }
}

/// The stock section of one period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockSection {
    /// Whether it was compared.
    pub status: SectionStatus,
    /// Every compared item (empty unless compared).
    pub lines: Vec<StockLine>,
}

/// The check of one period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodCheck {
    /// The period; every figure is as of its last day.
    pub period: Period,
    /// The other program's Trial Balance report against ours.
    pub trial_balance: SectionReport,
    /// Closing balances of asset and liability ledgers.
    pub balance_sheet: SectionReport,
    /// Closing balances of income and expense ledgers.
    pub profit_loss: SectionReport,
    /// Closing balances of the ledgers under Sundry Debtors and Sundry Creditors.
    pub outstanding: SectionReport,
    /// Ledger balances that could not be placed: the other program's ledgers none of ours
    /// matches, or matches more than once, and ours under a group with no nature.
    pub unplaced: SectionReport,
    /// Closing quantities of stock items.
    pub stock: StockSection,
    /// Closing values of stock items; `None` when the other program's answer has none.
    pub stock_value: Option<SectionReport>,
    /// Our net profit against the other program's income less expenses; `None` when it is not
    /// worked out (see [`PeriodCheck::not_compared`]).
    pub net_profit: Option<SectionReport>,
    /// The same for the other income and expense ledgers, when some have an opening balance and
    /// so leave the net profit not worked out; `None` otherwise.
    pub rest_profit: Option<SectionReport>,
    /// Each bill-wise party's net outstanding in our bills against its closing balance in the
    /// other program; `None` when it is not worked out. A party whose bills we cannot give is
    /// listed as [`LineStatus::NotCompared`].
    pub bill_wise: Option<SectionReport>,
    /// The figures of this period that could not be worked out, with the reason. They do not
    /// count as differences: the lines they come from are compared in their own sections.
    pub not_compared: Vec<Unsupported>,
    /// What the parsers set aside while reading this period's answers.
    pub warnings: Vec<String>,
}

impl PeriodCheck {
    /// Every compared section but the stock quantities, with its name, in the order they are shown.
    pub fn sections(&self) -> Vec<(&'static str, &SectionReport)> {
        let mut out = vec![
            ("Trial balance", &self.trial_balance),
            ("Balance sheet ledgers", &self.balance_sheet),
            ("Profit and loss ledgers", &self.profit_loss),
            ("Party balances (debtors and creditors)", &self.outstanding),
            ("Ledgers that could not be placed", &self.unplaced),
        ];
        if let Some(s) = &self.net_profit {
            out.push((NET_PROFIT, s));
        }
        if let Some(s) = &self.rest_profit {
            out.push((REST_PROFIT, s));
        }
        if let Some(s) = &self.bill_wise {
            out.push((BILL_WISE, s));
        }
        if let Some(s) = &self.stock_value {
            out.push((STOCK_VALUE, s));
        }
        out
    }

    /// The number of listed lines that do not match, and of sections not compared. A line that
    /// could not be compared is not a difference; [`PeriodCheck::left_out`] counts it.
    pub fn differences(&self) -> usize {
        let ledger_lines = self
            .sections()
            .iter()
            .map(|(_, s)| section_differences(s))
            .fold(0usize, usize::saturating_add);
        let stock = self
            .stock
            .lines
            .iter()
            .filter(|l| !l.matches())
            .count()
            .saturating_add(usize::from(self.stock.status != SectionStatus::Compared));
        ledger_lines.saturating_add(stock)
    }

    /// The number of parties and figures of this period that were not compared because our side
    /// cannot be worked out. Books with no bill-wise party have nothing to compare there, so that
    /// is not counted.
    pub fn left_out(&self) -> usize {
        let figures = self
            .not_compared
            .iter()
            .filter(|u| u.reason != figures::NO_PARTY)
            .count();
        self.sections()
            .iter()
            .map(|(_, s)| lines_left_out(s))
            .fold(figures, usize::saturating_add)
    }

    /// The period, its differences and, when something was not compared, that it is not
    /// complete. The screen and the printout both head the period with it.
    pub fn heading(&self) -> String {
        let left_out = self.left_out();
        let incomplete = if left_out > 0 {
            format!(" in what was compared; not complete, {left_out} not compared")
        } else {
            String::new()
        };
        format!(
            "{} to {}: {} difference(s){incomplete}",
            dmy(self.period.from()),
            dmy(self.period.to()),
            self.differences()
        )
    }
}

/// The lines of a section that do not match, and one more when it was not compared.
fn section_differences(s: &SectionReport) -> usize {
    s.lines
        .iter()
        .filter(|l| !matches!(l.status, LineStatus::Match | LineStatus::NotCompared { .. }))
        .count()
        .saturating_add(usize::from(s.status != SectionStatus::Compared))
}

fn lines_left_out(s: &SectionReport) -> usize {
    s.lines
        .iter()
        .filter(|l| matches!(l.status, LineStatus::NotCompared { .. }))
        .count()
}

/// What to say of a compared section some of whose lines were not compared; `None` when every
/// line was.
pub fn section_incomplete_text(s: &SectionReport) -> Option<String> {
    let left_out = lines_left_out(s);
    (left_out > 0).then(|| {
        format!(
            "not complete: {left_out} of {} not compared, each named below with the reason",
            s.lines.len()
        )
    })
}

/// The whole check: every period from the start of the books.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationCheck {
    /// The company as the other program names it.
    pub company: String,
    /// One check per financial year, oldest first.
    pub periods: Vec<PeriodCheck>,
}

impl MigrationCheck {
    /// What this check leaves out, and why: [`NOT_COMPARED`]. When some periods compared the closing
    /// stock value, the ones that did not are named, and it is left out of the list when all did.
    pub fn not_compared(&self) -> Vec<(String, &'static str)> {
        let without: Vec<String> = self
            .periods
            .iter()
            .filter(|p| p.stock_value.is_none())
            .map(|p| format!("{} to {}", dmy(p.period.from()), dmy(p.period.to())))
            .collect();
        let none = without.len() == self.periods.len();
        NOT_COMPARED
            .into_iter()
            .filter_map(|(what, why)| {
                if what != STOCK_VALUE || none {
                    Some((what.to_owned(), why))
                } else if without.is_empty() {
                    None
                } else {
                    Some((format!("{what} for {}", without.join(", ")), why))
                }
            })
            .collect()
    }

    /// `true` when every section of every period was compared, no party or figure was left out
    /// and every line matches. What [`NOT_COMPARED`] lists is never compared and does not count.
    pub fn is_green(&self) -> bool {
        !self.periods.is_empty()
            && self
                .periods
                .iter()
                .all(|p| p.differences() == 0 && p.left_out() == 0)
    }
}

// ---------------------------------------------------------------------------------------------
// Fetching
// ---------------------------------------------------------------------------------------------

/// The financial years (1 April to 31 March) from `books_begin` through `last_day`, the first
/// starting on `books_begin`.
///
/// # Errors
/// [`CheckError::DateRange`] when the dates cannot form a period.
pub fn check_periods(books_begin: Date, last_day: Date) -> Result<Vec<Period>, CheckError> {
    let range = CheckError::DateRange {
        from: books_begin,
        to: last_day,
    };
    let mut out = Vec::new();
    let mut from = books_begin;
    while from <= last_day {
        let fy = FinancialYear::containing(from).map_err(|_| range.clone())?;
        let end = fy.end().map_err(|_| range.clone())?.min(last_day);
        out.push(Period::new(from, end).map_err(|_| range.clone())?);
        match end.next_day() {
            Some(next) => from = next,
            None => break,
        }
    }
    if out.is_empty() {
        return Err(range);
    }
    Ok(out)
}

/// A short file-name-safe tag for a period: `20260401-20270331`.
fn period_tag(period: Period) -> String {
    let ymd = |d: Date| format!("{:04}{:02}{:02}", d.year(), u8::from(d.month()), d.day());
    format!("{}-{}", ymd(period.from()), ymd(period.to()))
}

fn ask(
    t: &dyn TallyTransport,
    request: &str,
    capture_dir: &Path,
    file: &str,
    cancel: &CancelToken,
) -> Result<String, CheckError> {
    if cancel.is_cancelled() {
        return Err(PullError::Cancelled {
            master_files_done: 0,
            batches_done: 0,
        }
        .into());
    }
    let raw = t.post(request).map_err(PullError::from)?;
    write_atomic(capture_dir, file, &raw)?;
    check_envelope(&raw, file)?;
    Ok(raw)
}

/// Asks the other program for its figures for `period` and reads them. Each raw answer is
/// written to `capture_dir` first (`check-<from>-<to>-<what>.xml`).
///
/// # Errors
/// [`CheckError`]: transport, capture, refusal, cancel, or an answer that cannot be read.
pub fn fetch_figures(
    t: &dyn TallyTransport,
    company: &str,
    period: Period,
    capture_dir: &Path,
    cancel: &CancelToken,
) -> Result<TheirFigures, CheckError> {
    std::fs::create_dir_all(capture_dir).map_err(|e| PullError::Io {
        path: capture_dir.display().to_string(),
        message: e.to_string(),
    })?;
    let tag = period_tag(period);
    let mut figures = TheirFigures::default();

    let file = format!("check-{tag}-trial-balance.xml");
    let request = report_request(
        company,
        TallyReportKind::TrialBalance,
        period.from(),
        period.to(),
    );
    let raw = ask(t, &request, capture_dir, &file, cancel)?;
    let (rows, warnings) =
        parse_report_xml(&raw, TallyReportKind::TrialBalance).map_err(|error| {
            CheckError::Report {
                file: file.clone(),
                error,
            }
        })?;
    figures.trial_balance = rows;
    figures.warnings.extend(
        warnings
            .iter()
            .map(|w| format!("{file} (byte {}): {}", w.offset, w.message)),
    );

    for object in [ClosingObject::Ledger, ClosingObject::StockItem] {
        let what = match object {
            ClosingObject::Ledger => "ledgers",
            ClosingObject::StockItem => "items",
        };
        let file = format!("check-{tag}-{what}.xml");
        let request = closing_balances_request(company, object, period.from(), period.to())
            .map_err(|error| CheckError::Request {
                what: format!("the closing balances of {what}"),
                error,
            })?;
        let raw = ask(t, &request, capture_dir, &file, cancel)?;
        let parsed = parse_masters_text(&raw).map_err(|error| CheckError::Closing {
            file: file.clone(),
            error,
        })?;
        figures.warnings.extend(
            parsed
                .warnings
                .iter()
                .map(|w| format!("{file} (byte {}): {}", w.offset, w.message)),
        );
        for master in parsed.masters {
            read_closing(master, object, &file, &mut figures);
        }
    }
    Ok(figures)
}

/// Why a master without a `CLOSINGBALANCE` element is not compared.
const NO_CLOSING: &str =
    "the other program's answer carries no closing balance for it (no CLOSINGBALANCE element)";

fn closing_text(rec: &MasterRecord) -> Option<&str> {
    rec.extra
        .iter()
        .find(|e| e.name == "CLOSINGBALANCE")
        .map(|e| e.text.trim())
}

/// The unit of the first quantity of `30 Nos =  3 Box`: an item with an alternate unit has its
/// closing balance in its own unit first (round s111, see [`crate::quantity`]).
fn first_unit(written: &str) -> String {
    written
        .split('=')
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn guid_of(rec: &MasterRecord) -> Option<String> {
    let guid = rec.tally_ref.guid.trim();
    (!guid.is_empty()).then(|| guid.to_owned())
}

fn read_closing(master: TallyMaster, object: ClosingObject, file: &str, out: &mut TheirFigures) {
    match (object, master) {
        (ClosingObject::Ledger, TallyMaster::Ledger(rec)) => {
            out.ledgers.push(ledger_row(&rec));
        }
        (ClosingObject::StockItem, TallyMaster::StockItem(rec)) => {
            let qty = match closing_text(&rec) {
                // An empty closing balance is nothing held, as an empty column of the help's Trial
                // Balance sample is nothing on that side. No element at all is not a zero.
                Some("") => Ok((Decimal::ZERO, String::new())),
                None => Err(NO_CLOSING.to_owned()),
                Some(raw) => parse_quantity("CLOSINGBALANCE", raw)
                    .map(|q| (q.qty.0, first_unit(&q.unit)))
                    .map_err(|e| e.to_string()),
            };
            out.items.push(ItemClosing {
                value: stock_value::read(&rec),
                guid: guid_of(&rec),
                name: rec.name,
                qty,
            });
        }
        (
            ClosingObject::Ledger | ClosingObject::StockItem,
            TallyMaster::Group(rec)
            | TallyMaster::Ledger(rec)
            | TallyMaster::StockItem(rec)
            | TallyMaster::Unit(rec)
            | TallyMaster::Godown(rec)
            | TallyMaster::VoucherType(rec)
            | TallyMaster::CostCentre(rec)
            | TallyMaster::CostCategory(rec)
            | TallyMaster::StockGroup(rec),
        ) => out.warnings.push(format!(
            "{file}: {} is not the kind of master asked for; set aside",
            rec.name
        )),
    }
}

/// A ledger's closing balance as a trial balance row. A negative amount is a debit (as a master's
/// `OPENINGBALANCE`); an amount that cannot be read keeps no side and is listed as unreadable.
fn ledger_row(rec: &MasterRecord) -> TReportRow {
    amount_row(&rec.name, guid_of(rec), closing_text(rec), "CLOSINGBALANCE")
}

/// A ledger's balance written in `field` (`raw`, `None` when the element is absent) as a trial
/// balance row; see [`ledger_row`].
fn amount_row(name: &str, guid: Option<String>, raw: Option<&str>, field: &str) -> TReportRow {
    let amount = match raw {
        Some("") => Ok(ReconAmount::ZERO),
        None => Err(NO_CLOSING.to_owned()),
        Some(raw) => parse_amount(field, raw)
            .map_err(|e| e.to_string())
            .and_then(|p| {
                if p.is_negative() {
                    p.checked_neg()
                        .map(|debit| ReconAmount {
                            debit,
                            credit: ledgerly_core::Paise::ZERO,
                        })
                        .map_err(|e| e.to_string())
                } else {
                    Ok(ReconAmount {
                        debit: ledgerly_core::Paise::ZERO,
                        credit: p,
                    })
                }
            }),
    };
    TReportRow {
        label: name.to_owned(),
        guid,
        party: None,
        date_text: None,
        is_total: false,
        amount: match amount {
            Ok(a) => TReportAmount::Columns {
                debit: a.debit,
                credit: a.credit,
            },
            // No side is guessed: the comparison lists a row without columns as unreadable.
            Err(_) => TReportAmount::Nil,
        },
    }
}

// ---------------------------------------------------------------------------------------------
// Comparing
// ---------------------------------------------------------------------------------------------

/// Where a ledger's closing balance is listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Placement {
    nature: Option<Nature>,
    party: bool,
    primary: Option<GroupId>,
}

fn placement(books: &Books, group: Option<GroupId>) -> Placement {
    let mut out = Placement {
        nature: None,
        party: false,
        primary: None,
    };
    let mut current = group;
    for _ in 0..MAX_GROUP_DEPTH {
        let Some(g) = current.and_then(|id| books.masters.groups.get(&id)) else {
            break;
        };
        out.primary = Some(g.id);
        if matches!(
            g.reserved,
            Some(ReservedGroup::SundryDebtors | ReservedGroup::SundryCreditors)
        ) {
            out.party = true;
        }
        if out.nature.is_none() {
            out.nature = g.nature;
        }
        current = g.parent;
    }
    out
}

fn compared(lines: Vec<ReconLine>) -> SectionReport {
    SectionReport {
        status: SectionStatus::Compared,
        lines,
    }
}

/// Why the trial balance of books with stock is not compared after the first financial year.
///
/// Both programs start such a year with income and expense at nil and the earlier years' profit or
/// loss in the Profit & Loss A/c (ours: `ledgerly_reports::year_start`; the other's: "The profit or
/// loss from the previous year is carried forward as the opening balance of the ledger",
/// <https://help.tallysolutions.com/tally-prime/accounting/ledgers-and-groups-in-tallyprime/>,
/// read 2026-12-21), so without stock everything is compared. That profit and the opening stock
/// need the stock's value, which this check is not given. The text is shown on screen, so it does
/// not name the other program.
pub const LATER_YEAR_STOCK: &str = "a year after the first opens with the stock of the year \
     before, and the value of that stock is not given to this check, so the opening stock, the \
     profit brought forward and the totals cannot be compared";

fn unsupported_section(what: &str, reason: &str) -> SectionReport {
    SectionReport {
        status: SectionStatus::Unsupported(Unsupported {
            what: what.to_owned(),
            reason: reason.to_owned(),
        }),
        lines: Vec::new(),
    }
}

/// `true` when `period` ends within the financial year the books begin in.
fn in_first_year(books: &Books, period: Period) -> bool {
    FinancialYear::containing(books.company.books_begin)
        .and_then(FinancialYear::end)
        .is_ok_and(|end| period.to() <= end)
}

/// Credit minus debit, in paise; `None` on overflow.
fn net(a: ReconAmount) -> Option<i64> {
    a.credit.get().checked_sub(a.debit.get())
}

/// Checks that the other program's ledger closings add up to its own Trial Balance row for each
/// of our primary groups that row names. Returns the first group that does not, with both sums.
/// `None` when they agree or when the check cannot be made completely (a ledger of theirs that
/// is not matched or not readable). Profit & Loss A/c is under no group and is left out.
///
/// The sums are net, credit less debit, and so is the row they are set against: this only asks
/// whether the closings are of the same date as the report. A group's two columns are compared
/// one by one in the trial balance section, which lists both.
fn roll_up_mismatch(
    books: &Books,
    ledger_lines: &[(Option<ledgerly_core::LedgerId>, ReconLine)],
    tb: &[TReportRow],
) -> Option<String> {
    let mut sums: BTreeMap<GroupId, i64> = BTreeMap::new();
    for (ledger, line) in ledger_lines {
        let not_theirs = match line.status {
            LineStatus::OnlyInOurs => true,
            LineStatus::NotCompared { .. } => line.theirs.is_none(),
            LineStatus::Match
            | LineStatus::Differs { .. }
            | LineStatus::NotInOurBooks
            | LineStatus::Ambiguous { .. }
            | LineStatus::Unreadable { .. } => false,
        };
        if not_theirs || figures::is_profit_and_loss(books, *ledger, line) {
            continue;
        }
        let (Some(id), Some(theirs)) = (ledger, line.theirs) else {
            return None;
        };
        let primary = books
            .masters
            .ledgers
            .get(id)
            .and_then(|l| placement(books, l.group).primary)?;
        let slot = sums.entry(primary).or_insert(0);
        *slot = slot.checked_add(net(theirs)?)?;
    }
    for row in tb.iter().filter(|r| !r.is_total) {
        let mut named = books
            .masters
            .groups
            .values()
            .filter(|g| g.parent.is_none() && g.name == row.label);
        let (Some(group), None) = (named.next(), named.next()) else {
            continue;
        };
        let TReportAmount::Columns { debit, credit } = row.amount else {
            return None;
        };
        let theirs = net(ReconAmount { debit, credit })?;
        let summed = sums.get(&group.id).copied().unwrap_or(0);
        if summed != theirs {
            let shown = |n: i64| {
                let side = if n < 0 { "Dr" } else { "Cr" };
                format!(
                    "{side} {}",
                    format_inr(ledgerly_core::Paise::new(n.saturating_abs()))
                )
            };
            return Some(format!(
                "the other program's ledger closing balances under {} add up to {}, but its own \
                 Trial Balance shows {}; how it gives a ledger's closing balance for this period \
                 is not established, so its ledger balances are not compared",
                group.name,
                shown(summed),
                shown(theirs)
            ));
        }
    }
    None
}

/// `line` of a Stock-in-Hand ledger in a later year: ours is the stock the year opened with, and
/// what the other program gives as the ledger's closing balance is not established.
fn stock_line_of_later_year(line: ReconLine) -> ReconLine {
    ReconLine {
        status: LineStatus::NotCompared {
            reason: LATER_YEAR_STOCK.to_owned(),
        },
        ..line
    }
}

/// The ledger lines split into balance sheet, profit and loss, party and unplaced lines.
fn place_lines(
    ours: &Books,
    lines: Vec<(Option<ledgerly_core::LedgerId>, ReconLine)>,
    first_year: bool,
) -> [Vec<ReconLine>; 4] {
    let mut out: [Vec<ReconLine>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let [bs, pl, party, unplaced] = &mut out;
    for (ledger, line) in lines {
        let master = ledger.and_then(|id| ours.masters.ledgers.get(&id));
        let line = if !first_year && master.is_some_and(|l| figures::under_stock_in_hand(ours, l)) {
            stock_line_of_later_year(line)
        } else {
            line
        };
        let Some(p) = master.map(|l| placement(ours, l.group)) else {
            unplaced.push(line);
            continue;
        };
        if p.party {
            party.push(line.clone());
        }
        match p.nature {
            Some(Nature::Asset | Nature::Liability) => bs.push(line),
            Some(Nature::Income | Nature::Expense) => pl.push(line),
            None => unplaced.push(line),
        }
    }
    out
}

/// Compares our books with `theirs` for `period`. See the module documentation.
pub fn check_period(ours: &Books, theirs: &TheirFigures, period: Period) -> PeriodCheck {
    let first_year = in_first_year(ours, period);
    let trial_balance = if first_year || !figures::holds_stock(ours) {
        match compare_rows(ours, &theirs.trial_balance, period) {
            Ok(lines) => compared(lines.into_iter().map(|(_, l)| l).collect()),
            Err(section) => section,
        }
    } else {
        unsupported_section("trial balance of a later year", LATER_YEAR_STOCK)
    };
    let mut worked = figures::Worked::ledgers_not_compared();
    let ledger_sections = match compare_rows(ours, &theirs.ledgers, period) {
        Ok(lines) => {
            if let Some(reason) = roll_up_mismatch(ours, &lines, &theirs.trial_balance) {
                let s = unsupported_section("ledger closing balances", &reason);
                [s.clone(), s.clone(), s.clone(), s]
            } else {
                worked = figures::Worked::work_out(ours, theirs, period, &lines);
                place_lines(ours, lines, first_year).map(compared)
            }
        }
        Err(section) => [section.clone(), section.clone(), section.clone(), section],
    };
    let [balance_sheet, profit_loss, outstanding, unplaced] = ledger_sections;
    PeriodCheck {
        period,
        trial_balance,
        balance_sheet,
        profit_loss,
        outstanding,
        unplaced,
        stock: stock_section(ours, &theirs.items, period),
        stock_value: None,
        net_profit: worked.net_profit,
        rest_profit: worked.rest_profit,
        bill_wise: worked.bill_wise,
        not_compared: worked.not_compared,
        warnings: theirs.warnings.clone(),
    }
}

/// Our closing quantity of every item held on `as_of`, in its base unit.
fn our_quantities(books: &Books, as_of: Date) -> Result<BTreeMap<StockItemId, Decimal>, String> {
    let held = positions(books, as_of)
        .map_err(|e| format!("our stock positions could not be produced: {e}"))?;
    let mut ours: BTreeMap<StockItemId, Decimal> = BTreeMap::new();
    for p in held {
        let slot = ours.entry(p.item).or_insert(Decimal::ZERO);
        *slot = slot
            .checked_add(p.qty.0)
            .ok_or_else(|| "our stock quantities overflow".to_owned())?;
    }
    Ok(ours)
}

/// Our item each row of `theirs` stands for, by GUID then name: `None` when we have none, and why
/// not when more than one matches.
fn item_ids(books: &Books, theirs: &[ItemClosing]) -> Vec<Result<Option<StockItemId>, String>> {
    let mut by_guid: BTreeMap<&str, Vec<StockItemId>> = BTreeMap::new();
    let mut by_name: BTreeMap<&str, Vec<StockItemId>> = BTreeMap::new();
    for item in books.masters.stock_items.values() {
        by_name.entry(item.name.as_str()).or_default().push(item.id);
        if let Some(t) = &item.tally {
            by_guid.entry(t.guid.as_str()).or_default().push(item.id);
        }
    }
    let resolve = |row: &ItemClosing| -> Result<Option<StockItemId>, String> {
        let hits = row
            .guid
            .as_deref()
            .and_then(|g| by_guid.get(g))
            .or_else(|| by_name.get(row.name.as_str()));
        match hits.map(Vec::as_slice) {
            None | Some([]) => Ok(None),
            Some([one]) => Ok(Some(*one)),
            Some([_, _, ..]) => Err(format!(
                "{} matches more than one of our stock items; rename one so the match is unique",
                row.name
            )),
        }
    };
    theirs.iter().map(resolve).collect()
}

fn stock_section(books: &Books, theirs: &[ItemClosing], period: Period) -> StockSection {
    let ours = match our_quantities(books, period.to()) {
        Ok(ours) => ours,
        Err(reason) => {
            return StockSection {
                status: SectionStatus::Failed { reason },
                lines: Vec::new(),
            };
        }
    };
    let mut seen: BTreeMap<StockItemId, usize> = BTreeMap::new();
    let resolved: Vec<(&ItemClosing, Result<Option<StockItemId>, String>)> =
        theirs.iter().zip(item_ids(books, theirs)).collect();
    for (_, r) in &resolved {
        if let Ok(Some(id)) = r {
            let n = seen.entry(*id).or_insert(0);
            *n = n.saturating_add(1);
        }
    }
    let mut lines = Vec::new();
    for (row, r) in resolved {
        lines.push(stock_line(books, &ours, &seen, row, r));
    }
    for (id, qty) in &ours {
        if qty.is_zero() || seen.contains_key(id) {
            continue;
        }
        let Some(item) = books.masters.stock_items.get(id) else {
            continue;
        };
        lines.push(StockLine {
            label: item.name.clone(),
            unit: books
                .masters
                .units
                .get(&item.unit)
                .map(|u| u.symbol.clone()),
            ours: Some(*qty),
            theirs: None,
            status: StockStatus::OnlyInOurs,
        });
    }
    StockSection {
        status: SectionStatus::Compared,
        lines,
    }
}

fn stock_line(
    books: &Books,
    ours: &BTreeMap<StockItemId, Decimal>,
    seen: &BTreeMap<StockItemId, usize>,
    row: &ItemClosing,
    resolved: Result<Option<StockItemId>, String>,
) -> StockLine {
    let their_qty = row.qty.as_ref().ok().map(|(q, _)| *q);
    let id = match resolved {
        Ok(Some(id)) => id,
        Ok(None) => {
            return StockLine {
                label: row.name.clone(),
                unit: None,
                ours: None,
                theirs: their_qty,
                status: StockStatus::NotInOurBooks,
            };
        }
        Err(reason) => {
            return StockLine {
                label: row.name.clone(),
                unit: None,
                ours: None,
                theirs: their_qty,
                status: StockStatus::Ambiguous { reason },
            };
        }
    };
    let our_qty = ours.get(&id).copied().unwrap_or(Decimal::ZERO);
    let unit = books
        .masters
        .stock_items
        .get(&id)
        .and_then(|item| books.masters.units.get(&item.unit));
    let mut line = StockLine {
        label: row.name.clone(),
        unit: unit.map(|u| u.symbol.clone()),
        ours: Some(our_qty),
        theirs: None,
        status: StockStatus::Match,
    };
    if seen.get(&id).copied().unwrap_or(0) > 1 {
        line.theirs = their_qty;
        line.status = StockStatus::Ambiguous {
            reason: format!(
                "the other program lists {} more than once, so no row can be matched to it",
                row.name
            ),
        };
        return line;
    }
    let (qty, written_unit) = match &row.qty {
        Ok(q) => q,
        Err(reason) => {
            line.status = StockStatus::Unreadable {
                reason: reason.clone(),
            };
            return line;
        }
    };
    if let Err(reason) = in_base_unit(unit, written_unit) {
        line.status = StockStatus::Unreadable { reason };
        return line;
    }
    line.theirs = Some(*qty);
    line.status = match our_qty.checked_sub(*qty) {
        Some(d) if d.is_zero() => StockStatus::Match,
        Some(difference) => StockStatus::Differs { difference },
        None => StockStatus::Unreadable {
            reason: "the difference cannot be computed".to_owned(),
        },
    };
    line
}

/// Whether a quantity written in `written_unit` is in our base unit `unit`.
fn in_base_unit(unit: Option<&ledgerly_model::Unit>, written_unit: &str) -> Result<(), String> {
    match unit.map(|u| (&u.kind, u.symbol.as_str())) {
        Some((UnitKind::Simple, symbol)) if written_unit.is_empty() || written_unit == symbol => {
            Ok(())
        }
        Some((UnitKind::Simple, symbol)) => Err(format!(
            "the other program shows the quantity in {written_unit}, not in the base unit {symbol}"
        )),
        Some((UnitKind::Compound { .. }, symbol)) => Err(format!(
            "the base unit {symbol} is compound, and how the other program writes a compound \
             closing quantity is not documented"
        )),
        None => Err("our stock item has no unit".to_owned()),
    }
}

// ---------------------------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------------------------

/// A pair of columns as text: `Dr 15,546.00`, `Cr 900.00`, `Nil`, or both sides.
pub fn amount_text(a: ReconAmount) -> String {
    match (a.debit.is_zero(), a.credit.is_zero()) {
        (true, true) => "Nil".to_owned(),
        (false, true) => format!("Dr {}", format_inr(a.debit)),
        (true, false) => format!("Cr {}", format_inr(a.credit)),
        (false, false) => format!("Dr {} / Cr {}", format_inr(a.debit), format_inr(a.credit)),
    }
}

/// What a line's status says, in words.
pub fn line_status_text(status: &LineStatus) -> String {
    match status {
        LineStatus::Match => "matches".to_owned(),
        LineStatus::Differs {
            debit_difference,
            credit_difference,
        } => {
            let mut parts = Vec::new();
            if !debit_difference.is_zero() {
                parts.push(format!(
                    "debit differs by {}",
                    format_inr(*debit_difference)
                ));
            }
            if !credit_difference.is_zero() {
                parts.push(format!(
                    "credit differs by {}",
                    format_inr(*credit_difference)
                ));
            }
            format!("{} (ours minus theirs)", parts.join(", "))
        }
        LineStatus::NotInOurBooks => "not in our books".to_owned(),
        LineStatus::OnlyInOurs => "only in our books".to_owned(),
        LineStatus::Ambiguous { reason } | LineStatus::Unreadable { reason } => reason.clone(),
        LineStatus::NotCompared { reason } => format!("not compared: {reason}"),
    }
}

/// What a stock line's status says, in words.
pub fn stock_status_text(status: &StockStatus) -> String {
    match status {
        StockStatus::Match => "matches".to_owned(),
        StockStatus::Differs { difference } => {
            format!("differs by {} (ours minus theirs)", difference.normalize())
        }
        StockStatus::NotInOurBooks => "not in our books".to_owned(),
        StockStatus::OnlyInOurs => "only in our books".to_owned(),
        StockStatus::Ambiguous { reason } | StockStatus::Unreadable { reason } => reason.clone(),
    }
}

/// A section's status, in words, when it was not compared.
pub fn section_status_text(status: &SectionStatus) -> Option<String> {
    match status {
        SectionStatus::Compared => None,
        SectionStatus::NotSupplied => Some("the other program supplied nothing".to_owned()),
        SectionStatus::Unsupported(Unsupported { what, reason }) => {
            Some(format!("not compared: {what}: {reason}"))
        }
        SectionStatus::Failed { reason } => Some(format!("not compared: {reason}")),
    }
}

/// A quantity with its unit, as text.
pub fn qty_text(qty: Option<Decimal>, unit: Option<&str>) -> String {
    match (qty, unit) {
        (Some(q), Some(u)) => format!("{} {u}", q.normalize()),
        (Some(q), None) => q.normalize().to_string(),
        (None, _) => "-".to_owned(),
    }
}

fn dmy(d: Date) -> String {
    format!("{:02}-{:02}-{:04}", d.day(), u8::from(d.month()), d.year())
}

impl fmt::Display for MigrationCheck {
    /// Every difference, period by period, then what is not compared.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Check against the other program: {}", self.company)?;
        for p in &self.periods {
            writeln!(f, "{}", p.heading())?;
            for (name, section) in p.sections() {
                if let Some(text) = section_status_text(&section.status) {
                    writeln!(f, "  {name}: {text}")?;
                }
                if let Some(text) = section_incomplete_text(section) {
                    writeln!(f, "  {name}: {text}")?;
                }
                for l in section
                    .lines
                    .iter()
                    .filter(|l| l.status != LineStatus::Match)
                {
                    writeln!(
                        f,
                        "  {name}: {}: ours {}, theirs {}: {}",
                        l.label,
                        l.ours.map_or_else(|| "-".to_owned(), amount_text),
                        l.theirs.map_or_else(|| "-".to_owned(), amount_text),
                        line_status_text(&l.status)
                    )?;
                }
            }
            if let Some(text) = section_status_text(&p.stock.status) {
                writeln!(f, "  Stock quantities: {text}")?;
            }
            for l in p.stock.lines.iter().filter(|l| !l.matches()) {
                writeln!(
                    f,
                    "  Stock quantities: {}: ours {}, theirs {}: {}",
                    l.label,
                    qty_text(l.ours, l.unit.as_deref()),
                    qty_text(l.theirs, l.unit.as_deref()),
                    stock_status_text(&l.status)
                )?;
            }
            for u in &p.not_compared {
                writeln!(f, "  {}: not compared, because {}", u.what, u.reason)?;
            }
            for w in &p.warnings {
                writeln!(f, "  Set aside while reading: {w}")?;
            }
        }
        writeln!(f, "Not compared:")?;
        for (what, why) in self.not_compared() {
            writeln!(f, "  {what}: not compared, because {why}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

    use time::macros::date;

    use super::*;

    #[test]
    fn the_periods_are_the_financial_years_from_the_start_of_the_books() {
        // derived: a financial year runs 1 April to 31 March; books begun on 1 October 2025 are
        // checked for the rest of 2025-26 and then for the whole of 2026-27.
        let periods = check_periods(date!(2025 - 10 - 01), date!(2027 - 03 - 31)).unwrap();
        let got: Vec<(Date, Date)> = periods.iter().map(|p| (p.from(), p.to())).collect();
        assert_eq!(
            got,
            vec![
                (date!(2025 - 10 - 01), date!(2026 - 03 - 31)),
                (date!(2026 - 04 - 01), date!(2027 - 03 - 31)),
            ]
        );
        assert!(check_periods(date!(2027 - 04 - 01), date!(2027 - 03 - 31)).is_err());
    }
}
