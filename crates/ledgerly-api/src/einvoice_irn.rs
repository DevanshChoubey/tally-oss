//! What the IRP answered for a voucher's e-invoice, recorded in the company file (round s23).
//!
//! Ledgerly works offline: the user uploads the JSON Ledgerly writes and brings back the IRP's
//! answer, which is recorded as one audited [`EDocEvent`]:
//!
//! * the Generate IRN response (its decrypted `Data` object: `AckNo`, `AckDt`, `Irn`,
//!   `SignedQRCode`, `Status`, `EwbNo`, `EwbDt`, `EwbValidTill`), NIC sandbox
//!   <https://einv-apisandbox.nic.in/version1.03/generate-irn.html>, read 2026-11-27;
//! * a bulk-generation result file (CSV columns "Document Type", "Document No.", "Document
//!   Date", "Ack No.", "Ack Date", "IRN", "Status", "Signed QR Code"),
//!   <https://einvoice6.gst.gov.in/content/kb/bulk-generation-cancellation/>, read 2026-11-27;
//! * the IRN, Ack No. and Ack Date typed in, as the accounting product's "Manually Update IRN
//!   Info" takes them (<https://help.tallysolutions.com/e-invoice-faq/>, read 2026-11-27).
//!
//! The signed QR code's payload is decoded and checked against the voucher (`SellerGstin`,
//! `BuyerGstin`, `DocNo`, `DocTyp`, `DocDt`, `TotInvVal`, `ItemCnt`, `Irn`); its signature is
//! not verified (that needs the IRP's public key, which is not bundled). `MainHsnCode` is not
//! checked: the schema page does not define which item is the main one.
//!
//! An invoice gets one IRN. The IRP does not give a cancelled document number a second IRN, so a
//! second record is refused either way. Cancelling is recorded only within 24 hours of `AckDt`
//! and not while an e-way bill of the invoice is active (NIC Cancel IRN,
//! <https://einv-apisandbox.nic.in/version1.03/cancel-irn.html>, read 2026-11-27); after 24 hours
//! the documented route is a credit note.
//!
//! A change to the voucher after its IRN is not blocked: the accounting product moves it to
//! "Voucher Information Mismatch with QR Code" (e-invoice FAQ above). [`EDocStatus::qr_mismatch`]
//! names each QR field whose value the voucher no longer has. The one change that is refused is of
//! the document's kind (a debit note no longer raised on a customer): the voucher would then be no
//! e-invoice document at all, and its live IRN would leave the report and the card.
//!
//! Times without a zone (`AckDt` and the others) are Indian Standard Time, +05:30.

use std::collections::BTreeSet;
use std::str::FromStr;

use ledgerly_core::{Decimal, Gstin, Outcome, Unsupported, VoucherId};
use ledgerly_gst_formats::einvoice::EInvoice;
use ledgerly_model::edoc::{
    EDocEvent, EwbFromIrp, IrnCancelReason, IrnDocument, IrnRecord, IrnSource,
};
use ledgerly_model::{BaseVoucherKind, Books, VoucherStatus};
use ledgerly_store::Event;
use serde_json::Value;
use time::{Date, Duration, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

use crate::command::Command;
use crate::einvoice_exported::EInvoiceExported;
use crate::einvoice_report::doc_type_word;
use crate::error::ApiError;
use crate::facade::Api;

/// Why an IRP response or bulk result could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IrpParseError {
    /// The text is not JSON.
    #[error("the IRP response is not JSON: {0}")]
    NotJson(String),
    /// A field the response must carry is missing or empty.
    #[error("the IRP response has no {0}")]
    Missing(&'static str),
    /// A field has a value of the wrong shape.
    #[error("{field} is {value:?}; expected {expected}")]
    BadField {
        /// The field name.
        field: &'static str,
        /// The value found.
        value: String,
        /// What the source documents.
        expected: &'static str,
    },
    /// The IRP says the IRN is cancelled.
    #[error("the IRP says IRN {0} is cancelled (Status CNL), so it is not recorded as active")]
    Cancelled(String),
    /// The CSV cannot be read.
    #[error("the bulk result file cannot be read: {0}")]
    Csv(String),
    /// A column the bulk result must carry is missing.
    #[error("the bulk result file has no {0:?} column")]
    MissingColumn(&'static str),
}

/// The IRP's answer for one document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrpAnswer {
    /// `Irn`.
    pub irn: String,
    /// `AckNo`.
    pub ack_no: u64,
    /// `AckDt`, in IST.
    pub ack_at: OffsetDateTime,
    /// `SignedQRCode`.
    pub signed_qr: Option<String>,
    /// The e-way bill generated with the IRN, when `EwbNo` is given.
    pub ewb: Option<EwbFromIrp>,
}

/// One row of a bulk result file and what became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkOutcome {
    /// The row number in the file, the header being row 1.
    pub row: usize,
    /// "Document No.".
    pub doc_no: String,
    /// The voucher the IRN was recorded for, or why it was not.
    pub result: Result<VoucherId, String>,
}

