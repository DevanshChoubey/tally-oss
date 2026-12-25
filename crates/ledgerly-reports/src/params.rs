//! Column expansion for report parameters (card RP1, spec 6.2).
//!
//! [`expand_columns`] turns the [`ColumnSpec`] of a [`ReportParams`] into concrete column headers
//! so every report engine lays out the same columns:
//!
//! - `Single`: one column covering `params.period`.
//! - `Comparative(periods)`: one column per listed period, in the order given. An empty list is an
//!   error, not an empty report.
//! - `Monthly`: one column per calendar month the period touches. The first and last months are
//!   clipped to the period. The period must lie inside the financial year, so a monthly report
//!   never has more than 12 columns; a period reaching outside it is an error, not a silent clip.
//!
//! Labels: period columns read `01-Apr-2025 to 31-Mar-2026` (a one-day comparative column reads
//! `01-Apr-2025` alone); monthly columns read `Apr 2025`.

use ledgerly_core::{FinancialYear, Period, PeriodError};
use time::{Date, Month};

use crate::{ColumnHeader, ColumnSpec, ReportError, ReportParams};

/// Expands the column layout of `params` into column headers.
///
/// # Errors
/// - [`ReportError::Invalid`] for `Comparative` with no periods, or `Monthly` over a period that
///   is not inside `fy`.
/// - [`ReportError::Period`] at the edges of the supported calendar.
pub fn expand_columns(
    params: &ReportParams,
    fy: FinancialYear,
) -> Result<Vec<ColumnHeader>, ReportError> {
    match &params.columns {
        ColumnSpec::Single => Ok(vec![period_column(params.period)]),
        ColumnSpec::Comparative(periods) => {
            if periods.is_empty() {
                return Err(ReportError::Invalid {
                    field: "columns".to_owned(),
                    reason: "a comparative report needs at least one period".to_owned(),
                });
            }
            Ok(periods.iter().copied().map(comparative_column).collect())
        }
        ColumnSpec::Monthly => monthly_columns(params.period, fy),
        ColumnSpec::ValuationMethods => Err(ReportError::Invalid {
            field: "columns".to_owned(),
            reason: "stock valuation method columns are laid out by `valuation_columns`".to_owned(),
        }),
        ColumnSpec::Layout(_) => Err(ReportError::Invalid {
            field: "columns".to_owned(),
            reason: "a report's own layout is laid out by that report".to_owned(),
        }),
    }
}

/// The quarters of `fy` that `period` touches, each clipped to `period`: the Quarterly choice of
/// Auto Column (round s39), laid out as a [`ColumnSpec::Comparative`] of these periods. A quarter
/// is three calendar months from the start of the financial year.
///
/// # Errors
/// [`ReportError::Invalid`] when `period` is not inside `fy`; [`ReportError::Period`] at the edges
/// of the supported calendar.
pub fn quarter_periods(period: Period, fy: FinancialYear) -> Result<Vec<Period>, ReportError> {
    year_parts(period, fy, 3)
}

/// The halves of `fy` that `period` touches, each clipped to `period`: the Half Yearly choice of
/// Auto Column (round s111), as [`quarter_periods`].
///
/// The TDL reference's example "Incorporating Auto Column Feature to Trial Balance report"
/// (<https://help.tallysolutions.com/article/DeveloperReference/tdlreference/reports_printing_and_validation.htm>,
/// read 2026-12-25) lists Quarterly, Monthly, Yearly and Half Yearly with the periodicities
/// "3 Month", "Month", "Year" and "6 Month", and starts the columns of each at `$$LowValue`, "the
/// beginning date of the Current Period". A half is therefore six months from the start of the
/// year, as a quarter is three. The example has no week, so no weekly column is built from it.
///
/// # Errors
/// As [`quarter_periods`].
pub fn half_year_periods(period: Period, fy: FinancialYear) -> Result<Vec<Period>, ReportError> {
    year_parts(period, fy, 6)
}

/// The financial years `period` touches, each clipped to `period`: the Yearly choice of Auto
/// Column (round s111, source at [`half_year_periods`]). A period inside one year gives one.
///
/// # Errors
/// [`ReportError::Period`] at the edges of the supported calendar.
pub fn year_periods(period: Period) -> Result<Vec<Period>, ReportError> {
    let mut out = Vec::new();
    let mut from = period.from();
    loop {
        let end = FinancialYear::containing(from)?.period()?.to();
        out.push(Period::new(from, end.min(period.to()))?);
        if end >= period.to() {
            return Ok(out);
        }
        from = end.next_day().ok_or(PeriodError::OutOfRange)?;
    }
}

