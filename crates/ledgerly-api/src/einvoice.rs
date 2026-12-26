//! A saved or drafted sales invoice as the IRP e-invoice JSON (INV-01).
//!
//! Every figure comes from the GST engine's per-line unrounded tax ([`compute_for`]); nothing is
//! computed here but the rounding of each item's heads to the paisa (half away from zero, as the
//! engine rounds a head total) and sums of those. A voucher whose item-wise heads do not add up to
//! the heads the voucher carries is `Unsupported` with the reason, never adjusted.
//!
//! Source of the shape: the NIC e-Invoice sandbox schema page,
//! <https://einv-apisandbox.nic.in/version1.03/generate-irn.html>, read 2026-11-26. No upload is
//! done (the product offers the same offline route, export then upload on the IRP bulk page:
//! <https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read 2026-11-26).
//!
//! Debit note raised on a customer (round s107): document type `DBN`, written like a credit note
//! with the invoice it raises in `RefDtls.PrecDocDtls` (schema page above, read 2026-12-21: the
//! type list is INV, CRN and DBN; `InvNo` and `InvDt` are "Reference of original invoice, if any"
//! and "Date of preceding invoice", the block is an array without a count; for a credit or debit
//! note the item tax values are not checked against rate and taxable value; every amount has a
//! minimum of 0, so the amounts stay positive). A price-rise line has no quantity: the schema's
//! `Qty` is optional and "mandatory for Goods and optional for Services", and the check of
//! `TotAmt` against quantity times unit price is withdrawn there, so a service line is written
//! with no `Qty` and `Unit`, `UnitPrice` 0 and `TotAmt` equal to the taxable value. A goods line
//! is written with `Qty` 0 (the schema's minimum), its unit code in `Unit` (mandatory for goods),
//! `UnitPrice` 0 and the same `TotAmt`. The portal's own acceptance of either is not observed.
//! Since round s111 a note on an export, on a supply to an SEZ or on a deemed export is a `DBN` of
//! its invoice's supply type, as GSTR-1 places it (`gstr1/debit.rs`). An exempt, nil-rated,
//! non-GST, reverse-charge or e-commerce operator note is refused, as no source read settles
//! them. An e-way bill for a debit note is refused: no goods move. So is a
//! note GSTR-1 leaves out (`ledgerly_gst::gstr1::customer_debit_invoice`, the return's own
//! check): one that names no single invoice in the books, or that differs from its invoice in
//! place of supply, tax heads or rate. An IRN for it would name a document neither return holds.
//!
//! Exports and supplies to an SEZ (round s23): the supply type follows the GST engine's line
//! classification (`classify_line`), which reads the supplier's IGST Act s.16(3) choice from
//! `Voucher::extra["gst_supply_option"]`: export with payment `EXPWP`, under bond or LUT
//! `EXPWOP`, SEZ with payment `SEZWP`, under bond or LUT `SEZWOP`. A direct export names the
//! buyer `URP` with state, place of supply 96 and PIN 999999 (schema validation 21, read
//! 2026-11-27; the product's export page, read 2026-11-28:
//! <https://help.tallysolutions.com/how-to-generate-e-invoices-for-export-transactions-tallyhelp/>).
//! `ExpDtls` comes from the voucher's export keys ([`EXPORT_SHIPPING_BILL_NO_KEY`] and the
//! others); the shipping bill number, its date and the port code go together, as the product
//! sends them only when all three are given.
//!
//! An address of delivery the voucher records is written to `ShipDtls` (round s111), or the document is
//! refused with the particulars it lacks (`delivery_address`).

use ledgerly_core::format::format_inr;
use ledgerly_core::{
    Date, Decimal, Gstin, Outcome, Paise, RoundingRule, VoucherId, round_rupees_to_paise,
};
use ledgerly_gst::classify::{SupplyKind, classify_line};
use ledgerly_gst::compute::{GstBreakup, LineSource, LineTax};
use ledgerly_gst::gstr1::{customer_debit_invoice, sales_invoices_named};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst::posted_tax::operator_of;
use ledgerly_gst_formats::einvoice::{
    DocType, EInvItem, EInvParty, EInvState, EInvTotals, EInvoice, ExportDetails, PrecedingDoc,
    SupplyType, einvoice_to_json, validate_einvoice,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, EcommerceSection, RegistrationType, TaxLedgerKind, Taxability,
    Voucher, VoucherStatus,
};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::BUNDLED_RATE_PACK;
use crate::registration::document_registration;
use crate::registration_address::own_block;
use crate::voucher_gst::compute_for;

pub use ledgerly_gst::classify::{
    EXPORT_COUNTRY_CODE_KEY, EXPORT_PORT_CODE_KEY, EXPORT_SERVICE_PLACE_KEY,
    EXPORT_SHIPPING_BILL_DATE_KEY, EXPORT_SHIPPING_BILL_NO_KEY,
};

