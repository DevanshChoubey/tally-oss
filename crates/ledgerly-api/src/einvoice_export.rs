//! E-invoices exported for the IRP's bulk upload (round s48), from the e-Invoice report's list of
//! invoices pending generation, and IRNs exported for the IRP's bulk cancellation (round s50).
//!
//! The accounting product's offline export
//! (<https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read 2026-12-07):
//! Send for e-Invoicing lists the transactions "pending for generation and cancellation", the
//! user selects some, Offline Export shows how many are lined up for IRN generation and
//! cancellation, and the JSON files are saved to a chosen folder; the user uploads them on the IRP
//! (e-Invoice > Bulk Upload, and e-Invoice > Bulk IRN Cancel:
//! <https://help.tallysolutions.com/cancel-irn-e-invoice-offline-tallyhelp/>, read 2026-12-07).
//!
//! The layouts are the NIC's (files from einvoice1.gst.gov.in/Documents/, read 2026-12-07 as data):
//! - generation: `EINVOICE_SCHEMA.xlsx`, sheet "Sample JSON", is a JSON array of invoice objects,
//!   each the single export's object ([`Api::einvoice_json`]); the bulk tool manual
//!   (`UserManual_BulkE_invoiceGenerationtool.pdf` v1.01, p. 15) says the file holds "details of
//!   the multiple invoices";
//! - cancellation: `EINVOICE_CANCEL_SCHEMA.xlsx`, sheet "Schema" ("E-Invoice Bulk Cancel
//!   Schema"), an object with `Version` and `Canceldtls`, an array of `{Irn, CnlRsn, CnlRem}`;
//!   `CnlRem` is optional (sheet "E-Invoice Attributes", 0..1) and left out when empty; the reason
//!   codes are 1 Duplicate and 2 Data Entry Mistake only (sheet "Master Codes", and "Validations"
//!   4). `Version` is written as `"1.01"`, the Attributes sheet's sample data: the only value the
//!   NIC gives, not a rule it states. (That workbook's "Sample JSON" sheet shows the single
//!   request, without the wrapper.)
//!
//! Size: the product splits its files under 2 MB, the manual allows 2 MB an upload (pp. 15, 19), and
//! the IRP's page (<https://einvoice6.gst.gov.in/content/kb/bulk-generation-cancellation/>, read
//! 2026-12-07) says a file "should not exceed 1MB". A file here holds at most 1,000,000 bytes,
//! which meets every reading; an invoice over that alone is not written.
//!
//! File names are Ledgerly's own: `e-invoices-` or `irn-cancel-`, the export's time
//! (`YYYYMMDD-HHMMSS`, India time), and the file's number from 1. A file already in the folder is
//! never overwritten: then nothing of that export is written. Only an invoice the report lists as
//! pending generation or exported (a file lost, or refused by the IRP, is written again) is
//! exported for generation, and only one with an IRN the IRP still cancels
//! (24 hours, no active e-way bill: [`Api::irn_cancel_json`]) for cancellation; any other is left
//! out with the reason. Nothing is sent anywhere. Since round s111 an export for generation is
//! recorded on each voucher written (`einvoice_exported`), all in one commit or, when nothing
//! was saved, not at all, and then the files are taken away again (they stay, and the error names
//! them, when it is not known that nothing was saved); an export for cancellation records
//! nothing.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use ledgerly_core::{Date, Outcome, VoucherId};
use ledgerly_model::edoc::IrnCancelReason;

use crate::einvoice_exported::json_sha256;
use crate::einvoice_irn::IST;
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

/// The most bytes a file holds (module docs).
const FILE_LIMIT: usize = 1_000_000;

/// The bulk cancel file's `Version` (module docs).
const CANCEL_VERSION: &str = "1.01";

/// The file each of `bodies` goes into, from 0, when files are `overhead` bytes of wrapper plus the
/// bodies joined by `,` and hold at most `limit` bytes; `None` for a body too big alone.
fn pack(bodies: &[String], overhead: usize, limit: usize) -> Vec<Option<usize>> {
    let mut out = Vec::with_capacity(bodies.len());
    let mut file: usize = 0;
    let mut size: Option<usize> = None;
    for body in bodies {
        let alone = overhead.saturating_add(body.len());
        if alone > limit {
            out.push(None);
            continue;
        }
        size = match size {
            None => Some(alone),
            Some(now) if now.saturating_add(1).saturating_add(body.len()) <= limit => {
                Some(now.saturating_add(1).saturating_add(body.len()))
            }
            Some(_) => {
                file = file.saturating_add(1);
                Some(alone)
            }
        };
        out.push(Some(file));
    }
    out
}

