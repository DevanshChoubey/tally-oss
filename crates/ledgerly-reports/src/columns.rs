//! Auto Column (round s39): a report with one column per sub-period, made by running the
//! single-column report once per column and setting the results side by side.
//!
//! Source, read 2026-12-07: `help.tallysolutions.com/profit-and-loss-statement-tally/` ("Profit &
//! Loss A/c > Alt+N (Auto Column)", "Select Quarterly in the Auto Column field"). The page does not
//! say what each column holds. Ours, because it is silent:
//! - each column is the same report run for that column's period alone, with its own opening and
//!   closing stock, and the report's own `as_of` (so post-dated vouchers count as in the whole
//!   report);
//! - the reports must have the same rows (drill key, depth and kind) in the same order, or the
//!   report is `Unsupported`: a figure set against another column's row would be a wrong number;
//! - a row whose wording differs between columns (the profit and loss says "Gross profit c/o" or
//!   "Gross loss c/o" by the sign) reads every wording once, joined with " / "; the side of each
//!   figure still says which it is;
//! - a column that cannot be computed makes the whole report `Unsupported`, naming the column;
//! - the notes are every column's notes, each once, in the order first seen.

use ledgerly_core::{Date, FinancialYear, GroupId, Outcome, Period, Unsupported};
use ledgerly_model::Books;
use ledgerly_stock::StockValuation;

use crate::balance_sheet::{balance_sheet, balance_sheet_rows, stock_is_shown};
use crate::ledger::{group_ledgers, group_ledgers_rows, group_summary, group_summary_rows};
use crate::params::expand_columns;
use crate::profit_loss::profit_loss;
use crate::trial_balance::{columns_note, trial_balance_rows, trial_balance_with_stock};
use crate::year_start::{StockOn, no_values};
use crate::{Cell, ColumnHeader, ColumnSpec, Report, ReportError, ReportParams, ReportRow};

/// The columns of `params` that end on or after the day the books begin. A year the books begin in
/// has months before them, which hold no figure to show; a report whose every column ends before
/// the books keeps them all, and each run says so.
fn columns_in_books(
    books: &Books,
    params: &ReportParams,
) -> Result<Vec<ColumnHeader>, ReportError> {
    let all = expand_columns(params, FinancialYear::containing(params.period.from())?)?;
    let begin = books.company.books_begin;
    let held: Vec<ColumnHeader> = all
        .iter()
        .filter(|h| h.period.is_none_or(|p| p.to() >= begin))
        .cloned()
        .collect();
    Ok(if held.is_empty() { all } else { held })
}

/// The note that columns were left out, when [`columns_in_books`] left any out of `params`.
fn left_out_note(books: &Books, params: &ReportParams) -> Option<String> {
    let year = FinancialYear::containing(params.period.from()).ok()?;
    let asked = expand_columns(params, year).ok()?.len();
    let shown = columns_in_books(books, params).ok()?.len();
    let begin = books.company.books_begin;
    (shown < asked)
        .then(|| format!("Columns that end before the books begin on {begin} are left out."))
}

/// The opening and closing stock valuations of one column's period: the opening dated the day
/// before the period starts, the closing dated its last day.
pub type StockPair = (Outcome<Vec<StockValuation>>, Outcome<Vec<StockValuation>>);

/// The profit and loss with the columns of `params.columns`: [`ColumnSpec::Single`] is
/// [`profit_loss`] itself; `Monthly` and `Comparative` run it once per column (see the module
/// notes). `stock` gives the opening and closing valuations for a column's period.
///
/// # Errors
/// As [`profit_loss`] and [`expand_columns`]; [`ReportError::Invalid`] when a column has no period.
pub fn profit_loss_columns<F>(
    books: &Books,
    params: &ReportParams,
    mut stock: F,
) -> Result<Outcome<Report>, ReportError>
where
    F: FnMut(Period) -> StockPair,
{
    let headers = match &params.columns {
        ColumnSpec::Single => {
            let (opening, closing) = stock(params.period);
            return profit_loss(books, params, &opening, &closing);
        }
        ColumnSpec::ValuationMethods => return Ok(crate::valuation_columns::not_here()),
        ColumnSpec::Layout(_) => return Ok(crate::layouts::not_here()),
        ColumnSpec::Monthly | ColumnSpec::Comparative(_) => columns_in_books(books, params)?,
    };
    let mut parts = Vec::with_capacity(headers.len());
    for header in &headers {
        let period = header.period.ok_or_else(|| ReportError::Invalid {
            field: "columns".to_owned(),
            reason: format!("column '{}' has no period", header.label),
        })?;
        let one = ReportParams {
            period,
            columns: ColumnSpec::Single,
            ..params.clone()
        };
        let (opening, closing) = stock(period);
        parts.push(profit_loss(books, &one, &opening, &closing)?);
    }
    Ok(merge_columns(params, headers, parts)?.map(|mut report| {
        report.notes.extend(left_out_note(books, params));
        report
    }))
}

