//! Import of ledgers and vouchers from a CSV or XLSX sheet through a mapping template (S23, gap
//! report blocker 7: "Excel/CSV import of masters and vouchers with saved column mappings").
//!
//! Modelled on the public help, read 2026-11-27:
//! - <https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/>:
//!   mapping templates are made separately for masters and for transactions; each field is
//!   mapped to a column header or a column letter; for accounting masters Name and Group Name are
//!   mandatory; a template is saved, altered and deleted by name;
//! - <https://help.tallysolutions.com/import-data-using-any-excel-file/>: the masters a row
//!   depends on (the parent group) must exist first, and a Preview Import Summary shows what will
//!   be imported before anything is ([`Api::preview_sheet_import`]).
//!
//! # Our own choices (the pages do not say)
//!
//! - **Rows of one voucher.** The help names an option "Ledger Details from Multiple Rows" but
//!   does not describe it. Here a row with a date starts a voucher, and each following row whose
//!   date, voucher type and number cells are all blank adds a ledger line to it.
//! - **Amounts.** An amount cell is digits with optional western or Indian comma grouping and at
//!   most two decimals; its side is the Dr/Cr column (`Dr` or `Cr`). A negative amount, a third
//!   decimal or any other text is an exception for that row, never a rounded or guessed figure.
//! - **Dates.** A date cell of the workbook, or text as `YYYY-MM-DD`, `DD-MM-YYYY` or
//!   `DD/MM/YYYY`.
//! - **An existing ledger** of the same name is an exception, not altered: the sheet import does
//!   not offer the XML import's Combine/Ignore/Modify choices yet.
//! - **Bill-wise lines.** A bill reference type (`New Ref`, `Agst Ref`, `Advance`,
//!   `On Account`) and name on a row make one bill of the whole line. A line on a bill-wise
//!   ledger with no reference is one On Account allocation of the whole line, as the XML import
//!   does (On Account records "an amount without linking it to a specific invoice or bill",
//!   <https://help.tallysolutions.com/receivables-payables-tracking-methods/>).
//! - **Saved templates** are kept in the company (as audited settings `sheetmap.<name>`), the
//!   help's "This Company" scope. A template for all companies is not built.
//!
//! Every exception names the 1-based sheet row a spreadsheet program shows.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;

use calamine::{Data, Reader, Xlsx};
use ledgerly_core::{Date, DrCr, LedgerId, Month, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{
    BillAllocation, BillRefKind, BillWiseConfig, Books, Ledger, LedgerLine, Voucher, VoucherMode,
    VoucherStatus,
};
use ledgerly_store::{Actor, Event};
use serde::{Deserialize, Serialize};

use crate::events::read_all;
use crate::security::{Action, Facility};
use crate::{Api, ApiError, Command};

/// The settings key prefix of a saved template.
const TEMPLATE_PREFIX: &str = "sheetmap.";

/// Where a field's values are in the sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetColumn {
    /// The column whose cell in the header row holds this text (case and runs of white space
    /// ignored).
    Header(String),
    /// A column letter, `A` for the first.
    Letter(String),
}

/// The columns of a masters (ledger) sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasterColumns {
    /// The ledger's name. Mandatory.
    pub name: SheetColumn,
    /// The name of the group it goes under, which must exist. Mandatory.
    pub group: SheetColumn,
    /// The opening balance; blank is zero.
    pub opening: Option<SheetColumn>,
    /// `Dr` or `Cr` for the opening balance; needed when an opening is not zero.
    pub opening_side: Option<SheetColumn>,
    /// `Yes` or `No`: keep balances bill by bill. Without the column, No.
    pub bill_wise: Option<SheetColumn>,
}

