//! The check against a masters file: the books' closing balances against a masters file the
//! other program exported with "Export closing balance as opening balance".
//!
//! The other program's export of masters has the option "Export closing balance as opening
//! balance": "Enable this option to use the closing balance in the masters as the opening balance
//! value" (<https://help.tallysolutions.com/export-data-in-tally/>, read 2026-11-28), and it is
//! "supported only in XML format" (<https://help.tallysolutions.com/export-data-faq/>, read
//! 2026-11-28). Each ledger's `OPENINGBALANCE` in such a file is its closing balance, read as the
//! pull reads an opening balance (debit negative).
//!
//! Neither page states the date of those balances, and the file does not carry it, so the date
//! is the caller's: the user gives the last day of the period they exported. Nor do they state
//! what the option writes for income and expense ledgers or for stock items, so only asset and
//! liability ledgers are compared; income and expense ledgers and Profit & Loss A/c are listed as
//! not compared, by name, and [`FILE_NOT_COMPARED`] says why.
//!
//! A ledger with no `OPENINGBALANCE` element is unreadable, never zero.

use std::fmt;

use ledgerly_core::{CancelToken, Date, Period};
use ledgerly_model::{Books, Nature, ReservedLedger};
use ledgerly_tally_xml::masters::ImportMasterKind;

use super::{
    CheckError, SectionReport, amount_row, amount_text, compared, dmy, line_status_text, placement,
    section_differences, section_status_text,
};
use crate::file_import::read_masters;
use crate::reconcile::{LineStatus, compare_rows};

/// What the check against a masters file leaves out, and why. Printed with every report.
pub const FILE_NOT_COMPARED: [(&str, &str); 2] = [
    (
        "Income and expense ledgers",
        "the help does not say what the export writes as the opening balance of an income or \
         expense ledger, or of Profit & Loss A/c",
    ),
    (
        "Stock",
        "the help does not say what the export writes for a stock item's closing balance",
    ),
];

/// The check against a masters file, as of one date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCheck {
    /// The day the file's balances are taken to be closing balances of, as given.
    pub as_of: Date,
    /// Closing balances of asset and liability ledgers.
    pub balance_sheet: SectionReport,
    /// Closing balances of the ledgers under Sundry Debtors and Sundry Creditors.
    pub outstanding: SectionReport,
    /// The file's ledgers none of ours matches, or matches more than once, and ours under a
    /// group with no nature.
    pub unplaced: SectionReport,
    /// The ledgers of the file not compared (income, expense, Profit & Loss A/c), by name.
    pub not_compared: Vec<String>,
    /// What the reader set aside, with the byte offset.
    pub warnings: Vec<String>,
}