/// Sets single-column reports side by side under `headers`, one report per header, as the
/// module notes say. The result carries `params` (the multi-column parameters).
///
/// # Errors
/// [`ReportError::Invalid`] when the number of reports differs from the number of headers or a
/// report has other than one column.
pub fn merge_columns(
    params: &ReportParams,
    headers: Vec<ColumnHeader>,
    parts: Vec<Outcome<Report>>,
) -> Result<Outcome<Report>, ReportError> {
    if parts.len() != headers.len() {
        return Err(ReportError::Invalid {
            field: "columns".to_owned(),
            reason: format!("{} reports for {} columns", parts.len(), headers.len()),
        });
    }
    let reports = match collect_parts(&headers, parts)? {
        Ok(reports) => reports,
        Err(refused) => return Ok(refused),
    };
    let Some(first) = reports.first() else {
        return Err(ReportError::Invalid {
            field: "columns".to_owned(),
            reason: "a report needs at least one column".to_owned(),
        });
    };
    let mut rows: Vec<ReportRow> = first
        .rows
        .iter()
        .map(|r| ReportRow {
            cells: Vec::with_capacity(headers.len()),
            ..r.clone()
        })
        .collect();
    let mut totals = Vec::with_capacity(headers.len());
    let mut notes: Vec<String> = Vec::new();
    for (header, report) in headers.iter().zip(&reports) {
        if report.rows.len() != rows.len() {
            return Ok(misaligned(&header.label));
        }
        for (merged, row) in rows.iter_mut().zip(&report.rows) {
            if row.key != merged.key
                || row.depth != merged.depth
                || row.kind != merged.kind
                || row.cells.len() != 1
            {
                return Ok(misaligned(&header.label));
            }
            if !merged.label.split(" / ").any(|l| l == row.label) {
                merged.label = format!("{} / {}", merged.label, row.label);
            }
            merged.cells.extend(row.cells.iter().cloned());
        }
        totals.extend(report.totals.iter().cloned());
        for note in &report.notes {
            if !notes.contains(note) {
                notes.push(note.clone());
            }
        }
    }
    Ok(Outcome::Value(Report {
        title: first.title.clone(),
        params: params.clone(),
        columns: headers,
        rows,
        totals,
        notes,
    }))
}

/// The reports of `parts`, each checked to have one column, or the refusal naming the first
/// column that cannot be computed.
fn collect_parts(
    headers: &[ColumnHeader],
    parts: Vec<Outcome<Report>>,
) -> Result<Result<Vec<Report>, Outcome<Report>>, ReportError> {
    let mut reports = Vec::with_capacity(parts.len());
    for (header, part) in headers.iter().zip(parts) {
        match part {
            Outcome::Value(report) => {
                if report.columns.len() != 1 || report.totals.len() != 1 {
                    return Err(ReportError::Invalid {
                        field: "columns".to_owned(),
                        reason: format!(
                            "column '{}' came as a report of {} columns",
                            header.label,
                            report.columns.len()
                        ),
                    });
                }
                reports.push(report);
            }
            Outcome::Unsupported(u) => {
                return Ok(Err(Outcome::unsupported(
                    format!("{} ({})", u.what, header.label),
                    format!(
                        "the {} column cannot be computed: {}",
                        header.label, u.reason
                    ),
                )));
            }
        }
    }
    Ok(Ok(reports))
}

fn misaligned(label: &str) -> Outcome<Report> {
    Outcome::unsupported(
        format!("report columns ({label})"),
        format!(
            "the rows of the {label} column do not line up with the first column's, so the figures cannot be set side by side; run one report per period"
        ),
    )
}

/// [`trial_balance_columns_with_stock`] for a caller with no stock values to give (see
/// [`crate::trial_balance::trial_balance`]).
///
/// # Errors
/// As [`trial_balance_columns_with_stock`].
pub fn trial_balance_columns(
    books: &Books,
    params: &ReportParams,
) -> Result<Outcome<Report>, ReportError> {
    trial_balance_columns_with_stock(books, params, &mut no_values)
}