/// One row on its way into a file: its voucher, number and body, or why it is left out.
struct Pending {
    voucher: VoucherId,
    number: String,
    body: Result<String, String>,
}

impl Api {
    /// Writes the e-invoice JSON of each voucher of `ids` the e-invoice report of `from` to `to`
    /// lists as pending generation or exported into the bulk files of an export to `folder`, in
    /// the order given, and records the export on each voucher written (module docs). A user who
    /// may not record it is refused before a file is written.
    ///
    /// `Unsupported` when `folder` is not an existing folder, or as [`Api::einvoice_report`].
    ///
    /// # Errors
    /// [`ApiError::FileExport`] when a file cannot be written for another reason than one already
    /// being there, plus the errors of [`Api::einvoice_report`] and [`Api::einvoice_json`], and
    /// those of the commit; nothing is written or recorded then, except with
    /// [`ApiError::ExportNotConfirmed`], which names the files kept.
    pub fn export_einvoices(
        &mut self,
        from: Date,
        to: Date,
        ids: &[VoucherId],
        folder: &Path,
    ) -> Result<Outcome<Vec<EInvoiceExportRow>>, ApiError> {
        self.guard_see(crate::security::Facility::GstReturns)?;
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
        let mut rows = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(row) = report.rows.iter().find(|r| r.voucher == id) else {
                rows.push(Pending {
                    voucher: id,
                    number: self.voucher_number_or_id(id)?,
                    body: Err("it is not an e-invoice of the period's report".to_owned()),
                });
                continue;
            };
            let not_pending = match row.section {
                EInvoiceSection::Pending | EInvoiceSection::Exported => None,
                EInvoiceSection::MissingInformation => Some(row.detail.clone()),
                EInvoiceSection::Mismatch => Some(
                    "it already has an IRN, and was changed after it (cancel the IRN first)"
                        .to_owned(),
                ),
                EInvoiceSection::IrnGenerated => Some("it already has an IRN".to_owned()),
                EInvoiceSection::IrnCancelled => Some("its IRN was cancelled".to_owned()),
            };
            let body = match not_pending {
                Some(why) => Err(why),
                None => match self.einvoice_json(id)? {
                    Outcome::Unsupported(u) => Err(u.reason),
                    Outcome::Value(json) => Ok(json),
                },
            };
            rows.push(Pending {
                voucher: id,
                number: row.number.clone(),
                body,
            });
        }
        let hashes: BTreeMap<VoucherId, String> = rows
            .iter()
            .filter_map(|r| Some((r.voucher, json_sha256(r.body.as_ref().ok()?))))
            .collect();
        self.guard_export_record(&hashes)?;
        let stamp = self.export_stamp();
        let done = write_files(
            folder,
            &format!("e-invoices-{stamp}"),
            ("[", "]"),
            rows,
            FILE_LIMIT,
        )?;
        self.record_written(&done, &hashes)?;
        Ok(Outcome::Value(done))
    }

    /// Writes the IRP's bulk cancel request for each voucher of `ids` whose IRN the IRP still
    /// cancels, with `reason` and `remark`, into the cancel files of an export to `folder`, in the
    /// order given (module docs). Nothing is recorded: [`Api::record_irn_cancelled`] does that
    /// once the IRP has cancelled the IRN.
    ///
    /// `Unsupported` when `folder` is not an existing folder, when `reason` is not one of the bulk
    /// file's codes (1 Duplicate, 2 Data Entry Mistake), or as [`Api::einvoice_report`].
    ///
    /// # Errors
    /// [`ApiError::FileExport`] when a file cannot be written for another reason than one already
    /// being there, plus the errors of [`Api::einvoice_report`].
    pub fn export_irn_cancellations(
        &self,
        from: Date,
        to: Date,
        ids: &[VoucherId],
        reason: IrnCancelReason,
        remark: &str,
        folder: &Path,
    ) -> Result<Outcome<Vec<EInvoiceExportRow>>, ApiError> {
        self.guard_see(crate::security::Facility::GstReturns)?;
        match reason {
            IrnCancelReason::Duplicate | IrnCancelReason::DataEntryMistake => {}
            IrnCancelReason::OrderCancelled | IrnCancelReason::Others => {
                return Ok(Outcome::unsupported(
                    "IRN bulk cancellation",
                    format!(
                        "the IRP's bulk cancel file takes the reasons 1 Duplicate and 2 Data Entry \
                         Mistake only, not {} {}",
                        reason.code(),
                        reason.label()
                    ),
                ));
            }
        }
        if !folder.is_dir() {
            return Ok(Outcome::unsupported(
                "IRN bulk cancellation",
                format!("the folder {} does not exist", folder.display()),
            ));
        }
        let report = match self.einvoice_report(from, to)? {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut rows = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(row) = report.rows.iter().find(|r| r.voucher == id) else {
                rows.push(Pending {
                    voucher: id,
                    number: self.voucher_number_or_id(id)?,
                    body: Err("it is not an e-invoice of the period's report".to_owned()),
                });
                continue;
            };
            let body = match row.section {
                EInvoiceSection::Pending
                | EInvoiceSection::Exported
                | EInvoiceSection::MissingInformation => Err("it has no IRN to cancel".to_owned()),
                EInvoiceSection::IrnCancelled => Err("its IRN was cancelled".to_owned()),
                EInvoiceSection::IrnGenerated | EInvoiceSection::Mismatch => {
                    match self.cancel_check(id, remark)? {
                        Err(why) => Err(why),
                        Ok((irn, _)) => {
                            let mut one = serde_json::Map::new();
                            one.insert("Irn".to_owned(), irn.into());
                            one.insert("CnlRsn".to_owned(), reason.code().into());
                            if !remark.is_empty() {
                                one.insert("CnlRem".to_owned(), remark.into());
                            }
                            Ok(serde_json::Value::Object(one).to_string())
                        }
                    }
                }
            };
            rows.push(Pending {
                voucher: id,
                number: row.number.clone(),
                body,
            });
        }
        let stamp = self.export_stamp();
        let open = format!(r#"{{"Version":"{CANCEL_VERSION}","Canceldtls":["#);
        write_files(
            folder,
            &format!("irn-cancel-{stamp}"),
            (&open, "]}"),
            rows,
            FILE_LIMIT,
        )
        .map(Outcome::Value)
    }

    /// The export's time for file names, India time (module docs).
    fn export_stamp(&self) -> String {
        let t = self.clock_now().to_offset(IST);
        format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            t.year(),
            u8::from(t.month()),
            t.day(),
            t.hour(),
            t.minute(),
            t.second()
        )
    }

    /// The number of voucher `id`, or words that say it has none: never the id of the company file
    /// (engineering rule B3).
    fn voucher_number_or_id(&self, id: VoucherId) -> Result<String, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(_) => return Ok("a voucher".to_owned()),
        };
        Ok(books.vouchers.get(&id).map_or_else(
            || "a voucher no longer in the books".to_owned(),
            |v| match v.number.as_deref() {
                Some(n) => n.to_owned(),
                None => format!("a voucher dated {} with no number", v.date),
            },
        ))
    }
}