/// The columns of a transactions sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherColumns {
    /// The voucher date; a row with a date starts a voucher.
    pub date: SheetColumn,
    /// The voucher type's name, which must exist.
    pub voucher_type: SheetColumn,
    /// The voucher number.
    pub number: Option<SheetColumn>,
    /// The party ledger's name.
    pub party: Option<SheetColumn>,
    /// The ledger of the row's line.
    pub ledger: SheetColumn,
    /// The line's amount.
    pub amount: SheetColumn,
    /// `Dr` or `Cr` for the line.
    pub side: SheetColumn,
    /// The narration.
    pub narration: Option<SheetColumn>,
    /// The bill reference type of the line: `New Ref`, `Agst Ref`, `Advance` or `On Account`.
    pub bill_type: Option<SheetColumn>,
    /// The bill reference name of the line.
    pub bill_name: Option<SheetColumn>,
}

/// What a template maps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetMapping {
    /// Ledgers.
    Masters(MasterColumns),
    /// Vouchers.
    Transactions(VoucherColumns),
}

/// A saved column mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingTemplate {
    /// The template's name.
    pub name: String,
    /// The worksheet of an XLSX file; `None` is the first. Ignored for CSV.
    pub sheet: Option<String>,
    /// The 1-based row holding the column headers; rows after it are data.
    pub header_row: u32,
    /// The columns.
    pub mapping: SheetMapping,
}

/// One row that is not imported, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetException {
    /// The 1-based sheet row (for a voucher, its first row).
    pub row: u32,
    /// Why.
    pub reason: String,
}

/// What an import would do: the preview.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SheetPlan {
    /// Ledgers that would be created, with their row.
    pub ledgers: Vec<(u32, Ledger)>,
    /// Vouchers that would be posted, with their first row.
    pub vouchers: Vec<(u32, Voucher)>,
    /// Rows that would not be imported.
    pub exceptions: Vec<SheetException>,
    /// Things done that the sheet did not say, such as an On Account allocation.
    pub notes: Vec<SheetException>,
}

/// What an import did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SheetImportSummary {
    /// Ledgers created or vouchers posted.
    pub created: usize,
    /// Rows not imported (planned rows the engine refused included).
    pub exceptions: Vec<SheetException>,
    /// Things done that the sheet did not say.
    pub notes: Vec<SheetException>,
}

/// A cell as read.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cell {
    Text(String),
    Date(Date),
}

impl Cell {
    fn text(&self) -> String {
        match self {
            Cell::Text(t) => t.trim().to_owned(),
            Cell::Date(d) => d.to_string(),
        }
    }
}

/// A sheet: rows of cells, row 1 first.
type Rows = Vec<Vec<Cell>>;

fn file_error(path: &Path, reason: impl Into<String>) -> ApiError {
    ApiError::FileImport {
        path: path.to_owned(),
        reason: reason.into(),
    }
}

fn read_csv(path: &Path, bytes: &[u8]) -> Result<Rows, ApiError> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(bytes);
    let mut rows = Vec::new();
    for record in reader.records() {
        let record =
            record.map_err(|e| file_error(path, format!("not a readable CSV file: {e}")))?;
        rows.push(record.iter().map(|c| Cell::Text(c.to_owned())).collect());
    }
    Ok(rows)
}

fn xlsx_cell(cell: &Data) -> Result<Cell, String> {
    Ok(match cell {
        Data::Empty => Cell::Text(String::new()),
        Data::String(s) => Cell::Text(s.clone()),
        Data::Int(i) => Cell::Text(i.to_string()),
        // The shortest text that reads back as the same number, so 2500.75 stays 2500.75 and a
        // value such as 0.30000000000000004 is refused by the amount rule, not rounded.
        Data::Float(f) => Cell::Text(f.to_string()),
        Data::Bool(b) => Cell::Text(if *b { "Yes" } else { "No" }.to_owned()),
        Data::DateTime(dt) => {
            if !dt.is_datetime() {
                return Err("the cell holds a duration, not a date".to_owned());
            }
            let (year, month, day, ..) = dt.to_ymd_hms_milli();
            let month = Month::try_from(month).map_err(|e| e.to_string())?;
            Cell::Date(
                Date::from_calendar_date(i32::from(year), month, day).map_err(|e| e.to_string())?,
            )
        }
        Data::DateTimeIso(s) => Cell::Text(s.split('T').next().unwrap_or_default().to_owned()),
        Data::DurationIso(_) | Data::Error(_) => {
            return Err("the cell holds an error or a duration".to_owned());
        }
    })
}