/// The trial balance with the columns of `params.columns` (round s41): [`ColumnSpec::Single`] is
/// [`trial_balance_with_stock`] itself; `Monthly` and `Comparative` run it once per column, as of the
/// column's last day, and set the columns side by side with [`merge_kept_rows`]. Each column keeps
/// the single report's Debit and Credit pair.
///
/// Sources, read 2026-12-07: the product's Balance Sheet page
/// (`help.tallysolutions.com/balance-sheet-tally/`) offers Alt+N (Auto Column) for "Monthly,
/// Weekly, Fortnightly, and so on"; its Dashboard FAQ says "Closing Balance is a cumulative balance
/// for each month". The Trial Balance page does not mention Auto Column, and no page says what a
/// column holds or how a row nil in one column reads. Ours, because they are silent: a column is
/// the closing balances at the column's end; the rows are every row any column shows; a row nil
/// in a column reads that column's own cells for a nil balance, which are blank. A column belongs
/// to the year it starts in ([`crate::year_start`]).
///
/// # Errors
/// As [`trial_balance_with_stock`] and [`expand_columns`]; [`ReportError::Invalid`] when a column
/// has no period.
pub fn trial_balance_columns_with_stock(
    books: &Books,
    params: &ReportParams,
    stock: StockOn<'_>,
) -> Result<Outcome<Report>, ReportError> {
    let headers = match &params.columns {
        ColumnSpec::Single => return trial_balance_with_stock(books, params, stock),
        ColumnSpec::ValuationMethods => return Ok(crate::valuation_columns::not_here()),
        ColumnSpec::Layout(_) => return Ok(crate::layouts::not_here()),
        ColumnSpec::Monthly | ColumnSpec::Comparative(_) => columns_in_books(books, params)?,
    };
    let mut parts = Vec::with_capacity(headers.len());
    for header in &headers {
        let period = column_period(header)?;
        let one = ReportParams {
            period,
            as_of: period.to(),
            columns: ColumnSpec::Single,
            ..params.clone()
        };
        parts.push(trial_balance_rows(books, &one, stock)?);
    }
    Ok(match merge_kept_rows(params, &headers, parts)? {
        Outcome::Value(mut report) => {
            report.notes = vec![columns_note(books, &params.scenario)];
            report.notes.extend(left_out_note(books, params));
            Outcome::Value(report)
        }
        refused @ Outcome::Unsupported(_) => refused,
    })
}

fn column_period(header: &ColumnHeader) -> Result<Period, ReportError> {
    header.period.ok_or_else(|| ReportError::Invalid {
        field: "columns".to_owned(),
        reason: format!("column '{}' has no period", header.label),
    })
}

/// A single-column report built with every row it could show, and beside each row whether it
/// shows it (a row is left out only when its figures are nil, and then carries the cells of nil).
pub type KeptRows = (Report, Vec<bool>);

/// Sets reports side by side under `headers`, one report per header (round s41). Unlike
/// [`merge_columns`], each report keeps its rows nil in that column, flagged as not shown, so
/// every column has the same rows in the same order: a row is kept when any column shows it, and
/// reads each column's own cells where that column shows it and blanks where it does not. A
/// report leaves a row out only when its figures are nil, so a blank is that column's nil. Every report must have the same number of columns; each header
/// becomes that many columns, labelled `"<header> <report column>"`. The notes are every column's,
/// each once.
///
/// A column that cannot be computed makes the whole report `Unsupported`, naming the column; rows
/// that differ between columns (drill key, label, depth or kind) make it `Unsupported` too.
///
/// # Errors
/// [`ReportError::Invalid`] when the number of reports differs from the number of headers, there
/// are none, or a report's flags, cells or totals do not match its columns.
pub fn merge_kept_rows(
    params: &ReportParams,
    headers: &[ColumnHeader],
    parts: Vec<Outcome<KeptRows>>,
) -> Result<Outcome<Report>, ReportError> {
    if parts.len() != headers.len() {
        return Err(ReportError::Invalid {
            field: "columns".to_owned(),
            reason: format!("{} reports for {} columns", parts.len(), headers.len()),
        });
    }
    let reports = match kept_parts(headers, parts) {
        Ok(reports) => reports,
        Err(refused) => return Ok(Outcome::Unsupported(refused)),
    };
    let Some((first, _)) = reports.first() else {
        return Err(ReportError::Invalid {
            field: "columns".to_owned(),
            reason: "a report needs at least one column".to_owned(),
        });
    };
    let width = first.columns.len();
    if let Some(refused) = check_kept(headers, &reports)? {
        return Ok(refused);
    }
    let mut columns = Vec::with_capacity(headers.len().saturating_mul(width));
    for header in headers {
        for sub in &first.columns {
            columns.push(ColumnHeader {
                label: format!("{} {}", header.label, sub.label),
                period: header.period,
            });
        }
    }
    let mut rows = Vec::new();
    for (index, template) in first.rows.iter().enumerate() {
        let any_shown = reports
            .iter()
            .any(|(_, shown)| shown.get(index).copied().unwrap_or(false));
        if !any_shown {
            continue;
        }
        let mut cells = Vec::with_capacity(columns.len());
        for (report, shown) in &reports {
            match report.rows.get(index) {
                Some(row) if shown.get(index).copied().unwrap_or(false) => {
                    cells.extend(row.cells.iter().cloned());
                }
                Some(_) | None => cells.extend(std::iter::repeat_n(Cell::Empty, width)),
            }
        }
        rows.push(ReportRow {
            cells,
            ..template.clone()
        });
    }
    let mut totals = Vec::with_capacity(columns.len());
    let mut notes: Vec<String> = Vec::new();
    for (report, _) in &reports {
        totals.extend(report.totals.iter().cloned());
        for note in &report.notes {
            if !notes.contains(note) {
                notes.push(note.clone());
            }
        }
    }
    Ok(Outcome::Value(Report {
        title: first.title.clone(),
        params: params.clone(),
        columns,
        rows,
        totals,
        notes,
    }))
}

