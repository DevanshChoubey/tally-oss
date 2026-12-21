//! The forms of the e-Invoice card (S23): the typed-in IRN, the IRN cancellation, Part B of the
//! e-way bill, and the e-way bill cancellation and extension.
//!
//! The mock states are `balance-sheet.voucher-irn-type`, `-irn-cancel`, `-ewb-partb`,
//! `-ewb-cancel` and `-ewb-extend` (design/mock-v2/index.html, `edocForm`). Each form holds what
//! was typed as text; this module turns it into what the API takes, refusing what it cannot read
//! instead of guessing. The limits the IRP and the portal set (24 hours, 8 hours, 100 and 50
//! characters) are the API's checks, not this module's.
//!
//! Sources, as the API cites them (read 2026-11-27): the IRP's Cancel IRN request (`CnlRsn` 1 to
//! 4, `CnlRem` up to 100 characters), <https://einv-apisandbox.nic.in/version1.03/cancel-irn.html>;
//! the e-way bill system's cancel and extend codes and Part B (mode, distance, vehicle number and
//! type, transporter, transport document),
//! <https://docs.ewaybillgst.gov.in/apidocs/version1.03/generate-eway-bill.html>.

use ledgerly_api::{
    EwbExtension, EwbTransport, NoteMovement, SubSupplyType, TransMode, VehicleType,
};
use ledgerly_model::edoc::{EwbCancelReason, EwbExtendReason, IrnCancelReason};
use thiserror::Error;
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

/// A field of a form, as an error names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The IRN.
    Irn,
    /// The Ack No.
    AckNo,
    /// The Ack Date.
    AckDate,
    /// The reason.
    Reason,
    /// The approximate distance.
    Distance,
    /// The transport document date.
    DocDate,
    /// The place the extension starts from.
    FromPlace,
    /// The remaining distance.
    RemainingKm,
    /// The distance the bill was generated with.
    OriginalKm,
    /// The new validity.
    ValidUntil,
}

impl Field {
    /// The catalog key of the field's label.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Irn => "edoc.f.irn",
            Self::AckNo => "edoc.f.ack_no",
            Self::AckDate => "edoc.f.ack_date",
            Self::Reason => "edoc.f.reason",
            Self::Distance => "edoc.f.distance",
            Self::DocDate => "edoc.f.doc_date",
            Self::FromPlace => "edoc.f.from_place",
            Self::RemainingKm => "edoc.f.remaining_km",
            Self::OriginalKm => "edoc.f.original_km",
            Self::ValidUntil => "edoc.f.valid_until",
        }
    }

    /// The field's label in English, as the mock names it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Irn => "IRN",
            Self::AckNo => "Ack No.",
            Self::AckDate => "Ack Date",
            Self::Reason => "Reason",
            Self::Distance => "Distance (km)",
            Self::DocDate => "Transport doc. date",
            Self::FromPlace => "From place",
            Self::RemainingKm => "Remaining distance (km)",
            Self::OriginalKm => "Distance on the e-way bill (km)",
            Self::ValidUntil => "Valid until",
        }
    }
}

/// Why a form's text cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FormError {
    /// A field that must be filled is empty.
    #[error("{} is empty", .0.label())]
    Blank(Field),
    /// A time is not `dd-mm-yyyy hh:mm`.
    #[error("{} is not a time as dd-mm-yyyy hh:mm", .0.label())]
    NotTime(Field),
    /// A date is not `dd-mm-yyyy`.
    #[error("{} is not a date as dd-mm-yyyy", .0.label())]
    NotDate(Field),
    /// A number is not a whole number.
    #[error("{} is not a whole number", .0.label())]
    NotNumber(Field),
    /// No reason was chosen.
    #[error("choose a reason first")]
    NoReason,
    /// No sub supply type was chosen for a delivery note's e-way bill.
    #[error("choose what the goods move for first")]
    NoSubSupply,
}

