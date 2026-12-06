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

use ledgerly_core::{FinancialYear, Outcome, Period};
use ledgerly_model::Books;
use ledgerly_stock::StockValuation;

use crate::params::expand_columns;
use crate::profit_loss::profit_loss;
use crate::{ColumnHeader, ColumnSpec, Report, ReportError, ReportParams, ReportRow};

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
        ColumnSpec::Monthly | ColumnSpec::Comparative(_) => {
            expand_columns(params, FinancialYear::containing(params.period.from())?)?
        }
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
    merge_columns(params, headers, parts)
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
