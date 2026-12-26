//! E-way bills of sales invoices: the JSON to upload, and the numbers, extensions and
//! cancellations the portal gave, recorded as audited events (round s23).
//!
//! Two routes, as the e-way bill system documents them (Generate E-way Bill API,
//! <https://docs.ewaybillgst.gov.in/apidocs/version1.03/generate-eway-bill.html>, read
//! 2026-11-27): a supplier that issues e-invoices generates the e-way bill of an e-invoice with
//! the IRN, so its Part B goes in the e-invoice's `EwbDtls` ([`Api::einvoice_json_with_ewb`]);
//! any other sales invoice gets the e-way bill JSON ([`Api::eway_bill_json`]), Part A from the
//! invoice and Part B from the transport details given.
//!
//! Every figure is the e-invoice mapper's (the GST engine's per-line tax, rounded per item); the
//! rate split of an intra-state line is half the GST rate each for CGST and SGST. A service line
//! is refused: an e-way bill is for the movement of goods.
//!
//! Goods delivered to another address than the buyer's (round s111): with the IRN, the e-invoice's
//! `ShipDtls` say where they go, and the portal works out the transaction type itself ("the Transaction
//! Type is determined by the NIC system, based on the Buyer and Consignee addresses",
//! <https://help.tallysolutions.com/e-invoice-faq/>, read 2026-12-25). The e-way bill JSON on its own is
//! refused, for the reason in `delivery_address`.
//!
//! Records (master codes and rules from the API pages, read 2026-11-27):
//! * cancel (`cancelRsnCode` 1 Duplicate, 2 Order Cancelled, 3 Data Entry mistake, 4 Others;
//!   `cancelRmrk` up to 50 characters) only within 24 hours of generation;
//! * extend (`extnRsnCode` 1, 2, 4, 5, 99) only from 8 hours before to 8 hours after the validity
//!   ends, and not to more than 360 days from generation. A remaining distance greater
//!   than the distance the bill was generated with is refused, as the system refuses it ("Remaining
//!   Distance Can not be greater than Actual Distance",
//!   <https://help.tallysolutions.com/ewb-extension-distance-error/>, read 2026-12-21). When that
//!   distance was never given there is nothing to check against, and the extension is recorded.
//!
//! Portal times are IST. The generate response gives `ewayBillDate` and `validUpto` as
//! "dd/MM/yyyy hh:mm:ss AM".

use ledgerly_core::{Decimal, Outcome, VoucherId};
use ledgerly_gst_formats::einvoice::{
    EInvParty, EInvState, EInvoice, EwbDetails, einvoice_to_json,
};
use ledgerly_gst_formats::ewb::{
    DocType, EwayBill, EwayItem, Party, SubSupplyType, SupplyType, TransactionType, Transport,
    VehicleType, ewb_to_json,
};
use ledgerly_model::edoc::{EDocEvent, EwbCancelReason, EwbExtendReason, EwbRecord};
use ledgerly_store::Event;
use serde_json::Value;
use time::{Duration, OffsetDateTime, PrimitiveDateTime, Time};

use crate::einvoice_irn::{IST, dmy};
use crate::error::ApiError;
use crate::facade::Api;

/// The longest an e-way bill can be extended to, from its generation.
const MAX_VALIDITY_DAYS: i64 = 360;

/// The first day of 14-digit e-way bill numbers, 1 January 2027 at 00:00 IST.
const FOURTEEN_DIGITS_FROM: OffsetDateTime = time::macros::datetime!(2027-01-01 00:00 +05:30);

