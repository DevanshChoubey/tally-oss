//! The e-invoice of the recipient's own invoice for a reverse-charge purchase (round s110).
//!
//! # The rule
//!
//! Notification 04/2026-Central Tax of 26 October 2026, in force 1 January 2027, extends
//! e-invoicing to "supply of goods or services or both received from an unregistered person where
//! the tax is payable on reverse charge basis by the recipient" and to "import of services"
//! ([`ledgerly_gst::einvoice_scope`]; read 2026-12-21 at
//! <https://tutorial.gst.gov.in/einvoice/files/Notification_No._04_2026.pdf>). Notification
//! 05/2026-Central Tax, rule 67, adds the supply types `RCMDOM` ("Domestic supply from
//! unregistered person under RCM") and `RCMIMP` ("Import of services") to FORM GST INV-01 from the
//! same day (<https://tutorial.gst.gov.in/einvoice/files/Notification_No._05_2026.pdf>, read
//! 2026-12-21). A GSTN advisory is said to allow both from 15 December 2026 of the user's choice;
//! its text could not be opened, so nothing is made for a document dated before 1 January 2027.
//!
//! # The document
//!
//! `RCMDOM` is written: the supplier is the seller, `URP`, in a State of India; the company is the
//! recipient, with its GSTIN; `RegRev` is `Y` (NIC schema page, validations 40 to 47, read
//! 2026-11-27, see `ledgerly_gst_formats::einvoice`). The number and date are those of the
//! recipient's invoice issued for the purchase ([`Api::issue_rcm_self_invoice`]), never the
//! purchase voucher's, so a purchase whose invoice is not issued, or was altered after it, has no
//! e-invoice. The tax is the reverse-charge working's, per line, rounded to the paisa; when the
//! lines do not add up to the working's totals the document is refused, as for a sale.
//!
//! A service booked on a ledger has no quantity or rate: `Qty` and `Unit` are left out (the schema
//! page has them mandatory for goods only) and `UnitPrice` is the line's value. Goods booked on a
//! ledger have no quantity to write and are refused.
//!
//! An import of services (`RCMIMP`) is refused by name: its tax (IGST Act s.5(3)) is not worked
//! out by `ledgerly_gst::rcm`, so there is no figure to write.
//!
//! # The IRN
//!
//! It is recorded, compared and cancelled on the purchase voucher as a sale's is
//! (`einvoice_irn`). While it is active the recipient's invoice cannot be withdrawn. Once it is
//! cancelled and the invoice withdrawn, a new invoice under a new number is a new document and may
//! have its own IRN; the IRP's refusal of a second IRN is for the same document number.

use ledgerly_core::{
    Date, Decimal, Hsn, Outcome, Paise, RoundingRule, VoucherId, round_rupees_to_paise,
};
use ledgerly_gst::compute::LineSource;
use ledgerly_gst::einvoice_scope::{EInvoiceCase, in_scope};
use ledgerly_gst::rcm::{RcmLine, RcmPayable};
use ledgerly_gst::rcm_documents::recipient_of;
use ledgerly_gst_formats::einvoice::{
    DocType, EInvItem, EInvParty, EInvState, EInvTotals, EInvoice, SupplyType, einvoice_to_json,
    validate_einvoice,
};
use ledgerly_model::{BaseVoucherKind, Books, RegistrationType, Voucher, VoucherStatus};
use ledgerly_print::pdf::{ReportPage, RowStyle};

use crate::einvoice::{item_sums, party_block};
use crate::einvoice_irn::{EDocStatus, IST, voucher_of_row};
use crate::einvoice_report::{EInvoiceRow, EInvoiceSection};
use crate::error::ApiError;
use crate::facade::Api;
use crate::rcm_documents::payable_for;
use crate::rcm_issued::RcmIssued;

/// What a refusal is about.
const WHAT: &str = "e-invoice";

/// How the report names the document type of the recipient's invoice.
const DOC_TYPE: &str = "INV RCM";

/// Why an import of services is refused.
const IMPORT_OF_SERVICES: &str = "the supplier is outside India: an import of services needs an \
     e-invoice (RCMIMP) from 1 January 2027 (Notification 04/2026-Central Tax), but its tax under \
     reverse charge (IGST Act s.5(3)) is not worked out here, so none is made; report it on the \
     portal. An import of goods has none";

