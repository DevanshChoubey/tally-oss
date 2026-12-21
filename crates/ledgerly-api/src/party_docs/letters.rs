//! The letters, laid out from the reports' own cells (see the parent module). Columns are found
//! by the report's headings, and a cell that is not a final figure stops the letter.

use ledgerly_core::format::{amount_in_words, format_inr};
use ledgerly_core::{Date, DrCr, Paise, Period, SignedAmount, StateCode};
use ledgerly_model::{Address, Books, Company, Ledger, PartyDetails};
use ledgerly_print::letter::{Letter, LetterBlock, LetterColumn, LetterRow, LetterTable};
use ledgerly_reports::outstanding::days_overdue;
use ledgerly_reports::{Cell, DrillKey, Report, ReportRow, RowKind};

use super::wording::fill;
use super::{PartyDocKind, PartyDocSkip, PartyDocWording};

/// The ageing columns of the bills outstanding report that hold bills due on or before its date.
const AGED: [&str; 4] = ["0-30 days", "31-60 days", "61-90 days", "Over 90 days"];

/// A date as day-month-year.
fn dmy(d: Date) -> String {
    format!("{:02}-{:02}-{}", d.day(), u8::from(d.month()), d.year())
}

/// An amount with its side: `1,234.00 Dr`; a nil amount has none.
fn sided(a: SignedAmount) -> String {
    if a.amount.is_zero() {
        return format_inr(a.amount);
    }
    match a.side {
        DrCr::Dr => format!("{} Dr", format_inr(a.amount)),
        DrCr::Cr => format!("{} Cr", format_inr(a.amount)),
    }
}

fn refused(why: impl Into<String>) -> PartyDocSkip {
    PartyDocSkip::Refused(why.into())
}

/// The cell of `row` under the heading `label`.
fn cell<'a>(report: &'a Report, cells: &'a [Cell], label: &str) -> Result<&'a Cell, PartyDocSkip> {
    report
        .columns
        .iter()
        .position(|c| c.label == label)
        .and_then(|n| cells.get(n))
        .ok_or_else(|| refused(format!("the report has no {label} figure")))
}

/// The amount in a cell; `None` when it is empty.
fn amount(cell: &Cell) -> Result<Option<SignedAmount>, PartyDocSkip> {
    match cell {
        Cell::Amount(a) => Ok(Some(*a)),
        Cell::Empty => Ok(None),
        Cell::Provisional { reason, .. } => {
            Err(refused(format!("a figure is not final: {reason}")))
        }
        Cell::Unsupported(u) => Err(refused(format!("{}: {}", u.what, u.reason))),
        Cell::Signed(_) | Cell::Qty(_) | Cell::Text(_) | Cell::Date(_) => Err(refused(
            "the report has another kind of value where an amount belongs",
        )),
    }
}

/// The text in a cell of words or a date.
fn words(cell: &Cell) -> Result<String, PartyDocSkip> {
    match cell {
        Cell::Text(s) => Ok(s.clone()),
        Cell::Date(d) => Ok(dmy(*d)),
        Cell::Empty => Ok(String::new()),
        Cell::Amount(_)
        | Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Provisional { .. }
        | Cell::Unsupported(_) => Err(refused(
            "the report has another kind of value where words belong",
        )),
    }
}

/// An amount under a Debit or Credit heading: bare on its own side, with the side otherwise.
fn on_side(a: Option<SignedAmount>, side: DrCr) -> String {
    match a {
        None => String::new(),
        Some(a) if a.side == side => format_inr(a.amount),
        Some(a) => sided(a),
    }
}

/// The debit-positive value of an amount; nil for none.
fn signed(a: Option<SignedAmount>) -> Result<Paise, PartyDocSkip> {
    a.map_or(Ok(Paise::ZERO), |a| {
        a.to_signed().map_err(|e| refused(e.to_string()))
    })
}

fn from_signed(p: Paise) -> Result<SignedAmount, PartyDocSkip> {
    SignedAmount::from_signed(p).map_err(|e| refused(e.to_string()))
}

fn add(a: Paise, b: Paise) -> Result<Paise, PartyDocSkip> {
    a.checked_add(b).map_err(|e| refused(e.to_string()))
}

/// The lines of an address; `state` is the state kept beside it, for an address without its own.
fn address_lines(a: &Address, state: Option<StateCode>) -> Vec<String> {
    let mut out: Vec<String> = a
        .lines
        .iter()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect();
    let mut last = Vec::new();
    if let Some(state) = a.state.or(state) {
        last.push(state.name().to_owned());
    }
    if let Some(pin) = a
        .pincode
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        last.push(pin.to_owned());
    }
    if !a.country.trim().is_empty() {
        last.push(a.country.trim().to_owned());
    }
    if !last.is_empty() {
        out.push(last.join(", "));
    }
    out
}