fn read_xlsx(path: &Path, bytes: &[u8], sheet: Option<&str>) -> Result<Rows, ApiError> {
    let mut book = calamine::open_workbook_from_rs::<Xlsx<_>, _>(Cursor::new(bytes))
        .map_err(|e| file_error(path, format!("not a readable XLSX file: {e}")))?;
    let name = match sheet {
        Some(name) => name.to_owned(),
        None => book
            .sheet_names()
            .first()
            .cloned()
            .ok_or_else(|| file_error(path, "the workbook has no sheets"))?,
    };
    let range = book
        .worksheet_range(&name)
        .map_err(|e| file_error(path, format!("sheet '{name}' cannot be read: {e}")))?;
    let (first_row, first_col) = range.start().unwrap_or((0, 0));
    let col0 = usize::try_from(first_col).map_err(|e| file_error(path, e.to_string()))?;
    let mut rows: Rows = (0..first_row).map(|_| Vec::new()).collect();
    for (n, r) in range.rows().enumerate() {
        let mut cells = vec![Cell::Text(String::new()); col0];
        for (c, cell) in r.iter().enumerate() {
            cells.push(xlsx_cell(cell).map_err(|e| {
                file_error(
                    path,
                    format!(
                        "row {}, column {}: {e}",
                        u64::from(first_row)
                            .saturating_add(n as u64)
                            .saturating_add(1),
                        c.saturating_add(col0).saturating_add(1)
                    ),
                )
            })?);
        }
        rows.push(cells);
    }
    Ok(rows)
}

