//! Interest receivable and payable (round s111): every ledger with interest settings and what it
//! bears for the period, and the workings of one ledger. The figures are
//! [`ledgerly_engine::interest`]'s, where the rules and their sources are.
//!
//! The help has a report of the ledgers of a group with "the Closing Balance ... and the Interest
//! calculated for the period", and one of a ledger with "the total balance of the ledger, From and
//! To date of interest calculation, Total number of Days, Rate and the amount of Interest"
//! (<https://help.tallysolutions.com/view-interest-calculation-reports/>, read 2026-12-25). The
//! older page adds that a credit "is payable and is a Liability"
//! (<https://help.tallysolutions.com/article/te9rel52/Advanced_Features/Advanced_Accounting_Features/Interest_Calculation_on_Ledger_Balances.htm>,
//! read 2026-12-25), so interest on a credit balance is in the payable column and never set off
//! against the receivable. The layout is ours: every ledger with settings is listed, not one
//! group's.

use std::collections::BTreeMap;

use ledgerly_core::{DrCr, LedgerId, Outcome, Paise, SignedAmount, Unsupported};
use ledgerly_engine::EngineError;
use ledgerly_engine::interest::{InterestBooks, InterestLine, LedgerInterest};
use ledgerly_model::{Books, InterestBasis, InterestTerms, Scenario};

use crate::analysis::{AnalysisDrill, AnalysisKind};
use crate::{
    Cell, ColumnHeader, ColumnSpec, DrillKey, Report, ReportError, ReportFilter, ReportKind,
    ReportParams, ReportRow, RowKind,
};

/// The title of the report over every ledger.
pub const TITLE: &str = "Interest Receivable and Payable";

/// The title of one ledger's workings.
pub const LEDGER_TITLE: &str = "Ledger Interest";

const COLUMNS: [&str; 3] = ["Closing balance", "Interest receivable", "Interest payable"];

const LEDGER_COLUMNS: [&str; 8] = [
    "Balance",
    "First day",
    "Last day",
    "Days",
    "Rate %",
    "Rate is for",
    "Interest receivable",
    "Interest payable",
];

/// The note on what the figure is.
pub const NOTE_FIGURE: &str = "Interest is the balance times the rate times the days, over the \
     days the rate is for. Each stretch of days at one balance and one rate is rounded on its own, \
     as the ledger's interest settings say, so the lines add up to the total.";

/// The note on the days.
pub const NOTE_DAYS: &str = "The first and the last day shown are both counted. Interest runs to \
     the last day of the period, or to the day a bill was paid, and starts on the day the books \
     begin at the earliest.";

/// The note that nothing is posted.
pub const NOTE_BOOKS: &str = "Nothing is posted. Enter interest charged or owed with a debit note, \
     a credit note or a journal.";

/// The note under a ledger whose interest is bill by bill.
pub const NOTE_ON_ACCOUNT: &str = "An amount kept on account belongs to no bill, so it takes \
     nothing off a bill's interest until it is set against the bill.";

/// The interest settings of every ledger that has any.
pub type Terms = BTreeMap<LedgerId, InterestTerms>;

/// Why the reports cannot be drawn with `params`, if they cannot.
fn refused(params: &ReportParams) -> Option<Outcome<Report>> {
    let actual = match &params.scenario {
        Scenario::Actual => true,
        Scenario::Including(statuses) => statuses.is_empty(),
        Scenario::WithTypes(types) => types.is_empty(),
    };
    let reason = if params.columns != ColumnSpec::Single {
        "the report has its own columns; run it once per period"
    } else if !actual {
        "interest is worked out on the vouchers in the books"
    } else if params.filter != ReportFilter::default() || params.exceptions_only {
        "the report lists every ledger with interest settings; clear the filter"
    } else {
        return None;
    };
    Some(Outcome::unsupported("interest", reason))
}

fn wrong_kind() -> ReportError {
    ReportError::Invalid {
        field: "kind".to_owned(),
        reason: "the interest engine only runs the interest reports".to_owned(),
    }
}

fn headers(labels: &[&str]) -> Vec<ColumnHeader> {
    labels
        .iter()
        .map(|label| ColumnHeader {
            label: (*label).to_owned(),
            period: None,
        })
        .collect()
}

