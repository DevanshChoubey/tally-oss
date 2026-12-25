//! What the government portals said about a voucher's e-invoice and e-way bill (round s23).
//!
//! Ledgerly does not call the portals. The user uploads the JSON Ledgerly writes, and brings back
//! what the portal answered: the e-invoice IRN, acknowledgement and signed QR code (from the
//! IRP's response JSON, the bulk-upload result file, or typed in as the accounting product's
//! "Manually Update IRN Info" does), the e-way bill number, and any cancellation or extension
//! done on the portal. Each is one audited event, an [`EDocEvent`]; the last event for a voucher
//! decides its state.
//!
//! Times are as the portals print them, in Indian Standard Time (the schema pages give no zone;
//! both portals are Indian government systems), and are stored with the +05:30 offset.

use ledgerly_core::{Paise, VoucherId};
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

/// Where an IRN record came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IrnSource {
    /// The IRP's Generate IRN response (its decrypted `Data` object).
    ApiResponse,
    /// A row of the IRP's bulk-generation result file (CSV).
    BulkResult,
    /// Typed in by the user from the portal's screen or result sheet (no signed QR code).
    Manual,
}

/// The document an IRN was registered for, as the books held it when the IRN was recorded. A
/// later change to the voucher that alters any of these is a mismatch with the QR code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IrnDocument {
    /// `DocDtls.Typ` code: `INV`, `CRN` or `DBN`.
    pub doc_type: String,
    /// `DocDtls.No`.
    pub doc_no: String,
    /// `DocDtls.Dt`.
    pub doc_date: Date,
    /// `ValDtls.TotInvVal`.
    pub total: Paise,
    /// The e-invoice JSON written for the voucher when the IRN was recorded, compact.
    pub json: String,
}

/// An e-way bill the IRP generated together with the IRN (`EwbNo`, `EwbDt`, `EwbValidTill`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EwbFromIrp {
    /// `EwbNo`.
    pub ewb_no: u64,
    /// `EwbDt`.
    pub generated_at: OffsetDateTime,
    /// `EwbValidTill`; `None` when Part B was not given.
    pub valid_until: Option<OffsetDateTime>,
}

/// An IRN the IRP registered for a voucher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IrnRecord {
    /// The 64-character IRN.
    pub irn: String,
    /// `AckNo`.
    pub ack_no: u64,
    /// `AckDt`.
    pub ack_at: OffsetDateTime,
    /// `SignedQRCode`, the signed JWT the QR code on the invoice encodes; `None` for a manual
    /// record.
    pub signed_qr: Option<String>,
    /// Where the record came from.
    pub source: IrnSource,
    /// The document as the books held it.
    pub document: IrnDocument,
    /// An e-way bill generated with the IRN.
    pub ewb: Option<EwbFromIrp>,
}

/// `CnlRsn` of the IRP's Cancel IRN request (1 to 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IrnCancelReason {
    /// 1: Duplicate.
    Duplicate,
    /// 2: Data entry mistake.
    DataEntryMistake,
    /// 3: Order cancelled.
    OrderCancelled,
    /// 4: Others.
    Others,
}

impl IrnCancelReason {
    /// The code written to `CnlRsn`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Duplicate => "1",
            Self::DataEntryMistake => "2",
            Self::OrderCancelled => "3",
            Self::Others => "4",
        }
    }

    /// The reason as the schema page names it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Duplicate => "Duplicate",
            Self::DataEntryMistake => "Data entry mistake",
            Self::OrderCancelled => "Order cancelled",
            Self::Others => "Others",
        }
    }
}

/// `cancelRsnCode` of the e-way bill system (its master code list: 1 Duplicate, 2 Order
/// Cancelled, 3 Data Entry mistake, 4 Others). Codes 2 and 3 are the other way round from the
/// IRP's [`IrnCancelReason`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EwbCancelReason {
    /// 1: Duplicate.
    Duplicate,
    /// 2: Order cancelled.
    OrderCancelled,
    /// 3: Data entry mistake.
    DataEntryMistake,
    /// 4: Others.
    Others,
}

impl EwbCancelReason {
    /// The code written to `cancelRsnCode`.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Duplicate => 1,
            Self::OrderCancelled => 2,
            Self::DataEntryMistake => 3,
            Self::Others => 4,
        }
    }

    /// The reason as the master code list names it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Duplicate => "Duplicate",
            Self::OrderCancelled => "Order cancelled",
            Self::DataEntryMistake => "Data entry mistake",
            Self::Others => "Others",
        }
    }
}