fn read_sheet(path: &Path, sheet: Option<&str>) -> Result<Rows, ApiError> {
    let bytes = std::fs::read(path).map_err(|e| file_error(path, e.to_string()))?;
    let ext = path
        .extension()
        .map_or_else(String::new, |e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_str() {
        "csv" => read_csv(path, &bytes),
        "xlsx" => read_xlsx(path, &bytes, sheet),
        _ => Err(file_error(
            path,
            "only .csv and .xlsx sheets can be imported; save the sheet in one of those",
        )),
    }
}

fn normalise(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// `A` is 0, `Z` 25, `AA` 26.
fn letter_index(letters: &str) -> Option<usize> {
    let t = letters.trim();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut n: usize = 0;
    for b in t.to_ascii_uppercase().bytes() {
        n = n
            .checked_mul(26)?
            .checked_add(usize::from(b.wrapping_sub(b'A')).checked_add(1)?)?;
    }
    n.checked_sub(1)
}

/// Resolves a column to its 0-based index.
fn resolve(path: &Path, header: &[Cell], column: &SheetColumn) -> Result<usize, ApiError> {
    match column {
        SheetColumn::Letter(l) => {
            letter_index(l).ok_or_else(|| file_error(path, format!("'{l}' is not a column letter")))
        }
        SheetColumn::Header(h) => {
            let want = normalise(h);
            let found: Vec<usize> = header
                .iter()
                .enumerate()
                .filter(|(_, c)| normalise(&c.text()) == want)
                .map(|(n, _)| n)
                .collect();
            match found.as_slice() {
                [one] => Ok(*one),
                [] => Err(file_error(
                    path,
                    format!("the header row has no column '{h}'; check the template's columns"),
                )),
                _ => Err(file_error(
                    path,
                    format!("the header row has more than one column '{h}'"),
                )),
            }
        }
    }
}

fn resolve_opt(
    path: &Path,
    header: &[Cell],
    column: Option<&SheetColumn>,
) -> Result<Option<usize>, ApiError> {
    column.map(|c| resolve(path, header, c)).transpose()
}

fn cell(row: &[Cell], col: usize) -> String {
    row.get(col).map_or_else(String::new, Cell::text)
}

fn opt_cell(row: &[Cell], col: Option<usize>) -> String {
    col.map_or_else(String::new, |c| cell(row, c))
}

/// Rupees into paise: digits, optional western or Indian grouping, at most two decimals.
fn parse_amount(text: &str) -> Result<Paise, String> {
    let (int_part, frac) = match text.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (text, None),
    };
    let groups: Vec<&str> = int_part.split(',').collect();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let grouped = match groups.split_first() {
        Some((first, [])) => digits(first),
        Some((first, rest)) => {
            let all = groups.iter().all(|g| digits(g));
            let western = first.len() <= 3 && rest.iter().all(|g| g.len() == 3);
            let indian = first.len() <= 2
                && rest
                    .split_last()
                    .is_some_and(|(last, mid)| last.len() == 3 && mid.iter().all(|g| g.len() == 2));
            all && (western || indian)
        }
        None => false,
    };
    if !grouped {
        return Err(format!(
            "'{text}' is not an amount (digits, optional comma grouping, at most two decimals, \
             no sign; the side goes in the Dr/Cr column)"
        ));
    }
    let paise: i64 = match frac {
        None => 0,
        Some(f) if !f.is_empty() && f.len() <= 2 && f.bytes().all(|b| b.is_ascii_digit()) => {
            let v: i64 = f.parse().map_err(|_| format!("'{text}': bad decimals"))?;
            if f.len() == 1 {
                v.saturating_mul(10)
            } else {
                v
            }
        }
        Some(_) => {
            return Err(format!(
                "'{text}' has more than two decimals or bad decimals; nothing is rounded"
            ));
        }
    };
    let rupees: i64 = int_part
        .replace(',', "")
        .parse()
        .map_err(|_| format!("'{text}' is too large"))?;
    rupees
        .checked_mul(100)
        .and_then(|r| r.checked_add(paise))
        .map(Paise::new)
        .ok_or_else(|| format!("'{text}' is too large"))
}

fn parse_side(text: &str) -> Result<DrCr, String> {
    if text.eq_ignore_ascii_case("dr") {
        Ok(DrCr::Dr)
    } else if text.eq_ignore_ascii_case("cr") {
        Ok(DrCr::Cr)
    } else {
        Err(format!("'{text}' in the Dr/Cr column is neither Dr nor Cr"))
    }
}

fn parse_yes_no(text: &str) -> Result<bool, String> {
    if text.is_empty() || text.eq_ignore_ascii_case("no") {
        Ok(false)
    } else if text.eq_ignore_ascii_case("yes") {
        Ok(true)
    } else {
        Err(format!("'{text}' is neither Yes nor No"))
    }
}

fn parse_date(c: Option<&Cell>) -> Result<Date, String> {
    let text = match c {
        Some(Cell::Date(d)) => return Ok(*d),
        Some(Cell::Text(t)) => t.trim(),
        None => "",
    };
    let parts: Vec<&str> = text.split(['-', '/']).collect();
    let num = |s: &str| {
        s.parse::<u16>()
            .map_err(|_| format!("'{text}' is not a date"))
    };
    let (y, m, d) = match parts.as_slice() {
        [y, m, d] if y.len() == 4 && text.contains('-') => (num(y)?, num(m)?, num(d)?),
        [d, m, y] if y.len() == 4 && d.len() <= 2 => (num(y)?, num(m)?, num(d)?),
        _ => {
            return Err(format!(
                "'{text}' is not a date as YYYY-MM-DD, DD-MM-YYYY or DD/MM/YYYY"
            ));
        }
    };
    let month = u8::try_from(m)
        .ok()
        .and_then(|m| Month::try_from(m).ok())
        .ok_or_else(|| format!("'{text}': no month {m}"))?;
    let day = u8::try_from(d).map_err(|_| format!("'{text}': no day {d}"))?;
    Date::from_calendar_date(i32::from(y), month, day).map_err(|e| format!("'{text}': {e}"))
}

fn parse_bill_type(text: &str) -> Result<BillRefKind, String> {
    match normalise(text).as_str() {
        "new ref" => Ok(BillRefKind::New),
        "agst ref" => Ok(BillRefKind::Against),
        "advance" => Ok(BillRefKind::Advance),
        "on account" => Ok(BillRefKind::OnAccount),
        _ => Err(format!(
            "'{text}' is not a reference type (New Ref, Agst Ref, Advance, On Account)"
        )),
    }
}

fn row_no(n: usize) -> u32 {
    u32::try_from(n.saturating_add(1)).unwrap_or(u32::MAX)
}

fn ledger_by_name<'a>(books: &'a Books, name: &str) -> Option<&'a Ledger> {
    books.masters.ledgers.values().find(|l| l.name == name)
}