/// The interest of a ledger, or why its settings or its bills cannot be read; one ledger's
/// refusal does not hide the others.
fn work_out(
    books: &InterestBooks<'_>,
    ledger: LedgerId,
    terms: &InterestTerms,
    params: &ReportParams,
) -> Result<Outcome<LedgerInterest>, ReportError> {
    match books.interest(ledger, terms, params.period) {
        Ok(interest) => Ok(Outcome::Value(interest)),
        Err(EngineError::Money(e)) => Err(ReportError::Money(e)),
        Err(e) => Ok(Outcome::Unsupported(Unsupported {
            what: "interest".to_owned(),
            reason: e.to_string(),
        })),
    }
}

/// `interest` in the column of `side`; a side that bears none is left empty.
fn total_cell(interest: &Outcome<Paise>, side: DrCr) -> Cell {
    match interest {
        Outcome::Value(amount) if amount.is_zero() => Cell::Empty,
        Outcome::Value(amount) => Cell::Amount(SignedAmount {
            amount: *amount,
            side,
        }),
        Outcome::Unsupported(u) => Cell::Unsupported(u.clone()),
    }
}

/// Adds `next` to `sum`; a figure that is refused refuses the sum.
fn add(sum: &mut Outcome<Paise>, next: &Outcome<Paise>) -> Result<(), ReportError> {
    let total = match (&*sum, next) {
        (Outcome::Value(a), Outcome::Value(b)) => Outcome::Value(a.checked_add(*b)?),
        (Outcome::Unsupported(u), _) | (Outcome::Value(_), Outcome::Unsupported(u)) => {
            Outcome::Unsupported(u.clone())
        }
    };
    *sum = total;
    Ok(())
}

/// Every ledger in `terms` with its closing balance and its interest over `params.period`, by
/// name.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is another report; [`ReportError::Money`] on
/// overflow.
pub fn interest_receivable_payable(
    books: &Books,
    params: &ReportParams,
    terms: &Terms,
) -> Result<Outcome<Report>, ReportError> {
    if params.kind != ReportKind::Analysis(AnalysisKind::Interest) {
        return Err(wrong_kind());
    }
    if let Some(refused) = refused(params) {
        return Ok(refused);
    }
    let mut rows = Vec::new();
    let mut receivable = Outcome::Value(Paise::ZERO);
    let mut payable = Outcome::Value(Paise::ZERO);
    let read = terms.iter().map(|(id, t)| (*id, t.basis)).collect();
    let read = InterestBooks::of(books, &read);
    for (id, terms) in terms {
        // The settings of a deleted ledger are nobody's.
        let Some(ledger) = books.masters.ledgers.get(id) else {
            continue;
        };
        let cells = match work_out(&read, *id, terms, params)? {
            Outcome::Value(found) => {
                add(&mut receivable, &found.receivable)?;
                add(&mut payable, &found.payable)?;
                vec![
                    Cell::Amount(found.closing),
                    total_cell(&found.receivable, DrCr::Dr),
                    total_cell(&found.payable, DrCr::Cr),
                ]
            }
            Outcome::Unsupported(u) => {
                add(&mut receivable, &Outcome::Unsupported(u.clone()))?;
                add(&mut payable, &Outcome::Unsupported(u.clone()))?;
                vec![
                    Cell::Empty,
                    Cell::Unsupported(u.clone()),
                    Cell::Unsupported(u),
                ]
            }
        };
        rows.push(ReportRow {
            key: Some(DrillKey::Analysis(AnalysisDrill::LedgerInterest(*id))),
            label: ledger.name.clone(),
            depth: 0,
            kind: RowKind::Ledger,
            cells,
        });
    }
    rows.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: headers(&COLUMNS),
        rows,
        totals: vec![
            Cell::Empty,
            total_cell(&receivable, DrCr::Dr),
            total_cell(&payable, DrCr::Cr),
        ],
        notes: [NOTE_FIGURE, NOTE_DAYS, NOTE_BOOKS]
            .map(str::to_owned)
            .to_vec(),
    }))
}

