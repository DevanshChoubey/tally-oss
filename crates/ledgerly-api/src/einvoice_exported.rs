//! What was exported for IRN generation, recorded on the voucher (round s111).
//!
//! The accounting product's e-Invoice report has a section Exported
//! (<https://help.tallysolutions.com/how-to-view-e-invoice-report-and-get-irn-information-tallyhelp/>,
//! read 2026-12-25), and its offline page takes the user, once the files are exported and
//! uploaded, to "the For IRN generation section under Exported" to type the IRN in
//! (<https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read 2026-12-25). So
//! an exported invoice waits under Exported for its IRN, and leaves it for IRN Generated when the
//! IRN is recorded.
//!
//! Neither page says what becomes of an exported voucher that is altered before its IRN. The
//! nearest rule they give is for the vouchers the IRP refused and the ones with missing details:
//! once changed, they are "Pending > For IRN Generation" again. Ledgerly's own choice follows it:
//! the record keeps a hash of the e-invoice JSON as exported, and an invoice whose JSON reads
//! differently now is Pending again, with the export named in its row, because no file states the
//! invoice as it is. Altered back, it is Exported again. The JSON decides, not the alteration: a
//! change the e-invoice does not show (a narration) leaves the invoice under Exported, and a
//! change to the buyer's address, which the voucher does not hold, returns it to Pending.
//!
//! The record is an [`EDocEvent::IrnExported`]. It says a file was written, not that it was
//! uploaded: Ledgerly sends nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::edoc::EDocEvent;
use ledgerly_store::shared::Head;
use ledgerly_store::{Event, StoreError};
use serde_json::Value;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

use crate::einvoice_export::{EInvoiceExportResult, EInvoiceExportRow};
use crate::einvoice_irn::{EDocStatus, IST};
use crate::einvoice_report::EInvoiceSection;
use crate::error::ApiError;
use crate::facade::Api;

/// The last export of a voucher's e-invoice for IRN generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EInvoiceExported {
    /// SHA-256 (lower-case hex) of the e-invoice JSON as exported.
    pub json_sha256: String,
    /// The file's name.
    pub file: String,
    /// When it was written.
    pub at: OffsetDateTime,
}