/// A voucher's e-invoice and e-way bill state, from its recorded events.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EDocStatus {
    /// The last export of the voucher's e-invoice for IRN generation, while no IRN was recorded
    /// after it (round s111).
    pub exported: Option<EInvoiceExported>,
    /// The IRN recorded for the voucher.
    pub irn: Option<IrnRecord>,
    /// When the IRN was cancelled, when it was.
    pub irn_cancelled_at: Option<OffsetDateTime>,
    /// Why the IRN was cancelled, when it was.
    pub irn_cancel_reason: Option<IrnCancelReason>,
    /// The voucher's e-way bill.
    pub ewb: Option<EwbStatus>,
    /// The distance the e-way bill was generated with, in kilometres; `None` when it was never
    /// given. An extension's remaining distance is checked against it.
    pub ewb_distance_km: Option<u32>,
    /// Each QR code field whose value the voucher no longer has, for an active IRN ("Voucher
    /// Information Mismatch with QR Code").
    pub qr_mismatch: Vec<String>,
}

/// A voucher's e-way bill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EwbStatus {
    /// The number: 12 digits, or 14 for a bill generated from 1 January 2027.
    pub ewb_no: u64,
    /// When it was generated.
    pub generated_at: OffsetDateTime,
    /// Valid until (after the last extension); `None` while only Part A is filled.
    pub valid_until: Option<OffsetDateTime>,
    /// How many times it was extended.
    pub extensions: u32,
    /// When it was cancelled, when it was.
    pub cancelled_at: Option<OffsetDateTime>,
}

impl EDocStatus {
    /// Whether the voucher has an IRN that is not cancelled.
    #[must_use]
    pub fn irn_active(&self) -> bool {
        self.irn.is_some() && self.irn_cancelled_at.is_none()
    }

    /// The e-way bill, when it is not cancelled.
    #[must_use]
    pub fn active_ewb(&self) -> Option<&EwbStatus> {
        self.ewb.as_ref().filter(|e| e.cancelled_at.is_none())
    }
}

/// Indian Standard Time.
pub(crate) const IST: UtcOffset = match UtcOffset::from_hms(5, 30, 0) {
    Ok(o) => o,
    Err(_) => UtcOffset::UTC,
};

/// Parses the IRP's Generate IRN response: its decrypted `Data` object, or a wrapper holding it
/// as `Data` (an object or a JSON string).
///
/// # Errors
/// [`IrpParseError`] when a field is missing or malformed, or the IRN is cancelled.
pub fn parse_irp_response(text: &str) -> Result<IrpAnswer, IrpParseError> {
    let mut v: Value =
        serde_json::from_str(text).map_err(|e| IrpParseError::NotJson(e.to_string()))?;
    if let Some(data) = v.get("Data").cloned() {
        v = match data {
            Value::String(s) => {
                serde_json::from_str(&s).map_err(|e| IrpParseError::NotJson(e.to_string()))?
            }
            other @ (Value::Object(_)
            | Value::Null
            | Value::Bool(_)
            | Value::Number(_)
            | Value::Array(_)) => other,
        };
    }
    let irn = text_of(&v, "Irn")?.ok_or(IrpParseError::Missing("Irn"))?;
    let ack_no = number_of(&v, "AckNo")?.ok_or(IrpParseError::Missing("AckNo"))?;
    let ack_text = text_of(&v, "AckDt")?.ok_or(IrpParseError::Missing("AckDt"))?;
    let ack_at = ist_time("AckDt", &ack_text)?;
    if let Some(status) = text_of(&v, "Status")? {
        status_ok(&status, &irn)?;
    }
    let signed_qr = text_of(&v, "SignedQRCode")?;
    let ewb = match number_of(&v, "EwbNo")? {
        None => None,
        Some(ewb_no) => {
            let dt = text_of(&v, "EwbDt")?.ok_or(IrpParseError::Missing("EwbDt"))?;
            let valid = text_of(&v, "EwbValidTill")?;
            Some(EwbFromIrp {
                ewb_no,
                generated_at: ist_time("EwbDt", &dt)?,
                valid_until: valid.map(|t| ist_time("EwbValidTill", &t)).transpose()?,
            })
        }
    };
    Ok(IrpAnswer {
        irn,
        ack_no,
        ack_at,
        signed_qr,
        ewb,
    })
}

fn status_ok(status: &str, irn: &str) -> Result<(), IrpParseError> {
    match status.trim() {
        "ACT" => Ok(()),
        "CNL" => Err(IrpParseError::Cancelled(irn.to_owned())),
        other => Err(IrpParseError::BadField {
            field: "Status",
            value: other.to_owned(),
            expected: "ACT or CNL",
        }),
    }
}

