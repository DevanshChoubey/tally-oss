//! Export of the open company to the other program's XML import form (S23, gap report blocker 6).
//!
//! [`Api::export_tally_xml`] writes two files into a folder, `masters.xml` and `vouchers.xml`,
//! because the import screen reads masters and transactions separately
//! (<https://help.tallysolutions.com/import-data-from-xml-or-json/>, read 2026-11-27). What goes
//! in, what is left out and why, and the GUID rule are in [`ledgerly_tally_bridge::file_export`].
//! Both files read back through [`Api::import_tally_xml_file`] into the same books (the S23
//! round-trip test); whether the other program accepts them is `pending`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ledgerly_core::Outcome;
use ledgerly_store::Event;
use ledgerly_tally_bridge::file_export::{LeftOut, export_books_as};
use ledgerly_tally_xml::writer::{try_write_masters, try_write_vouchers};

use crate::security::{Action, Facility};
use crate::{Api, ApiError};

/// File name of the masters document.
pub const MASTERS_FILE: &str = "masters.xml";
/// File name of the vouchers document.
pub const VOUCHERS_FILE: &str = "vouchers.xml";

/// What [`Api::export_tally_xml`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlExportSummary {
    /// The masters file.
    pub masters_path: PathBuf,
    /// The vouchers file.
    pub vouchers_path: PathBuf,
    /// Masters written (groups, voucher types, ledgers).
    pub masters: usize,
    /// Vouchers written.
    pub vouchers: usize,
    /// Everything not written, with why.
    pub left_out: Vec<LeftOut>,
}

/// Writes the two files whole or neither: both are written beside their places first and only then
/// put there, so a full disk does not leave new masters next to the vouchers of an earlier export.
fn write_both(files: [(&Path, &str); 2]) -> Result<(), ApiError> {
    let parts = files.map(|(path, _)| {
        let mut part = path.as_os_str().to_owned();
        part.push(".part");
        PathBuf::from(part)
    });
    let failed = |path: &Path, e: std::io::Error| {
        for part in &parts {
            // What is left of a failed export; the reason that matters is the one returned.
            drop(std::fs::remove_file(part));
        }
        ApiError::FileExport {
            path: path.to_owned(),
            reason: e.to_string(),
        }
    };
    for ((path, text), part) in files.iter().zip(&parts) {
        // A folder in the file's place would refuse it only after the other was put in its own.
        if path.is_dir() {
            let taken = std::io::Error::other("a folder has this name");
            return Err(failed(path, taken));
        }
        let body = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>{text}");
        std::fs::write(part, body).map_err(|e| failed(path, e))?;
    }
    for ((path, _), part) in files.iter().zip(&parts) {
        std::fs::rename(part, path).map_err(|e| failed(path, e))?;
    }
    Ok(())
}

/// The families of settings that hold records of the business, by the start of their key, and what
/// the user calls them. Choices about this program (backup, printing, assistant, security) are not
/// records of the books, and are not listed.
const RECORDS: [(&str, &str); 14] = [
    ("tds.", "TDS details of the company and its ledgers"),
    ("tcs.", "TCS details of the company and its ledgers"),
    ("payroll.", "payroll masters, salaries and attendance"),
    ("budget.", "budgets"),
    ("interest.", "interest settings of ledgers"),
    ("scenario.", "scenarios"),
    ("schedule3.", "Schedule III heads"),
    ("cost_class.", "cost centre classes"),
    (
        "credit_limit.post_dated.",
        "whether post-dated receipts count against a credit limit",
    ),
    ("msme.", "MSME details of suppliers"),
    ("cheque.", "cheque ranges"),
    ("bank.", "bank rules"),
    ("gst.", "GST filing choices and Rule 42 workings"),
    ("gstr", "what was filed in GSTR-1 and GSTR-9"),
];