/// Whether `ewb_no` has the shape of an e-way bill number generated at `generated_at`: 12
/// digits on any date, 14 digits for a bill generated on or after 1 January 2027 (IST). GSTN's
/// advisory of 4 November 2026 revises the number from 12 digits to 14 "with effect from 1
/// January 2027" (<https://docs.ewaybillgst.gov.in/Documents/ewb_no_14digits_advisory.pdf>, read
/// 2026-12-08); bills generated before keep their 12-digit numbers.
///
/// # Errors
/// The reason, for any other length or a 14-digit number dated before the change.
pub(crate) fn ewb_number_check(ewb_no: u64, generated_at: OffsetDateTime) -> Result<(), String> {
    if (100_000_000_000..=999_999_999_999).contains(&ewb_no) {
        return Ok(());
    }
    if (10_000_000_000_000..=99_999_999_999_999).contains(&ewb_no) {
        return if generated_at >= FOURTEEN_DIGITS_FROM {
            Ok(())
        } else {
            Err(format!(
                "{ewb_no} has 14 digits, but e-way bill numbers have 14 digits only from 1 \
                 January 2027 (GSTN advisory of 4 November 2026) and this bill was generated \
                 before"
            ))
        };
    }
    Err(format!(
        "{ewb_no} is not a 12-digit e-way bill number (or a 14-digit one from 1 January 2027)"
    ))
}

/// What the e-way bill system answered to a Generate request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EwbAnswer {
    /// `ewayBillNo`.
    pub ewb_no: u64,
    /// `ewayBillDate`.
    pub generated_at: OffsetDateTime,
    /// `validUpto`; `None` when only Part A was generated.
    pub valid_until: Option<OffsetDateTime>,
}

/// Why a distance of 0 is not kept as the distance of an e-way bill.
const NO_DISTANCE: &str = "a distance of 0 km asks the portal to work it out and is not the \
                           bill's distance; give the distance the e-way bill shows, or none";

/// An extension of an e-way bill, as done on the portal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EwbExtension {
    /// `extnRsnCode`.
    pub reason: EwbExtendReason,
    /// `extnRemarks`.
    pub remark: String,
    /// The place the goods are at (`fromPlace`).
    pub from_place: String,
    /// The distance still to travel (`remainingDistance`, km).
    pub remaining_km: u32,
    /// The distance the bill was generated with (km), when the user gives it; `None` leaves the
    /// one kept with the bill.
    pub original_km: Option<u32>,
    /// `validUpto` after the extension.
    pub valid_until: OffsetDateTime,
}

/// Why the distances of `extension` cannot stand, given the distance kept with the bill.
fn distance_fault(extension: &EwbExtension, kept: Option<u32>) -> Option<String> {
    if extension.original_km == Some(0) {
        return Some(NO_DISTANCE.to_owned());
    }
    let original = extension.original_km.or(kept)?;
    (extension.remaining_km > original).then(|| {
        format!(
            "the remaining distance ({} km) is greater than the distance the e-way bill was \
             generated with ({original} km)",
            extension.remaining_km
        )
    })
}

/// Parses the e-way bill system's Generate response (its decrypted `data` object).
///
/// # Errors
/// The reason, when a field is missing or not in the documented shape.
pub fn parse_ewb_response(text: &str) -> Result<EwbAnswer, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
    let ewb_no = match v.get("ewayBillNo") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        None | Some(Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_)) => None,
    }
    .ok_or("the response has no ewayBillNo")?;
    let text_at = |field: &str| v.get(field).and_then(Value::as_str).map(str::to_owned);
    let generated = text_at("ewayBillDate").ok_or("the response has no ewayBillDate")?;
    Ok(EwbAnswer {
        ewb_no,
        generated_at: portal_time(&generated)
            .ok_or_else(|| format!("ewayBillDate {generated:?} is not dd/MM/yyyy hh:mm:ss AM"))?,
        valid_until: match text_at("validUpto").filter(|t| !t.trim().is_empty()) {
            None => None,
            Some(t) => Some(
                portal_time(&t)
                    .ok_or_else(|| format!("validUpto {t:?} is not dd/MM/yyyy hh:mm:ss AM"))?,
            ),
        },
    })
}