/// The name the company's documents carry.
fn company_name(c: &Company) -> String {
    c.mailing_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&c.name)
        .to_owned()
}

/// The company's GSTINs on `on`, the last day the letter speaks of: a registration that starts
/// later is not the company's yet, and one GSTIN kept as two entries (regular, then composition)
/// is one registration.
fn gstin_lines(company: &Company, on: Date) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in company
        .registrations
        .iter()
        .filter(|r| r.effective_from <= on)
    {
        let line = format!("GSTIN: {}", r.gstin.as_str());
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

/// The parts every letter shares, with `on` the last day it speaks of and `middle` between the two texts of the wording.
fn letter(
    books: &Books,
    party: &Ledger,
    kind: PartyDocKind,
    (date_line, on): (String, Date),
    wording: &PartyDocWording,
    values: &[(&str, String)],
    middle: Vec<LetterBlock>,
) -> Result<Letter, PartyDocSkip> {
    let company = &books.company;
    let name = company_name(company);
    let value = |wanted: &str| match wanted {
        "party" => Some(party.name.clone()),
        "company" => Some(name.clone()),
        other => values
            .iter()
            .find(|(n, _)| *n == other)
            .map(|(_, v)| v.clone()),
    };
    let mut company_lines = address_lines(&company.address, Some(company.state));
    company_lines.extend(gstin_lines(company, on));
    if let Some(pan) = &company.pan {
        company_lines.push(format!("PAN: {}", pan.as_str()));
    }
    let mut to = vec![party.name.clone()];
    if let Some(p) = party.party_latest() {
        to.extend(party_lines(&p));
    }
    let mut body = Vec::new();
    let before = fill(&wording.before, &value).map_err(refused)?;
    if !before.trim().is_empty() {
        body.push(LetterBlock::Text(before));
    }
    body.extend(middle);
    let after = fill(&wording.after, &value).map_err(refused)?;
    if !after.trim().is_empty() {
        body.push(LetterBlock::Text(after));
    }
    body.push(LetterBlock::Together(vec![
        format!("For {name}"),
        String::new(),
        String::new(),
        "Authorised signatory".to_owned(),
    ]));
    Ok(Letter {
        company: name,
        company_lines,
        title: kind.title().to_owned(),
        date_line,
        to,
        body,
    })
}

fn party_lines(p: &PartyDetails) -> Vec<String> {
    let mut out = address_lines(&p.address, p.state);
    if let Some(gstin) = &p.gstin {
        out.push(format!("GSTIN: {}", gstin.as_str()));
    }
    if let Some(uin) = &p.uin {
        out.push(format!("UIN: {}", uin.as_str()));
    }
    if let Some(pan) = &p.pan {
        out.push(format!("PAN: {}", pan.as_str()));
    }
    out
}

/// The balance of the ledger vouchers report's last row, its closing balance.
fn closing(report: &Report) -> Result<SignedAmount, PartyDocSkip> {
    let row = report
        .rows
        .last()
        .filter(|r| r.kind == RowKind::Subtotal)
        .ok_or_else(|| refused("the report has no closing balance"))?;
    amount(cell(report, &row.cells, "Balance")?)?
        .ok_or_else(|| refused("the report has no closing balance"))
}

/// One line of the statement, from the report's cells.
fn statement_row(
    report: &Report,
    label: Option<&str>,
    cells: &[Cell],
    bold: bool,
) -> Result<LetterRow, PartyDocSkip> {
    let text = |name| words(cell(report, cells, name)?);
    let figure = |name| amount(cell(report, cells, name)?);
    Ok(LetterRow {
        cells: vec![
            text("Date")?,
            match label {
                Some(label) => label.to_owned(),
                None => text("Particulars")?,
            },
            text("Voucher Type")?,
            text("Voucher No")?,
            on_side(figure("Debit")?, DrCr::Dr),
            on_side(figure("Credit")?, DrCr::Cr),
            figure("Balance")?.map_or_else(String::new, sided),
        ],
        bold,
    })
}

/// The statement of account of `period`, from the ledger vouchers report.
pub(super) fn statement(
    books: &Books,
    party: &Ledger,
    report: &Report,
    period: Period,
    wording: &PartyDocWording,
) -> Result<Letter, PartyDocSkip> {
    let balance = closing(report)?;
    let vouchers = report.rows.iter().any(|r| r.kind == RowKind::Voucher);
    if !vouchers && balance.amount.is_zero() {
        return Err(PartyDocSkip::NoEntries);
    }
    let mut rows = Vec::with_capacity(report.rows.len().saturating_add(1));
    for row in &report.rows {
        if row.kind == RowKind::Subtotal {
            // The report's total line, without its balance: that is the closing line under it.
            let mut total = statement_row(report, Some("Total"), &report.totals, true)?;
            if let Some(last) = total.cells.last_mut() {
                last.clear();
            }
            rows.push(total);
        }
        let bold = row.kind != RowKind::Voucher;
        rows.push(statement_row(report, None, &row.cells, bold)?);
    }
    let mut middle = vec![LetterBlock::Table(LetterTable {
        headings: [
            "Date",
            "Particulars",
            "Voucher type",
            "Voucher no.",
            "Debit",
            "Credit",
            "Balance",
        ]
        .map(str::to_owned)
        .to_vec(),
        columns: vec![
            LetterColumn::Narrow,
            LetterColumn::Wide,
            LetterColumn::Text,
            LetterColumn::Text,
            LetterColumn::Figure,
            LetterColumn::Figure,
            LetterColumn::Figure,
        ],
        rows,
    })];
    middle.extend(notes(report));
    letter(
        books,
        party,
        PartyDocKind::Statement,
        (
            format!("{} to {}", dmy(period.from()), dmy(period.to())),
            period.to(),
        ),
        wording,
        &[
            ("from", dmy(period.from())),
            ("to", dmy(period.to())),
            ("balance", format!("Rs {}", sided(balance))),
        ],
        middle,
    )
}

/// The report's notes a party can use: all but the one that names the scenario, which is always
/// the books as they are here.
fn notes(report: &Report) -> impl Iterator<Item = LetterBlock> + '_ {
    report
        .notes
        .iter()
        .filter(|n| n.as_str() != "Scenario: Actual.")
        .map(|n| LetterBlock::Text(format!("Note: {n}")))
}

