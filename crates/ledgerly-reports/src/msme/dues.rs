//! MSME Supplier Dues (round s110): each bill of a micro or small supplier with the last day
//! MSMED Act s.15 gives to pay it ([`super::law`]), when it was paid, how many days late, and
//! what is unpaid on the report date.
//!
//! A bill is listed when it is unpaid on the report date, or was entered or last settled in the
//! period. A bill s.15 does not cover (a medium or unregistered enterprise, a trader) is left
//! out; one whose cover, day of acceptance or settlement the books do not hold is listed with
//! that cell refused, and so is the total it belongs to.
//!
//! * Last paid on: the day of the last payment.
//! * Days late: the days after the last day to pay until the last payment, or until the report
//!   date while something is unpaid. Empty when nothing is late.
//! * Paid late: what was paid after the last day to pay.
//! * Overdue: what is unpaid on the report date, once the last day to pay has passed.

use ledgerly_core::{Date, DrCr, Outcome, Paise};
use ledgerly_model::Books;

use super::bills::{Account, Bill, How, accounts, counted, label, moved, without_facts};
use super::law::Cover;
use super::{Figure, SupplierFacts, add, cell, check, columns, refused};
use crate::analysis::AnalysisKind;
use crate::{Cell, DrillKey, Report, ReportError, ReportParams, ReportRow, RowKind};

/// The report's title.
pub const TITLE: &str = "MSME Supplier Dues";

const COLUMNS: [&str; 9] = [
    "Bill Date",
    "Accepted On",
    "Last Day to Pay",
    "Bill Amount",
    "Last Paid On",
    "Days Late",
    "Paid Late",
    "Unpaid",
    "Overdue",
];

const LAW_NOTE: &str = "Last day to pay: the days agreed in writing, never more than 45 from the \
     day of acceptance, or 15 days when nothing is agreed in writing (MSMED Act, 2006, sections \
     15 and 2(b)). The day of acceptance is the invoice date unless another is entered on the \
     bill. Interest under section 16 is in the MSME Interest on Late Payment report.";

/// The most names a note lists.
const NAMES: usize = 20;

/// The four money columns.
#[derive(Debug, Clone)]
struct Money {
    amount: Figure,
    paid_late: Figure,
    unpaid: Figure,
    overdue: Figure,
}

impl Money {
    const ZERO: Money = Money {
        amount: Ok(Paise::ZERO),
        paid_late: Ok(Paise::ZERO),
        unpaid: Ok(Paise::ZERO),
        overdue: Ok(Paise::ZERO),
    };

    fn add(&mut self, other: &Money) -> Result<(), ReportError> {
        add(&mut self.amount, &other.amount)?;
        add(&mut self.paid_late, &other.paid_late)?;
        add(&mut self.unpaid, &other.unpaid)?;
        add(&mut self.overdue, &other.overdue)
    }

    /// The row's cells, with the dates and days of one bill or empty ones.
    fn cells(self, dates: [Cell; 3], paid_on: Cell, days_late: Cell) -> Vec<Cell> {
        let [bill, accepted, pay_by] = dates;
        vec![
            bill,
            accepted,
            pay_by,
            cell("the bill amount", self.amount, Cell::Signed),
            paid_on,
            days_late,
            cell("the amount paid late", self.paid_late, Cell::Signed),
            cell("the amount unpaid", self.unpaid, Cell::Signed),
            cell("the amount overdue", self.overdue, Cell::Signed),
        ]
    }

    fn total_cells(self) -> Vec<Cell> {
        self.cells(
            [Cell::Empty, Cell::Empty, Cell::Empty],
            Cell::Empty,
            Cell::Empty,
        )
    }
}

/// What one bill's row shows besides its money.
struct Dates {
    paid_on: Result<Option<Date>, String>,
    days_late: Result<i64, String>,
}