impl FormError {
    /// The error in the user's language.
    #[must_use]
    pub fn text(self) -> String {
        let with = |key: &str, field: Field| {
            crate::i18n::tf(key, &[("field", &crate::i18n::t(field.key()))])
        };
        match self {
            Self::Blank(f) => with("edoc.err.blank", f),
            Self::NotTime(f) => with("edoc.err.time", f),
            Self::NotDate(f) => with("edoc.err.date", f),
            Self::NotNumber(f) => with("edoc.err.number", f),
            Self::NoReason => crate::i18n::t("edoc.err.no_reason"),
            Self::NoSubSupply => crate::i18n::t("edoc.err.no_sub_supply"),
        }
    }
}

/// India Standard Time, the zone the IRP and the portal show times in.
fn ist() -> Option<UtcOffset> {
    UtcOffset::from_hms(5, 30, 0).ok()
}

/// Reads `dd-mm-yyyy hh:mm` as a time in IST, the way the IRP's and the portal's screens show it.
///
/// # Errors
/// [`FormError::Blank`] for empty text, [`FormError::NotTime`] for anything else that is not such
/// a time.
pub fn ist_input(field: Field, text: &str) -> Result<OffsetDateTime, FormError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(FormError::Blank(field));
    }
    let bad = FormError::NotTime(field);
    let (day, clock) = text.split_once(' ').ok_or(bad)?;
    let date = dmy(day.trim()).ok_or(bad)?;
    let (h, m) = clock.trim().split_once(':').ok_or(bad)?;
    let digits = |s: &str| !s.is_empty() && s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(h) || !digits(m) {
        return Err(bad);
    }
    let hour: u8 = h.parse().map_err(|_| bad)?;
    let minute: u8 = m.parse().map_err(|_| bad)?;
    let time = Time::from_hms(hour, minute, 0).map_err(|_| bad)?;
    let offset = ist().ok_or(bad)?;
    Ok(PrimitiveDateTime::new(date, time).assume_offset(offset))
}

/// Reads `dd-mm-yyyy` (four-digit year) and nothing else.
fn dmy(text: &str) -> Option<Date> {
    let parts: Vec<&str> = text.split('-').collect();
    let [d, m, y] = parts.as_slice() else {
        return None;
    };
    if d.is_empty() || d.len() > 2 || m.is_empty() || m.len() > 2 || y.len() != 4 {
        return None;
    }
    super::text::parse_period_date(text).ok()
}

/// A date typed as `dd-mm-yyyy`, or `None` when the field is empty.
///
/// # Errors
/// [`FormError::NotDate`] for text that is not such a date.
pub fn optional_date(field: Field, text: &str) -> Result<Option<Date>, FormError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    dmy(text).map(Some).ok_or(FormError::NotDate(field))
}

fn whole(field: Field, text: &str) -> Result<u32, FormError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(FormError::Blank(field));
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(FormError::NotNumber(field));
    }
    text.parse().map_err(|_| FormError::NotNumber(field))
}

fn optional_text(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The IRP's four cancel reasons, in the order the mock lists them.
pub const IRN_REASONS: [IrnCancelReason; 4] = [
    IrnCancelReason::Duplicate,
    IrnCancelReason::DataEntryMistake,
    IrnCancelReason::OrderCancelled,
    IrnCancelReason::Others,
];

/// The e-way bill system's four cancel reasons, in its code order.
pub const EWB_CANCEL_REASONS: [EwbCancelReason; 4] = [
    EwbCancelReason::Duplicate,
    EwbCancelReason::OrderCancelled,
    EwbCancelReason::DataEntryMistake,
    EwbCancelReason::Others,
];

/// The e-way bill system's five extend reasons, in its code order.
pub const EWB_EXTEND_REASONS: [EwbExtendReason; 5] = [
    EwbExtendReason::NaturalCalamity,
    EwbExtendReason::LawAndOrder,
    EwbExtendReason::Transshipment,
    EwbExtendReason::Accident,
    EwbExtendReason::Others,
];

/// The four modes, in their code order.
pub const MODES: [TransMode; 4] = [
    TransMode::Road,
    TransMode::Rail,
    TransMode::Air,
    TransMode::Ship,
];

/// The two vehicle types.
pub const VEHICLE_TYPES: [VehicleType; 2] = [VehicleType::Regular, VehicleType::OverDimensional];

/// The catalog key of an IRN cancel reason's label.
#[must_use]
pub const fn irn_reason_key(r: IrnCancelReason) -> &'static str {
    match r {
        IrnCancelReason::Duplicate => "edoc.reason.duplicate",
        IrnCancelReason::DataEntryMistake => "edoc.reason.data_entry_mistake",
        IrnCancelReason::OrderCancelled => "edoc.reason.order_cancelled",
        IrnCancelReason::Others => "edoc.reason.others",
    }
}