/// A string field; `None` when absent, null or empty.
fn text_of(v: &Value, field: &'static str) -> Result<Option<String>, IrpParseError> {
    match v.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim().to_owned())),
        Some(other @ (Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_))) => {
            Err(IrpParseError::BadField {
                field,
                value: other.to_string(),
                expected: "a string",
            })
        }
    }
}

/// A whole-number field, written as a JSON number or a string of digits.
fn number_of(v: &Value, field: &'static str) -> Result<Option<u64>, IrpParseError> {
    let bad = |value: String| IrpParseError::BadField {
        field,
        value,
        expected: "a whole number",
    };
    match v.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n.as_u64().map(Some).ok_or_else(|| bad(n.to_string())),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => s.trim().parse().map(Some).map_err(|_| bad(s.clone())),
        Some(other @ (Value::Bool(_) | Value::Array(_) | Value::Object(_))) => {
            Err(bad(other.to_string()))
        }
    }
}

/// A portal time, "yyyy-MM-dd HH:mm:ss" (the NIC page's format) or "dd/MM/yyyy HH:mm:ss", in
/// IST.
///
/// # Errors
/// [`IrpParseError::BadField`] when the text is not in either shape.
pub fn ist_time(field: &'static str, text: &str) -> Result<OffsetDateTime, IrpParseError> {
    let bad = || IrpParseError::BadField {
        field,
        value: text.to_owned(),
        expected: "yyyy-MM-dd HH:mm:ss or dd/MM/yyyy HH:mm:ss (IST)",
    };
    let (day, clock) = text.trim().split_once(' ').ok_or_else(bad)?;
    let date = if day.contains('-') {
        ymd(day, '-')
    } else {
        dmy(day, '/')
    }
    .ok_or_else(bad)?;
    let parts: Vec<&str> = clock.trim().split(':').collect();
    let [h, m, s] = parts.as_slice() else {
        return Err(bad());
    };
    let n = |t: &str| t.parse::<u8>().ok();
    let time = match (n(h), n(m), n(s)) {
        (Some(h), Some(m), Some(s)) => Time::from_hms(h, m, s).map_err(|_| bad())?,
        _ => return Err(bad()),
    };
    Ok(PrimitiveDateTime::new(date, time).assume_offset(IST))
}

fn ymd(text: &str, sep: char) -> Option<Date> {
    let p: Vec<&str> = text.split(sep).collect();
    let [y, m, d] = p.as_slice() else { return None };
    calendar(y, m, d)
}

/// A date written day first, "dd/MM/yyyy".
pub(crate) fn dmy(text: &str, sep: char) -> Option<Date> {
    let p: Vec<&str> = text.trim().split(sep).collect();
    let [d, m, y] = p.as_slice() else { return None };
    calendar(y, m, d)
}

fn calendar(y: &str, m: &str, d: &str) -> Option<Date> {
    if y.len() != 4 {
        return None;
    }
    let month = Month::try_from(m.parse::<u8>().ok()?).ok()?;
    Date::from_calendar_date(y.parse().ok()?, month, d.parse().ok()?).ok()
}

/// One parsed row of a bulk result file.
struct BulkRow {
    row: usize,
    doc_type: String,
    doc_no: String,
    /// The "Seller GSTIN" of the row, else the one in its signed QR code.
    seller: Option<String>,
    answer: Result<IrpAnswer, String>,
}

/// Parses a bulk-generation result file (CSV, columns found by their header names).
fn parse_bulk(text: &str) -> Result<Vec<BulkRow>, IrpParseError> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(text.as_bytes());
    let headers = reader
        .headers()
        .map_err(|e| IrpParseError::Csv(e.to_string()))?
        .clone();
    let col = |name: &'static str| {
        headers
            .iter()
            .position(|h| h.eq_ignore_ascii_case(name))
            .ok_or(IrpParseError::MissingColumn(name))
    };
    let (typ, no, ack_no, ack_dt, irn, status) = (
        col("Document Type")?,
        col("Document No.")?,
        col("Ack No.")?,
        col("Ack Date")?,
        col("IRN")?,
        col("Status")?,
    );
    let qr = col("Signed QR Code").ok();
    let seller = col("Seller GSTIN").ok();
    let mut rows = Vec::new();
    for (i, record) in reader.records().enumerate() {
        let record = record.map_err(|e| IrpParseError::Csv(e.to_string()))?;
        let cell = |c: usize| record.get(c).unwrap_or("").to_owned();
        let row = i.saturating_add(2);
        let answer = bulk_answer(
            &cell(irn),
            &cell(ack_no),
            &cell(ack_dt),
            &cell(status),
            qr.map(&cell),
        );
        rows.push(BulkRow {
            row,
            doc_type: cell(typ),
            doc_no: cell(no),
            seller: seller
                .map(&cell)
                .filter(|g| !g.is_empty())
                .or_else(|| answer.as_ref().ok().and_then(seller_of)),
            answer: answer.map_err(|e| e.to_string()),
        });
    }
    Ok(rows)
}