/// Writes the bodies of `rows` into files `<stem>-<n>.json` in `folder`, each `wrap.0`, the
/// bodies joined by `,`, then `wrap.1`, of at most `limit` bytes; every file or none (module docs).
fn write_files(
    folder: &Path,
    stem: &str,
    wrap: (&str, &str),
    rows: Vec<Pending>,
    limit: usize,
) -> Result<Vec<EInvoiceExportRow>, ApiError> {
    let bodies: Vec<String> = rows
        .iter()
        .filter_map(|r| r.body.as_ref().ok().cloned())
        .collect();
    let places = pack(&bodies, wrap.0.len().saturating_add(wrap.1.len()), limit);
    let count = places
        .iter()
        .flatten()
        .max()
        .map_or(0, |n| n.saturating_add(1));
    let mut files: Vec<Vec<&str>> = vec![Vec::new(); count];
    for (body, place) in bodies.iter().zip(&places) {
        if let Some(file) = place.and_then(|n| files.get_mut(n)) {
            file.push(body);
        }
    }
    let paths: Vec<PathBuf> = (1..=count)
        .map(|n| folder.join(format!("{stem}-{n}.json")))
        .collect();
    let contents: Vec<String> = files
        .iter()
        .map(|f| format!("{}{}{}", wrap.0, f.join(","), wrap.1))
        .collect();
    let kept = write_new_all(&paths, &contents)?;
    let mut places = places.into_iter();
    Ok(rows
        .into_iter()
        .map(|r| {
            let result = match r.body {
                Err(why) => EInvoiceExportResult::NotWritten(why),
                Ok(_) => match (places.next().flatten(), &kept) {
                    (None, _) => EInvoiceExportResult::NotWritten(format!(
                        "its JSON is larger than the {limit} bytes the IRP takes in one file"
                    )),
                    (Some(_), Some(why)) => EInvoiceExportResult::NotWritten(why.clone()),
                    (Some(n), None) => paths.get(n).map_or_else(
                        || EInvoiceExportResult::NotWritten("no file".to_owned()),
                        |p| EInvoiceExportResult::Written(p.clone()),
                    ),
                },
            };
            EInvoiceExportRow {
                voucher: r.voucher,
                number: r.number,
                result,
            }
        })
        .collect())
}