impl Api {
    /// The e-invoice JSON of saved voucher `id`.
    ///
    /// A sales item invoice (`INV`), a credit note (`CRN`) or a debit note raised on a customer
    /// (`DBN`), the notes naming in `RefDtls` the invoice their reference points to, to a
    /// registered buyer maps; a debit note to a supplier, accounting invoices and unregistered
    /// buyers are `Unsupported` with the reason, and so is a document whose supplier, buyer or
    /// items lack what the schema requires. A reverse-charge purchase gives the e-invoice of the
    /// recipient's invoice issued for it (`rcm_einvoice`).
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`] when the voucher is not in the books, plus the errors of the
    /// GST engine and the rule pack.
    pub fn einvoice_json(&self, id: VoucherId) -> Result<Outcome<String>, ApiError> {
        self.guard_see(crate::security::Facility::GstReturns)?;
        if let Some(own) = self.rcm_einvoice(id)? {
            return Ok(own.map(|(_, json)| json));
        }
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let v = books
            .vouchers
            .get(&id)
            .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
        let Some(number) = v.number.as_deref() else {
            return Ok(Outcome::unsupported(
                "e-invoice",
                "the voucher has no number yet",
            ));
        };
        Ok(map(books, v, number)?.map_json())
    }

    /// Whether `draft` (a sales invoice not yet saved) would map to e-invoice JSON, so the
    /// invoice screen can say so before the save. The document number is a stand-in.
    ///
    /// # Errors
    /// As [`Api::einvoice_json`].
    pub fn einvoice_check(&self, draft: &Voucher) -> Result<Outcome<()>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(map(books, draft, "1")?.map_json().map(|_json| ()))
    }
}

impl Api {
    /// The mapped e-invoice of saved voucher `id` and its JSON, for recording what the IRP
    /// answered and for spotting a later change (round s23).
    pub(crate) fn einvoice_document(
        &self,
        id: VoucherId,
    ) -> Result<Outcome<(EInvoice, String)>, ApiError> {
        if let Some(own) = self.rcm_einvoice(id)? {
            return Ok(own);
        }
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let v = books
            .vouchers
            .get(&id)
            .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
        let Some(number) = v.number.as_deref() else {
            return Ok(Outcome::unsupported(
                "e-invoice",
                "the voucher has no number yet",
            ));
        };
        Ok(match map(books, v, number)?.0 {
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
            Outcome::Value(e) => match einvoice_to_json(&e) {
                Ok(json) => Outcome::Value((e, json)),
                Err(err) => Outcome::unsupported("e-invoice", err.to_string()),
            },
        })
    }
}

impl Api {
    /// The figures and parties of saved voucher `id` for its e-way bill (round s58): as
    /// [`Api::einvoice_document`], but a sale to an unregistered buyer or consumer maps too
    /// (its buyer has no GSTIN) and the e-invoice schema is not checked.
    pub(crate) fn ewb_document(&self, id: VoucherId) -> Result<Outcome<EInvoice>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let v = books
            .vouchers
            .get(&id)
            .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
        let Some(number) = v.number.as_deref() else {
            return Ok(Outcome::unsupported(
                "e-way bill",
                "the voucher has no number yet",
            ));
        };
        Ok(map_for(books, v, number, Purpose::EwayBill)?.0)
    }
}

/// The mapped document, or why there is none.
struct Mapped(Outcome<EInvoice>);

impl Mapped {
    fn map_json(self) -> Outcome<String> {
        match self.0 {
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
            Outcome::Value(e) => match einvoice_to_json(&e) {
                Ok(json) => Outcome::Value(json),
                Err(err) => Outcome::unsupported("e-invoice", err.to_string()),
            },
        }
    }
}

/// Why an optional voucher has no e-invoice and no e-way bill.
pub(crate) const OPTIONAL: &str = "the voucher is optional, so it is not in the books or the \
     returns; make it regular first";

fn no(reason: impl Into<String>) -> Mapped {
    Mapped(Outcome::unsupported("e-invoice", reason))
}

/// The document type of voucher `v`, or why it is not a supplier's e-invoice document.
///
/// A sales invoice is `INV`, a credit note `CRN` and a debit note raised on a customer `DBN`. A
/// debit note to a supplier is the purchase-side document (its party is the supplier, as voucher
/// tax and the original-invoice lookup read it), which the supplier, not the company, reports; it
/// is refused.
fn doc_type_of(books: &Books, v: &Voucher) -> Result<DocType, String> {
    // The portal would hold, and carry into GSTR-1, a document the books and the returns leave out.
    if v.status == VoucherStatus::Optional {
        return Err(OPTIONAL.to_owned());
    }
    let kind = books.masters.voucher_types.get(&v.type_id).map(|t| t.base);
    match kind {
        Some(BaseVoucherKind::Sales) => Ok(DocType::Invoice),
        Some(BaseVoucherKind::CreditNote) => Ok(DocType::CreditNote),
        Some(BaseVoucherKind::DebitNote) if v.rare.customer_debit_note => Ok(DocType::DebitNote),
        Some(BaseVoucherKind::DebitNote) => Err(
            "a debit note to a supplier is the purchase-side document (the party is the \
             supplier), so the supplier reports it and it is not the company's e-invoice"
                .to_owned(),
        ),
        Some(_) | None => Err(
            "only a sales invoice, a credit note or a debit note raised on a customer is an \
             e-invoice"
                .to_owned(),
        ),
    }
}

/// The text of `v`'s reference, when it has one.
fn reference_of(v: &Voucher) -> Option<&str> {
    v.reference
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
}

/// The invoice a note names in its reference, with its number and date as the books have them. It
/// is found as GSTR-1 finds it ([`sales_invoices_named`]): number without regard to case, and the
/// reference date when the note gives one.
///
/// A credit note that names no such invoice gives none (the schema's `RefDtls` is optional, so
/// nothing is guessed), and one that names several is refused, as it has to say which. A debit
/// note is tied to its one invoice by `debit_note_scope` before this.
fn preceding_of(
    books: &Books,
    v: &Voucher,
    doc_type: DocType,
) -> Result<Vec<PrecedingDoc>, String> {
    match doc_type {
        DocType::Invoice => return Ok(Vec::new()),
        DocType::CreditNote | DocType::DebitNote => {}
    }
    let Some(wanted) = reference_of(v) else {
        return Ok(Vec::new());
    };
    match sales_invoices_named(books, v, wanted, v.reference_date).as_slice() {
        [] => Ok(Vec::new()),
        [one] => Ok(vec![PrecedingDoc {
            number: one.number.as_deref().unwrap_or(wanted).trim().to_owned(),
            date: one.date,
        }]),
        many @ [_, _, ..] => Err(format!(
            "the note's reference {wanted} names {} sales invoices of this party; give the \
             invoice's date as the reference date",
            many.len()
        )),
    }
}

/// How a message names the debit note `v`.
fn note_name(v: &Voucher) -> String {
    v.number.as_deref().map_or_else(
        || "this debit note".to_owned(),
        |n| format!("debit note {n}"),
    )
}

/// Why a debit note on a customer is not mapped before its parties are read: reverse charge and
/// an e-commerce operator on the note are not settled by any source read (an operator on its
/// invoice is GSTR-1's refusal), and a reference date that is not the invoice's needs correcting.
fn debit_note_early(books: &Books, v: &Voucher) -> Option<String> {
    let who = note_name(v);
    if v.reverse_charge {
        return Some(format!(
            "{who} is on reverse charge, which no source read settles for a debit note; report \
             it on the portal"
        ));
    }
    if v.rare.ecommerce.is_some() {
        return Some(format!(
            "{who} is on a sale through an e-commerce operator, which no source read settles for \
             a debit note; report it on the portal"
        ));
    }
    let wanted = reference_of(v)?;
    let typed = v.reference_date?;
    // With one invoice of that number, say its date; GSTR-1's words cover every other case.
    match sales_invoices_named(books, v, wanted, None).as_slice() {
        [one] if one.date != typed => Some(format!(
            "{who} gives invoice {wanted} the date {typed}, but that invoice is dated {} in the \
             books; correct the reference date",
            one.date
        )),
        [] | [_] | [_, _, ..] => None,
    }
}

/// Why a debit note to a buyer of `kind` is not mapped. One to an SEZ or on an export is a `DBN` of
/// its supply type, as a credit note is a `CRN` of it (round s111): the schema page's supply types
/// and document types are independent lists, and the GSTN manual says that Table 9B's notes to
/// registered and to unregistered persons, export notes among the latter, are both filled from
/// e-invoices (section C; read 2026-12-25). The invoice it raises decides through GSTR-1.
fn debit_note_buyer(v: &Voucher, kind: BuyerKind) -> Option<String> {
    match kind {
        BuyerKind::Regular | BuyerKind::Sez | BuyerKind::Overseas => None,
        BuyerKind::Unregistered => Some(format!(
            "{} is to an unregistered buyer, who gets no e-invoice",
            note_name(v)
        )),
    }
}

/// Why a debit note on a customer is outside what is mapped, in the order a reader meets it: its
/// supply (reverse charge, operator), its buyer, then whatever makes GSTR-1 leave it out (its
/// lines, its invoice, and that invoice's place of supply, tax heads and rates), so that no IRN is
/// asked for a note that is in neither return.
fn debit_note_scope(
    books: &Books,
    v: &Voucher,
    purpose: Purpose,
    pack: &RulePack,
) -> Result<Outcome<Option<String>>, ApiError> {
    if let Some(why) = debit_note_early(books, v) {
        return Ok(Outcome::Value(Some(why)));
    }
    let registration = books.masters.party_of_document(v).map(|p| p.registration);
    if let Some(Ok(kind)) = registration.map(|r| buyer_kind(r, purpose))
        && let Some(why) = debit_note_buyer(v, kind)
    {
        return Ok(Outcome::Value(Some(why)));
    }
    Ok(Outcome::Value(
        customer_debit_invoice(books, v, pack)?.err().map(|reason| {
            format!(
                "GSTR-1 leaves this debit note out, so no e-invoice is written for it: {}",
                reason.strip_prefix("unsupported: ").unwrap_or(&reason)
            )
        }),
    ))
}

impl Api {
    /// Why voucher `id` has no e-way bill: it is a debit note raised on a customer, with which no
    /// goods move, or it is optional. `None` for any other voucher.
    pub(crate) fn no_ewb_reason(&self, id: VoucherId) -> Result<Option<String>, ApiError> {
        let Some(books) = self.cached_books()?.value() else {
            return Ok(None);
        };
        let Some(v) = books.vouchers.get(&id) else {
            return Ok(None);
        };
        if v.status == VoucherStatus::Optional {
            return Ok(Some(OPTIONAL.to_owned()));
        }
        let is_note = books.masters.voucher_types.get(&v.type_id).map(|t| t.base)
            == Some(BaseVoucherKind::DebitNote)
            && v.rare.customer_debit_note;
        Ok(is_note.then(|| format!("{} moves no goods, so it has no e-way bill", note_name(v))))
    }

    /// Why no e-way bill JSON is written for voucher `id` when its goods go to, or start from, another
    /// place than the parties' own (round s111, [`crate::delivery_address::no_eway_json`]). A bill made
    /// on the portal can still be recorded.
    pub(crate) fn ships_elsewhere(&self, id: VoucherId) -> Result<Option<String>, ApiError> {
        let Some(books) = self.cached_books()?.value() else {
            return Ok(None);
        };
        let voucher = books.vouchers.get(&id);
        Ok(voucher.and_then(|v| crate::delivery_address::no_eway_json(books, v)))
    }
}

/// Who the buyer is, as far as the supply type is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuyerKind {
    /// A registered regular taxpayer (`B2B`).
    Regular,
    /// An SEZ unit or developer (`SEZWP` or `SEZWOP`).
    Sez,
    /// A party outside India (`EXPWP` or `EXPWOP`).
    Overseas,
    /// An unregistered person or consumer: only for an e-way bill, written `URP`.
    Unregistered,
}

/// The kind of buyer of a `registration`, or why it is not mapped for `purpose`.
fn buyer_kind(registration: RegistrationType, purpose: Purpose) -> Result<BuyerKind, String> {
    Ok(match (registration, purpose) {
        (RegistrationType::Regular, _) => BuyerKind::Regular,
        (RegistrationType::Sez, _) => BuyerKind::Sez,
        (RegistrationType::Overseas, _) => BuyerKind::Overseas,
        (RegistrationType::Unregistered | RegistrationType::Consumer, Purpose::EwayBill) => {
            BuyerKind::Unregistered
        }
        (RegistrationType::Uin, Purpose::EInvoice | Purpose::EwayBill) => {
            // No source read says whether an e-invoice or an e-way bill covers a supply to a UIN
            // holder (the IRP schema's buyer GSTIN pattern, read 2026-12-20, names only a
            // 15-character GSTIN-shaped number or URP), so nothing is made.
            return Err(
                "not made: the buyer is a UIN holder, and no source read says whether an \
                 e-invoice or e-way bill covers a supply to one"
                    .to_owned(),
            );
        }
        (
            RegistrationType::Composition
            | RegistrationType::Unregistered
            | RegistrationType::Consumer,
            Purpose::EInvoice,
        )
        | (RegistrationType::Composition, Purpose::EwayBill) => {
            return Err(
                "not applicable: the buyer is not a registered regular taxpayer, an SEZ or a \
                 party outside India (B2C)"
                    .to_owned(),
            );
        }
    })
}

/// The seller, the buyer, the place of supply and the kind of buyer, or why the invoice is not
/// an e-invoice.
fn parties(
    books: &Books,
    v: &Voucher,
    purpose: Purpose,
) -> Result<(EInvParty, EInvParty, EInvState, BuyerKind), String> {
    if v.inventory_lines.is_empty() {
        return Err(
            "an accounting invoice has no items to list (ItemList needs HSN codes)".to_owned(),
        );
    }
    if v.reverse_charge {
        return Err("reverse charge is not mapped".to_owned());
    }
    let buyer = v
        .party
        .and_then(|p| books.masters.ledgers.get(&p))
        .ok_or("the invoice has no buyer")?;
    let details = buyer
        .party_on(v.date)
        .ok_or("the buyer is not a party ledger")?;
    let kind = buyer_kind(details.registration, purpose)?;
    // The invoice's own registration (round s110), never the latest of several.
    let reg = document_registration(books, v)?
        .filter(|r| r.effective_from <= v.date)
        .ok_or("the company has no GST registration in force on the invoice date")?;
    if let Some(reason) = ledgerly_gst::registration_type::invoice_across_change(books, v) {
        return Err(reason);
    }
    if reg.composition_on(v.date) {
        return Err("a composition taxpayer issues no tax invoice".to_owned());
    }
    let seller = own_block(books, reg)?;
    let who = format!("the buyer {}", buyer.name);
    if kind == BuyerKind::Overseas {
        // Validation 21: a direct export's recipient is URP, state and place of supply 96, PIN
        // 999999.
        let block = foreign_block(&who, buyer.name.clone(), &details.address)?;
        return Ok((seller, block, EInvState::OtherCountry, kind));
    }
    let pos = v
        .place_of_supply
        .ok_or("the invoice has no place of supply")?;
    if kind == BuyerKind::Unregistered {
        let block = unregistered_block(&who, buyer.name.clone(), &details, pos)?;
        return Ok((seller, block, EInvState::State(pos), kind));
    }
    let buyer_gstin = details
        .gstin
        .as_ref()
        .ok_or_else(|| format!("{who} has no GSTIN"))?;
    let buyer_state = buyer_gstin
        .state()
        .ok_or("the buyer's GSTIN has no state code")?;
    let buyer_block = party_block(
        &who,
        buyer.name.clone(),
        Some(buyer_gstin.clone()),
        buyer_state,
        &details.address,
    )?;
    Ok((seller, buyer_block, EInvState::State(pos), kind))
}

/// Whether the item of line `line` is exempt or nil-rated on `on` (its latest details not after
/// that day).
fn exempt_item(books: &Books, v: &Voucher, line: usize, on: Date) -> bool {
    v.inventory_lines
        .get(line)
        .and_then(|l| books.masters.stock_items.get(&l.item))
        .and_then(|item| {
            item.gst_history
                .iter()
                .filter(|h| h.effective_from <= on)
                .max_by_key(|h| h.effective_from)
        })
        .is_some_and(|h| match h.taxability {
            Taxability::Exempt | Taxability::NilRated => true,
            Taxability::Taxable | Taxability::NonGst => false,
        })
}

/// The `TranDtls.SupTyp` of a voucher to a buyer of `kind`: for a regular buyer `B2B`, or `DEXP`
/// when every line is a deemed export (round s111: it was written as `B2B`, which GSTR-1 reads as
/// Table 4 and not 6C), else the one zero-rated kind every item line classifies as (see the module
/// docs).
fn supply_type_of(
    books: &Books,
    v: &Voucher,
    kind: BuyerKind,
    pack: &RulePack,
) -> Result<Outcome<SupplyType>, ApiError> {
    if kind == BuyerKind::Unregistered {
        // An unregistered buyer is mapped only for an e-way bill, which does not write the
        // e-invoice supply type.
        return Ok(Outcome::Value(SupplyType::B2b));
    }
    let tos = books.masters.rate_day(v);
    let rules = match pack.for_time_of_supply(tos) {
        Outcome::Value(rules) => rules,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut found: Option<SupplyType> = None;
    for line in 0..v.inventory_lines.len() {
        let class = match classify_line(v, line, &books.masters, &rules)? {
            Outcome::Value(k) => k,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let regular = kind == BuyerKind::Regular;
        if !regular && exempt_item(books, v, line, tos) {
            // CGST Act s.31(3)(c): an exempt supply has a bill of supply, not the invoice that
            // Rule 48(4) puts on the e-invoice portal.
            return Ok(Outcome::unsupported(
                "e-invoice",
                format!(
                    "item line {} is an exempt or nil-rated export or SEZ supply, which has a \
                     bill of supply; it is not mapped",
                    line + 1
                ),
            ));
        }
        let this = match class {
            SupplyKind::DeemedExport if regular => SupplyType::Dexp,
            SupplyKind::Taxable
            | SupplyKind::Exempt
            | SupplyKind::NilRated
            | SupplyKind::NonGst
                if regular =>
            {
                SupplyType::B2b
            }
            SupplyKind::ExportWithPayment => SupplyType::Expwp,
            SupplyKind::ExportUnderLut => SupplyType::Expwop,
            SupplyKind::SezWithPayment => SupplyType::Sezwp,
            SupplyKind::SezUnderLut => SupplyType::Sezwop,
            SupplyKind::Taxable
            | SupplyKind::Exempt
            | SupplyKind::NilRated
            | SupplyKind::NonGst
            | SupplyKind::DeemedExport
            | SupplyKind::Advance => {
                return Ok(Outcome::unsupported(
                    "e-invoice",
                    format!(
                        "item line {} classifies as {class:?}, which is not a zero-rated export \
                         or SEZ supply; it is not mapped",
                        line + 1
                    ),
                ));
            }
        };
        match found {
            Some(earlier) if earlier != this => {
                return Ok(Outcome::unsupported(
                    "e-invoice",
                    format!(
                        "the item lines are of two supply types ({} and {}), and an e-invoice \
                         has one",
                        earlier.code(),
                        this.code()
                    ),
                ));
            }
            Some(_) | None => found = Some(this),
        }
    }
    Ok(match found {
        Some(t) => Outcome::Value(t),
        None => Outcome::unsupported("e-invoice", "the invoice has no item lines"),
    })
}

/// `ExpDtls` from the voucher's export keys: `None` when none is set, refused when they are set
/// on a supply that is not an export, when the shipping bill details are incomplete, or when the
/// date cannot be read. The country is the voucher's key when imported data set one, else, on an
/// export, the code of the party's Country: the product takes it from the party details
/// (help.tallysolutions.com/generate-e-invoices-for-export-transactions/, read 2026-11-29), and
/// the code is the e-invoice system's Country Codes master's ([`ledgerly_model::country`]). A
/// Country that is not a name of that list has no code and sends no `CntCode`, which the schema
/// leaves optional.
fn export_details(
    books: &Books,
    v: &Voucher,
    supply_type: SupplyType,
) -> Result<Option<ExportDetails>, String> {
    let get = |key: &str| {
        v.rare
            .extra
            .get(key)
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty())
    };
    let bill_no = get(EXPORT_SHIPPING_BILL_NO_KEY);
    let bill_date = get(EXPORT_SHIPPING_BILL_DATE_KEY);
    let port = get(EXPORT_PORT_CODE_KEY);
    let country = get(EXPORT_COUNTRY_CODE_KEY).or_else(|| {
        if !supply_type.is_export() {
            return None;
        }
        books
            .masters
            .party_of_document(v)
            .and_then(|p| ledgerly_model::country::country_code(&p.address.country))
            .map(str::to_owned)
    });
    if bill_no.is_none() && bill_date.is_none() && port.is_none() && country.is_none() {
        return Ok(None);
    }
    if !supply_type.is_export() {
        return Err(format!(
            "export details (shipping bill, port, country) are given but the supply is {}, \
             not an export",
            supply_type.code()
        ));
    }
    let missing: Vec<&str> = [
        ("the shipping bill number", bill_no.is_none()),
        ("the shipping bill date", bill_date.is_none()),
        ("the port code", port.is_none()),
    ]
    .into_iter()
    .filter_map(|(what, absent)| absent.then_some(what))
    .collect();
    if !missing.is_empty() && missing.len() < 3 {
        return Err(format!(
            "the shipping bill number, its date and the port code go together (all three or \
             none); missing {}",
            missing.join(", ")
        ));
    }
    let shipping_bill_date = match bill_date {
        None => None,
        Some(text) => {
            let format = time::macros::format_description!("[year]-[month]-[day]");
            Some(time::Date::parse(&text, &format).map_err(|_| {
                format!("the shipping bill date \"{text}\" is not a date as yyyy-mm-dd")
            })?)
        }
    };
    Ok(Some(ExportDetails {
        shipping_bill_no: bill_no,
        shipping_bill_date,
        port,
        refund_claim: None,
        currency: None,
        country,
    }))
}

/// The items' assessable value, CGST, SGST, IGST and total, each summed; `None` on overflow.
pub(crate) fn item_sums(items: &[EInvItem]) -> Option<[Paise; 5]> {
    let sum = |f: fn(&EInvItem) -> Paise| {
        items
            .iter()
            .try_fold(Paise::ZERO, |acc, i| acc.checked_add(f(i)))
            .ok()
    };
    Some([
        sum(|i| i.assessable)?,
        sum(|i| i.cgst)?,
        sum(|i| i.sgst)?,
        sum(|i| i.igst)?,
        sum(|i| i.total)?,
    ])
}

/// What a mapped document is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// The e-invoice itself: checked against the e-invoice schema.
    EInvoice,
    /// The figures and parties of an e-way bill (round s58): a buyer without a GSTIN is taken
    /// (written as `URP` by the e-way bill writer), and the e-invoice schema is not checked; the
    /// e-way bill writer checks its own.
    EwayBill,
}

fn map(books: &Books, v: &Voucher, doc_no: &str) -> Result<Mapped, ApiError> {
    map_for(books, v, doc_no, Purpose::EInvoice)
}

/// The GSTIN of the e-commerce operator the supply goes through (round s99), for `EcmGstin`. A
/// supply on which the operator pays the tax under CGST Act s.9(5) is refused: the operator issues
/// its invoice (Circular 167/23/2021-GST, answer 10, read 2026-12-20), not the seller.
fn operator_for(books: &Books, v: &Voucher) -> Result<Option<Gstin>, String> {
    match operator_of(books, v)? {
        None => Ok(None),
        Some((EcommerceSection::Collects52, gstin)) => Ok(Some(gstin)),
        Some((EcommerceSection::Pays95, _)) => Err(
            "the e-commerce operator pays the tax on this sale under section 9(5) and issues its invoice, so the seller has no e-invoice to make for it"
                .to_owned(),
        ),
    }
}

/// The `ExpDtls` and the `ShipDtls` of the document, each `None` when the voucher records nothing for
/// it.
fn optional_blocks(
    books: &Books,
    v: &Voucher,
    supply_type: SupplyType,
) -> Result<(Option<ExportDetails>, Option<EInvParty>), String> {
    Ok((
        export_details(books, v, supply_type)?,
        crate::delivery_address::ship_to(books, v)?,
    ))
}

fn map_for(books: &Books, v: &Voucher, doc_no: &str, purpose: Purpose) -> Result<Mapped, ApiError> {
    let doc_type = match doc_type_of(books, v) {
        Ok(t) => t,
        Err(why) => return Ok(no(why)),
    };
    let pack = load_pack(BUNDLED_RATE_PACK)?;
    if doc_type == DocType::DebitNote {
        match debit_note_scope(books, v, purpose, &pack)? {
            Outcome::Value(None) => {}
            Outcome::Value(Some(why)) => return Ok(no(why)),
            Outcome::Unsupported(u) => return Ok(Mapped(Outcome::Unsupported(u))),
        }
    }
    let ecom_gstin = match operator_for(books, v) {
        Ok(g) => g,
        Err(why) => return Ok(no(why)),
    };
    let (seller, buyer, place_of_supply, buyer_kind) = match parties(books, v, purpose) {
        Ok(p) => p,
        Err(why) => return Ok(no(why)),
    };
    let breakup = match compute_for(books, v, &pack)? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(Mapped(Outcome::Unsupported(u))),
    };
    let supply_type = match supply_type_of(books, v, buyer_kind, &pack)? {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => return Ok(Mapped(Outcome::Unsupported(u))),
    };
    let (export, ship_to) = match optional_blocks(books, v, supply_type) {
        Ok(blocks) => blocks,
        Err(why) => return Ok(no(why)),
    };
    let (items, preceding) = match (
        items_of(books, v, &breakup),
        preceding_of(books, v, doc_type),
    ) {
        (Ok(items), Ok(preceding)) => (items, preceding),
        (Err(why), _) | (Ok(_), Err(why)) => return Ok(no(why)),
    };
    let Some([assessable, cgst, sgst, igst, items_total]) = item_sums(&items) else {
        return Ok(no("the item amounts overflow"));
    };
    if let Some(why) = disagrees_with_stored(v, cgst, sgst, igst) {
        return Ok(no(why));
    }
    let round_off = v.gst.as_ref().map_or(breakup.round_off, |g| g.round_off);
    let Ok(total) = items_total.checked_add(round_off) else {
        return Ok(no("the invoice total overflows"));
    };
    let totals = EInvTotals {
        assessable,
        cgst,
        sgst,
        igst,
        cess: Paise::ZERO,
        state_cess: Paise::ZERO,
        discount: Paise::ZERO,
        other_charges: Paise::ZERO,
        round_off,
        total,
    };
    let e = EInvoice {
        supply_type,
        reverse_charge: false,
        ecom_gstin,
        igst_on_intra: false,
        doc_type,
        doc_no: doc_no.to_owned(),
        doc_date: v.date,
        seller,
        buyer,
        place_of_supply,
        ship_to,
        items,
        totals,
        preceding,
        export,
        ewb: None,
    };
    Ok(checked(e, purpose))
}

/// `e` as a mapped document, checked against the e-invoice schema unless it is for an e-way bill.
fn checked(e: EInvoice, purpose: Purpose) -> Mapped {
    if purpose == Purpose::EwayBill {
        return Mapped(Outcome::Value(e));
    }
    match validate_einvoice(&e) {
        Ok(()) => Mapped(Outcome::Value(e)),
        Err(errs) => {
            let why: Vec<String> = errs.iter().map(ToString::to_string).collect();
            no(why.join("; "))
        }
    }
}

/// The buyer block of an unregistered buyer or consumer, for an e-way bill only (round s58). The
/// e-way bill system's Generate page (read 2026-12-08): "In case of unregistered person involved
/// in the transaction, pass URP"; toStateCode is the State of supply and the tax heads follow the
/// from and to State codes, so the buyer's State must be the place of supply.
fn unregistered_block(
    who: &str,
    name: String,
    details: &ledgerly_model::PartyDetails,
    pos: ledgerly_core::StateCode,
) -> Result<EInvParty, String> {
    let state = details
        .state
        .ok_or_else(|| format!("{who} has no State (the e-way bill's toStateCode)"))?;
    if state != pos {
        return Err(format!(
            "{who} is in State {} but the invoice's place of supply is {}; an e-way bill with a \
             separate ship-to place is not written",
            state.get(),
            pos.get()
        ));
    }
    party_block(who, name, None, state, &details.address)
}

/// One `SellerDtls` or `BuyerDtls` block. The address lines map as the first line to `Addr1`,
/// the last to `Loc` (the place) and any between to `Addr2`; fewer than two lines or no PIN
/// cannot be written to the schema and are refused, never invented. `gstin` is `None` only for
/// an unregistered buyer of an e-way bill.
pub(crate) fn party_block(
    who: &str,
    name: String,
    gstin: Option<ledgerly_core::Gstin>,
    state: ledgerly_core::StateCode,
    address: &Address,
) -> Result<EInvParty, String> {
    let lines: Vec<&str> = address
        .lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
        return Err(format!("{who} has no address (Addr1 and Loc are required)"));
    };
    if lines.len() < 2 {
        return Err(format!(
            "{who} has one address line; the schema needs a street line and a place (Loc)"
        ));
    }
    let middle: Vec<&str> = lines
        .get(1..lines.len().saturating_sub(1))
        .unwrap_or_default()
        .to_vec();
    let Some(pin) = address
        .pincode
        .as_deref()
        .and_then(|p| p.trim().parse::<u32>().ok())
    else {
        return Err(format!("{who} has no PIN code (Pin is required)"));
    };
    Ok(EInvParty {
        gstin,
        legal_name: name,
        trade_name: None,
        address1: (*first).to_owned(),
        address2: if middle.is_empty() {
            None
        } else {
            Some(middle.join(", "))
        },
        location: (*last).to_owned(),
        pin,
        state: EInvState::State(state),
        phone: None,
        email: None,
    })
}

/// The `BuyerDtls` block of a party outside India: `URP`, state 96 and PIN 999999
/// (validation 21); the address lines map as in [`party_block`].
fn foreign_block(who: &str, name: String, address: &Address) -> Result<EInvParty, String> {
    let lines: Vec<&str> = address
        .lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
        return Err(format!("{who} has no address (Addr1 and Loc are required)"));
    };
    if lines.len() < 2 {
        return Err(format!(
            "{who} has one address line; the schema needs a street line and a place (Loc)"
        ));
    }
    let middle: Vec<&str> = lines
        .get(1..lines.len().saturating_sub(1))
        .unwrap_or_default()
        .to_vec();
    Ok(EInvParty {
        gstin: None,
        legal_name: name,
        trade_name: None,
        address1: (*first).to_owned(),
        address2: if middle.is_empty() {
            None
        } else {
            Some(middle.join(", "))
        },
        location: (*last).to_owned(),
        pin: 999_999,
        state: EInvState::OtherCountry,
        phone: None,
        email: None,
    })
}

/// The items, one per engine line, each head rounded to the paisa.
pub(crate) fn items_of(
    books: &Books,
    v: &Voucher,
    breakup: &GstBreakup,
) -> Result<Vec<EInvItem>, String> {
    let mut items = Vec::new();
    for line in &breakup.lines {
        let LineSource::Inventory { index } = line.source else {
            return Err("a line that is not an item line".to_owned());
        };
        let inv = v
            .inventory_lines
            .get(index)
            .ok_or("an item line is missing")?;
        items.push(item_of(books, v, inv, line)?);
    }
    if items.is_empty() {
        return Err("the invoice has no taxable item".to_owned());
    }
    Ok(items)
}

/// The item of engine line `line`, which is item line `inv` of `v`.
fn item_of(
    books: &Books,
    v: &Voucher,
    inv: &ledgerly_model::InventoryLine,
    line: &LineTax,
) -> Result<EInvItem, String> {
    let item = books
        .masters
        .stock_items
        .get(&inv.item)
        .ok_or("an item is not in the masters")?;
    let hsn = item
        .hsn
        .clone()
        .ok_or_else(|| format!("item {} has no HSN code", item.name))?;
    let is_service = hsn.as_str().starts_with("99");
    // A price-rise line of a debit note has no quantity and no rate, an amount only.
    let price_rise = v.rare.customer_debit_note && inv.qty.0.is_zero() && inv.rate.0.is_zero();
    // A price-rise line of a service has no quantity or unit (optional for services); one of
    // goods has quantity 0 and its unit code (mandatory for goods).
    let unit = if price_rise && is_service {
        None
    } else {
        Some(
            books
                .masters
                .units
                .get(&inv.unit)
                .and_then(|u| u.uqc.clone())
                .ok_or_else(|| format!("the unit of item {} has no UQC code", item.name))?,
        )
    };
    if !line.utgst.is_zero() {
        return Err("UTGST has no field in the schema".to_owned());
    }
    if !line.cess.is_zero() {
        return Err("cess is not mapped".to_owned());
    }
    let round = |d: Decimal| round_rupees_to_paise(d, RoundingRule::HalfUpToPaise);
    let (quantity, free_quantity) = crate::billed::einvoice_quantities(inv, &item.name)?;
    let gross = if price_rise {
        line.taxable
    } else {
        round(
            quantity
                .checked_mul(inv.rate.0)
                .ok_or("the line amount overflows")?,
        )
        .map_err(|e| e.to_string())?
    };
    let discount = gross.checked_sub(line.taxable).map_err(|e| e.to_string())?;
    if discount.get() < 0 {
        return Err(format!(
            "item {}: the taxable value is more than quantity times rate",
            item.name
        ));
    }
    let cgst = round(line.cgst).map_err(|e| e.to_string())?;
    let sgst = round(line.sgst).map_err(|e| e.to_string())?;
    let igst = round(line.igst).map_err(|e| e.to_string())?;
    let total = [cgst, sgst, igst]
        .into_iter()
        .try_fold(line.taxable, Paise::checked_add)
        .map_err(|e| e.to_string())?;
    Ok(EInvItem {
        description: Some(item.name.clone()),
        is_service,
        hsn,
        quantity: (!(price_rise && is_service)).then_some(quantity),
        free_quantity,
        unit,
        unit_price: inv.rate.0,
        gross_amount: gross,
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

/// When the voucher carries its heads and the item-wise rounded heads do not add up to them, the
/// reason. The invoice is then not mapped: the schema wants the items to add to the totals.
fn disagrees_with_stored(v: &Voucher, cgst: Paise, sgst: Paise, igst: Paise) -> Option<String> {
    let gst = v.gst.as_ref()?;
    let stored = |kinds: &[TaxLedgerKind]| {
        gst.lines
            .iter()
            .filter(|l| kinds.contains(&l.kind))
            .try_fold(Paise::ZERO, |acc, l| acc.checked_add(l.tax))
    };
    let pairs = [
        ("CGST", cgst, stored(&[TaxLedgerKind::Cgst])),
        ("SGST", sgst, stored(&[TaxLedgerKind::Sgst])),
        ("IGST", igst, stored(&[TaxLedgerKind::Igst])),
    ];
    pairs
        .into_iter()
        .find_map(|(head, items, total)| match total {
            Ok(total) if total == items => None,
            Ok(total) => Some(format!(
                "the items' {head} adds to {} but the voucher's {head} is {}; \
             the schema needs them equal",
                format_inr(items),
                format_inr(total)
            )),
            Err(_) => Some(format!("the voucher's {head} overflows")),
        })
}