/// A time as the e-way bill system writes it, "dd/MM/yyyy hh:mm:ss AM" (12-hour, IST); a
/// 24-hour time without AM/PM is also read.
#[must_use]
pub fn portal_time(text: &str) -> Option<OffsetDateTime> {
    let mut parts = text.split_whitespace();
    let date = dmy(parts.next()?, '/')?;
    let clock: Vec<u8> = parts
        .next()?
        .split(':')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    let [h, m, s] = clock.as_slice() else {
        return None;
    };
    let hour = match parts.next() {
        None => *h,
        Some(ampm) => {
            if !(1..=12).contains(h) {
                return None;
            }
            match ampm.to_ascii_uppercase().as_str() {
                "AM" => h % 12,
                "PM" => h % 12 + 12,
                _ => return None,
            }
        }
    };
    let time = Time::from_hms(hour, *m, *s).ok()?;
    Some(PrimitiveDateTime::new(date, time).assume_offset(IST))
}

fn party_of(p: &EInvParty) -> Result<Party, String> {
    let EInvState::State(state) = p.state else {
        return Err(format!(
            "{} is outside India; an export's e-way bill is not written yet",
            p.legal_name
        ));
    };
    Ok(Party {
        gstin: p.gstin.clone(),
        trade_name: p.trade_name.clone().unwrap_or_else(|| p.legal_name.clone()),
        addr1: p.address1.clone(),
        addr2: p.address2.clone(),
        place: p.location.clone(),
        pincode: p.pin,
        state_code: state,
        actual_state_code: state,
    })
}

/// What the header of an e-way bill says besides the figures and the parties: the sub supply
/// type, its description and the type of the base document.
#[derive(Debug, Clone)]
pub(crate) struct Header {
    pub(crate) sub_supply_type: SubSupplyType,
    pub(crate) sub_supply_desc: Option<String>,
    pub(crate) doc_type: DocType,
}

fn bill_of(e: &EInvoice, transport: &Transport) -> Result<EwayBill, String> {
    let header = Header {
        sub_supply_type: SubSupplyType::Supply,
        sub_supply_desc: None,
        doc_type: DocType::Invoice,
    };
    bill_with(e, transport, header)
}

/// The e-way bill of document `e` with Part B `transport`, under `header`.
pub(crate) fn bill_with(
    e: &EInvoice,
    transport: &Transport,
    header: Header,
) -> Result<EwayBill, String> {
    let half = Decimal::new(5, 1);
    let mut items = Vec::new();
    for i in &e.items {
        if i.is_service {
            return Err(format!(
                "item {} is a service; an e-way bill is for goods",
                i.description.as_deref().unwrap_or("")
            ));
        }
        if i.free_quantity.is_some() {
            let name = i.description.as_deref().unwrap_or("");
            return Err(crate::billed::no_eway_quantity(name));
        }
        let (Some(qty), Some(unit)) = (i.quantity, i.unit.clone()) else {
            return Err("an item has no quantity or unit (UQC)".to_owned());
        };
        let intra = i.igst.is_zero();
        items.push(EwayItem {
            product_name: i.description.clone().unwrap_or_default(),
            product_desc: None,
            hsn: i.hsn.clone(),
            quantity: qty,
            qty_unit: unit,
            taxable_amount: i.assessable,
            cgst_rate: if intra {
                i.gst_rate * half
            } else {
                Decimal::ZERO
            },
            sgst_rate: if intra {
                i.gst_rate * half
            } else {
                Decimal::ZERO
            },
            igst_rate: if intra { Decimal::ZERO } else { i.gst_rate },
            cess_rate: Decimal::ZERO,
            cess_non_advol: ledgerly_core::Paise::ZERO,
        });
    }
    let Some(user_gstin) = e.seller.gstin.clone() else {
        return Err("the company has no GSTIN".to_owned());
    };
    let t = &e.totals;
    Ok(EwayBill {
        user_gstin,
        supply_type: SupplyType::Outward,
        sub_supply_type: header.sub_supply_type,
        sub_supply_desc: header.sub_supply_desc,
        doc_type: header.doc_type,
        doc_no: e.doc_no.clone(),
        doc_date: e.doc_date,
        from: party_of(&e.seller)?,
        to: party_of(&e.buyer)?,
        transaction_type: TransactionType::Regular,
        other_value: t.round_off,
        total_value: t.assessable,
        cgst_value: t.cgst,
        sgst_value: t.sgst,
        igst_value: t.igst,
        cess_value: t.cess,
        cess_non_advol_value: ledgerly_core::Paise::ZERO,
        tot_inv_value: t.total,
        transport: transport.clone(),
        items,
    })
}