/// Writes each of `contents` to its path of `paths`, none of which may exist yet. When one does,
/// those already written are removed and the reason is returned; `None` when all were written.
fn write_new_all(paths: &[PathBuf], contents: &[String]) -> Result<Option<String>, ApiError> {
    let mut done: Vec<&PathBuf> = Vec::with_capacity(paths.len());
    let undo = |done: &[&PathBuf]| {
        for path in done {
            // Best effort: no part of an export is left for the upload.
            let _removed = std::fs::remove_file(path);
        }
    };
    for (path, json) in paths.iter().zip(contents) {
        let failed = |e: std::io::Error| ApiError::FileExport {
            path: path.clone(),
            reason: e.to_string(),
        };
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                undo(&done);
                return Ok(Some(format!(
                    "a file named {} is already in the folder; it is kept, and nothing was written",
                    path.file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                )));
            }
            Err(e) => {
                undo(&done);
                return Err(failed(e));
            }
        };
        if let Err(e) = file
            .write_all(json.as_bytes())
            .and_then(|()| file.sync_all())
        {
            drop(file);
            done.push(path);
            undo(&done);
            return Err(failed(e));
        }
        done.push(path);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        reason = "test code: rule B2 lets tests index and unwrap"
    )]

    use super::{EInvoiceExportResult, Pending, pack, write_files};
    use ledgerly_core::VoucherId;

    // provenance: derived: wrapper 2 bytes ("[" and "]"), limit 10. "aaa" alone is 5 bytes;
    // with "bbb" 5 + 1 + 3 = 9 <= 10, still the first file; with "cc" 9 + 1 + 2 = 12 > 10, so
    // the second file; "dddddddddd" alone is 12 > 10, too big; "e" joins the second file
    // (2 + 2 + 1 + 1 = 6).
    #[test]
    fn bodies_are_packed_in_order_under_the_limit() {
        let bodies: Vec<String> = ["aaa", "bbb", "cc", "dddddddddd", "e"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(
            pack(&bodies, 2, 10),
            vec![Some(0), Some(0), Some(1), None, Some(1)]
        );
    }

    // provenance: derived: a body that exactly fills the limit (2 + 8 = 10) fits alone.
    #[test]
    fn a_body_exactly_at_the_limit_fits() {
        assert_eq!(pack(&["12345678".to_owned()], 2, 10), vec![Some(0)]);
    }

    // provenance: derived: wrapper "[" + "]" (2 bytes), limit 12. "AAAA" (4) and "BBBB" (4) make
    // 2 + 4 + 1 + 4 = 11, the first file; "CCCC" would make 16, so it starts the second file;
    // "DDDDDDDDDDDD" (12) alone is 14 > 12, not written; the row with no body keeps its reason.
    #[test]
    fn rows_go_into_the_files_they_were_packed_into() {
        let dir = tempfile::tempdir().unwrap();
        let row = |n: u64, body: Result<&str, &str>| Pending {
            voucher: VoucherId(n),
            number: format!("N{n}"),
            body: body.map(str::to_owned).map_err(str::to_owned),
        };
        let rows = vec![
            row(1, Ok("AAAA")),
            row(2, Err("not pending")),
            row(3, Ok("BBBB")),
            row(4, Ok("CCCC")),
            row(5, Ok("DDDDDDDDDDDD")),
        ];
        let got = write_files(dir.path(), "t", ("[", "]"), rows, 12).unwrap();
        let first = dir.path().join("t-1.json");
        let second = dir.path().join("t-2.json");
        assert_eq!(got[0].result, EInvoiceExportResult::Written(first.clone()));
        assert_eq!(
            got[1].result,
            EInvoiceExportResult::NotWritten("not pending".to_owned())
        );
        assert_eq!(got[2].result, EInvoiceExportResult::Written(first.clone()));
        assert_eq!(got[3].result, EInvoiceExportResult::Written(second.clone()));
        assert!(
            matches!(&got[4].result, EInvoiceExportResult::NotWritten(why) if why.contains("12 bytes")),
            "{:?}",
            got[4].result
        );
        assert_eq!(std::fs::read_to_string(first).unwrap(), "[AAAA,BBBB]");
        assert_eq!(std::fs::read_to_string(second).unwrap(), "[CCCC]");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