/// The catalog key of an e-way bill cancel reason's label.
#[must_use]
pub const fn ewb_cancel_reason_key(r: EwbCancelReason) -> &'static str {
    match r {
        EwbCancelReason::Duplicate => "edoc.reason.duplicate",
        EwbCancelReason::OrderCancelled => "edoc.reason.order_cancelled",
        EwbCancelReason::DataEntryMistake => "edoc.reason.data_entry_mistake",
        EwbCancelReason::Others => "edoc.reason.others",
    }
}

/// The catalog key of an extend reason's label.
#[must_use]
pub const fn extend_reason_key(r: EwbExtendReason) -> &'static str {
    match r {
        EwbExtendReason::NaturalCalamity => "edoc.reason.natural_calamity",
        EwbExtendReason::LawAndOrder => "edoc.reason.law_and_order",
        EwbExtendReason::Transshipment => "edoc.reason.transshipment",
        EwbExtendReason::Accident => "edoc.reason.accident",
        EwbExtendReason::Others => "edoc.reason.others",
    }
}

/// The catalog key of a mode's label.
#[must_use]
pub const fn mode_key(m: TransMode) -> &'static str {
    match m {
        TransMode::Road => "edoc.mode.road",
        TransMode::Rail => "edoc.mode.rail",
        TransMode::Air => "edoc.mode.air",
        TransMode::Ship => "edoc.mode.ship",
    }
}

/// The catalog key of a sub supply type's label in the delivery note's Part B. The seven a
/// Delivery Challan goes with are offered ([`ledgerly_api::NOTE_SUB_SUPPLIES`]); the others have
/// one key that says so.
#[must_use]
pub const fn sub_supply_key(s: SubSupplyType) -> &'static str {
    match s {
        SubSupplyType::Others => "edoc.sub.others",
        SubSupplyType::ForOwnUse => "edoc.sub.own_use",
        SubSupplyType::JobWork => "edoc.sub.job_work",
        SubSupplyType::SkdCkd => "edoc.sub.skd_ckd",
        SubSupplyType::LineSales => "edoc.sub.line_sales",
        SubSupplyType::RecipientNotKnown => "edoc.sub.not_known",
        SubSupplyType::ExhibitionOrFairs => "edoc.sub.exhibition",
        SubSupplyType::Supply
        | SubSupplyType::Import
        | SubSupplyType::Export
        | SubSupplyType::JobWorkReturns
        | SubSupplyType::SalesReturn => "edoc.sub.not_offered",
    }
}

/// The catalog key of a vehicle type's label.
#[must_use]
pub const fn vehicle_type_key(v: VehicleType) -> &'static str {
    match v {
        VehicleType::Regular => "edoc.vehicle.regular",
        VehicleType::OverDimensional => "edoc.vehicle.odc",
    }
}

/// An IRN read off the portal's screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypedIrnForm {
    /// The IRN.
    pub irn: String,
    /// The Ack No.
    pub ack_no: String,
    /// The Ack Date, `dd-mm-yyyy hh:mm` in IST.
    pub ack_date: String,
}

/// What a typed-in IRN gives the API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedIrn {
    /// The IRN, trimmed.
    pub irn: String,
    /// The Ack No.
    pub ack_no: u64,
    /// The Ack Date.
    pub ack_at: OffsetDateTime,
}