/// `extnRsnCode` of the e-way bill system (master code list: 1, 2, 4, 5 and 99).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EwbExtendReason {
    /// 1: Natural calamity.
    NaturalCalamity,
    /// 2: Law and order situation.
    LawAndOrder,
    /// 4: Transshipment.
    Transshipment,
    /// 5: Accident.
    Accident,
    /// 99: Others.
    Others,
}

impl EwbExtendReason {
    /// The code written to `extnRsnCode`.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::NaturalCalamity => 1,
            Self::LawAndOrder => 2,
            Self::Transshipment => 4,
            Self::Accident => 5,
            Self::Others => 99,
        }
    }

    /// The reason as the master code list names it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NaturalCalamity => "Natural calamity",
            Self::LawAndOrder => "Law and order situation",
            Self::Transshipment => "Transshipment",
            Self::Accident => "Accident",
            Self::Others => "Others",
        }
    }
}

/// An e-way bill the portal generated for a voucher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EwbRecord {
    /// The e-way bill number: 12 digits, or 14 for a bill generated from 1 January 2027.
    pub ewb_no: u64,
    /// When it was generated.
    pub generated_at: OffsetDateTime,
    /// Valid until; `None` while only Part A is filled.
    pub valid_until: Option<OffsetDateTime>,
    /// The distance the bill was generated with, in kilometres; `None` when it was not given
    /// (round s110; every older record).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance_km: Option<u32>,
}

/// One change to a voucher's e-invoice or e-way bill, as the user recorded it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EDocEvent {
    /// The voucher's e-invoice JSON was written to a file for the IRP's IRN generation (round
    /// s111). Says what was written, not that it was uploaded.
    IrnExported {
        /// The voucher.
        voucher: VoucherId,
        /// SHA-256 (lower-case hex) of the voucher's e-invoice JSON as exported, compact and
        /// without an e-way bill's Part B, so a later change to the voucher is seen.
        json_sha256: String,
        /// The file's name, without its folder.
        file: String,
        /// When it was written.
        exported_at: OffsetDateTime,
    },
    /// The IRP registered the voucher and gave an IRN.
    IrnRecorded {
        /// The voucher.
        voucher: VoucherId,
        /// What the IRP gave.
        record: IrnRecord,
    },
    /// The IRN was cancelled on the IRP.
    IrnCancelled {
        /// The voucher.
        voucher: VoucherId,
        /// The IRN cancelled.
        irn: String,
        /// `CnlRsn`.
        reason: IrnCancelReason,
        /// `CnlRem`, up to 100 characters.
        remark: String,
        /// `CancelDate` as the IRP gave it, or when the user recorded it.
        cancelled_at: OffsetDateTime,
    },
    /// The e-way bill system generated an e-way bill for the voucher.
    EwbRecorded {
        /// The voucher.
        voucher: VoucherId,
        /// What the portal gave.
        record: EwbRecord,
    },
    /// The e-way bill's validity was extended on the portal.
    EwbExtended {
        /// The voucher.
        voucher: VoucherId,
        /// The e-way bill number.
        ewb_no: u64,
        /// `extnRsnCode`.
        reason: EwbExtendReason,
        /// `extnRemarks`.
        remark: String,
        /// The place the goods were at (`fromPlace`).
        from_place: String,
        /// The distance still to travel (`remainingDistance`, km).
        remaining_km: u32,
        /// The distance the bill was generated with (km), when it was given with the extension
        /// (round s110).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        original_km: Option<u32>,
        /// `validUpto` after the extension.
        valid_until: OffsetDateTime,
    },
    /// The e-way bill was cancelled on the portal.
    EwbCancelled {
        /// The voucher.
        voucher: VoucherId,
        /// The e-way bill number.
        ewb_no: u64,
        /// `cancelRsnCode`.
        reason: EwbCancelReason,
        /// `cancelRmrk`, up to 50 characters.
        remark: String,
        /// `cancelDate`.
        cancelled_at: OffsetDateTime,
    },
}

impl EDocEvent {
    /// The voucher the event is about.
    #[must_use]
    pub const fn voucher(&self) -> VoucherId {
        match self {
            Self::IrnExported { voucher, .. }
            | Self::IrnRecorded { voucher, .. }
            | Self::IrnCancelled { voucher, .. }
            | Self::EwbRecorded { voucher, .. }
            | Self::EwbExtended { voucher, .. }
            | Self::EwbCancelled { voucher, .. } => *voucher,
        }
    }
}
