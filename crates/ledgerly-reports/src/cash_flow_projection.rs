//! Cash Flow Projection (round s111): the bank balance expected month by month to the end of the
//! financial year, from the bills falling due.
//!
//! Source: `help.tallysolutions.com/tally-prime/accounting-financial-reports/cash-flow-and-projection-report-tally/`
//! (read 2026-12-25). What it settles:
//!
//! - the report covers "the remaining days of a financial year, for which no transaction has been
//!   passed", from the date of the last entry: a last entry on 25 February gives a column from the
//!   25th to the 28th and one for March; the columns are months by default;
//! - Current Balance "displays the projected opening balances of Cash / Bank / Bank OD accounts";
//!   by default Bank Accounts and Bank OD A/c, with Include Cash Account Cash-in-Hand too;
//! - Receivables and Payables are "the amounts that are receivable from customers" and "payable to
//!   suppliers for each period", and drill to "the party details, due dates, and transaction
//!   amount": a bill belongs to the period of its due date;
//! - Nett Balance is Current Balance and Receivables less Payables, "(A+B) and your Payables (C)";
//! - overdue bills are left out unless Include Overdues is chosen, which adds an Overdue row to
//!   each of the two sections.
//!
//! What we chose where it says nothing:
//!
//! - the day the projection starts is the report date, which is the date of the last entry when
//!   the report opens;
//! - a month opens with the Nett Balance of the month before, the only balance a projection has;
//! - a bill is a receivable when it is owed to the company and a payable when the company owes
//!   it, whichever group the party is in: the page's own detailed view lists Sundry Creditors
//!   under Receivables and Sundry Debtors under Payables;
//! - included overdue bills fall in the first column, being due already.
//!
//! What cannot be placed in a month is left out and stated in a note with its amount, never put
//! in a month: bills without a due date, amounts on account, bills due after the year, and the
//! overdue bills when they are not included. Overdraft limits and scenarios are not in it.

use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, FinancialYear, Outcome, Paise, Period};
use ledgerly_model::{Books, ReservedGroup, Scenario};

use crate::analysis::AnalysisKind;
use crate::cash_flow::under;
use crate::outstanding::outstanding;
use crate::params::{date_label, expand_columns};
use crate::scenario::{self, Inclusion};
use crate::{
    Cell, ColumnSpec, Detail, DrillKey, Report, ReportError, ReportFilter, ReportKind,
    ReportParams, ReportRow, RowKind,
};

/// The report's title.
pub const TITLE: &str = "Cash Flow Projection";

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

/// An open bill of either side.
struct Bill {
    /// The party's ledger row it is under.
    key: Option<DrillKey>,
    label: String,
    due: Date,
    /// Owed to the company when positive.
    amount: Paise,
}

/// Amounts owed to the company and by it, both positive.
#[derive(Debug, Clone, Copy, Default)]
struct Sides {
    receivable: Paise,
    payable: Paise,
}

impl Sides {
    fn add(&mut self, amount: Paise) -> Result<(), ReportError> {
        if amount.is_negative() {
            self.payable = self.payable.checked_sub(amount)?;
        } else {
            self.receivable = self.receivable.checked_add(amount)?;
        }
        Ok(())
    }

    fn is_nil(self) -> bool {
        self.receivable.is_zero() && self.payable.is_zero()
    }
}

/// What the parties owe and are owed on the report date.
#[derive(Default)]
struct Owed {
    bills: Vec<Bill>,
    without_due: Sides,
    on_account: Sides,
    notes: Vec<String>,
}

/// The parameters this report does not compute.
fn refused(params: &ReportParams) -> Option<Outcome<Report>> {
    let why = if params.columns != ColumnSpec::Single {
        "the report lays out its own months"
    } else if params.scenario != Scenario::Actual {
        "the projection is worked out from the actual books"
    } else if params.filter != ReportFilter::default() || params.exceptions_only {
        "a filtered projection would not be the company's bank balance; clear the filter"
    } else {
        return None;
    };
    Some(Outcome::unsupported("cash flow projection", why))
}

/// The amount of a cell of the bills outstanding, debit positive.
fn amount_of(cell: Option<&Cell>) -> Result<Paise, ReportError> {
    Ok(match cell {
        Some(Cell::Amount(a)) => a.to_signed()?,
        Some(
            Cell::Signed(_)
            | Cell::Qty(_)
            | Cell::Text(_)
            | Cell::Date(_)
            | Cell::Empty
            | Cell::Provisional { .. }
            | Cell::Unsupported(_),
        )
        | None => Paise::ZERO,
    })
}

