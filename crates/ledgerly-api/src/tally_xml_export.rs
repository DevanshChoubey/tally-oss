//! Export of the open company to the other program's XML import form (S23, gap report blocker 6).
//!
//! [`Api::export_tally_xml`] writes two files into a folder, `masters.xml` and `vouchers.xml`,
//! because the import screen reads masters and transactions separately
//! (<https://help.tallysolutions.com/import-data-from-xml-or-json/>, read 2026-11-27). What goes
//! in, what is left out and why, and the GUID rule are in [`ledgerly_tally_bridge::file_export`].
//! Both files read back through [`Api::import_tally_xml_file`] into the same books (the S23
//! round-trip test); whether the other program accepts them is `pending`.

use std::path::{Path, PathBuf};

use ledgerly_core::Outcome;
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

fn write_atomically(path: &Path, text: &str) -> Result<(), ApiError> {
    let failed = |e: std::io::Error| ApiError::FileExport {
        path: path.to_owned(),
        reason: e.to_string(),
    };
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let body = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>{text}");
    std::fs::write(&part, body).map_err(failed)?;
    std::fs::rename(&part, path).map_err(failed)
}

impl Api {
    /// Writes the company's masters and vouchers to `dir/masters.xml` and `dir/vouchers.xml` in
    /// the import form, each file whole or not at all. Anything the form cannot carry yet is in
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
        write_atomically(&masters_path, &masters)?;
        write_atomically(&vouchers_path, &vouchers)?;
        Ok(Outcome::Value(XmlExportSummary {
            masters_path,
            vouchers_path,
            masters: export.masters.len(),
            vouchers: export.vouchers.len(),
            left_out: export.left_out,
        }))
    }
}