/// The MSME Supplier Dues of `books` over `params.period`, as of `params.as_of`, for the
/// suppliers in `facts`. Enter on a bill opens its voucher.
///
/// # Errors
/// [`ReportError::Invalid`] when the kind is not this report; [`ReportError::NotFound`] for a
/// voucher naming a missing voucher type; [`ReportError::Money`] on overflow.
pub fn msme_dues(
    books: &Books,
    params: &ReportParams,
    facts: &SupplierFacts,
) -> Result<Outcome<Report>, ReportError> {
    check(params, &AnalysisKind::MsmeDues)?;
    if let Some(r) = refused(params, TITLE) {
        return Ok(r);
    }
    let mut rows = Vec::new();
    let mut total = Money::ZERO;
    let mut notes = vec![LAW_NOTE.to_owned()];
    for account in accounts(books, facts, params.as_of)? {
        let (sum, mut lines) = supplier(&account, params)?;
        if !account.loose.is_empty() {
            let vouchers: Vec<&str> = account.loose.iter().map(|(_, l)| l.as_str()).collect();
            notes.push(format!(
                "{}: {} is paid or debited without a bill, so it may pay a bill shown here as \
                 unpaid. Set it against its bill.",
                account.ledger.name,
                named(&vouchers)
            ));
        }
        if lines.is_empty() {
            continue;
        }
        total.add(&sum)?;
        rows.push(ReportRow {
            key: Some(DrillKey::Ledger(account.ledger.id)),
            label: account.ledger.name.clone(),
            depth: 0,
            kind: RowKind::Ledger,
            cells: sum.total_cells(),
        });
        rows.append(&mut lines);
    }
    if let Some(note) = unrecorded(books, params.as_of, facts)? {
        notes.push(note);
    }
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: columns(&COLUMNS),
        rows,
        totals: total.total_cells(),
        notes,
    }))
}

/// `names` as a list, cut after [`NAMES`] with how many more there are.
pub(super) fn named(names: &[&str]) -> String {
    let shown: Vec<&str> = names.iter().take(NAMES).copied().collect();
    let more = names.len().saturating_sub(shown.len());
    if more == 0 {
        shown.join(", ")
    } else {
        format!("{} and {more} more", shown.join(", "))
    }
}

/// The note naming the creditors with bills or other credits and no recorded facts.
pub(super) fn unrecorded(
    books: &Books,
    until: Date,
    facts: &SupplierFacts,
) -> Result<Option<String>, ReportError> {
    let credited = moved(&counted(books, until)?, DrCr::Cr, |_| true);
    let ledgers = without_facts(books, facts, |l| {
        Ok(credited.contains(&l.id) || !l.opening.amount.is_zero())
    })?;
    if ledgers.is_empty() {
        return Ok(None);
    }
    let names: Vec<&str> = ledgers.iter().map(|l| l.name.as_str()).collect();
    Ok(Some(format!(
        "Not in this report, because no MSME details are recorded for them: {}.",
        named(&names)
    )))
}

/// The rows of one supplier and their sums.
fn supplier(
    account: &Account<'_>,
    params: &ReportParams,
) -> Result<(Money, Vec<ReportRow>), ReportError> {
    let mut sum = Money::ZERO;
    let mut rows = Vec::new();
    if let Some(fault) = &account.fault {
        let none = refused_money(Err(fault.clone()), fault);
        sum.add(&none)?;
        rows.push(refused_row(
            account.ledger.name.clone(),
            DrillKey::Ledger(account.ledger.id),
            Cell::Empty,
            none,
            fault,
        ));
        return Ok((sum, rows));
    }
    for bill in &account.bills {
        if bill.cover == Cover::Not || !listed(bill, params)? {
            continue;
        }
        let (money, dates) = work_out(bill, params.as_of)?;
        sum.add(&money)?;
        rows.push(bill_row(account, bill, money, dates));
    }
    for (v, amount) in &account.unbilled {
        let reason = format!(
            "voucher {} credits the supplier without naming a bill (a New Ref), so its payment \
             cannot be followed",
            label(v)
        );
        let money = refused_money(Ok(*amount), &reason);
        sum.add(&money)?;
        rows.push(refused_row(
            label(v),
            DrillKey::Voucher(v.id),
            Cell::Date(v.reference_date.unwrap_or(v.date)),
            money,
            &reason,
        ));
    }
    Ok((sum, rows))
}

fn refused_money(amount: Figure, reason: &str) -> Money {
    Money {
        amount,
        paid_late: Err(reason.to_owned()),
        unpaid: Err(reason.to_owned()),
        overdue: Err(reason.to_owned()),
    }
}