fn ewb_details(t: &Transport) -> EwbDetails {
    EwbDetails {
        transporter_id: t.transporter_id.clone(),
        transporter_name: t.transporter_name.clone(),
        mode: t.mode.map(ledgerly_gst_formats::ewb::TransMode::code),
        distance_km: t.distance_km,
        doc_no: t.doc_no.clone(),
        doc_date: t.doc_date,
        vehicle_no: t.vehicle_no.clone(),
        over_dimensional: t.vehicle_type.map(|v| v == VehicleType::OverDimensional),
    }
}

/// The JSON [`Api::part_b_json`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartBJson {
    /// The e-invoice JSON with Part B in `EwbDtls`: upload it on the IRP, which generates the
    /// e-way bill with the IRN.
    EInvoice(String),
    /// The e-way bill JSON: upload it on the e-way bill portal.
    EwayBill(String),
}

impl Api {
    /// Whether the company issues e-invoices for voucher `id` (its date is on or after the
    /// applicable-from date and the buyer is registered or overseas).
    fn issues_einvoice(&self, id: VoucherId) -> Result<bool, ApiError> {
        let Some(from) = self.einvoice_applicable_from()? else {
            return Ok(false);
        };
        let Some(books) = self.cached_books()?.value() else {
            return Ok(false);
        };
        Ok(books
            .vouchers
            .get(&id)
            .is_some_and(|v| v.date >= from && crate::einvoice_report::in_einvoice_scope(books, v)))
    }