impl FileCheck {
    /// Every section with its name, in the order they are shown.
    pub fn sections(&self) -> [(&'static str, &SectionReport); 3] {
        [
            ("Balance sheet ledgers", &self.balance_sheet),
            ("Party balances (debtors and creditors)", &self.outstanding),
            ("Ledgers that could not be placed", &self.unplaced),
        ]
    }

    /// The number of listed lines that do not match, and of sections not compared.
    pub fn differences(&self) -> usize {
        self.sections()
            .iter()
            .map(|(_, s)| section_differences(s))
            .fold(0usize, usize::saturating_add)
    }

    /// `true` when every section was compared and every line matches. Ledgers the check leaves
    /// out ([`FileCheck::not_compared`]) do not count; [`FileCheck::is_complete`] says whether
    /// there are any.
    pub fn is_green(&self) -> bool {
        self.differences() == 0
    }

    /// `true` when no ledger of the file was left out. Stock is never compared
    /// ([`FILE_NOT_COMPARED`]) and does not count.
    pub fn is_complete(&self) -> bool {
        self.not_compared.is_empty()
    }
}

/// Compares `books` as of `as_of` with the masters file `bytes`. See the module documentation.
/// `cancel` is looked at before the file is read, once it is read, and once the balances are
/// compared; one of those steps already begun is finished first.
///
/// # Errors
/// [`CheckError::Cancelled`] once `cancel` is set;
/// [`CheckError::File`] when the file is not a readable XML document of masters;
/// [`CheckError::DateRange`] when `as_of` is before the books begin.
pub fn check_masters_file(
    books: &Books,
    bytes: &[u8],
    as_of: Date,
    cancel: &CancelToken,
) -> Result<FileCheck, CheckError> {
    let checkpoint = || {
        if cancel.is_cancelled() {
            Err(CheckError::Cancelled)
        } else {
            Ok(())
        }
    };
    let begin = books.company.books_begin;
    let period = Period::new(begin, as_of).map_err(|_| CheckError::DateRange {
        from: begin,
        to: as_of,
    })?;
    checkpoint()?;
    let contents = read_masters(bytes).map_err(|reason| CheckError::File { reason })?;
    checkpoint()?;
    let rows: Vec<_> = contents
        .items
        .iter()
        .filter(|m| m.kind == ImportMasterKind::Ledger)
        .map(|m| {
            let raw = m
                .extra
                .iter()
                .find(|e| e.name == "OPENINGBALANCE")
                .map(|e| e.text.trim());
            amount_row(&m.name, m.guid.clone(), raw, "OPENINGBALANCE")
        })
        .collect();
    let warnings = contents
        .warnings
        .iter()
        .map(|w| format!("byte {}: {}", w.offset, w.message))
        .collect();
    let compared_rows = compare_rows(books, &rows, period);
    checkpoint()?;
    let lines = match compared_rows {
        Ok(lines) => lines,
        Err(section) => {
            return Ok(FileCheck {
                as_of,
                balance_sheet: section.clone(),
                outstanding: section.clone(),
                unplaced: section,
                not_compared: Vec::new(),
                warnings,
            });
        }
    };
    let mut out = FileCheck {
        as_of,
        balance_sheet: compared(Vec::new()),
        outstanding: compared(Vec::new()),
        unplaced: compared(Vec::new()),
        not_compared: Vec::new(),
        warnings,
    };
    for (ledger, line) in lines {
        let Some(master) = ledger.and_then(|id| books.masters.ledgers.get(&id)) else {
            out.unplaced.lines.push(line);
            continue;
        };
        if master.reserved == Some(ReservedLedger::ProfitAndLoss) {
            out.not_compared.push(line.label);
            continue;
        }
        let p = placement(books, master.group);
        match p.nature {
            Some(Nature::Asset | Nature::Liability) => {
                if p.party {
                    out.outstanding.lines.push(line.clone());
                }
                out.balance_sheet.lines.push(line);
            }
            Some(Nature::Income | Nature::Expense) => out.not_compared.push(line.label),
            None => out.unplaced.lines.push(line),
        }
    }
    Ok(out)
}

impl fmt::Display for FileCheck {
    /// Every difference, then what is not compared.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "Check against the other program's masters file, closing balances as on {} (the \
             date given; the file does not state it): {} difference(s){}",
            dmy(self.as_of),
            self.differences(),
            if self.is_complete() {
                String::new()
            } else {
                format!(
                    " in what was compared; not complete, {} ledger(s) not compared",
                    self.not_compared.len()
                )
            }
        )?;
        for (name, section) in self.sections() {
            if let Some(text) = section_status_text(&section.status) {
                writeln!(f, "  {name}: {text}")?;
            }
            for l in section
                .lines
                .iter()
                .filter(|l| l.status != LineStatus::Match)
            {
                writeln!(
                    f,
                    "  {name}: {}: ours {}, theirs {}: {}",
                    l.label,
                    l.ours.map_or_else(|| "-".to_owned(), amount_text),
                    l.theirs.map_or_else(|| "-".to_owned(), amount_text),
                    line_status_text(&l.status)
                )?;
            }
        }
        for w in &self.warnings {
            writeln!(f, "  Set aside while reading: {w}")?;
        }
        writeln!(f, "Not compared:")?;
        if !self.not_compared.is_empty() {
            writeln!(f, "  Ledgers: {}", self.not_compared.join(", "))?;
        }
        for (what, why) in FILE_NOT_COMPARED {
            writeln!(f, "  {what}: not compared, because {why}")?;
        }
        Ok(())
    }
}