/// Reads the bills of both sides from the bills outstanding, which this report agrees with.
fn owed(books: &Books, params: &ReportParams) -> Result<Outcome<Owed>, ReportError> {
    let mut out = Owed::default();
    for receivable in [true, false] {
        let p = ReportParams {
            kind: ReportKind::Outstanding { receivable },
            detail: Detail::Detailed,
            ..params.clone()
        };
        let report = supported!(outstanding(books, &p, receivable)?);
        let mut party: (Option<DrillKey>, String) = (None, String::new());
        for row in &report.rows {
            match (&row.key, row.kind) {
                (Some(DrillKey::Ledger(_)), RowKind::Ledger) => {
                    party = (row.key.clone(), row.label.clone());
                }
                (Some(DrillKey::Bill { name, .. }), _) => {
                    // Bill date, due date, pending: `outstanding::COLUMN_LABELS`.
                    let amount = amount_of(row.cells.get(2))?;
                    if let Some(Cell::Date(due)) = row.cells.get(1) {
                        out.bills.push(Bill {
                            key: party.0.clone(),
                            label: format!("{}: {name} ({})", party.1, date_label(*due)),
                            due: *due,
                            amount,
                        });
                    } else {
                        out.without_due.add(amount)?;
                    }
                }
                // The On account row of the party: its tenth cell.
                (Some(DrillKey::Ledger(_)), _) => {
                    out.on_account.add(amount_of(row.cells.get(9))?)?;
                }
                (
                    Some(
                        DrillKey::Group(_)
                        | DrillKey::Voucher(_)
                        | DrillKey::Item(_)
                        | DrillKey::CostCentre(_)
                        | DrillKey::Analysis(_),
                    )
                    | None,
                    _,
                ) => {}
            }
        }
        let left_out = report.notes.into_iter();
        out.notes
            .extend(left_out.filter(|n| n.starts_with("Not listed because")));
    }
    out.bills
        .sort_by(|a, b| (a.due, &a.label).cmp(&(b.due, &b.label)));
    Ok(Outcome::Value(out))
}

/// The balance of the ledgers under `group` on `on`, debit positive.
fn balance(books: &Books, group: ReservedGroup, on: Date) -> Result<Paise, ReportError> {
    let mut total = Paise::ZERO;
    let ledgers = &books.masters.ledgers;
    for ledger in ledgers.values().filter(|l| under(books, l.group, &[group])) {
        total = total.checked_add(ledger.opening.to_signed()?)?;
    }
    for p in books.postings.iter().filter(|p| p.date <= on) {
        // The actual books hold nothing this rule cannot place.
        let counted = matches!(
            scenario::posting(books, p, &Scenario::Actual, on)?,
            Inclusion::Include
        );
        let held = ledgers.get(&p.ledger).and_then(|l| l.group);
        if counted && under(books, held, &[group]) {
            total = total.checked_add(p.amount.to_signed()?)?;
        }
    }
    Ok(total)
}

/// The Cash Flow Projection from `params.as_of` to the end of its financial year; `cash` adds the
/// Cash-in-Hand to the balance and `overdue` the bills already past their due date.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is another report or the report date is before the
/// books begin; the errors of [`outstanding`]; [`ReportError::Money`] on overflow.
pub fn cash_flow_projection(
    books: &Books,
    params: &ReportParams,
    cash: bool,
    overdue: bool,
) -> Result<Outcome<Report>, ReportError> {
    let kind = AnalysisKind::CashFlowProjection { cash, overdue };
    if params.kind != ReportKind::Analysis(kind) {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: "this is the Cash Flow Projection".to_owned(),
        });
    }
    if let Some(refused) = refused(params) {
        return Ok(refused);
    }
    let start = params.as_of;
    let year = FinancialYear::containing(start)?;
    let span = Period::new(start, year.end()?)?;
    let owed = supported!(owed(books, params)?);
    let columns = expand_columns(
        &ReportParams {
            period: span,
            columns: ColumnSpec::Monthly,
            ..params.clone()
        },
        year,
    )?;
    let months: Vec<Period> = columns.iter().filter_map(|c| c.period).collect();
    let mut groups = vec![
        ("Bank Accounts", ReservedGroup::BankAccounts),
        ("Bank OD A/c", ReservedGroup::BankOd),
    ];
    if cash {
        groups.push(("Cash-in-Hand", ReservedGroup::CashInHand));
    }
    let mut held = Vec::new();
    let mut opening = Paise::ZERO;
    for (label, group) in groups {
        let amount = balance(books, group, start)?;
        opening = opening.checked_add(amount)?;
        held.push((label, amount));
    }

    let projected = project(&owed.bills, &months, opening, overdue)?;
    let detailed = params.detail == Detail::Detailed;
    let mut table = Table {
        months: &months,
        rows: Vec::new(),
    };
    table.fill(&projected, &held, &owed.bills, (detailed, overdue))?;
    let late = if overdue {
        Sides::default()
    } else {
        projected.late
    };
    let left_out = [
        ("overdue bills", late),
        ("bills without a due date", owed.without_due),
        ("amounts on account", owed.on_account),
        ("bills due after this financial year", projected.after),
    ];
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns,
        rows: table.rows,
        totals: Vec::new(),
        notes: notes(start, &left_out, owed.notes),
    }))
}