fn bulk_answer(
    irn: &str,
    ack_no: &str,
    ack_dt: &str,
    status: &str,
    qr: Option<String>,
) -> Result<IrpAnswer, IrpParseError> {
    if irn.is_empty() {
        return Err(IrpParseError::Missing("IRN"));
    }
    status_ok(status, irn)?;
    let ack_no = ack_no.parse().map_err(|_| IrpParseError::BadField {
        field: "Ack No.",
        value: ack_no.to_owned(),
        expected: "a whole number",
    })?;
    Ok(IrpAnswer {
        irn: irn.to_owned(),
        ack_no,
        ack_at: ist_time("Ack Date", ack_dt)?,
        signed_qr: qr.filter(|q| !q.is_empty()),
        ewb: None,
    })
}

/// Decodes base64url (RFC 4648 section 5), padding optional.
fn b64url_decode(text: &str) -> Option<Vec<u8>> {
    let mut bits: u32 = 0;
    let mut count = 0u32;
    let mut out = Vec::new();
    for c in text.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(v);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push(u8::try_from((bits >> count) & 0xFF).ok()?);
        }
    }
    Some(out)
}

/// The seller's GSTIN in the signed QR code of `answer`, when it has one that can be read.
fn seller_of(answer: &IrpAnswer) -> Option<String> {
    let data = qr_payload(answer.signed_qr.as_deref()?).ok()?;
    let gstin = data.get("SellerGstin")?.as_str()?.trim();
    (!gstin.is_empty()).then(|| gstin.to_owned())
}

/// The `data` object of a signed QR code JWT.
fn qr_payload(signed_qr: &str) -> Result<Value, String> {
    let bad = || "the signed QR code is not a JWT the IRP writes".to_owned();
    let mut parts = signed_qr.split('.');
    let (Some(_header), Some(payload), Some(_sig)) = (parts.next(), parts.next(), parts.next())
    else {
        return Err(bad());
    };
    let bytes = b64url_decode(payload).ok_or_else(bad)?;
    let outer: Value = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    match outer.get("data") {
        Some(Value::String(s)) => serde_json::from_str(s).map_err(|_| bad()),
        Some(obj @ Value::Object(_)) => Ok(obj.clone()),
        None | Some(Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_)) => {
            Err(bad())
        }
    }
}

/// The QR code fields of an e-invoice JSON, by the QR payload's names.
fn qr_fields_of_json(json: &str) -> Result<Vec<(&'static str, String)>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let s = |path: &[&str]| -> String {
        let mut cur = &v;
        for p in path {
            match cur.get(*p) {
                Some(next) => cur = next,
                None => return String::new(),
            }
        }
        match cur {
            Value::String(t) => t.clone(),
            Value::Null => String::new(),
            other @ (Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_)) => {
                decimal_text(other)
            }
        }
    };
    let items = v
        .get("ItemList")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    Ok(vec![
        ("SellerGstin", s(&["SellerDtls", "Gstin"])),
        ("BuyerGstin", s(&["BuyerDtls", "Gstin"])),
        ("DocNo", s(&["DocDtls", "No"])),
        ("DocTyp", s(&["DocDtls", "Typ"])),
        ("DocDt", s(&["DocDtls", "Dt"])),
        ("TotInvVal", s(&["ValDtls", "TotInvVal"])),
        ("ItemCnt", items.to_string()),
    ])
}

/// A JSON number as a normalised decimal, so 11800 and 11800.00 compare equal.
fn decimal_text(v: &Value) -> String {
    let raw = match v {
        Value::String(t) => t.clone(),
        other @ (Value::Null
        | Value::Bool(_)
        | Value::Number(_)
        | Value::Array(_)
        | Value::Object(_)) => other.to_string(),
    };
    Decimal::from_str(raw.trim()).map_or(raw, |d| d.normalize().to_string())
}

/// Each QR field of `json_now` that differs from `json_then`, named with both values.
fn qr_differences(json_then: &str, json_now: &str) -> Result<Vec<String>, String> {
    let then = qr_fields_of_json(json_then)?;
    let now = qr_fields_of_json(json_now)?;
    Ok(then
        .iter()
        .zip(now.iter())
        .filter(|((_, a), (_, b))| a != b)
        .map(|((name, a), (_, b))| format!("{name}: the QR code has {a}, the voucher now {b}"))
        .collect())
}