/// Which case of the notification a reverse-charge purchase from a supplier of `registration` is,
/// or `None` when it is neither: a registered supplier issues the invoice.
const fn case_of(registration: RegistrationType) -> Option<EInvoiceCase> {
    match registration {
        RegistrationType::Unregistered | RegistrationType::Consumer => {
            Some(EInvoiceCase::ReverseChargeFromUnregistered)
        }
        RegistrationType::Overseas => Some(EInvoiceCase::ImportOfServices),
        RegistrationType::Regular
        | RegistrationType::Composition
        | RegistrationType::Sez
        | RegistrationType::Uin => None,
    }
}

/// Whether a recipient's invoice dated `date`, for a purchase from an unregistered supplier, is a
/// document e-invoicing covers.
#[must_use]
pub fn self_invoice_needs_irn(date: Date) -> bool {
    in_scope(EInvoiceCase::ReverseChargeFromUnregistered, date).is_ok()
}

/// The registration of `v`'s party.
fn supplier_registration(books: &Books, v: &Voucher) -> Option<RegistrationType> {
    books.masters.party_of_supply(v).map(|p| p.registration)
}

/// Whether `v` is a purchase marked reverse charge.
fn is_rcm(books: &Books, v: &Voucher) -> bool {
    v.reverse_charge
        && books
            .masters
            .voucher_types
            .get(&v.type_id)
            .is_some_and(|t| t.base == BaseVoucherKind::Purchase)
}

/// The supplier as the seller, `URP`, and the company as the recipient.
fn parties(books: &Books, v: &Voucher) -> Result<(EInvParty, EInvParty), String> {
    let supplier = v
        .party
        .and_then(|p| books.masters.ledgers.get(&p))
        .ok_or("the purchase has no supplier")?;
    let details = supplier
        .party_on(books.masters.supply_day(v))
        .ok_or("the supplier is not a party ledger")?;
    let who = format!("the supplier {}", supplier.name);
    let state = details
        .state
        .ok_or_else(|| format!("{who} has no State (Stcd is required)"))?;
    let seller = party_block(&who, supplier.name.clone(), None, state, &details.address)?;
    let own =
        recipient_of(&books.company, v).map_err(|why| format!("the books do not hold {why}"))?;
    let reg = books
        .company
        .registrations
        .iter()
        .find(|r| r.effective_from <= v.date && r.gstin == *own.gstin)
        .ok_or("the company has no GST registration in force on the purchase's date")?;
    if reg.composition_on(v.date) {
        return Err(
            "the company is a composition taxpayer, and no source read says whether its \
             reverse-charge invoices are e-invoices"
                .to_owned(),
        );
    }
    let name = books
        .company
        .mailing_name
        .clone()
        .unwrap_or_else(|| books.company.name.clone());
    let buyer = party_block(
        "the company",
        name,
        Some(reg.gstin.clone()),
        reg.state,
        own.address,
    )?;
    Ok((seller, buyer))
}

/// What a line's source says of it: the name, code, quantity, unit code and unit price.
struct LineFacts {
    name: String,
    hsn: Hsn,
    quantity: Option<Decimal>,
    free_quantity: Option<Decimal>,
    unit: Option<String>,
    unit_price: Decimal,
    gross: Paise,
}