fn plan_masters(
    path: &Path,
    rows: &Rows,
    header_at: usize,
    c: &MasterColumns,
    books: &Books,
) -> Result<SheetPlan, ApiError> {
    let header = rows.get(header_at).map_or(&[][..], Vec::as_slice);
    let name_col = resolve(path, header, &c.name)?;
    let group_col = resolve(path, header, &c.group)?;
    let opening_col = resolve_opt(path, header, c.opening.as_ref())?;
    let side_col = resolve_opt(path, header, c.opening_side.as_ref())?;
    let bill_col = resolve_opt(path, header, c.bill_wise.as_ref())?;
    let mut plan = SheetPlan::default();
    let mut seen: Vec<String> = Vec::new();
    for (n, row) in rows.iter().enumerate().skip(header_at.saturating_add(1)) {
        if row.iter().all(|c| c.text().is_empty()) {
            continue;
        }
        let at = row_no(n);
        let result = (|| -> Result<Ledger, String> {
            let name = cell(row, name_col);
            if name.is_empty() {
                return Err("the Name cell is blank".to_owned());
            }
            if ledger_by_name(books, &name).is_some() || seen.contains(&name) {
                return Err(format!(
                    "a ledger '{name}' already exists; it is not altered"
                ));
            }
            let group_name = cell(row, group_col);
            let group = books
                .masters
                .groups
                .values()
                .find(|g| g.name == group_name)
                .ok_or_else(|| {
                    format!("there is no group '{group_name}'; create it first, then import again")
                })?;
            let amount_text = opt_cell(row, opening_col);
            let amount = if amount_text.is_empty() {
                Paise::ZERO
            } else {
                parse_amount(&amount_text)?
            };
            let side_text = opt_cell(row, side_col);
            let side = if amount == Paise::ZERO && side_text.is_empty() {
                DrCr::Dr
            } else if side_text.is_empty() {
                return Err("the opening balance has no Dr or Cr".to_owned());
            } else {
                parse_side(&side_text)?
            };
            let bill_wise = parse_yes_no(&opt_cell(row, bill_col))?;
            Ok(Ledger {
                ineligible_itc: None,
                id: LedgerId(0),
                name,
                aliases: Vec::new(),
                group: Some(group.id),
                opening: SignedAmount { amount, side },
                bill_wise: bill_wise.then_some(BillWiseConfig {
                    default_credit_days: None,
                }),
                cost_centres_applicable: false,
                party: None,
                bank: None,
                tax: None,
                gst: None,
                reserved: None,
                tally: None,
            })
        })();
        match result {
            Ok(l) => {
                seen.push(l.name.clone());
                plan.ledgers.push((at, l));
            }
            Err(reason) => plan.exceptions.push(SheetException { row: at, reason }),
        }
    }
    Ok(plan)
}

/// The resolved columns of a transactions sheet.
struct VoucherCols {
    date: usize,
    vtype: usize,
    number: Option<usize>,
    party: Option<usize>,
    ledger: usize,
    amount: usize,
    side: usize,
    narration: Option<usize>,
    bill_type: Option<usize>,
    bill_name: Option<usize>,
}

fn starts_voucher(row: &[Cell], cols: &VoucherCols) -> bool {
    !cell(row, cols.date).is_empty()
        || !cell(row, cols.vtype).is_empty()
        || !opt_cell(row, cols.number).is_empty()
}