impl TypedIrnForm {
    /// The IRN, the Ack No. and the Ack Date as the API takes them. The IRN's own shape is the
    /// API's check.
    ///
    /// # Errors
    /// A [`FormError`] naming the first field that cannot be read.
    pub fn read(&self) -> Result<TypedIrn, FormError> {
        let irn = self.irn.trim();
        if irn.is_empty() {
            return Err(FormError::Blank(Field::Irn));
        }
        let ack = self.ack_no.trim();
        if ack.is_empty() {
            return Err(FormError::Blank(Field::AckNo));
        }
        if !ack.bytes().all(|b| b.is_ascii_digit()) {
            return Err(FormError::NotNumber(Field::AckNo));
        }
        let ack_no = ack
            .parse()
            .map_err(|_| FormError::NotNumber(Field::AckNo))?;
        let ack_at = ist_input(Field::AckDate, &self.ack_date)?;
        Ok(TypedIrn {
            irn: irn.to_owned(),
            ack_no,
            ack_at,
        })
    }
}

/// The IRN cancellation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CancelIrnForm {
    /// The chosen reason; none until one is chosen.
    pub reason: Option<IrnCancelReason>,
    /// The remark (`CnlRem`).
    pub remark: String,
}

impl CancelIrnForm {
    /// The reason and the trimmed remark.
    ///
    /// # Errors
    /// [`FormError::NoReason`] when no reason is chosen.
    pub fn read(&self) -> Result<(IrnCancelReason, String), FormError> {
        let reason = self.reason.ok_or(FormError::NoReason)?;
        Ok((reason, self.remark.trim().to_owned()))
    }
}

/// Part B of the e-way bill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartBForm {
    /// The mode.
    pub mode: TransMode,
    /// The approximate distance in kilometres; empty means 0, which asks the portal.
    pub distance: String,
    /// The vehicle number as typed.
    pub vehicle_no: String,
    /// The vehicle type.
    pub vehicle_type: VehicleType,
    /// The transporter's GSTIN or TRANSIN.
    pub transporter_id: String,
    /// The transporter's name.
    pub transporter_name: String,
    /// The transport document number.
    pub doc_no: String,
    /// The transport document date, `dd-mm-yyyy`.
    pub doc_date: String,
    /// The form is a delivery note's: it asks what the goods move for (round s88).
    pub for_note: bool,
    /// What the goods of a delivery note move for; none until one is chosen.
    pub sub_supply: Option<SubSupplyType>,
    /// What the movement is, for Others (up to 20 characters).
    pub description: String,
}

impl Default for PartBForm {
    fn default() -> Self {
        Self {
            mode: TransMode::Road,
            distance: String::new(),
            vehicle_no: String::new(),
            vehicle_type: VehicleType::Regular,
            transporter_id: String::new(),
            transporter_name: String::new(),
            doc_no: String::new(),
            doc_date: String::new(),
            for_note: false,
            sub_supply: None,
            description: String::new(),
        }
    }
}

impl PartBForm {
    /// What a delivery note's goods move for, as the API takes it. The user's choice only: it is
    /// never worked out from the party. The description is read for Others and left out for the
    /// rest; its length and the pairing with the party are the API's checks.
    ///
    /// # Errors
    /// [`FormError::NoSubSupply`] when none is chosen.
    pub fn movement(&self) -> Result<NoteMovement, FormError> {
        let sub_supply = self.sub_supply.ok_or(FormError::NoSubSupply)?;
        Ok(NoteMovement {
            sub_supply,
            description: optional_text(&self.description),
        })
    }