/// Checks a signed QR code against the document it is recorded for.
fn check_qr(signed_qr: &str, json: &str, irn: &str) -> Result<(), String> {
    let data = qr_payload(signed_qr)?;
    let mut wrong = Vec::new();
    for (name, ours) in qr_fields_of_json(json)? {
        let theirs = match data.get(name) {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(t)) if name == "TotInvVal" => {
                decimal_text(&Value::String(t.clone()))
            }
            Some(Value::String(t)) => t.clone(),
            Some(
                other @ (Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_)),
            ) => decimal_text(other),
        };
        if theirs != ours {
            wrong.push(format!(
                "{name} is {theirs:?} in the QR code, {ours:?} on the voucher"
            ));
        }
    }
    match data.get("Irn").and_then(Value::as_str) {
        Some(q) if q == irn => {}
        Some(q) => wrong.push(format!(
            "Irn is {q:?} in the QR code, {irn:?} in the answer"
        )),
        None => wrong.push("the QR code has no Irn".to_owned()),
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the signed QR code is not this invoice's: {}",
            wrong.join("; ")
        ))
    }
}

/// The state of `voucher` from `events`, in order.
fn fold(events: &[&EDocEvent]) -> EDocStatus {
    let mut s = EDocStatus::default();
    for e in events {
        match e {
            EDocEvent::IrnExported {
                json_sha256,
                file,
                exported_at,
                ..
            } => {
                s.exported = Some(EInvoiceExported {
                    json_sha256: json_sha256.clone(),
                    file: file.clone(),
                    at: *exported_at,
                });
            }
            EDocEvent::IrnRecorded { record, .. } => {
                // The answer is here: the export waits for nothing more.
                s.exported = None;
                if let Some(ewb) = &record.ewb {
                    s.ewb = Some(EwbStatus {
                        ewb_no: ewb.ewb_no,
                        generated_at: ewb.generated_at,
                        valid_until: ewb.valid_until,
                        extensions: 0,
                        cancelled_at: None,
                    });
                    s.ewb_distance_km = None;
                }
                s.irn = Some(record.clone());
                s.irn_cancelled_at = None;
                s.irn_cancel_reason = None;
            }
            EDocEvent::IrnCancelled {
                reason,
                cancelled_at,
                ..
            } => {
                s.irn_cancelled_at = Some(*cancelled_at);
                s.irn_cancel_reason = Some(*reason);
            }
            EDocEvent::EwbRecorded { record, .. } => {
                s.ewb = Some(EwbStatus {
                    ewb_no: record.ewb_no,
                    generated_at: record.generated_at,
                    valid_until: record.valid_until,
                    extensions: 0,
                    cancelled_at: None,
                });
                s.ewb_distance_km = record.distance_km;
            }
            EDocEvent::EwbExtended {
                valid_until,
                original_km,
                ..
            } => {
                s.ewb_distance_km = original_km.or(s.ewb_distance_km);
                if let Some(ewb) = s.ewb.as_mut() {
                    ewb.valid_until = Some(*valid_until);
                    ewb.extensions = ewb.extensions.saturating_add(1);
                }
            }
            EDocEvent::EwbCancelled { cancelled_at, .. } => {
                if let Some(ewb) = s.ewb.as_mut() {
                    ewb.cancelled_at = Some(*cancelled_at);
                }
            }
        }
    }
    s
}

/// The voucher of a bulk row: the one saved, not cancelled sales invoice (`INV`), credit note
/// (`CRN`) or debit note raised on a customer (`DBN`) with that number, and of the company's GSTIN
/// `own` when the row names it.
pub(crate) fn voucher_of_row(
    books: &Books,
    doc_type: &str,
    doc_no: &str,
    own: Option<&str>,
) -> Result<VoucherId, String> {
    let (kind, word) = match doc_type {
        "INV" => (BaseVoucherKind::Sales, "sales invoice"),
        "CRN" => (BaseVoucherKind::CreditNote, "credit note"),
        "DBN" => (BaseVoucherKind::DebitNote, "debit note"),
        other => {
            return Err(format!(
                "document type {other:?} is not one Ledgerly writes (INV, CRN or DBN)"
            ));
        }
    };
    let found: Vec<VoucherId> = books
        .vouchers
        .values()
        .filter(|v| {
            v.status != VoucherStatus::Cancelled
                && v.number.as_deref().map(str::trim) == Some(doc_no)
                && books.masters.voucher_types.get(&v.type_id).map(|t| t.base) == Some(kind)
                && (kind != BaseVoucherKind::DebitNote || v.rare.customer_debit_note)
        })
        .map(|v| v.id)
        .collect();
    match crate::registration::with_documents(books, found, own).as_slice() {
        [one] => Ok(*one),
        [] => Err(format!("no {word} {doc_no} in the books")),
        [_, _, ..] => Err(format!("more than one {word} is numbered {doc_no}")),
    }
}