fn facts_of(books: &Books, v: &Voucher, line: &RcmLine) -> Result<LineFacts, String> {
    match line.source {
        LineSource::Inventory { index } => {
            let inv = v
                .inventory_lines
                .get(index)
                .ok_or("an item line is missing")?;
            let item = books
                .masters
                .stock_items
                .get(&inv.item)
                .ok_or("an item is not in the masters")?;
            let hsn = item
                .hsn
                .clone()
                .ok_or_else(|| format!("item {} has no HSN code", item.name))?;
            let unit = books
                .masters
                .units
                .get(&inv.unit)
                .and_then(|u| u.uqc.clone())
                .ok_or_else(|| format!("the unit of item {} has no UQC code", item.name))?;
            let (quantity, free_quantity) = crate::billed::einvoice_quantities(inv, &item.name)?;
            let exact = quantity
                .checked_mul(inv.rate.0)
                .ok_or("the line amount overflows")?;
            let gross = round_rupees_to_paise(exact, RoundingRule::HalfUpToPaise)
                .map_err(|e| e.to_string())?;
            Ok(LineFacts {
                name: item.name.clone(),
                hsn,
                quantity: Some(quantity),
                free_quantity,
                unit: Some(unit),
                unit_price: inv.rate.0,
                gross,
            })
        }
        LineSource::Ledger { ledger } => {
            let ledger = books
                .masters
                .ledgers
                .get(&ledger)
                .ok_or("a ledger is not in the masters")?;
            let hsn = ledger
                .gst
                .as_ref()
                .and_then(|g| g.hsn.clone())
                .ok_or_else(|| format!("ledger {} has no HSN/SAC", ledger.name))?;
            if !hsn.is_sac() {
                return Err(format!(
                    "ledger {} is for goods, and an e-invoice needs their quantity and unit; \
                     enter the purchase with stock items",
                    ledger.name
                ));
            }
            Ok(LineFacts {
                name: ledger.name.clone(),
                hsn,
                quantity: None,
                free_quantity: None,
                unit: None,
                unit_price: line.taxable.to_rupees(),
                gross: line.taxable,
            })
        }
    }
}

/// One item from one line of the reverse-charge working, each head rounded to the paisa.
fn item_of(books: &Books, v: &Voucher, line: &RcmLine) -> Result<EInvItem, String> {
    if !line.utgst.is_zero() {
        return Err("UTGST has no field in the schema".to_owned());
    }
    let facts = facts_of(books, v, line)?;
    let discount = facts
        .gross
        .checked_sub(line.taxable)
        .map_err(|e| e.to_string())?;
    if discount.get() < 0 {
        return Err(format!(
            "{}: the taxable value is more than quantity times rate",
            facts.name
        ));
    }
    let round = |d: Decimal| {
        round_rupees_to_paise(d, RoundingRule::HalfUpToPaise).map_err(|e| e.to_string())
    };
    let (cgst, sgst, igst) = (round(line.cgst)?, round(line.sgst)?, round(line.igst)?);
    let total = [cgst, sgst, igst]
        .into_iter()
        .try_fold(line.taxable, Paise::checked_add)
        .map_err(|e| e.to_string())?;
    Ok(EInvItem {
        description: Some(facts.name),
        is_service: facts.hsn.is_sac(),
        hsn: facts.hsn,
        quantity: facts.quantity,
        free_quantity: facts.free_quantity,
        unit: facts.unit,
        unit_price: facts.unit_price,
        gross_amount: facts.gross,
        discount,
        assessable: line.taxable,
        gst_rate: line.rate_percent,
        igst,
        cgst,
        sgst,
        cess: Paise::ZERO,
        state_cess: Paise::ZERO,
        total,
    })
}

/// `ValDtls`, when the items add up to the reverse-charge working's totals.
fn totals_of(items: &[EInvItem], payable: &RcmPayable) -> Result<EInvTotals, String> {
    let [assessable, cgst, sgst, igst, total] =
        item_sums(items).ok_or("the item amounts overflow")?;
    let t = &payable.totals;
    if !t.cess.is_zero() || !t.utgst.is_zero() {
        return Err("cess and UTGST are not mapped".to_owned());
    }
    if (assessable, cgst, sgst, igst) != (payable.taxable_total, t.cgst, t.sgst, t.igst) {
        return Err(
            "the lines' tax, each rounded to the paisa, does not add up to the tax payable on the \
             purchase; the schema needs them equal"
                .to_owned(),
        );
    }
    Ok(EInvTotals {
        assessable,
        cgst,
        sgst,
        igst,
        cess: Paise::ZERO,
        state_cess: Paise::ZERO,
        discount: Paise::ZERO,
        other_charges: Paise::ZERO,
        round_off: Paise::ZERO,
        total,
    })
}

