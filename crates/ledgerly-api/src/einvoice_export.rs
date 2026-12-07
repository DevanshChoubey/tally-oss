//! E-invoices exported for the IRP's bulk upload (round s48), from the e-Invoice report's list of
//! invoices pending generation.
//!
//! The accounting product's offline export
//! (<https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read 2026-12-07):
//! Send for e-Invoicing lists the transactions "pending for generation", the user selects some,
//! Offline Export shows how many are queued, and the JSON files are saved to a chosen folder; the
//! user uploads them on the IRP. The IRP's bulk generation page
//! (<https://einvoice6.gst.gov.in/content/kb/bulk-generation-cancellation/>, read 2026-12-07) takes
//! "valid JSON" files of at most 1 MB. Neither page gives the layout of a file holding several
//! invoices, so each invoice is written to its own file with the JSON of [`Api::einvoice_json`]
//! (one invoice is far under 1 MB). The file name is Ledgerly's own: the voucher number with every
//! character but letters, digits and `-` made `_`, then `.json`.
//!
//! Only an invoice the report lists as pending generation is written; any other is left out with
//! the reason, and the rest are still written. A file already in the folder is never overwritten.
//! Nothing is sent anywhere, and the export is not recorded in the books.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use ledgerly_core::{Date, Outcome, VoucherId};

use crate::einvoice_report::EInvoiceSection;
use crate::error::ApiError;
use crate::facade::Api;

/// What became of one invoice of an export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EInvoiceExportResult {
    /// Its JSON was written to this file.
    Written(PathBuf),
    /// It was not written, for this reason.
    NotWritten(String),
}

/// One invoice of an export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EInvoiceExportRow {
    /// The voucher.
    pub voucher: VoucherId,
    /// Its number.
    pub number: String,
    /// What became of it.
    pub result: EInvoiceExportResult,
}

/// The file name of voucher number `number` (module docs).
fn file_name(number: &str) -> String {
    let stem: String = number
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{stem}.json")
}

impl Api {
    /// Writes the e-invoice JSON of each voucher of `ids` the e-invoice report of `from` to `to`
    /// lists as pending generation to its own file in `folder`, in the order given (module docs).
    ///
    /// `Unsupported` when `folder` is not an existing folder, or as [`Api::einvoice_report`].
    ///
    /// # Errors
    /// [`ApiError::FileExport`] when a file cannot be written for another reason than one already
    /// being there, plus the errors of [`Api::einvoice_report`] and [`Api::einvoice_json`].
    pub fn export_einvoices(
        &self,
        from: Date,
        to: Date,
        ids: &[VoucherId],
        folder: &Path,
    ) -> Result<Outcome<Vec<EInvoiceExportRow>>, ApiError> {
        if !folder.is_dir() {
            return Ok(Outcome::unsupported(
                "e-invoice export",
                format!("the folder {} does not exist", folder.display()),
            ));
        }
        let report = match self.einvoice_report(from, to)? {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut out = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(row) = report.rows.iter().find(|r| r.voucher == id) else {
                let number = self.voucher_number_or_id(id)?;
                out.push(EInvoiceExportRow {
                    voucher: id,
                    number,
                    result: EInvoiceExportResult::NotWritten(
                        "it is not an e-invoice of the period's report".to_owned(),
                    ),
                });
                continue;
            };
            let not_pending = match row.section {
                EInvoiceSection::Pending => None,
                EInvoiceSection::MissingInformation => Some(row.detail.clone()),
                EInvoiceSection::Mismatch => Some(
                    "it already has an IRN, and was changed after it (cancel the IRN first)"
                        .to_owned(),
                ),
                EInvoiceSection::IrnGenerated => Some("it already has an IRN".to_owned()),
                EInvoiceSection::IrnCancelled => Some("its IRN was cancelled".to_owned()),
            };
            let result = match not_pending {
                Some(why) => EInvoiceExportResult::NotWritten(why),
                None => match self.einvoice_json(id)? {
                    Outcome::Unsupported(u) => EInvoiceExportResult::NotWritten(u.reason),
                    Outcome::Value(json) => write_new(&folder.join(file_name(&row.number)), &json)?,
                },
            };
            out.push(EInvoiceExportRow {
                voucher: id,
                number: row.number.clone(),
                result,
            });
        }
        Ok(Outcome::Value(out))
    }

    /// The number of voucher `id`, or its id in words when it has none.
    fn voucher_number_or_id(&self, id: VoucherId) -> Result<String, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(_) => return Ok(format!("voucher {}", id.0)),
        };
        Ok(books
            .vouchers
            .get(&id)
            .and_then(|v| v.number.clone())
            .unwrap_or_else(|| format!("voucher {}", id.0)))
    }
}

/// Writes `json` to `path`, which must not exist yet.
fn write_new(path: &Path, json: &str) -> Result<EInvoiceExportResult, ApiError> {
    let failed = |e: std::io::Error| ApiError::FileExport {
        path: path.to_owned(),
        reason: e.to_string(),
    };
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Ok(EInvoiceExportResult::NotWritten(format!(
                "a file named {} is already in the folder; it is kept",
                path.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            )));
        }
        Err(e) => return Err(failed(e)),
    };
    if let Err(e) = file
        .write_all(json.as_bytes())
        .and_then(|()| file.sync_all())
    {
        // No half-written file is left for the upload (best effort: the error says what failed).
        drop(file);
        let _removed = std::fs::remove_file(path);
        return Err(failed(e));
    }
    Ok(EInvoiceExportResult::Written(path.to_owned()))
}