fn refused_row(label: String, key: DrillKey, date: Cell, money: Money, reason: &str) -> ReportRow {
    let no = |what: &str| cell(what, Err::<Date, String>(reason.to_owned()), Cell::Date);
    ReportRow {
        key: Some(key),
        label,
        depth: 1,
        kind: RowKind::Bill,
        cells: money.cells(
            [date, no("the day of acceptance"), no("the last day to pay")],
            no("the day it was paid"),
            no("the days late"),
        ),
    }
}

/// Whether the report lists `bill`: unpaid on the report date, or entered or last settled in the
/// period.
pub(super) fn listed(bill: &Bill<'_>, params: &ReportParams) -> Result<bool, ReportError> {
    let open = match bill.unpaid_on(params.as_of)? {
        Ok(left) => !left.is_zero(),
        Err(_) => true,
    };
    let entered = bill.voucher.is_some_and(|v| params.period.contains(v.date));
    let settled = bill
        .settled
        .last()
        .is_some_and(|s| params.period.contains(s.date));
    Ok(open || entered || settled)
}

/// The figures of one bill on `as_of`.
fn work_out(bill: &Bill<'_>, as_of: Date) -> Result<(Money, Dates), ReportError> {
    let unpaid = bill.unpaid_on(as_of)?;
    let unclear = bill
        .settled
        .iter()
        .find(|s| s.how == How::Unclear)
        .map(|s| {
            format!(
                "bill {} is settled by a voucher of {} that is neither a payment nor a debit note, \
             which does not say when the supplier was paid",
                bill.name, s.date
            )
        });
    let last = bill.settled.iter().rev().find(|s| s.how == How::Paid);
    let paid_on = match &unclear {
        Some(reason) => Err(reason.clone()),
        None => Ok(last.map(|s| s.date)),
    };
    let mut paid_late = Ok(Paise::ZERO);
    for s in &bill.settled {
        let part = match (&bill.pay_by, s.how) {
            (Err(reason), How::Paid | How::Unclear) => Err(reason.clone()),
            (Ok(_) | Err(_), How::Reduced) => continue,
            (Ok(day), How::Paid | How::Unclear) if s.date <= *day => continue,
            (Ok(_), How::Paid) => Ok(s.amount),
            (Ok(_), How::Unclear) => Err(unclear.clone().unwrap_or_default()),
        };
        add(&mut paid_late, &part)?;
    }
    let overdue = match (&unpaid, &bill.pay_by) {
        (Ok(left), _) if left.is_zero() => Ok(Paise::ZERO),
        (Err(reason), _) | (Ok(_), Err(reason)) => Err(reason.clone()),
        (Ok(left), Ok(day)) => Ok(if as_of > *day { *left } else { Paise::ZERO }),
    };
    let until = match (&unpaid, &paid_on) {
        (Err(reason), _) => Err(reason.clone()),
        (Ok(left), _) if !left.is_zero() => Ok(Some(as_of)),
        (Ok(_), paid) => paid.clone(),
    };
    let days_late = match (until, &bill.pay_by) {
        (Ok(None), _) => Ok(0),
        (Err(reason), _) => Err(reason),
        (Ok(Some(_)), Err(reason)) => Err(reason.clone()),
        (Ok(Some(until)), Ok(day)) => Ok((until - *day).whole_days().max(0)),
    };
    let amount = match &bill.fault {
        Some(fault) => Err(fault.clone()),
        None => Ok(bill.amount),
    };
    Ok((
        Money {
            amount,
            paid_late,
            unpaid,
            overdue,
        },
        Dates { paid_on, days_late },
    ))
}

fn bill_row(account: &Account<'_>, bill: &Bill<'_>, money: Money, dates: Dates) -> ReportRow {
    ReportRow {
        key: Some(match bill.voucher {
            Some(v) => DrillKey::Voucher(v.id),
            None => DrillKey::Ledger(account.ledger.id),
        }),
        label: bill.name.clone(),
        depth: 1,
        kind: RowKind::Bill,
        cells: money.cells(
            [
                Cell::Date(bill.date),
                cell("the day of acceptance", bill.accepted.clone(), Cell::Date),
                cell("the last day to pay", bill.pay_by.clone(), Cell::Date),
            ],
            cell("the day it was paid", dates.paid_on, |d| {
                d.map_or(Cell::Empty, Cell::Date)
            }),
            cell("the days late", dates.days_late, |n| {
                if n == 0 {
                    Cell::Empty
                } else {
                    Cell::Text(n.to_string())
                }
            }),
        ),
    }
}