    /// Part B as the API takes it. The vehicle number is written upper case without spaces or
    /// hyphens, the form the schema asks for (`KA01AB1234`); the vehicle type goes with a vehicle
    /// number only. Which fields a mode needs is the API's check.
    ///
    /// # Errors
    /// [`FormError::NotNumber`] for a distance that is not a whole number, [`FormError::NotDate`]
    /// for an unreadable document date.
    pub fn transport(&self) -> Result<EwbTransport, FormError> {
        let distance_km = if self.distance.trim().is_empty() {
            0
        } else {
            whole(Field::Distance, &self.distance)?
        };
        let vehicle: String = self
            .vehicle_no
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .flat_map(char::to_uppercase)
            .collect();
        let vehicle_no = (!vehicle.is_empty()).then_some(vehicle);
        Ok(EwbTransport {
            transporter_id: optional_text(&self.transporter_id).map(|t| t.to_uppercase()),
            transporter_name: optional_text(&self.transporter_name),
            mode: Some(self.mode),
            distance_km,
            doc_no: optional_text(&self.doc_no),
            doc_date: optional_date(Field::DocDate, &self.doc_date)?,
            vehicle_type: vehicle_no.as_ref().map(|_| self.vehicle_type),
            vehicle_no,
        })
    }
}

/// The e-way bill cancellation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CancelEwbForm {
    /// The chosen reason; none until one is chosen.
    pub reason: Option<EwbCancelReason>,
    /// The remark (`cancelRmrk`).
    pub remark: String,
}

impl CancelEwbForm {
    /// The reason and the trimmed remark.
    ///
    /// # Errors
    /// [`FormError::NoReason`] when no reason is chosen.
    pub fn read(&self) -> Result<(EwbCancelReason, String), FormError> {
        let reason = self.reason.ok_or(FormError::NoReason)?;
        Ok((reason, self.remark.trim().to_owned()))
    }
}

/// The e-way bill extension, as done on the portal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtendEwbForm {
    /// The chosen reason; none until one is chosen.
    pub reason: Option<EwbExtendReason>,
    /// The remark.
    pub remark: String,
    /// Where the goods are now.
    pub from_place: String,
    /// The distance still to go, in kilometres.
    pub remaining_km: String,
    /// The distance the bill was generated with, in kilometres; empty when it is not known.
    pub original_km: String,
    /// The new validity the portal gave, `dd-mm-yyyy hh:mm` in IST.
    pub valid_until: String,
}

impl ExtendEwbForm {
    /// The extension as the API takes it.
    ///
    /// # Errors
    /// A [`FormError`] naming the first field that cannot be read.
    pub fn read(&self) -> Result<EwbExtension, FormError> {
        let reason = self.reason.ok_or(FormError::NoReason)?;
        let from_place = self.from_place.trim();
        if from_place.is_empty() {
            return Err(FormError::Blank(Field::FromPlace));
        }
        Ok(EwbExtension {
            reason,
            remark: self.remark.trim().to_owned(),
            from_place: from_place.to_owned(),
            remaining_km: whole(Field::RemainingKm, &self.remaining_km)?,
            original_km: if self.original_km.trim().is_empty() {
                None
            } else {
                Some(whole(Field::OriginalKm, &self.original_km)?)
            },
            valid_until: ist_input(Field::ValidUntil, &self.valid_until)?,
        })
    }
}

/// The form open in the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EDocForm {
    /// Alt+S: an IRN typed in.
    TypedIrn(TypedIrnForm),
    /// Alt+Q: the IRN cancellation.
    CancelIrn(CancelIrnForm),
    /// Alt+B: Part B of the e-way bill.
    PartB(PartBForm),
    /// Alt+J: the e-way bill cancellation.
    CancelEwb(CancelEwbForm),
    /// Alt+V: the e-way bill extension.
    ExtendEwb(ExtendEwbForm),
}

impl EDocForm {
    /// Whether Ctrl+A records something in this form.
    #[must_use]
    pub const fn records(&self) -> bool {
        match self {
            Self::TypedIrn(_) | Self::CancelIrn(_) | Self::CancelEwb(_) | Self::ExtendEwb(_) => {
                true
            }
            Self::PartB(_) => false,
        }
    }

    /// Whether Ctrl+E saves a JSON file from this form.
    #[must_use]
    pub const fn saves(&self) -> bool {
        match self {
            Self::CancelIrn(_) | Self::PartB(_) => true,
            Self::TypedIrn(_) | Self::CancelEwb(_) | Self::ExtendEwb(_) => false,
        }
    }
}