/// The bills of the reminder and what they add up to.
struct Bills {
    rows: Vec<LetterRow>,
    total: Paise,
}

/// The bills the report ages, with their days overdue and ageing column.
fn overdue_bills(report: &Report, party: &Ledger, on: Date) -> Result<Bills, PartyDocSkip> {
    let mut out = Bills {
        rows: Vec::new(),
        total: Paise::ZERO,
    };
    for row in &report.rows {
        let Some(DrillKey::Bill { ledger, name }) = &row.key else {
            continue;
        };
        if *ledger != party.id {
            return Err(refused("the report lists another party's bill"));
        }
        for band in AGED {
            let Some(open) = amount(cell(report, &row.cells, band)?)? else {
                continue;
            };
            let Cell::Date(due) = *cell(report, &row.cells, "Due date")? else {
                return Err(refused(format!("bill {name} is aged but has no due date")));
            };
            let days = days_overdue(on, Some(due))
                .ok_or_else(|| refused(format!("bill {name} is aged but is not due yet")))?;
            out.total = add(out.total, signed(Some(open))?)?;
            out.rows.push(LetterRow {
                cells: vec![
                    name.clone(),
                    words(cell(report, &row.cells, "Bill date")?)?,
                    dmy(due),
                    days.to_string(),
                    band.to_owned(),
                    sided(open),
                ],
                bold: false,
            });
        }
    }
    Ok(out)
}

/// The party's own row of the bills receivable report.
fn party_row<'a>(report: &'a Report, party: &Ledger) -> Option<&'a ReportRow> {
    report
        .rows
        .iter()
        .find(|r| r.kind == RowKind::Ledger && r.key == Some(DrillKey::Ledger(party.id)))
}

/// The whole of the party's account under the bills: each ageing column that holds an amount, the
/// amounts on account and the net, as the report has them.
fn account_table(report: &Report, row: &ReportRow) -> Result<LetterTable, PartyDocSkip> {
    let lines = [
        ("0-30 days", "Overdue 0-30 days"),
        ("31-60 days", "Overdue 31-60 days"),
        ("61-90 days", "Overdue 61-90 days"),
        ("Over 90 days", "Overdue over 90 days"),
        ("Not yet due", "Not yet due"),
        ("No due date", "Bills with no due date"),
        ("On account", "On account, not matched to a bill"),
        ("Net outstanding", "Net outstanding"),
    ];
    let mut rows = Vec::new();
    for (column, label) in lines {
        if let Some(a) = amount(cell(report, &row.cells, column)?)? {
            rows.push(LetterRow {
                cells: vec![label.to_owned(), sided(a)],
                bold: column == "Net outstanding",
            });
        }
    }
    Ok(LetterTable {
        headings: vec!["Your account".to_owned(), "Amount".to_owned()],
        columns: vec![LetterColumn::Text, LetterColumn::Figure],
        rows,
    })
}