/// The `RCMDOM` document of purchase `v`, whose recipient's invoice is `issued`.
fn document(
    books: &Books,
    v: &Voucher,
    payable: &RcmPayable,
    issued: &RcmIssued,
) -> Result<(EInvoice, String), String> {
    let (seller, buyer) = parties(books, v)?;
    let place_of_supply = v
        .place_of_supply
        .map(EInvState::State)
        .ok_or("the purchase has no place of supply")?;
    let items = payable
        .lines
        .iter()
        .map(|l| item_of(books, v, l))
        .collect::<Result<Vec<_>, _>>()?;
    let totals = totals_of(&items, payable)?;
    let e = EInvoice {
        supply_type: SupplyType::Rcmdom,
        reverse_charge: true,
        ecom_gstin: None,
        igst_on_intra: false,
        doc_type: DocType::Invoice,
        doc_no: issued.serial.clone(),
        doc_date: issued.issued_on,
        seller,
        buyer,
        place_of_supply,
        ship_to: None,
        items,
        totals,
        preceding: Vec::new(),
        export: None,
        ewb: None,
    };
    if let Err(errs) = validate_einvoice(&e) {
        let why: Vec<String> = errs.iter().map(ToString::to_string).collect();
        return Err(why.join("; "));
    }
    let json = einvoice_to_json(&e).map_err(|err| err.to_string())?;
    Ok((e, json))
}

/// The voucher of a bulk result row: as [`voucher_of_row`], with an `INV` row also matched to the
/// purchase whose recipient's invoice has that number (`own`). A number both a sale and such an
/// invoice have is refused, as the row does not say which it is. `seller` is the GSTIN the row
/// names as the seller, if any.
pub(crate) fn row_voucher(
    books: &Books,
    own: &[(String, VoucherId)],
    doc_type: &str,
    doc_no: &str,
    seller: Option<&str>,
) -> Result<VoucherId, String> {
    let sale = || voucher_of_row(books, doc_type, doc_no, seller);
    if doc_type != "INV" {
        return sale();
    }
    let mut found = own
        .iter()
        .filter(|(serial, _)| serial.eq_ignore_ascii_case(doc_no))
        .map(|(_, id)| *id);
    let Some(one) = found.next() else {
        return sale();
    };
    if found.next().is_some() {
        return Err(format!(
            "more than one reverse-charge purchase has the invoice number {doc_no}"
        ));
    }
    let sold = books.vouchers.values().any(|v| {
        v.status != VoucherStatus::Cancelled
            && v.number.as_deref().map(str::trim) == Some(doc_no)
            && books.masters.voucher_types.get(&v.type_id).map(|t| t.base)
                == Some(BaseVoucherKind::Sales)
    });
    if sold {
        return Err(format!(
            "{doc_no} is the number of both a sales invoice and the invoice of a reverse-charge \
             purchase; record the IRN on the voucher itself"
        ));
    }
    Ok(one)
}

impl Api {
    /// Whether voucher `id` is a purchase marked reverse charge.
    pub(crate) fn is_rcm_purchase(&self, id: VoucherId) -> Result<bool, ApiError> {
        Ok(match self.cached_books()? {
            Outcome::Value(books) => books.vouchers.get(&id).is_some_and(|v| is_rcm(books, v)),
            Outcome::Unsupported(_) => false,
        })
    }