impl Api {
    /// The saved, not cancelled sales invoice (`doc_type` `INV`), credit note (`CRN`) or debit
    /// note raised on a customer (`DBN`) numbered `number`; `Unsupported` when there is none or
    /// more than one.
    ///
    /// # Errors
    /// [`ApiError::Store`] and [`ApiError::Stale`].
    pub fn einvoice_voucher(
        &self,
        doc_type: &str,
        number: &str,
    ) -> Result<Outcome<VoucherId>, ApiError> {
        self.einvoice_voucher_of(doc_type, number, None)
    }

    /// As [`Api::einvoice_voucher`], of the company's GSTIN `own` when one is given: each GSTIN
    /// numbers its own documents.
    ///
    /// # Errors
    /// As [`Api::einvoice_voucher`].
    pub fn einvoice_voucher_of(
        &self,
        doc_type: &str,
        number: &str,
        own: Option<&Gstin>,
    ) -> Result<Outcome<VoucherId>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(
            match voucher_of_row(
                books,
                doc_type.trim(),
                number.trim(),
                own.map(Gstin::as_str),
            ) {
                Ok(id) => Outcome::Value(id),
                Err(why) => Outcome::unsupported("voucher", why),
            },
        )
    }
}

impl Api {
    /// The e-invoice and e-way bill state of voucher `id`, with the QR mismatch check.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`], [`ApiError::Store`] and the e-invoice mapper's errors.
    pub fn edoc_status(&self, id: VoucherId) -> Result<Outcome<EDocStatus>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let voucher = books
            .vouchers
            .get(&id)
            .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
        let cancelled_in_books = voucher.status == VoucherStatus::Cancelled;
        let mut s = self.edoc_current(id)?;
        if s.irn_active()
            && let Some(irn) = &s.irn
        {
            let then = irn.document.json.clone();
            if cancelled_in_books {
                s.qr_mismatch
                    .push("the voucher is cancelled in the books; its IRN is active".to_owned());
            } else {
                match self.einvoice_document(id)? {
                    Outcome::Unsupported(u) => s.qr_mismatch.push(format!(
                        "the voucher no longer maps to an e-invoice: {}",
                        u.reason
                    )),
                    Outcome::Value((_, now)) => match qr_differences(&then, &now) {
                        Ok(d) => s.qr_mismatch.extend(d),
                        Err(why) => s.qr_mismatch.push(why),
                    },
                }
            }
        }
        Ok(Outcome::Value(s))
    }

    /// The state of `id` from its recorded events only.
    pub(crate) fn edoc_events_of(&self, id: VoucherId) -> Result<EDocStatus, ApiError> {
        let records = self.journal()?;
        let events: Vec<&EDocEvent> = records
            .iter()
            .filter_map(|r| match &r.event {
                Event::EDocRecorded(e) if e.voucher() == id => Some(e),
                Event::EDocRecorded(_)
                | Event::MasterCreated(_)
                | Event::MasterAltered { .. }
                | Event::MasterDeleted(_)
                | Event::VoucherPosted(_)
                | Event::VoucherAltered { .. }
                | Event::VoucherCancelled { .. }
                | Event::VoucherDeleted { .. }
                | Event::SettingChanged { .. }
                | Event::PeriodLocked { .. }
                | Event::StatementImported(_)
                | Event::MatchConfirmed(_)
                | Event::MatchRemoved(_)
                | Event::AiProposalRecorded(_)
                | Event::BankStatementStored { .. }
                | Event::Gstr2bImported { .. }
                | Event::ImsActionRecorded { .. }
                | Event::Gstr3bFiled { .. }
                | Event::DuplicateDismissed { .. }
                | Event::AiActivityRecorded(_) => None,
            })
            .collect();
        Ok(fold(&events))
    }

    /// The refusal of an alteration that would leave a voucher with an active IRN another kind of
    /// document than the one the IRN was given for (see the module docs), or `None`. A voucher
    /// already altered so in an older version can still be altered, and altered back.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read.
    pub(crate) fn irn_kind_guard(
        &self,
        cmd: &Command,
        books: &Books,
    ) -> Result<Option<Unsupported>, ApiError> {
        let Command::AlterVoucher(after) = cmd else {
            return Ok(None);
        };
        let Some(before) = books.vouchers.get(&after.id) else {
            return Ok(None);
        };
        let kind = doc_type_word(books, after);
        if kind == doc_type_word(books, before) {
            return Ok(None);
        }
        let status = self.edoc_events_of(after.id)?;
        let Some(irn) = status.irn.as_ref().filter(|_| status.irn_active()) else {
            return Ok(None);
        };
        if kind == Some(irn.document.doc_type.as_str()) {
            return Ok(None);
        }
        Ok(Some(Unsupported {
            what: "altering a voucher with an active IRN".to_owned(),
            reason: format!(
                "{} is registered on the IRP as a {} document under IRN {}, so it has to stay \
                 one; cancel the IRN on the IRP and record that first",
                irn.document.doc_no, irn.document.doc_type, irn.irn
            ),
        }))
    }

    /// The IRN record `answer` would make for voucher `id`, or why it is refused.
    fn irn_record_for(
        &self,
        id: VoucherId,
        answer: &IrpAnswer,
        source: IrnSource,
    ) -> Result<Result<IrnRecord, String>, ApiError> {
        if answer.irn.len() != 64 || !answer.irn.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Ok(Err(format!(
                "the IRN {:?} is not the IRP's 64-character reference number",
                answer.irn
            )));
        }
        let status = self.edoc_current(id)?;
        if let Some(have) = &status.irn {
            let state = if status.irn_cancelled_at.is_some() {
                "a cancelled IRN (the IRP does not give the same document number a second IRN)"
            } else {
                "an IRN"
            };
            return Ok(Err(format!(
                "the voucher already has {state}: {}",
                have.irn
            )));
        }
        if let Some(books) = self.cached_books()?.value()
            && books
                .vouchers
                .get(&id)
                .is_some_and(|v| v.status == VoucherStatus::Cancelled)
        {
            return Ok(Err("the voucher is cancelled in the books".to_owned()));
        }
        let (e, json): (EInvoice, String) = match self.einvoice_document(id)? {
            Outcome::Value(d) => d,
            Outcome::Unsupported(u) => return Ok(Err(u.reason)),
        };
        if let Some(qr) = &answer.signed_qr
            && let Err(why) = check_qr(qr, &json, &answer.irn)
        {
            return Ok(Err(why));
        }
        if answer.ewb.is_some()
            && let Some(why) = self.no_ewb_reason(id)?
        {
            return Ok(Err(format!("the IRP's e-way bill: {why}")));
        }
        if let Some(ewb) = &answer.ewb
            && let Err(why) = crate::eway_bill::ewb_number_check(ewb.ewb_no, ewb.generated_at)
        {
            return Ok(Err(format!("the IRP's e-way bill: {why}")));
        }
        Ok(Ok(IrnRecord {
            irn: answer.irn.clone(),
            ack_no: answer.ack_no,
            ack_at: answer.ack_at,
            signed_qr: answer.signed_qr.clone(),
            source,
            document: IrnDocument {
                doc_type: e.doc_type.code().to_owned(),
                doc_no: e.doc_no.clone(),
                doc_date: e.doc_date,
                total: e.totals.total,
                json,
            },
            ewb: answer.ewb.clone(),
        }))
    }

    /// Records the IRP's answer for voucher `id` as an audited event.
    ///
    /// `Unsupported` when the voucher does not map to an e-invoice, already has an IRN, or the
    /// signed QR code names another document.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`], [`ApiError::Store`] and the e-invoice mapper's errors.
    pub fn record_irn(
        &mut self,
        id: VoucherId,
        answer: &IrpAnswer,
        source: IrnSource,
    ) -> Result<Outcome<()>, ApiError> {
        match self.irn_record_for(id, answer, source)? {
            Err(why) => Ok(Outcome::unsupported("recording the IRN", why)),
            Ok(record) => {
                let event = Event::EDocRecorded(EDocEvent::IrnRecorded {
                    voucher: id,
                    record,
                });
                let actor = self.actor().clone();
                self.commit_as(&[event], &actor)?;
                Ok(Outcome::Value(()))
            }
        }
    }

    /// Records an IRN typed in by the user (no signed QR code).
    ///
    /// # Errors
    /// As [`Api::record_irn`].
    pub fn record_irn_manual(
        &mut self,
        id: VoucherId,
        irn: &str,
        ack_no: u64,
        ack_at: OffsetDateTime,
    ) -> Result<Outcome<()>, ApiError> {
        let answer = IrpAnswer {
            irn: irn.trim().to_owned(),
            ack_no,
            ack_at,
            signed_qr: None,
            ewb: None,
        };
        self.record_irn(id, &answer, IrnSource::Manual)
    }

    /// Reads a bulk-generation result file and records the IRN of each row whose invoice is in
    /// the books, in one commit. Each row says what became of it.
    ///
    /// `Unsupported` when the file cannot be read or lacks a column.
    ///
    /// # Errors
    /// [`ApiError::Store`] and the e-invoice mapper's errors.
    pub fn import_irp_bulk(&mut self, text: &str) -> Result<Outcome<Vec<BulkOutcome>>, ApiError> {
        let rows = match parse_bulk(text) {
            Ok(r) => r,
            Err(e) => return Ok(Outcome::unsupported("IRP bulk result", e.to_string())),
        };
        let books = match self.cached_books()? {
            Outcome::Value(b) => b.clone(),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let own_invoices = self.rcm_self_invoice_numbers()?;
        let mut events = Vec::new();
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for row in rows {
            let result = match (
                &row.answer,
                crate::rcm_einvoice::row_voucher(
                    &books,
                    &own_invoices,
                    row.doc_type.trim(),
                    row.doc_no.trim(),
                    // Two GSTINs may each have the number.
                    row.seller.as_deref(),
                ),
            ) {
                (Err(why), _) => Err(why.clone()),
                (Ok(_), Err(why)) => Err(why),
                (Ok(_), Ok(id)) if !seen.insert(id) => {
                    Err("the file names this document twice".to_owned())
                }
                (Ok(answer), Ok(id)) => {
                    match self.irn_record_for(id, answer, IrnSource::BulkResult)? {
                        Err(why) => Err(why),
                        Ok(record) => {
                            events.push(Event::EDocRecorded(EDocEvent::IrnRecorded {
                                voucher: id,
                                record,
                            }));
                            Ok(id)
                        }
                    }
                }
            };
            out.push(BulkOutcome {
                row: row.row,
                doc_no: row.doc_no,
                result,
            });
        }
        let actor = self.actor().clone();
        self.commit_as(&events, &actor)?;
        Ok(Outcome::Value(out))
    }

    /// Why the IRN of `id` cannot be cancelled now, or the IRN and the time.
    pub(crate) fn cancel_check(
        &self,
        id: VoucherId,
        remark: &str,
    ) -> Result<Result<(String, OffsetDateTime), String>, ApiError> {
        let status = self.edoc_events_of(id)?;
        let Some(irn) = status.irn.as_ref() else {
            return Ok(Err("the voucher has no IRN".to_owned()));
        };
        if status.irn_cancelled_at.is_some() {
            return Ok(Err(format!("IRN {} is already cancelled", irn.irn)));
        }
        if remark.chars().count() > 100 {
            return Ok(Err(
                "the remark (CnlRem) is longer than 100 characters".to_owned()
            ));
        }
        let now = self.clock().now().to_offset(IST);
        if now - irn.ack_at > Duration::hours(24) {
            // No source read names the route for a debit note whose IRN is past the limit, so
            // none is advised for one.
            // The same holds for the recipient's own invoice of a reverse-charge purchase.
            let advice = if irn.document.doc_type == "DBN" || self.is_rcm_purchase(id)? {
                ""
            } else {
                "; raise a credit note against the invoice instead"
            };
            return Ok(Err(format!(
                "the IRP cancels an IRN only within 24 hours of its generation \
                 (Ack Date {}){advice}",
                irn.ack_at
            )));
        }
        if let Some(ewb) = status.active_ewb() {
            return Ok(Err(format!(
                "e-way bill {} of the invoice is active; cancel it on the e-way bill portal and \
                 record that first (the IRP does not cancel an IRN with an active e-way bill)",
                ewb.ewb_no
            )));
        }
        Ok(Ok((irn.irn.clone(), now)))
    }

    /// The IRP's Cancel IRN request for voucher `id` (`Irn`, `CnlRsn`, `CnlRem`), for upload.
    ///
    /// # Errors
    /// [`ApiError::Store`].
    pub fn irn_cancel_json(
        &self,
        id: VoucherId,
        reason: IrnCancelReason,
        remark: &str,
    ) -> Result<Outcome<String>, ApiError> {
        self.guard_see(crate::security::Facility::GstReturns)?;
        Ok(match self.cancel_check(id, remark)? {
            Err(why) => Outcome::unsupported("cancelling the IRN", why),
            Ok((irn, _)) => Outcome::Value(
                serde_json::json!({ "Irn": irn, "CnlRsn": reason.code(), "CnlRem": remark })
                    .to_string(),
            ),
        })
    }

    /// Records that the IRN of voucher `id` was cancelled on the IRP, now by the clock.
    ///
    /// # Errors
    /// [`ApiError::Store`].
    pub fn record_irn_cancelled(
        &mut self,
        id: VoucherId,
        reason: IrnCancelReason,
        remark: &str,
    ) -> Result<Outcome<()>, ApiError> {
        match self.cancel_check(id, remark)? {
            Err(why) => Ok(Outcome::unsupported("cancelling the IRN", why)),
            Ok((irn, now)) => {
                let event = Event::EDocRecorded(EDocEvent::IrnCancelled {
                    voucher: id,
                    irn,
                    reason,
                    remark: remark.to_owned(),
                    cancelled_at: now,
                });
                let actor = self.actor().clone();
                self.commit_as(&[event], &actor)?;
                Ok(Outcome::Value(()))
            }
        }
    }
}