/// The balance sheet with the columns of `params.columns` (round s41): [`ColumnSpec::Single`] is
/// [`balance_sheet`] itself; `Monthly` and `Comparative` run it once per column, as of the
/// column's last day with `stock` valuing the closing stock on that day, and set the columns side
/// by side with [`merge_kept_rows`]. Each column keeps the single report's Liabilities and Assets.
///
/// Sources as [`trial_balance_columns`] (the Balance Sheet page offers Auto Column and is silent
/// on what a column holds). Ours, because it is silent: a column is the balance sheet at the
/// column's end; a row that takes its side from its sign (the Profit and Loss A/c) is listed on
/// each side it stands on in any column. Every column is checked against the single report for
/// its date: a column whose rows or figures differ from it makes the report `Unsupported`, so a
/// figure is never set against another column's row.
///
/// # Errors
/// As [`balance_sheet`] and [`expand_columns`]; [`ReportError::Invalid`] when a column has no
/// period.
pub fn balance_sheet_columns<F>(
    books: &Books,
    params: &ReportParams,
    mut stock: F,
) -> Result<Outcome<Report>, ReportError>
where
    F: FnMut(Date) -> Outcome<Vec<StockValuation>>,
{
    let headers = match &params.columns {
        ColumnSpec::Single => return balance_sheet(books, params, &stock(params.as_of)),
        ColumnSpec::ValuationMethods => return Ok(crate::valuation_columns::not_here()),
        ColumnSpec::Layout(_) => return Ok(crate::layouts::not_here()),
        ColumnSpec::Monthly | ColumnSpec::Comparative(_) => columns_in_books(books, params)?,
    };
    let mut runs = Vec::with_capacity(headers.len());
    for header in &headers {
        let period = column_period(header)?;
        let one = ReportParams {
            period,
            as_of: period.to(),
            columns: ColumnSpec::Single,
            ..params.clone()
        };
        let closing = stock(period.to());
        runs.push(SheetRun {
            books,
            params: one,
            closing,
        });
    }
    merge_balance_sheets(books, params, &headers, &runs)
}

/// One column of a balance sheet with columns: the single-column parameters (dated as the column
/// ends), the closing stock valuation for that date, and the books, whose items carry the method
/// the column values stock by (the opening stock is valued from them).
pub(crate) struct SheetRun<'a> {
    pub(crate) books: &'a Books,
    pub(crate) params: ReportParams,
    pub(crate) closing: Outcome<Vec<StockValuation>>,
}