/// The cells of one stretch of days.
fn line_cells(line: &InterestLine) -> Vec<Cell> {
    let interest = match &line.interest {
        Outcome::Value(amount) => Cell::Amount(*amount),
        Outcome::Unsupported(u) => Cell::Unsupported(u.clone()),
    };
    let (receivable, payable) = match line.balance.side {
        DrCr::Dr => (interest, Cell::Empty),
        DrCr::Cr => (Cell::Empty, interest),
    };
    vec![
        Cell::Amount(line.balance),
        Cell::Date(line.first),
        Cell::Date(line.last),
        Cell::Text(line.days.to_string()),
        Cell::Text(line.percent.0.normalize().to_string()),
        Cell::Text(line.style.label().to_owned()),
        receivable,
        payable,
    ]
}

/// A row with nothing but a balance.
fn balance_only(balance: Cell) -> Vec<Cell> {
    let mut cells = vec![Cell::Empty; LEDGER_COLUMNS.len()];
    if let Some(first) = cells.first_mut() {
        *first = balance;
    }
    cells
}

/// The workings of one ledger: a row for each stretch of days at one balance and one rate, bill by
/// bill when its interest is. Under the ledger's own row, which has its closing balance.
///
/// # Errors
/// As [`interest_receivable_payable`]; [`ReportError::NotFound`] for an unknown ledger.
pub fn ledger_interest_report(
    books: &Books,
    params: &ReportParams,
    terms: &Terms,
) -> Result<Outcome<Report>, ReportError> {
    let ReportKind::Analysis(AnalysisKind::LedgerInterest(id)) = &params.kind else {
        return Err(wrong_kind());
    };
    if let Some(refused) = refused(params) {
        return Ok(refused);
    }
    if !books.masters.ledgers.contains_key(id) {
        return Err(ReportError::NotFound {
            what: format!("ledger id {}", id.0),
        });
    }
    let Some(terms) = terms.get(id) else {
        return Ok(Outcome::unsupported(
            "interest",
            "the ledger has no interest settings; set its rate first",
        ));
    };
    let read = InterestBooks::of(books, &BTreeMap::from([(*id, terms.basis)]));
    let found = match work_out(&read, *id, terms, params)? {
        Outcome::Value(found) => found,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut rows = vec![ReportRow {
        key: Some(DrillKey::Ledger(*id)),
        label: found.name.clone(),
        depth: 0,
        kind: RowKind::Ledger,
        cells: balance_only(Cell::Amount(found.closing)),
    }];
    for part in &found.parts {
        let on_balance = match terms.basis {
            InterestBasis::Balance => "Balance",
            InterestBasis::Bills => "On account",
        };
        let label = part.bill.clone().unwrap_or_else(|| on_balance.to_owned());
        let mut row = |cells| {
            rows.push(ReportRow {
                key: None,
                label: label.clone(),
                depth: 1,
                // The company names a bill; the other rows are the report's own words.
                kind: if part.bill.is_some() {
                    RowKind::Bill
                } else {
                    RowKind::Text
                },
                cells,
            });
        };
        match &part.lines {
            Outcome::Value(lines) => lines.iter().map(line_cells).for_each(&mut row),
            Outcome::Unsupported(u) => {
                let mut cells = balance_only(Cell::Empty);
                if let Some(last) = cells.last_mut() {
                    *last = Cell::Unsupported(u.clone());
                }
                row(cells);
            }
        }
    }
    let mut totals = balance_only(Cell::Empty);
    for (at, cell) in totals.iter_mut().rev().zip([
        total_cell(&found.payable, DrCr::Cr),
        total_cell(&found.receivable, DrCr::Dr),
    ]) {
        *at = cell;
    }
    let mut notes = vec![NOTE_FIGURE.to_owned(), NOTE_DAYS.to_owned()];
    if terms.basis == InterestBasis::Bills {
        notes.push(NOTE_ON_ACCOUNT.to_owned());
    }
    notes.push(NOTE_BOOKS.to_owned());
    Ok(Outcome::Value(Report {
        title: LEDGER_TITLE.to_owned(),
        params: params.clone(),
        columns: headers(&LEDGER_COLUMNS),
        rows,
        totals,
        notes,
    }))
}