/// The day the projection starts, and each amount that is in no month.
fn notes(start: Date, left_out: &[(&str, Sides)], parties: Vec<String>) -> Vec<String> {
    let mut notes = vec![format!(
        "Projected from {}: the balance on that day, and the bills as they fall due.",
        date_label(start)
    )];
    for (what, sides) in left_out.iter().filter(|(_, s)| !s.is_nil()) {
        notes.push(format!(
            "Left out, {what}: receivable {}, payable {}.",
            format_inr(sides.receivable),
            format_inr(sides.payable)
        ));
    }
    notes.extend(parties);
    notes
}

/// The figures of each month.
struct Projection {
    /// The bills due before the first month.
    late: Sides,
    /// Those due after the last.
    after: Sides,
    current: Vec<Paise>,
    each: Vec<Sides>,
    nett: Vec<Paise>,
}

/// Puts each bill in the month of its due date and carries the balance on from `opening`.
fn project(
    bills: &[Bill],
    months: &[Period],
    opening: Paise,
    overdue: bool,
) -> Result<Projection, ReportError> {
    let mut out = Projection {
        late: Sides::default(),
        after: Sides::default(),
        current: Vec::new(),
        each: Vec::new(),
        nett: Vec::new(),
    };
    for bill in bills {
        if months.first().is_some_and(|m| bill.due < m.from()) {
            out.late.add(bill.amount)?;
        } else if months.last().is_some_and(|m| bill.due > m.to()) {
            out.after.add(bill.amount)?;
        }
    }
    let mut balance = opening;
    for (at, month) in months.iter().enumerate() {
        let mut sides = Sides::default();
        if at == 0 && overdue {
            sides = out.late;
        }
        for bill in bills.iter().filter(|b| month.contains(b.due)) {
            sides.add(bill.amount)?;
        }
        out.current.push(balance);
        balance = balance
            .checked_add(sides.receivable)?
            .checked_sub(sides.payable)?;
        out.nett.push(balance);
        out.each.push(sides);
    }
    Ok(out)
}

/// The rows, one cell for each month.
struct Table<'a> {
    months: &'a [Period],
    rows: Vec<ReportRow>,
}

impl Table<'_> {
    /// Every row: the balance, the two sections and what they leave.
    fn fill(
        &mut self,
        projected: &Projection,
        held: &[(&str, Paise)],
        bills: &[Bill],
        (detailed, overdue): (bool, bool),
    ) -> Result<(), ReportError> {
        let each = |f: fn(&Sides) -> Paise| -> Vec<Paise> {
            let sides = projected.each.iter();
            sides.map(f).collect()
        };
        self.sum("Current Balance", &projected.current);
        if detailed {
            for (label, amount) in held {
                self.first(label, *amount, 1);
            }
        }
        self.sum("Receivables", &each(|s| s.receivable));
        if overdue {
            self.first("Overdue Receivables", projected.late.receivable, 1);
        }
        if detailed {
            self.bills(bills, false)?;
        }
        self.sum("Payables", &each(|s| s.payable));
        if overdue {
            self.first("Overdue Payables", projected.late.payable, 1);
        }
        if detailed {
            self.bills(bills, true)?;
        }
        self.sum("Nett Balance", &projected.nett);
        Ok(())
    }

    fn push(&mut self, label: &str, depth: u8, key: Option<DrillKey>, cells: Vec<Cell>) {
        self.rows.push(ReportRow {
            kind: match (&key, depth) {
                (Some(_), _) => RowKind::Ledger,
                (None, 0) => RowKind::Subtotal,
                (None, _) => RowKind::Item,
            },
            key,
            label: label.to_owned(),
            depth,
            cells,
        });
    }

    fn sum(&mut self, label: &str, amounts: &[Paise]) {
        let cells = amounts.iter().map(|a| Cell::Signed(*a)).collect();
        self.push(label, 0, None, cells);
    }

    /// A row with a figure in the first month alone.
    fn first(&mut self, label: &str, amount: Paise, depth: u8) {
        let mut cells = vec![Cell::Empty; self.months.len()];
        if let Some(cell) = cells.first_mut() {
            *cell = Cell::Signed(amount);
        }
        self.push(label, depth, None, cells);
    }

    /// The bills of one side, each in the month it falls due.
    fn bills(&mut self, bills: &[Bill], payable: bool) -> Result<(), ReportError> {
        for bill in bills.iter().filter(|b| b.amount.is_negative() == payable) {
            let Some(at) = self.months.iter().position(|m| m.contains(bill.due)) else {
                continue;
            };
            let amount = bill.amount.checked_abs()?;
            let cells = (0..self.months.len()).map(|i| {
                if i == at {
                    Cell::Signed(amount)
                } else {
                    Cell::Empty
                }
            });
            self.push(&bill.label, 1, bill.key.clone(), cells.collect());
        }
        Ok(())
    }
}