    /// The e-invoice (and its JSON) of the recipient's invoice issued for purchase `id`, or why
    /// there is none; `None` when `id` is not a purchase marked reverse charge.
    pub(crate) fn rcm_einvoice(
        &self,
        id: VoucherId,
    ) -> Result<Option<Outcome<(EInvoice, String)>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Some(Outcome::Unsupported(u))),
        };
        let Some(v) = books.vouchers.get(&id).filter(|v| is_rcm(books, v)) else {
            return Ok(None);
        };
        let no = |why: String| Ok(Some(Outcome::unsupported(WHAT, why)));
        match supplier_registration(books, v).and_then(case_of) {
            Some(EInvoiceCase::ReverseChargeFromUnregistered) => {}
            Some(EInvoiceCase::ImportOfServices) => return no(IMPORT_OF_SERVICES.to_owned()),
            Some(
                EInvoiceCase::SupplyToRegistered
                | EInvoiceCase::Export
                | EInvoiceCase::SupplyToUnregistered,
            )
            | None => {
                return no(
                    "the supplier is not an unregistered person, so this purchase is not the \
                     company's e-invoice"
                        .to_owned(),
                );
            }
        }
        if crate::delivery_address::is_recorded(v) {
            return no(
                "the purchase records an address of delivery, and no source read says how the \
                 recipient's own e-invoice gives one; report it on the portal"
                    .to_owned(),
            );
        }
        let status = self.rcm_self_invoice_status(id)?;
        let Some(issued) = status.issued else {
            return no(status.refusal.unwrap_or_else(|| {
                "the recipient's invoice of this reverse-charge purchase is not issued yet; issue \
                 it on the purchase first"
                    .to_owned()
            }));
        };
        if let Some(why) = status.altered {
            return no(why);
        }
        if let Err(why) = in_scope(
            EInvoiceCase::ReverseChargeFromUnregistered,
            issued.issued_on,
        ) {
            return no(why);
        }
        let payable = match payable_for(books, v)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Some(Outcome::Unsupported(u))),
        };
        Ok(Some(match document(books, v, &payable, &issued) {
            Ok(made) => Outcome::Value(made),
            Err(why) => Outcome::unsupported(WHAT, why),
        }))
    }

    /// The e-invoice records of `id` as they bear on its document now: as recorded, but without a
    /// cancelled IRN of an earlier, withdrawn recipient's invoice once a new one is issued.
    pub(crate) fn edoc_current(&self, id: VoucherId) -> Result<EDocStatus, ApiError> {
        let mut s = self.edoc_events_of(id)?;
        let Some(irn) = s.irn.as_ref().filter(|_| s.irn_cancelled_at.is_some()) else {
            return Ok(s);
        };
        if self.is_rcm_purchase(id)?
            && self
                .rcm_self_invoice_record(id)?
                .is_some_and(|now| now.serial != irn.document.doc_no)
        {
            s.irn = None;
            s.irn_cancelled_at = None;
            s.irn_cancel_reason = None;
        }
        Ok(s)
    }

    /// Why the recipient's invoice of `purchase` cannot be withdrawn: it has an active IRN.
    pub(crate) fn rcm_irn_holds(&self, purchase: VoucherId) -> Result<Option<String>, ApiError> {
        let s = self.edoc_events_of(purchase)?;
        Ok(s.irn.as_ref().filter(|_| s.irn_active()).map(|irn| {
            format!(
                "it has IRN {}; cancel the IRN on the IRP (within 24 hours of its Ack Date) and \
                 record that first",
                irn.irn
            )
        }))
    }

    /// Adds the active IRN, Ack No. and Ack Date of `purchase` under the page's number and date.
    pub(crate) fn add_irn_rows(
        &self,
        purchase: VoucherId,
        page: &mut ReportPage,
    ) -> Result<(), ApiError> {
        let s = self.edoc_events_of(purchase)?;
        let Some(irn) = s.irn.as_ref().filter(|_| s.irn_active()) else {
            return Ok(());
        };
        let at = irn.ack_at.to_offset(IST);
        let ack_date = format!(
            "{} {:02}:{:02}",
            crate::rcm_documents::dmy(at.date()),
            at.hour(),
            at.minute()
        );
        let rows = [
            ("IRN", irn.irn.clone()),
            ("Ack No.", irn.ack_no.to_string()),
            ("Ack Date", ack_date),
        ];
        // After the serial number and the date of issue.
        let after = page.rows.len().min(2);
        for (n, (label, value)) in rows.into_iter().enumerate() {
            page.rows
                .insert(after.saturating_add(n), vec![label.to_owned(), value]);
            page.styles.push(RowStyle::Plain);
        }
        Ok(())
    }

    /// The numbers of the recipient's invoices issued, each with its purchase.
    pub(crate) fn rcm_self_invoice_numbers(&self) -> Result<Vec<(String, VoucherId)>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(_) => return Ok(Vec::new()),
        };
        let mut out = Vec::new();
        for v in books.vouchers.values().filter(|v| is_rcm(books, v)) {
            if let Some(issued) = self.rcm_self_invoice_record(v.id)? {
                out.push((issued.serial, v.id));
            }
        }
        Ok(out)
    }

    /// The reverse-charge purchase whose recipient's invoice is numbered `number`; `Unsupported`
    /// when there is none or more than one. For the command line.
    ///
    /// # Errors
    /// [`ApiError::Store`] and [`ApiError::BadSetting`].
    pub fn rcm_purchase_of_invoice(&self, number: &str) -> Result<Outcome<VoucherId>, ApiError> {
        let number = number.trim();
        let own = self.rcm_self_invoice_numbers()?;
        let mut found = own
            .iter()
            .filter(|(serial, _)| serial.eq_ignore_ascii_case(number));
        Ok(match (found.next(), found.next()) {
            (Some((_, id)), None) => Outcome::Value(*id),
            (None, _) => Outcome::unsupported(
                "voucher",
                format!("no reverse-charge purchase has an invoice numbered {number}"),
            ),
            (Some(_), Some(_)) => Outcome::unsupported(
                "voucher",
                format!("more than one reverse-charge purchase has the invoice number {number}"),
            ),
        })
    }

    /// The report's rows for the reverse-charge purchases e-invoicing covers, dated `from` to
    /// `to`: by the date of the recipient's invoice, or the purchase's while none is issued.
    pub(crate) fn rcm_report_rows(
        &self,
        books: &Books,
        from: Date,
        to: Date,
    ) -> Result<Vec<EInvoiceRow>, ApiError> {
        let mut rows = Vec::new();
        for v in books.vouchers.values().filter(|v| is_rcm(books, v)) {
            let Some(case) = supplier_registration(books, v).and_then(case_of) else {
                continue;
            };
            let issued = self.rcm_self_invoice_record(v.id)?;
            let date = issued.as_ref().map_or(v.date, |i| i.issued_on);
            if date < from || date > to || in_scope(case, date).is_err() {
                continue;
            }
            let Some((section, detail)) = self.rcm_section(v)? else {
                continue;
            };
            rows.push(EInvoiceRow {
                voucher: v.id,
                number: issued.map_or_else(
                    || v.number.as_deref().unwrap_or_default().to_owned(),
                    |i| i.serial,
                ),
                date,
                party: v
                    .party
                    .and_then(|p| books.masters.ledgers.get(&p))
                    .map_or_else(String::new, |l| l.name.clone()),
                doc_type: DOC_TYPE,
                section,
                detail,
            });
        }
        Ok(rows)
    }

    /// The section of purchase `v` and its detail; `None` when it is not in the books and has no
    /// IRN.
    fn rcm_section(&self, v: &Voucher) -> Result<Option<(EInvoiceSection, String)>, ApiError> {
        let status = match self.edoc_status(v.id)? {
            Outcome::Value(s) => s,
            Outcome::Unsupported(u) => {
                return Ok(Some((EInvoiceSection::MissingInformation, u.reason)));
            }
        };
        Ok(match (&status.irn, status.irn_cancelled_at) {
            (Some(irn), Some(_)) => Some((EInvoiceSection::IrnCancelled, irn.irn.clone())),
            (Some(_), None) if !status.qr_mismatch.is_empty() => {
                Some((EInvoiceSection::Mismatch, status.qr_mismatch.join("; ")))
            }
            (Some(irn), None) => Some((EInvoiceSection::IrnGenerated, irn.irn.clone())),
            (None, _) if matches!(v.status, VoucherStatus::Cancelled | VoucherStatus::Optional) => {
                None
            }
            (None, _) => Some(match self.einvoice_document(v.id)? {
                Outcome::Value((_, json)) => {
                    crate::einvoice_exported::waiting_section(&status, &json)
                }
                Outcome::Unsupported(u) => (EInvoiceSection::MissingInformation, u.reason),
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::case_of;
    use ledgerly_gst::einvoice_scope::EInvoiceCase;
    use ledgerly_model::RegistrationType;

    // provenance: derived: Notification 04/2026-Central Tax, items (iii) and (iv): a supply
    // received "from an unregistered person", and "import of services". A registered supplier's
    // reverse-charge invoice is the supplier's own e-invoice under item (i).
    #[test]
    fn only_unregistered_and_overseas_suppliers_make_the_recipient_report() {
        assert_eq!(
            case_of(RegistrationType::Unregistered),
            Some(EInvoiceCase::ReverseChargeFromUnregistered)
        );
        assert_eq!(
            case_of(RegistrationType::Overseas),
            Some(EInvoiceCase::ImportOfServices)
        );
        for registered in [
            RegistrationType::Regular,
            RegistrationType::Composition,
            RegistrationType::Sez,
        ] {
            assert_eq!(case_of(registered), None);
        }
    }
}
