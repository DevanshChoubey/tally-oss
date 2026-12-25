//! The Cash/Bank Summary, the first screen of the Cash/Bank Book (round s111): every cash and bank
//! ledger with its opening balance, debits, credits and closing balance for the period.
//!
//! Sources, read 2026-12-25:
//! - <https://help.tallysolutions.com/cash-bank-book-tally/>: the "Cash/Bank Summary screen
//!   appears, displaying the Cash and Bank transactions of your company"; it gives "the debit
//!   balance, credit balance, closing balance and so on"; "Select the Cash ledger ... The Ledger
//!   Monthly Summary screen displays the Debit and Credit amounts of all the vouchers for the
//!   period"; "select the required Bank from the list of Bank Accounts".
//! - Which ledgers it lists: the page above does not say whether a bank overdraft is among them.
//!   <https://help.tallysolutions.com/docs/te9rel65/Creating_Masters/Accounts_Info/Intro_Groups.htm>
//!   does: "An account under Cash-in-hand group or Bank Accounts/Bank OCC A/c group is printed as a
//!   separate Cash Book in the traditional Cash Book format and does not form part of the Ledger",
//!   Bank OCC A/c being the other name of Bank OD A/c on the same page. So the three groups are
//!   listed, each under its own heading, and the notes name them.
//! - <https://help.tallysolutions.com/article/Tally.ERP9/Reports/Display_Registers_Ledgers/Display_Cash_Bank_Summary.htm>:
//!   its options show the opening balances, the transactions and the closing balances. All three
//!   are shown; the order of the ledgers (by name) and the sums of each group are ours.

use std::collections::BTreeSet;

use ledgerly_core::{DrCr, LedgerId, Outcome};
use ledgerly_model::{Books, Group, Ledger, ReservedGroup};

use crate::analysis::AnalysisKind;
use crate::ledger::{
    Collected, Movement, collect, flow_cell, members_of, movements, openings, side_cell,
};
use crate::year_start::YearStart;
use crate::{
    Cell, ColumnHeader, ColumnSpec, DrillKey, Report, ReportError, ReportFilter, ReportKind,
    ReportParams, ReportRow, RowKind,
};

/// The report's title.
pub const TITLE: &str = "Cash/Bank Summary";

/// Column labels, in cell order.
const COLUMNS: [&str; 4] = ["Opening", "Debit", "Credit", "Closing"];

/// The groups whose ledgers are cash and bank books, in the order listed.
const GROUPS: [ReservedGroup; 3] = [
    ReservedGroup::CashInHand,
    ReservedGroup::BankAccounts,
    ReservedGroup::BankOd,
];

/// The note naming the ledgers listed.
const LISTED: &str = "Lists every ledger under Cash-in-Hand, Bank Accounts and Bank OD A/c. A bank \
     overdraft is a credit balance.";

/// The cash and bank ledgers with their balances and movements over `params.period`, closing at
/// `params.as_of`.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is another report, `as_of` is before the books
/// begin or a posting is; [`ReportError::NotFound`] for a missing master; [`ReportError::Money`] on
/// overflow.
pub fn cash_bank_book(
    books: &Books,
    params: &ReportParams,
) -> Result<Outcome<Report>, ReportError> {
    if params.kind != ReportKind::Analysis(AnalysisKind::CashBankBook) {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: "the cash and bank book engine only runs the cash and bank book".to_owned(),
        });
    }
    if let Some(refused) = refused(params) {
        return Ok(refused);
    }
    if params.as_of < books.company.books_begin {
        return Err(ReportError::Invalid {
            field: "as_of".to_owned(),
            reason: format!(
                "{} is before the books begin on {}",
                params.as_of, books.company.books_begin
            ),
        });
    }
    let year = YearStart::of(books, params)?;
    let from = params.period.from();
    let mut seen: BTreeSet<LedgerId> = BTreeSet::new();
    let mut rows = Vec::new();
    let mut total = Movement::default();
    let groups = GROUPS.iter().filter_map(|reserved| {
        let mut all = books.masters.groups.values();
        all.find(|g| g.reserved == Some(*reserved))
    });
    for group in groups {
        let mut members = members_of(books, group.id);
        members.retain(|l| seen.insert(l.id));
        members.sort_by(|a, b| (&a.name, a.id).cmp(&(&b.name, b.id)));
        if members.is_empty() {
            continue;
        }
        let (mut listed, sum) = match group_rows(books, params, &year, group, &members)? {
            Outcome::Value(value) => value,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        rows.append(&mut listed);
        total.add(sum)?;
    }
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: COLUMNS
            .into_iter()
            .map(|label| ColumnHeader {
                label: label.to_owned(),
                period: None,
            })
            .collect(),
        rows,
        totals: cells(total)?,
        notes: vec![
            crate::scenario::words(books, &params.scenario),
            LISTED.to_owned(),
            format!(
                "Opening is the balance at {from}; Debit and Credit are posted from then to {}.",
                params.as_of
            ),
        ],
    }))
}

/// The heading row of `group`, then a row for each of `members`, and the sum of their figures.
fn group_rows(
    books: &Books,
    params: &ReportParams,
    year: &YearStart<'_>,
    group: &Group,
    members: &[&Ledger],
) -> Result<Outcome<(Vec<ReportRow>, Movement)>, ReportError> {
    let ids: BTreeSet<LedgerId> = members.iter().map(|l| l.id).collect();
    let included = match collect(books, &params.scenario, year, params.as_of, |p| {
        ids.contains(&p.ledger)
    })? {
        Collected::Postings(postings) => postings,
        Collected::Unsupported(reason) => {
            return Ok(Outcome::unsupported(
                "cash and bank book: the scenario",
                reason,
            ));
        }
    };
    let opening = match openings(members, year)? {
        Outcome::Value(opening) => opening,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let lines = movements(&opening, &included, params.period.from())?;
    let mut sum = Movement::default();
    let mut rows = Vec::with_capacity(members.len().saturating_add(1));
    for ledger in members {
        let line = lines.get(&ledger.id).copied().unwrap_or_default();
        sum.add(line)?;
        rows.push(ReportRow {
            key: Some(DrillKey::Ledger(ledger.id)),
            label: ledger.name.clone(),
            depth: 1,
            kind: RowKind::Ledger,
            cells: cells(line)?,
        });
    }
    let heading = ReportRow {
        key: Some(DrillKey::Group(group.id)),
        label: group.name.clone(),
        depth: 0,
        kind: RowKind::Group,
        cells: cells(sum)?,
    };
    rows.insert(0, heading);
    Ok(Outcome::Value((rows, sum)))
}

fn cells(m: Movement) -> Result<Vec<Cell>, ReportError> {
    Ok(vec![
        side_cell(m.opening)?,
        flow_cell(m.debit, DrCr::Dr),
        flow_cell(m.credit, DrCr::Cr),
        side_cell(m.closing)?,
    ])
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
                "cash and bank book: columns",
                "the summary has one set of balances for the period; open a ledger for its months \
                 and quarters",
            ));
        }
    }
    if params.filter != ReportFilter::default() || params.exceptions_only {
        return Some(Outcome::unsupported(
            "cash and bank book: filters or exceptions",
            "the summary lists every cash and bank ledger; clear the filter",
        ));
    }
    None
}