/// The payment reminder as on `on`, from the party's block of the bills receivable report.
pub(super) fn reminder(
    books: &Books,
    party: &Ledger,
    report: &Report,
    on: Date,
    wording: &PartyDocWording,
) -> Result<Letter, PartyDocSkip> {
    let Some(row) = party_row(report, party) else {
        return Err(PartyDocSkip::NothingOverdue);
    };
    let bills = overdue_bills(report, party, on)?;
    let mut aged = Paise::ZERO;
    for band in AGED {
        aged = add(aged, signed(amount(cell(report, &row.cells, band)?)?)?)?;
    }
    if aged != bills.total {
        return Err(refused(
            "the overdue bills do not add up to the report's ageing columns",
        ));
    }
    if bills.rows.is_empty() || bills.total <= Paise::ZERO {
        return Err(PartyDocSkip::NothingOverdue);
    }
    let net = signed(amount(cell(report, &row.cells, "Net outstanding")?)?)?;
    if net <= Paise::ZERO {
        return Err(PartyDocSkip::OwesNothing);
    }
    let total = sided(from_signed(bills.total)?);
    let mut rows = bills.rows;
    rows.push(LetterRow {
        cells: vec![
            "Total overdue".to_owned(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            total.clone(),
        ],
        bold: true,
    });
    let mut middle = vec![
        LetterBlock::Table(LetterTable {
            headings: [
                "Bill no.",
                "Bill date",
                "Due date",
                "Days overdue",
                "Ageing",
                "Amount due",
            ]
            .map(str::to_owned)
            .to_vec(),
            columns: vec![
                LetterColumn::Text,
                LetterColumn::Narrow,
                LetterColumn::Narrow,
                LetterColumn::Figure,
                LetterColumn::Narrow,
                LetterColumn::Figure,
            ],
            rows,
        }),
        LetterBlock::Heading(format!("Your account in our books as on {}", dmy(on))),
        LetterBlock::Table(account_table(report, row)?),
    ];
    middle.extend(notes(report));
    letter(
        books,
        party,
        PartyDocKind::Reminder,
        (format!("As on {}", dmy(on)), on),
        wording,
        &[
            ("as_on", dmy(on)),
            ("overdue", format!("Rs {total}")),
            ("net", format!("Rs {}", sided(from_signed(net)?))),
        ],
        middle,
    )
}

/// The balance confirmation as at the end of `on`, from the ledger vouchers report of that day.
pub(super) fn confirmation(
    books: &Books,
    party: &Ledger,
    report: &Report,
    on: Date,
    wording: &PartyDocWording,
) -> Result<Letter, PartyDocSkip> {
    let balance = closing(report)?;
    if balance.amount.is_zero() {
        return Err(PartyDocSkip::NilBalance);
    }
    let direction = match balance.side {
        DrCr::Dr => "payable by you to us",
        DrCr::Cr => "payable by us to you",
    };
    let day = dmy(on);
    let middle = vec![
        LetterBlock::Table(LetterTable {
            headings: vec!["Account".to_owned(), format!("Balance as on {day}")],
            columns: vec![LetterColumn::Text, LetterColumn::Figure],
            rows: vec![LetterRow {
                cells: vec![party.name.clone(), format!("Rs {}", sided(balance))],
                bold: true,
            }],
        }),
        LetterBlock::Text(format!("{}, {direction}.", amount_in_words(balance.amount))),
    ];
    let mut out = letter(
        books,
        party,
        PartyDocKind::Confirmation,
        (format!("As on {day}"), on),
        wording,
        &[
            ("as_on", day.clone()),
            ("balance", format!("Rs {}", sided(balance))),
        ],
        middle,
    )?;
    let blank = "_".repeat(24);
    out.body.push(LetterBlock::Together(vec![
        format!("Reply to {}", company_name(&books.company)),
        String::new(),
        format!(
            "[  ] We confirm the balance of Rs {} as on {day}.",
            sided(balance)
        ),
        format!("[  ] Our books show a balance of Rs {blank} as on {day}. Details are attached."),
        String::new(),
        String::new(),
        format!("For {}", party.name),
        String::new(),
        format!(
            "Name, signature and seal: {blank}    Date: {}",
            "_".repeat(12)
        ),
    ]));
    Ok(out)
}
