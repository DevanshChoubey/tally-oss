//! What is owed to micro and small suppliers against the time the MSMED Act, 2006 gives (round
//! s110): the dues report ([`dues`]) and the sums a closed year may not deduct ([`year_end`]).
//!
//! * [`law`]: the rules, with their sources.
//! * `bills`: the bills of the suppliers with recorded facts, and what settled them.
//!
//! Which suppliers are micro or small, and the days agreed in writing, are the facts the user
//! states (`ledgerly_model::msme`); a bill whose facts are missing is shown with the reason and
//! never left out or taken as covered. [`interest`] has the interest of s.16 and [`paid_later`] the
//! sums of an earlier year deducted when they were paid.

mod bills;
pub mod dues;
pub mod interest;
pub mod law;
pub mod paid_later;
pub mod year_end;

use std::collections::BTreeMap;

use ledgerly_core::{LedgerId, Outcome, Paise, Unsupported};
use ledgerly_model::{MsmeHistory, Scenario};

use crate::analysis::AnalysisKind;
use crate::{
    Cell, ColumnHeader, ColumnSpec, Report, ReportError, ReportFilter, ReportKind, ReportParams,
};

/// The recorded facts of every supplier that has any.
pub type SupplierFacts = BTreeMap<LedgerId, MsmeHistory>;

/// An amount, or the reason it cannot be told.
type Figure = Result<Paise, String>;

/// Refuses parameters of another report.
fn check(params: &ReportParams, kind: &AnalysisKind) -> Result<(), ReportError> {
    if params.kind == ReportKind::Analysis(kind.clone()) {
        Ok(())
    } else {
        Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: format!("the {} engine only runs that report", kind.title()),
        })
    }
}

/// The reason a report over bills cannot be drawn with `params`, if any.
fn refused(params: &ReportParams, title: &str) -> Option<Outcome<Report>> {
    let reason = if params.columns != ColumnSpec::Single {
        "the report has its own columns; run it once per period"
    } else if params.scenario != Scenario::Actual {
        "the bills are read from the actual books"
    } else if params.filter != ReportFilter::default() || params.exceptions_only {
        "the report lists every supplier's bills; clear the filter"
    } else {
        return None;
    };
    Some(Outcome::unsupported(title, reason))
}

fn columns(labels: &[&str]) -> Vec<ColumnHeader> {
    labels
        .iter()
        .map(|l| ColumnHeader {
            label: (*l).to_owned(),
            period: None,
        })
        .collect()
}

/// The cell of `value`, whose refusal names `what`.
fn cell<T>(what: &str, value: Result<T, String>, draw: impl FnOnce(T) -> Cell) -> Cell {
    match value {
        Ok(v) => draw(v),
        Err(reason) => Cell::Unsupported(Unsupported {
            what: what.to_owned(),
            reason,
        }),
    }
}

/// Adds `next` to `sum`; a figure that cannot be told makes the sum one that cannot be told, for
/// the first such reason.
fn add(sum: &mut Figure, next: &Figure) -> Result<(), ReportError> {
    let total = match (&*sum, next) {
        (Ok(a), Ok(b)) => Ok(a.checked_add(*b)?),
        (Err(e), Ok(_) | Err(_)) | (Ok(_), Err(e)) => Err(e.clone()),
    };
    *sum = total;
    Ok(())
}