/// Runs the balance sheet for each of `runs` (one per header) and sets the columns side by side,
/// each checked against the single report for its date, as [`balance_sheet_columns`] says.
pub(crate) fn merge_balance_sheets(
    books: &Books,
    params: &ReportParams,
    headers: &[ColumnHeader],
    runs: &[SheetRun<'_>],
) -> Result<Outcome<Report>, ReportError> {
    let mut stock_somewhere = false;
    for run in runs {
        stock_somewhere |= stock_is_shown(run.books, &run.closing, run.params.as_of)?;
    }
    let mut parts = Vec::with_capacity(runs.len());
    for (run, header) in runs.iter().zip(headers) {
        let single = balance_sheet(run.books, &run.params, &run.closing)?;
        let kept = balance_sheet_rows(run.books, &run.params, &run.closing, stock_somewhere)?;
        parts.push(match (single, kept) {
            (Outcome::Value(single), Outcome::Value(kept)) => {
                if !agrees(&single, &kept) {
                    return Ok(misaligned(&header.label));
                }
                Outcome::Value(kept)
            }
            (Outcome::Unsupported(u), _) | (_, Outcome::Unsupported(u)) => Outcome::Unsupported(u),
        });
    }
    Ok(match merge_kept_rows(params, headers, parts)? {
        Outcome::Value(mut report) => {
            // One scenario note for the report; the other notes (provisional stock) as they came.
            let mut notes = vec![columns_note(books, &params.scenario)];
            notes.extend(
                report
                    .notes
                    .into_iter()
                    .filter(|n| !n.starts_with("Scenario: ")),
            );
            if params.columns != ColumnSpec::ValuationMethods {
                notes.extend(left_out_note(books, params));
            }
            report.notes = notes;
            Outcome::Value(report)
        }
        refused @ Outcome::Unsupported(_) => refused,
    })
}

/// Checks that every report has the first one's width and rows (drill key, label, depth, kind):
/// `Some` refusal naming the first column whose rows differ.
fn check_kept(
    headers: &[ColumnHeader],
    reports: &[KeptRows],
) -> Result<Option<Outcome<Report>>, ReportError> {
    let Some((first, _)) = reports.first() else {
        return Ok(None);
    };
    let width = first.columns.len();
    let rows_len = first.rows.len();
    for (header, (report, shown)) in headers.iter().zip(reports) {
        if shown.len() != report.rows.len()
            || report.columns.len() != width
            || report.totals.len() != width
            || report.rows.iter().any(|r| r.cells.len() != width)
        {
            return Err(ReportError::Invalid {
                field: "columns".to_owned(),
                reason: format!(
                    "column '{}' does not have {width} cells on every row",
                    header.label
                ),
            });
        }
        if report.rows.len() != rows_len
            || report.rows.iter().zip(&first.rows).any(|(a, b)| {
                a.key != b.key || a.label != b.label || a.depth != b.depth || a.kind != b.kind
            })
        {
            return Ok(Some(misaligned(&header.label)));
        }
    }
    Ok(None)
}

/// The reports of `parts`, or the refusal naming the first column that cannot be computed.
fn kept_parts(
    headers: &[ColumnHeader],
    parts: Vec<Outcome<KeptRows>>,
) -> Result<Vec<KeptRows>, Unsupported> {
    let mut reports: Vec<KeptRows> = Vec::with_capacity(parts.len());
    for (header, part) in headers.iter().zip(parts) {
        match part {
            Outcome::Value(kept) => reports.push(kept),
            Outcome::Unsupported(u) => {
                return Err(Unsupported {
                    what: format!("{} ({})", u.what, header.label),
                    reason: format!(
                        "the {} column cannot be computed: {}",
                        header.label, u.reason
                    ),
                });
            }
        }
    }
    Ok(reports)
}

/// Whether `kept`, with its rows not shown left out, is `single` row for row and figure for
/// figure.
fn agrees(single: &Report, (report, shown): &KeptRows) -> bool {
    let rows: Vec<&ReportRow> = report
        .rows
        .iter()
        .zip(shown)
        .filter(|(_, shown)| **shown)
        .map(|(row, _)| row)
        .collect();
    rows.len() == single.rows.len()
        && rows.iter().zip(&single.rows).all(|(a, b)| *a == b)
        && report.totals == single.totals
        && report.columns == single.columns
}

/// The group ledgers report with the columns of `params.columns` (round s58):
/// [`ColumnSpec::Single`] is [`group_ledgers`] itself; `Monthly` and `Comparative` run it once per
/// column, for the column's period and as of its last day, and set the columns side by side with
/// [`merge_kept_rows`]. Each column repeats the report's own columns (GSTIN, Opening, Debit,
/// Credit, Closing), as the product's How to Use Reports page says Auto Column does ("repeat the
/// columns of the current report", read 2026-12-08); so a column opens at the balance on its
/// first day and closes at its last. A sub-group nil in a column is blank there. Every column is
/// checked against the single report for its period, as [`group_summary_columns`] does.
///
/// # Errors
/// As [`group_ledgers`] and [`expand_columns`]; [`ReportError::Invalid`] when a column has no
/// period.
pub fn group_ledgers_columns(
    books: &Books,
    params: &ReportParams,
    group: GroupId,
) -> Result<Outcome<Report>, ReportError> {
    let headers = match &params.columns {
        ColumnSpec::Single => return group_ledgers(books, params, group),
        ColumnSpec::ValuationMethods => return Ok(crate::valuation_columns::not_here()),
        ColumnSpec::Layout(_) => return Ok(crate::layouts::not_here()),
        ColumnSpec::Monthly | ColumnSpec::Comparative(_) => columns_in_books(books, params)?,
    };
    let mut parts = Vec::with_capacity(headers.len());
    for header in &headers {
        let period = column_period(header)?;
        let one = ReportParams {
            period,
            as_of: period.to(),
            columns: ColumnSpec::Single,
            ..params.clone()
        };
        let single = group_ledgers(books, &one, group)?;
        let kept = group_ledgers_rows(books, &one, group)?;
        parts.push(match (single, kept) {
            (Outcome::Value(single), Outcome::Value((mut report, shown))) => {
                if !agrees(&single, &(report.clone(), shown.clone())) {
                    return Ok(misaligned(&header.label));
                }
                // The report has no totals line (its total is the Subtotal row); the merge wants
                // one cell per column, so each column gets blanks, taken off again below.
                report.totals = vec![Cell::Empty; report.columns.len()];
                Outcome::Value((report, shown))
            }
            (Outcome::Unsupported(u), _) | (_, Outcome::Unsupported(u)) => Outcome::Unsupported(u),
        });
    }
    Ok(match merge_kept_rows(params, &headers, parts)? {
        Outcome::Value(mut report) => {
            report.totals = Vec::new();
            report.notes.extend(left_out_note(books, params));
            Outcome::Value(report)
        }
        refused @ Outcome::Unsupported(_) => refused,
    })
}

/// The group summary with the columns of `params.columns` (round s41): [`ColumnSpec::Single`] is
/// [`group_summary`] itself; `Monthly` and `Comparative` run it once per column, as of the
/// column's last day, each with its Debit and Credit pair, and set the columns side by side with
/// [`merge_kept_rows`]. Ours, as [`trial_balance_columns`] (the product's pages are silent on
/// what a column holds): closing balances at the column's end; a row nil in a column is blank
/// there. Every column is checked against the single report for its date, as
/// [`balance_sheet_columns`] does.
///
/// # Errors
/// As [`group_summary`] and [`expand_columns`]; [`ReportError::Invalid`] when a column has no
/// period.
pub fn group_summary_columns(
    books: &Books,
    params: &ReportParams,
    group: GroupId,
) -> Result<Outcome<Report>, ReportError> {
    let headers = match &params.columns {
        ColumnSpec::Single => return group_summary(books, params, group),
        ColumnSpec::ValuationMethods => return Ok(crate::valuation_columns::not_here()),
        ColumnSpec::Layout(_) => return Ok(crate::layouts::not_here()),
        ColumnSpec::Monthly | ColumnSpec::Comparative(_) => columns_in_books(books, params)?,
    };
    let mut parts = Vec::with_capacity(headers.len());
    for header in &headers {
        let period = column_period(header)?;
        let one = ReportParams {
            period,
            as_of: period.to(),
            columns: ColumnSpec::Single,
            ..params.clone()
        };
        let single = group_summary(books, &one, group)?;
        let kept = group_summary_rows(books, &one, group)?;
        parts.push(match (single, kept) {
            (Outcome::Value(single), Outcome::Value(kept)) => {
                if !agrees(&single, &kept) {
                    return Ok(misaligned(&header.label));
                }
                Outcome::Value(kept)
            }
            (Outcome::Unsupported(u), _) | (_, Outcome::Unsupported(u)) => Outcome::Unsupported(u),
        });
    }
    Ok(match merge_kept_rows(params, &headers, parts)? {
        Outcome::Value(mut report) => {
            let mut notes: Vec<String> = report
                .notes
                .into_iter()
                .filter(|n| !n.starts_with("Closing balances as of "))
                .collect();
            notes.push("Closing balances as of each column's last day.".to_owned());
            notes.extend(left_out_note(books, params));
            report.notes = notes;
            Outcome::Value(report)
        }
        refused @ Outcome::Unsupported(_) => refused,
    })
}