    /// The e-way bill JSON of sales invoice `id` with Part B `transport`.
    ///
    /// `Unsupported` when the invoice is an e-invoice of the company (its e-way bill goes with
    /// the IRN), does not map, or has a service line.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`], [`ApiError::Store`] and the mapper's errors.
    pub fn eway_bill_json(
        &self,
        id: VoucherId,
        transport: &Transport,
    ) -> Result<Outcome<String>, ApiError> {
        self.guard_see(crate::security::Facility::GstReturns)?;
        if let Some(why) = self.no_ewb_reason(id)? {
            return Ok(Outcome::unsupported("e-way bill", why));
        }
        if self.issues_einvoice(id)? {
            return Ok(Outcome::unsupported(
                "e-way bill",
                "the company issues e-invoices for this invoice, so its e-way bill is generated \
                 with the IRN: export the e-invoice with the transport details (EwbDtls)",
            ));
        }
        if let Some(why) = self.ships_elsewhere(id)? {
            return Ok(Outcome::unsupported("e-way bill", why));
        }
        let e = match self.ewb_document(id)? {
            Outcome::Value(e) => e,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(match bill_of(&e, transport) {
            Err(why) => Outcome::unsupported("e-way bill", why),
            Ok(bill) => match ewb_to_json(&bill) {
                Ok(json) => Outcome::Value(json),
                Err(err) => Outcome::unsupported("e-way bill", err.to_string()),
            },
        })
    }

    /// Part B of the e-way bill of voucher `id`, written where the e-way bill is generated: in the
    /// e-invoice JSON (`EwbDtls`) when the company issues e-invoices for it, otherwise as the
    /// e-way bill JSON.
    ///
    /// # Errors
    /// As [`Api::eway_bill_json`] and [`Api::einvoice_json_with_ewb`].
    pub fn part_b_json(
        &self,
        id: VoucherId,
        transport: &Transport,
    ) -> Result<Outcome<PartBJson>, ApiError> {
        self.guard_see(crate::security::Facility::GstReturns)?;
        if self.issues_einvoice(id)? {
            Ok(self
                .einvoice_json_with_ewb(id, transport)?
                .map(PartBJson::EInvoice))
        } else {
            Ok(self.eway_bill_json(id, transport)?.map(PartBJson::EwayBill))
        }
    }

    /// The e-invoice JSON of voucher `id` with Part B of its e-way bill in `EwbDtls`.
    ///
    /// # Errors
    /// As [`Api::einvoice_json`].
    pub fn einvoice_json_with_ewb(
        &self,
        id: VoucherId,
        transport: &Transport,
    ) -> Result<Outcome<String>, ApiError> {
        self.guard_see(crate::security::Facility::GstReturns)?;
        if let Some(why) = self.no_ewb_reason(id)? {
            return Ok(Outcome::unsupported("e-way bill", why));
        }
        if self.is_rcm_purchase(id)? {
            return Ok(Outcome::unsupported(
                "e-way bill",
                "no source read says how Part B goes with the e-invoice of a reverse-charge \
                 purchase; export the e-invoice without it",
            ));
        }
        let mut e = match self.einvoice_document(id)? {
            Outcome::Value((e, _)) => e,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Err(why) = bill_of(&e, transport) {
            return Ok(Outcome::unsupported("e-way bill", why));
        }
        e.ewb = Some(ewb_details(transport));
        Ok(match einvoice_to_json(&e) {
            Ok(json) => Outcome::Value(json),
            Err(err) => Outcome::unsupported("e-invoice", err.to_string()),
        })
    }

    /// Records the e-way bill the portal generated for voucher `id`. `Unsupported` for a debit note
    /// raised on a customer, which has none: a bill of another document recorded on it would also
    /// stop its IRN being cancelled.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`] and [`ApiError::Store`].
    pub fn record_ewb(
        &mut self,
        id: VoucherId,
        answer: &EwbAnswer,
    ) -> Result<Outcome<()>, ApiError> {
        self.record_ewb_with_distance(id, answer, None)
    }

    /// Records the e-way bill the portal generated for voucher `id` with the distance it was
    /// generated with, in kilometres: a later extension is checked against it. The portal's
    /// response does not say the distance, so it is `None` when the user has not given it.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`] and [`ApiError::Store`].
    pub fn record_ewb_with_distance(
        &mut self,
        id: VoucherId,
        answer: &EwbAnswer,
        distance_km: Option<u32>,
    ) -> Result<Outcome<()>, ApiError> {
        if distance_km == Some(0) {
            return Ok(Outcome::unsupported(
                "recording the e-way bill",
                NO_DISTANCE,
            ));
        }
        if !self.voucher_exists(id)? {
            return Err(ApiError::UnknownVoucher { id: id.0 });
        }
        if let Some(why) = self.no_ewb_reason(id)? {
            return Ok(Outcome::unsupported("recording the e-way bill", why));
        }
        if let Err(why) = ewb_number_check(answer.ewb_no, answer.generated_at) {
            return Ok(Outcome::unsupported("recording the e-way bill", why));
        }
        let status = self.edoc_events_of(id)?;
        if let Some(have) = status.active_ewb() {
            return Ok(Outcome::unsupported(
                "recording the e-way bill",
                format!("the voucher already has e-way bill {}", have.ewb_no),
            ));
        }
        self.commit_edoc(EDocEvent::EwbRecorded {
            voucher: id,
            record: EwbRecord {
                ewb_no: answer.ewb_no,
                generated_at: answer.generated_at,
                valid_until: answer.valid_until,
                distance_km,
            },
        })
    }

    /// Records that the e-way bill of voucher `id` was cancelled on the portal, now by the clock.
    ///
    /// # Errors
    /// [`ApiError::Store`].
    pub fn record_ewb_cancelled(
        &mut self,
        id: VoucherId,
        reason: EwbCancelReason,
        remark: &str,
    ) -> Result<Outcome<()>, ApiError> {
        let status = self.edoc_events_of(id)?;
        let Some(ewb) = status.active_ewb() else {
            return Ok(Outcome::unsupported(
                "cancelling the e-way bill",
                "the voucher has no active e-way bill",
            ));
        };
        if remark.chars().count() > 50 {
            return Ok(Outcome::unsupported(
                "cancelling the e-way bill",
                "the remark (cancelRmrk) is longer than 50 characters",
            ));
        }
        let now = self.clock().now().to_offset(IST);
        if now - ewb.generated_at > Duration::hours(24) {
            return Ok(Outcome::unsupported(
                "cancelling the e-way bill",
                format!(
                    "the e-way bill system cancels an e-way bill only within 24 hours of its \
                     generation ({})",
                    ewb.generated_at
                ),
            ));
        }
        let ewb_no = ewb.ewb_no;
        self.commit_edoc(EDocEvent::EwbCancelled {
            voucher: id,
            ewb_no,
            reason,
            remark: remark.to_owned(),
            cancelled_at: now,
        })
    }

    /// Records that the e-way bill of voucher `id` was extended on the portal to `valid_until`.
    /// The remaining distance is checked against the distance kept with the bill, when one is.
    ///
    /// # Errors
    /// [`ApiError::Store`].
    pub fn record_ewb_extended(
        &mut self,
        id: VoucherId,
        reason: EwbExtendReason,
        remark: &str,
        from_place: &str,
        remaining_km: u32,
        valid_until: OffsetDateTime,
    ) -> Result<Outcome<()>, ApiError> {
        self.record_ewb_extension(
            id,
            &EwbExtension {
                reason,
                remark: remark.to_owned(),
                from_place: from_place.to_owned(),
                remaining_km,
                original_km: None,
                valid_until,
            },
        )
    }

    /// Records an extension done on the portal, with the distance the bill was generated with
    /// when the user gives it; that distance is kept for the next extension.
    ///
    /// # Errors
    /// [`ApiError::Store`].
    pub fn record_ewb_extension(
        &mut self,
        id: VoucherId,
        extension: &EwbExtension,
    ) -> Result<Outcome<()>, ApiError> {
        let valid_until = extension.valid_until;
        let what = "extending the e-way bill";
        let status = self.edoc_events_of(id)?;
        let Some(ewb) = status.active_ewb() else {
            return Ok(Outcome::unsupported(
                what,
                "the voucher has no active e-way bill",
            ));
        };
        let Some(ends) = ewb.valid_until else {
            return Ok(Outcome::unsupported(
                what,
                "the e-way bill has no validity yet (Part B was not filled)",
            ));
        };
        let now = self.clock().now().to_offset(IST);
        if now < ends - Duration::hours(8) || now > ends + Duration::hours(8) {
            return Ok(Outcome::unsupported(
                what,
                format!(
                    "the e-way bill system extends an e-way bill only from 8 hours before to 8 \
                     hours after its validity ends ({ends})"
                ),
            ));
        }
        if valid_until <= ends {
            return Ok(Outcome::unsupported(
                what,
                "the new validity is not later than the current one",
            ));
        }
        if valid_until - ewb.generated_at > Duration::days(MAX_VALIDITY_DAYS) {
            return Ok(Outcome::unsupported(
                what,
                "an e-way bill cannot be extended beyond 360 days from its generation",
            ));
        }
        if extension.from_place.trim().is_empty() {
            return Ok(Outcome::unsupported(
                what,
                "the current place (fromPlace) is required",
            ));
        }
        if let Some(why) = distance_fault(extension, status.ewb_distance_km) {
            return Ok(Outcome::unsupported(what, why));
        }
        let ewb_no = ewb.ewb_no;
        self.commit_edoc(EDocEvent::EwbExtended {
            voucher: id,
            ewb_no,
            reason: extension.reason,
            remark: extension.remark.clone(),
            from_place: extension.from_place.trim().to_owned(),
            remaining_km: extension.remaining_km,
            original_km: extension.original_km,
            valid_until: valid_until.to_offset(IST),
        })
    }

    fn voucher_exists(&self, id: VoucherId) -> Result<bool, ApiError> {
        Ok(self
            .cached_books()?
            .value()
            .is_some_and(|b| b.vouchers.contains_key(&id)))
    }

    fn commit_edoc(&mut self, e: EDocEvent) -> Result<Outcome<()>, ApiError> {
        let actor = self.actor().clone();
        self.commit_as(&[Event::EDocRecorded(e)], &actor)?;
        Ok(Outcome::Value(()))
    }
}
