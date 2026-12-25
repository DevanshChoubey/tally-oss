//! Parties over their credit limit (round s110): every party ledger with credit terms that is
//! past them on the report date. Where a party stands comes from
//! [`ledgerly_engine::credit_limit::positions_counting`], so this report and the question asked while a
//! voucher is saved agree.
//!
//! A party is listed when its balance is above its limit, or when its bills are to be checked and
//! one is past its due date, or when those bills cannot be read (that cell then says why). The
//! vendor lists a customer's credit usage, "the amount currently outstanding from that customer",
//! against the limit, and the overdue amounts apart from it
//! (<https://help.tallysolutions.com/monitor-customer-credit-usage-in-tallyprime/>, read
//! 2026-12-21); the layout here is ours.
//!
//! The balance is the ledger's on the report date: vouchers dated up to it, post-dated ones
//! included. The question at saving counts a regular voucher of a later date too, so a party
//! questioned over an invoice dated next week is listed here from next week.

use std::collections::BTreeSet;

use ledgerly_core::format::format_inr;
use ledgerly_core::{DrCr, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_engine::EngineError;
use ledgerly_engine::credit_limit::{CreditPosition, positions_counting};
use ledgerly_model::{Books, Scenario};

use crate::analysis::AnalysisKind;
use crate::{
    Cell, ColumnHeader, ColumnSpec, DrillKey, Report, ReportError, ReportFilter, ReportKind,
    ReportParams, ReportRow, RowKind,
};

/// The report's title.
pub const TITLE: &str = "Parties Over Credit Limit";

/// Column labels, in cell order.
const COLUMN_LABELS: [&str; 6] = [
    "Balance",
    "Credit limit",
    "Over by",
    "Overdue bills",
    "Overdue amount",
    "Oldest due date",
];

/// The note under the report.
const NOTE: &str = "The balance is what the party owes on the report date: its opening balance \
     and its regular vouchers, receipts and advances included, and post-dated vouchers whose date \
     has come. Optional vouchers are not counted. Only parties with a credit limit or a check for \
     overdue bills are looked at.";

/// The parties past their credit terms on `params.as_of`. The limit of a party in `early` counts
/// its post-dated receipts of later dates too (round s111), and a note says how much they are.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is another report or the engine rejects the books;
/// [`ReportError::NotFound`] for a missing master; [`ReportError::Money`] on overflow.
pub fn credit_limits(
    books: &Books,
    params: &ReportParams,
    early: &BTreeSet<LedgerId>,
) -> Result<Outcome<Report>, ReportError> {
    if params.kind != ReportKind::Analysis(AnalysisKind::CreditLimits) {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: "the credit limit engine only runs the credit limit report".to_owned(),
        });
    }
    if let Some(refused) = refused(params) {
        return Ok(refused);
    }
    let mut rows = Vec::new();
    let mut notes = vec![NOTE.to_owned()];
    for position in positions_counting(books, params.as_of, early).map_err(|e| map_engine(&e))? {
        let Some(row) = row(&position)? else {
            continue;
        };
        if !position.post_dated.is_zero() {
            notes.push(format!(
                "{}: its post-dated receipts of {} dated after this day are taken off before the \
                 balance is compared with the limit.",
                position.party,
                format_inr(position.post_dated)
            ));
        }
        rows.push(row);
    }
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: COLUMN_LABELS
            .into_iter()
            .map(|label| ColumnHeader {
                label: label.to_owned(),
                period: None,
            })
            .collect(),
        rows,
        totals: vec![Cell::Empty; COLUMN_LABELS.len()],
        notes,
    }))
}

/// Parameters this report does not compute.
fn refused(params: &ReportParams) -> Option<Outcome<Report>> {
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_)
        | ColumnSpec::Monthly
        | ColumnSpec::ValuationMethods
        | ColumnSpec::Layout(_) => {
            return Some(Outcome::unsupported(
                "credit limits: comparative or monthly columns",
                "a limit is held as it is now, not as it was in each period; run the report once \
                 per date",
            ));
        }
    }
    let actual = match &params.scenario {
        Scenario::Actual => true,
        Scenario::Including(statuses) => statuses.is_empty(),
        Scenario::WithTypes(types) => types.is_empty(),
    };
    if !actual {
        return Some(Outcome::unsupported(
            "credit limits: scenario with optional or other vouchers",
            "only vouchers that are in the books count against a credit limit",
        ));
    }
    if params.filter != ReportFilter::default() || params.exceptions_only {
        return Some(Outcome::unsupported(
            "credit limits: filters or exceptions",
            "the report lists only the parties past their terms; clear the filter",
        ));
    }
    None
}

fn map_engine(error: &EngineError) -> ReportError {
    if let EngineError::NotFound { what } = error {
        return ReportError::NotFound { what: what.clone() };
    }
    if let EngineError::Money(money) = error {
        return ReportError::Money(money.clone());
    }
    ReportError::Invalid {
        field: "credit limits".to_owned(),
        reason: error.to_string(),
    }
}

fn debit(amount: Paise) -> Cell {
    Cell::Amount(SignedAmount {
        amount,
        side: DrCr::Dr,
    })
}

/// The row of a party past its terms; `None` for one within them.
fn row(p: &CreditPosition) -> Result<Option<ReportRow>, ReportError> {
    let overdue = match &p.overdue {
        Outcome::Unsupported(u) => [Cell::Unsupported(u.clone()), Cell::Empty, Cell::Empty],
        Outcome::Value(bills) => match bills.first() {
            Some(oldest) => {
                let sum = bills
                    .iter()
                    .try_fold(Paise::ZERO, |sum, bill| sum.checked_add(bill.open))?;
                [
                    Cell::Text(bills.len().to_string()),
                    debit(sum),
                    Cell::Date(oldest.due),
                ]
            }
            None if p.excess.is_zero() => return Ok(None),
            None => [Cell::Empty, Cell::Empty, Cell::Empty],
        },
    };
    let mut cells = vec![
        Cell::Amount(p.balance),
        p.terms.limit.map_or(Cell::Empty, debit),
        if p.excess.is_zero() {
            Cell::Empty
        } else {
            debit(p.excess)
        },
    ];
    cells.extend(overdue);
    Ok(Some(ReportRow {
        key: Some(DrillKey::Ledger(p.terms.ledger)),
        label: p.party.clone(),
        depth: 0,
        kind: RowKind::Ledger,
        cells,
    }))
}