fn line_of(
    row: &[Cell],
    at: u32,
    cols: &VoucherCols,
    books: &Books,
    notes: &mut Vec<SheetException>,
) -> Result<LedgerLine, String> {
    let name = cell(row, cols.ledger);
    let ledger = ledger_by_name(books, &name)
        .ok_or_else(|| format!("there is no ledger '{name}'; import or create it first"))?;
    let amount = SignedAmount {
        amount: parse_amount(&cell(row, cols.amount))?,
        side: parse_side(&cell(row, cols.side))?,
    };
    let bill_type = opt_cell(row, cols.bill_type);
    let bill_name = opt_cell(row, cols.bill_name);
    let bills = if !bill_type.is_empty() || !bill_name.is_empty() {
        if ledger.bill_wise.is_none() {
            return Err(format!(
                "'{name}' does not keep balances bill by bill, so the row's reference cannot go on it"
            ));
        }
        let kind = parse_bill_type(&bill_type)?;
        if bill_name.is_empty() && kind != BillRefKind::OnAccount {
            return Err("the reference has no name".to_owned());
        }
        vec![BillAllocation {
            kind,
            name: bill_name,
            due_date: None,
            credit_days: None,
            amount,
        }]
    } else if ledger.bill_wise.is_some() {
        notes.push(SheetException {
            row: at,
            reason: format!(
                "'{name}' keeps balances bill by bill and the row has no reference: the whole \
                 line is recorded On Account"
            ),
        });
        vec![BillAllocation {
            kind: BillRefKind::OnAccount,
            name: String::new(),
            due_date: None,
            credit_days: None,
            amount,
        }]
    } else {
        Vec::new()
    };
    Ok(LedgerLine {
        ineligible_itc: None,
        ledger: ledger.id,
        amount,
        bills,
        cost: Vec::new(),
        bank: None,
    })
}

fn head_of(row: &[Cell], cols: &VoucherCols, books: &Books) -> Result<Voucher, String> {
    let date = parse_date(row.get(cols.date))?;
    let type_name = cell(row, cols.vtype);
    let vt = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == type_name)
        .ok_or_else(|| format!("there is no voucher type '{type_name}'"))?;
    let party_name = opt_cell(row, cols.party);
    let party = if party_name.is_empty() {
        None
    } else {
        Some(
            ledger_by_name(books, &party_name)
                .ok_or_else(|| format!("there is no party ledger '{party_name}'"))?
                .id,
        )
    };
    let number = opt_cell(row, cols.number);
    Ok(Voucher {
        id: VoucherId(0),
        type_id: vt.id,
        number: (!number.is_empty()).then_some(number),
        series: None,
        date,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: opt_cell(row, cols.narration),
        ledger_lines: Vec::new(),
        inventory_lines: Vec::new(),
        gst: None,
        tally: None,
        extra: BTreeMap::new(),
    })
}

fn plan_vouchers(
    path: &Path,
    rows: &Rows,
    header_at: usize,
    c: &VoucherColumns,
    books: &Books,
) -> Result<SheetPlan, ApiError> {
    let header = rows.get(header_at).map_or(&[][..], Vec::as_slice);
    let cols = VoucherCols {
        date: resolve(path, header, &c.date)?,
        vtype: resolve(path, header, &c.voucher_type)?,
        number: resolve_opt(path, header, c.number.as_ref())?,
        party: resolve_opt(path, header, c.party.as_ref())?,
        ledger: resolve(path, header, &c.ledger)?,
        amount: resolve(path, header, &c.amount)?,
        side: resolve(path, header, &c.side)?,
        narration: resolve_opt(path, header, c.narration.as_ref())?,
        bill_type: resolve_opt(path, header, c.bill_type.as_ref())?,
        bill_name: resolve_opt(path, header, c.bill_name.as_ref())?,
    };
    let mut plan = SheetPlan::default();
    // The voucher being built: its first row, and the voucher or why it is refused.
    let mut current: Option<(u32, Result<Voucher, String>)> = None;
    let finish = |plan: &mut SheetPlan, cur: Option<(u32, Result<Voucher, String>)>| match cur {
        Some((at, Ok(v))) => plan.vouchers.push((at, v)),
        Some((at, Err(reason))) => plan.exceptions.push(SheetException { row: at, reason }),
        None => {}
    };
    for (n, row) in rows.iter().enumerate().skip(header_at.saturating_add(1)) {
        if row.iter().all(|c| c.text().is_empty()) {
            continue;
        }
        let at = row_no(n);
        if starts_voucher(row, &cols) {
            finish(&mut plan, current.take());
            current = Some((at, head_of(row, &cols, books)));
        }
        let Some((first, state)) = current.as_mut() else {
            plan.exceptions.push(SheetException {
                row: at,
                reason: "the row has no date, voucher type or number and there is no voucher \
                         above it to belong to"
                    .to_owned(),
            });
            continue;
        };
        if let Ok(v) = state {
            match line_of(row, at, &cols, books, &mut plan.notes) {
                Ok(line) => v.ledger_lines.push(line),
                Err(reason) => {
                    let reason = if at == *first {
                        reason
                    } else {
                        format!("row {at}: {reason}")
                    };
                    *state = Err(reason);
                }
            }
        }
    }
    finish(&mut plan, current.take());
    Ok(plan)
}