/// What the setting `key` with `value` records, when it is a record of the business and not empty.
fn setting_record(key: &str, value: &str) -> Option<&'static str> {
    if matches!(value, "" | "[]" | "{}") {
        return None;
    }
    RECORDS
        .iter()
        .find(|(start, _)| key.starts_with(start))
        .map(|(_, what)| *what)
}

/// What `event` records that is in no master, voucher or setting, in the user's words.
fn record_of(event: &Event) -> Option<&'static str> {
    match event {
        Event::StatementImported(_)
        | Event::BankStatementStored { .. }
        | Event::MatchConfirmed(_)
        | Event::MatchRemoved(_) => Some("bank statements and what they were matched to"),
        Event::Gstr2bImported { .. } | Event::ImsActionRecorded { .. } => {
            Some("GSTR-2B files and the actions on them")
        }
        Event::EDocRecorded(_) => Some("e-invoice and e-way bill records"),
        Event::Gstr3bFiled { .. } => Some("what was filed in GSTR-3B"),
        Event::SettingChanged { .. }
        | Event::MasterCreated(_)
        | Event::MasterAltered { .. }
        | Event::MasterDeleted(_)
        | Event::VoucherPosted(_)
        | Event::VoucherAltered { .. }
        | Event::VoucherCancelled { .. }
        | Event::VoucherDeleted { .. }
        | Event::PeriodLocked { .. }
        | Event::AiProposalRecorded(_)
        | Event::DuplicateDismissed { .. }
        | Event::AiActivityRecorded(_) => None,
    }
}

impl Api {
    /// The records of the company that are in no master or voucher and that the import form has no
    /// place for (round s110).
    fn records_left_out(&self) -> Result<Vec<LeftOut>, ApiError> {
        let mut found: BTreeSet<&'static str> = BTreeSet::new();
        let journal = self.journal()?;
        // The last value of a setting is the one in force.
        let mut settings: BTreeMap<&str, &str> = BTreeMap::new();
        for record in journal.iter() {
            if let Event::SettingChanged { key, after, .. } = &record.event {
                settings.insert(key, after);
            }
            found.extend(record_of(&record.event));
        }
        found.extend(settings.iter().filter_map(|(k, v)| setting_record(k, v)));
        Ok(found
            .into_iter()
            .map(|what| LeftOut {
                object: what.to_owned(),
                reason: "not exported: the import form holds masters and vouchers only".to_owned(),
            })
            .collect())
    }

    /// Writes the company's masters and vouchers to `dir/masters.xml` and `dir/vouchers.xml` in
    /// the import form, both files whole or neither. Anything the form cannot carry yet is in
    /// [`XmlExportSummary::left_out`], never dropped silently.
    ///
    /// Under security control the user needs the right to print reports: the files hold every
    /// figure in the books.
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`] or [`ApiError::AccessDenied`] under security control;
    /// [`ApiError::FileExport`] when a value cannot be written as XML (the writer names it) or a
    /// file cannot be written; the errors of [`Api::books`].
    pub fn export_tally_xml(&self, dir: &Path) -> Result<Outcome<XmlExportSummary>, ApiError> {
        self.guard_facility(Facility::Reports, Action::Print)?;
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let export = export_books_as(&books, &self.voucher_identities()?);
        let masters_path = dir.join(MASTERS_FILE);
        let vouchers_path = dir.join(VOUCHERS_FILE);
        let masters = try_write_masters(&export.masters).map_err(|e| ApiError::FileExport {
            path: masters_path.clone(),
            reason: e.to_string(),
        })?;
        let vouchers = try_write_vouchers(&export.vouchers).map_err(|e| ApiError::FileExport {
            path: vouchers_path.clone(),
            reason: e.to_string(),
        })?;
        let mut left_out = export.left_out;
        left_out.extend(self.records_left_out()?);
        write_both([(&masters_path, &masters), (&vouchers_path, &vouchers)])?;
        Ok(Outcome::Value(XmlExportSummary {
            masters_path,
            vouchers_path,
            masters: export.masters.len(),
            vouchers: export.vouchers.len(),
            left_out,
        }))
    }
}