/// `fy` cut into parts of `months` calendar months from its start, those `period` touches, each
/// clipped to `period`.
fn year_parts(period: Period, fy: FinancialYear, months: u32) -> Result<Vec<Period>, ReportError> {
    let columns = monthly_columns(period, fy)?;
    let year_start = fy.period()?.from();
    let mut out: Vec<Period> = Vec::new();
    let mut current: Option<(u32, Period)> = None;
    for month in columns {
        let Some(p) = month.period else { continue };
        let index = months_between(year_start, p.from()) / months;
        current = match current {
            Some((q, open)) if q == index => Some((q, Period::new(open.from(), p.to())?)),
            Some((_, open)) => {
                out.push(open);
                Some((index, p))
            }
            None => Some((index, p)),
        };
    }
    out.extend(current.map(|(_, p)| p));
    Ok(out)
}

/// The months of `fy` that `period` touches, each clipped to `period`: the rows of the Ledger
/// Monthly Summary (round s44), whose month Enter opens.
///
/// # Errors
/// [`ReportError::Invalid`] when `period` is not inside `fy`; [`ReportError::Period`] at the edges
/// of the supported calendar.
pub fn month_periods(period: Period, fy: FinancialYear) -> Result<Vec<Period>, ReportError> {
    Ok(monthly_columns(period, fy)?
        .into_iter()
        .filter_map(|c| c.period)
        .collect())
}

/// Each day of `period`, in order: the Daily choice of Auto Column (round s43), laid out as a
/// [`ColumnSpec::Comparative`] of these one-day periods.
///
/// # Errors
/// [`ReportError::Period`] at the edges of the supported calendar.
pub fn day_periods(period: Period) -> Result<Vec<Period>, ReportError> {
    let mut out = Vec::new();
    let mut day = period.from();
    loop {
        out.push(Period::new(day, day)?);
        if day >= period.to() {
            return Ok(out);
        }
        day = day.next_day().ok_or(PeriodError::OutOfRange)?;
    }
}

/// Whole months from the month of `start` to the month of `date`, `date` not before `start`.
fn months_between(start: Date, date: Date) -> u32 {
    let years = u32::try_from(date.year().saturating_sub(start.year())).unwrap_or(0);
    let (a, b) = (
        u32::from(u8::from(start.month())),
        u32::from(u8::from(date.month())),
    );
    years.saturating_mul(12).saturating_add(b).saturating_sub(a)
}

/// A column of a comparative layout: a one-day column (the Daily choice, round s43) reads its
/// date alone, a longer one as [`period_column`] does.
fn comparative_column(period: Period) -> ColumnHeader {
    if period.from() == period.to() {
        ColumnHeader {
            label: date_label(period.from()),
            period: Some(period),
        }
    } else {
        period_column(period)
    }
}

pub(crate) fn period_column(period: Period) -> ColumnHeader {
    ColumnHeader {
        label: format!(
            "{} to {}",
            date_label(period.from()),
            date_label(period.to())
        ),
        period: Some(period),
    }
}

fn monthly_columns(period: Period, fy: FinancialYear) -> Result<Vec<ColumnHeader>, ReportError> {
    let year = fy.period()?;
    if period.from() < year.from() || period.to() > year.to() {
        return Err(ReportError::Invalid {
            field: "columns".to_owned(),
            reason: format!(
                "monthly columns need a period inside financial year {}, got {} to {}",
                fy.label(),
                date_label(period.from()),
                date_label(period.to())
            ),
        });
    }
    let mut columns = Vec::new();
    // First day of the month being laid out.
    let mut month_start = period
        .from()
        .replace_day(1)
        .map_err(|_| PeriodError::OutOfRange)?;
    while month_start <= period.to() {
        let next_start = next_month_start(month_start)?;
        let month_end = next_start.previous_day().ok_or(PeriodError::OutOfRange)?;
        let from = month_start.max(period.from());
        let to = month_end.min(period.to());
        columns.push(ColumnHeader {
            label: format!("{} {}", month_name(month_start.month()), month_start.year()),
            period: Some(Period::new(from, to)?),
        });
        month_start = next_start;
    }
    Ok(columns)
}

fn next_month_start(month_start: Date) -> Result<Date, PeriodError> {
    let month = month_start.month().next();
    let year = if month == Month::January {
        month_start
            .year()
            .checked_add(1)
            .ok_or(PeriodError::OutOfRange)?
    } else {
        month_start.year()
    };
    Date::from_calendar_date(year, month, 1).map_err(|_| PeriodError::OutOfRange)
}

pub(crate) fn date_label(date: Date) -> String {
    format!(
        "{:02}-{}-{}",
        date.day(),
        month_name(date.month()),
        date.year()
    )
}

fn month_name(month: Month) -> &'static str {
    match month {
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