/// The settings that hold saved templates, latest value per name.
fn saved_templates(api: &Api) -> Result<BTreeMap<String, String>, ApiError> {
    let mut out = BTreeMap::new();
    for rec in read_all(api.store())? {
        if let Event::SettingChanged { key, after, .. } = &rec.event
            && let Some(name) = key.strip_prefix(TEMPLATE_PREFIX)
        {
            if after.is_empty() {
                out.remove(name);
            } else {
                out.insert(name.to_owned(), after.clone());
            }
        }
    }
    Ok(out)
}

impl Api {
    /// What importing `path` through `template` would do, without changing the books: the
    /// Preview Import Summary.
    ///
    /// # Errors
    /// [`ApiError::FileImport`] when the file cannot be read, is not CSV or XLSX, or the header
    /// row lacks a mapped column; the errors of [`Api::books`].
    pub fn preview_sheet_import(
        &self,
        template: &MappingTemplate,
        path: &Path,
    ) -> Result<Outcome<SheetPlan>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let rows = read_sheet(path, template.sheet.as_deref())?;
        let header_at = usize::try_from(template.header_row.saturating_sub(1))
            .map_err(|e| file_error(path, e.to_string()))?;
        if template.header_row == 0 || header_at >= rows.len() {
            return Err(file_error(
                path,
                format!(
                    "the sheet has no row {} to read headers from",
                    template.header_row
                ),
            ));
        }
        let plan = match &template.mapping {
            SheetMapping::Masters(c) => plan_masters(path, &rows, header_at, c, &books)?,
            SheetMapping::Transactions(c) => plan_vouchers(path, &rows, header_at, c, &books)?,
        };
        Ok(Outcome::Value(plan))
    }

    /// Imports `path` through `template`: creates each planned ledger or posts each planned
    /// voucher through the engine, one by one, so a refused one is listed and the rest go in.
    ///
    /// # Errors
    /// As [`Api::preview_sheet_import`]; a store error stops the import with what was posted
    /// before it kept.
    pub fn import_sheet(
        &mut self,
        template: &MappingTemplate,
        path: &Path,
    ) -> Result<Outcome<SheetImportSummary>, ApiError> {
        let plan = match self.preview_sheet_import(template, path)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let (facility, what) = match &template.mapping {
            SheetMapping::Masters(_) => (Facility::AccountsMasters, "ledger"),
            SheetMapping::Transactions(_) => (Facility::Vouchers, "voucher"),
        };
        // Checked before any row goes in, so a user without the right gets one refusal and an
        // unchanged company rather than a partial import.
        self.guard_facility(facility, Action::Create)?;
        tracing::debug!(what, "sheet import");
        let saved = self.actor().clone();
        let on_behalf_of = match saved.clone() {
            Actor::User(user) => user,
            Actor::Import { on_behalf_of, .. } | Actor::Assistant { on_behalf_of, .. } => {
                on_behalf_of
            }
        };
        self.set_actor(Actor::Import {
            job: format!("sheet-import '{}' {}", template.name, self.clock_date()),
            on_behalf_of,
        });
        let result = self.run_plan(plan);
        self.set_actor(saved);
        result
    }

    fn run_plan(&mut self, plan: SheetPlan) -> Result<Outcome<SheetImportSummary>, ApiError> {
        let mut summary = SheetImportSummary {
            created: 0,
            exceptions: plan.exceptions,
            notes: plan.notes,
        };
        let mut commands: Vec<(u32, Command)> = Vec::new();
        for (at, l) in plan.ledgers {
            commands.push((at, Command::CreateLedger(l)));
        }
        for (at, v) in plan.vouchers {
            commands.push((at, Command::PostVoucher(v)));
        }
        for (at, mut cmd) in commands {
            if let Command::PostVoucher(v) = &mut cmd {
                {
                    let books = match self.books()? {
                        Outcome::Value(b) => b,
                        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                    };
                    let last = books.vouchers.keys().next_back().map_or(0, |k| k.0);
                    let Some(next) = last.checked_add(1) else {
                        summary.exceptions.push(SheetException {
                            row: at,
                            reason: "the books hold no free voucher number".to_owned(),
                        });
                        continue;
                    };
                    v.id = VoucherId(next);
                }
            }
            match self.execute(cmd) {
                Ok(Outcome::Value(_)) => summary.created = summary.created.saturating_add(1),
                Ok(Outcome::Unsupported(u)) => summary.exceptions.push(SheetException {
                    row: at,
                    reason: format!("{}: {}", u.what, u.reason),
                }),
                Err(ApiError::Engine(e)) => summary.exceptions.push(SheetException {
                    row: at,
                    reason: e.to_string(),
                }),
                // A level may refuse one voucher type or a back-dated entry: that row is listed
                // and the others go in.
                Err(ApiError::AccessDenied(reason)) => {
                    summary.exceptions.push(SheetException { row: at, reason });
                }
                Err(e) => return Err(e),
            }
        }
        summary.exceptions.sort_by_key(|e| e.row);
        Ok(Outcome::Value(summary))
    }

    /// The templates saved in this company, by name.
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`] when the company uses security control and nobody is signed
    /// in; [`ApiError::Store`] when the log cannot be read.
    pub fn mapping_templates(&self) -> Result<Outcome<Vec<MappingTemplate>>, ApiError> {
        self.guard_signed_in()?;
        let mut out = Vec::new();
        for (name, json) in saved_templates(self)? {
            match serde_json::from_str::<MappingTemplate>(&json) {
                Ok(t) => out.push(t),
                Err(e) => {
                    return Ok(Outcome::unsupported(
                        "mapping templates",
                        format!("the saved template '{name}' cannot be read: {e}"),
                    ));
                }
            }
        }
        Ok(Outcome::Value(out))
    }

    /// Saves `template` in this company under its name, replacing one of the same name. The
    /// change is an audited setting.
    ///
    /// # Errors
    /// The guard errors under security control; [`ApiError::Store`]. A blank name is
    /// `Unsupported`.
    pub fn save_mapping_template(
        &mut self,
        template: &MappingTemplate,
    ) -> Result<Outcome<()>, ApiError> {
        let name = template.name.trim();
        if name.is_empty() || name != template.name {
            return Ok(Outcome::unsupported(
                "save mapping template",
                "a template needs a name without leading or trailing spaces",
            ));
        }
        let json = serde_json::to_string(template)
            .map_err(|e| ApiError::Security(format!("the template cannot be saved: {e}")))?;
        let before = saved_templates(self)?.remove(name).unwrap_or_default();
        if before == json {
            return Ok(Outcome::Value(()));
        }
        let event = Event::SettingChanged {
            key: format!("{TEMPLATE_PREFIX}{name}"),
            before,
            after: json,
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }

    /// Deletes the saved template `name`. Deleting one that is not saved does nothing.
    ///
    /// # Errors
    /// As [`Api::save_mapping_template`].
    pub fn delete_mapping_template(&mut self, name: &str) -> Result<Outcome<()>, ApiError> {
        let Some(before) = saved_templates(self)?.remove(name) else {
            return Ok(Outcome::Value(()));
        };
        let event = Event::SettingChanged {
            key: format!("{TEMPLATE_PREFIX}{name}"),
            before,
            after: String::new(),
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }
}