/// The lower-case hex SHA-256 of `json`.
pub(crate) fn json_sha256(json: &str) -> String {
    use std::fmt::Write as _;
    Sha256::digest(json.as_bytes())
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            // Writing to a String does not fail.
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// `07-10-2026 10:15`: `at` in Indian time.
fn ist_minute(at: OffsetDateTime) -> String {
    let t = at.to_offset(IST);
    format!(
        "{:02}-{:02}-{:04} {:02}:{:02}",
        t.day(),
        u8::from(t.month()),
        t.year(),
        t.hour(),
        t.minute()
    )
}

/// The section and detail of a voucher that maps to the e-invoice `json` and has no IRN: Exported
/// while its last export wrote that very JSON, else Pending (module docs).
pub(crate) fn waiting_section(status: &EDocStatus, json: &str) -> (EInvoiceSection, String) {
    let Some(last) = &status.exported else {
        return (EInvoiceSection::Pending, String::new());
    };
    let (at, file) = (ist_minute(last.at), &last.file);
    if last.json_sha256 == json_sha256(json) {
        (
            EInvoiceSection::Exported,
            format!("exported {at} to {file}"),
        )
    } else {
        (
            EInvoiceSection::Pending,
            format!("changed since it was exported {at} to {file}; export it again"),
        )
    }
}

/// `json` without the e-way bill's Part B, or `None` when it is not a JSON object.
fn without_part_b(json: &str) -> Option<Value> {
    let mut value: Value = serde_json::from_str(json).ok()?;
    value.as_object_mut()?.remove("EwbDtls");
    Some(value)
}

/// The name of `path`'s file.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

impl Api {
    /// The record that voucher `id`'s e-invoice, hashed `json_sha256`, was written to `file` now.
    fn exported_event(&self, id: VoucherId, json_sha256: &str, file: String) -> Event {
        Event::EDocRecorded(EDocEvent::IrnExported {
            voucher: id,
            json_sha256: json_sha256.to_owned(),
            file,
            exported_at: self.clock_now().to_offset(IST),
        })
    }

    /// Refuses unless the signed-in user may record the export of the vouchers of `hashes`, so
    /// that a refusal comes before a file is written.
    pub(crate) fn guard_export_record(
        &self,
        hashes: &BTreeMap<VoucherId, String>,
    ) -> Result<(), ApiError> {
        let events: Vec<Event> = hashes
            .iter()
            .map(|(id, hash)| self.exported_event(*id, hash, String::new()))
            .collect();
        if events.is_empty() {
            return Ok(());
        }
        self.guard_change(&events, self.actor())
    }

    /// Whether the change that failed with `e` was certainly not saved: it was refused before the
    /// save, or the log of the company file kept here still ends where it did (`before`). A company
    /// kept by another computer may have saved it and the answer been lost.
    fn surely_not_saved(&self, e: &ApiError, before: Option<Head>) -> bool {
        if matches!(
            e,
            ApiError::AccessDenied(_)
                | ApiError::SignInRequired
                | ApiError::Store(StoreError::Moved)
        ) {
            return true;
        }
        self.upstream.is_none() && before.is_some() && self.store().head().ok() == before
    }

    /// Records the export of each row of `done` that was written, in one commit. When the commit
    /// fails and nothing was saved, the files are removed. When it was saved and could not be read
    /// back, or that is not known, they stay and the error names them: a record without its file
    /// would list as exported what nobody can upload.
    ///
    /// # Errors
    /// The error of the commit, with the files gone; [`ApiError::ExportNotConfirmed`] with the
    /// files kept.
    pub(crate) fn record_written(
        &mut self,
        done: &[EInvoiceExportRow],
        hashes: &BTreeMap<VoucherId, String>,
    ) -> Result<(), ApiError> {
        let mut events = Vec::new();
        let mut files = BTreeSet::new();
        let mut seen = BTreeSet::new();
        for row in done {
            let EInvoiceExportResult::Written(path) = &row.result else {
                continue;
            };
            files.insert(path);
            if let Some(hash) = hashes.get(&row.voucher)
                && seen.insert(row.voucher)
            {
                events.push(self.exported_event(row.voucher, hash, file_name(path)));
            }
        }
        let actor = self.actor().clone();
        let before = self.store().head().ok();
        if let Err(e) = self.commit_as(&events, &actor) {
            if !self.surely_not_saved(&e, before) {
                return Err(ApiError::ExportNotConfirmed {
                    files: files.into_iter().cloned().collect(),
                    reason: e.to_string(),
                });
            }
            for path in files {
                // Best effort: an unrecorded export is not left for the upload.
                let _removed = std::fs::remove_file(path);
            }
            return Err(e);
        }
        Ok(())
    }

    /// Records that `json`, the e-invoice of voucher `id` as [`Api::einvoice_json`] or
    /// [`Api::einvoice_json_with_ewb`] gave it, was written to the file at `path` for IRN
    /// generation. Call it once the file is written. `false` when the voucher already has an IRN:
    /// then it waits for none, and nothing is recorded.
    ///
    /// `Unsupported`, with nothing recorded, when the voucher no longer maps to an e-invoice or now
    /// gives another e-invoice than `json`.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`], [`ApiError::Store`] and the e-invoice mapper's errors.
    pub fn record_einvoice_exported(
        &mut self,
        id: VoucherId,
        json: &str,
        path: &Path,
    ) -> Result<Outcome<bool>, ApiError> {
        const WHAT: &str = "recording the e-invoice export";
        if self.edoc_current(id)?.irn.is_some() {
            return Ok(Outcome::Value(false));
        }
        let now = match self.einvoice_document(id)? {
            Outcome::Value((_, now)) => now,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let written = without_part_b(json);
        if written.is_none() || written != without_part_b(&now) {
            return Ok(Outcome::unsupported(
                WHAT,
                "the voucher was changed after the file was made; export it again",
            ));
        }
        let event = self.exported_event(id, &json_sha256(&now), file_name(path));
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(true))
    }
}
