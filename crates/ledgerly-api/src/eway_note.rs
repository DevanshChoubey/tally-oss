//! E-way bills of delivery notes (round s88): goods sent to another branch, to a job worker or on
//! a delivery challan move on the note, not on an invoice.
//!
//! The e-way bill system's document-type matrix lets an outward Delivery Challan (`CHL`) go with
//! Job Work, SKD/CKD/Lots, Recipient Not Known, For Own Use, Exhibition or Fairs, Line Sales and
//! Others, and takes an outward Supply only with a Tax Invoice or a Bill of Supply
//! (<https://docs.ewaybillgst.gov.in/apidocs/sub-docType-mapping.html>, read 2026-12-20; the codes
//! are on <https://docs.ewaybillgst.gov.in/apidocs/master-codes-list.html>, read the same day).
//! So the note is written as an outward Delivery Challan and the sub supply type is the user's
//! pick ([`NoteMovement`]): a branch with another GSTIN is Others, which asks for a description of
//! up to 20 characters (`subSupplyDesc`, the Generate page's schema). It is never read from the
//! party's name; round s94 adds that a note's purpose gives it where a source maps the two
//! ([`NoteMovement::from_purpose`]), and a sub supply type the user picks always wins. The sub supply types that go from Self to Self need the note's party to carry the
//! company's own GSTIN; job work and SKD/CKD/Lots need another GSTIN or an unregistered party. The
//! checks live in `ledgerly_gst_formats::ewb::validate_ewb`, which every bill passes.
//!
//! Tax. Rule 55(1) of the CGST Rules lists the taxable value on a delivery challan, and the tax
//! rate and amount "where the transportation is for supply to the consignee"
//! (<https://taxinformation.cbic.gov.in/content/html/tax_repository/gst/rules/cgst_rules/active/chapter6/rule55_v1.00.html>,
//! read 2026-12-20). So a note that posts no tax is written with its taxable value and no tax. A
//! note that posts to GST tax ledgers is written with the tax the engine works out for it as a
//! supply by the company, as for a sales invoice of the same lines, and is refused when the tax it
//! posts differs from that, head by head. Rule 138, Explanation 2, says the consignment value is
//! the value declared "in an invoice, a bill of supply or a delivery challan" and "includes the
//! central tax, State or Union territory tax, integrated tax and cess charged, if any, in the
//! document" (<https://taxinformation.cbic.gov.in/content/html/tax_repository/gst/rules/cgst_rules/active/chapter16/rule138_v1.00.html>,
//! read 2026-12-20): the total is the taxable value plus the tax the note posts, with no
//! round-off, since a note has none. The same Explanation leaves out exempt supplies of a document
//! that has both exempt and taxable lines; a note that posts tax on some lines and not others is
//! refused, because it does not say which are exempt.
//!
//! A delivery note is not a tax document: it never reaches GSTR-1 or GSTR-3B (the returns read
//! sales, purchase, credit and debit notes only), and the tax computed here is written to the
//! JSON alone, never stored.

use ledgerly_core::format::format_inr;
use ledgerly_core::{DrCr, Gstin, Outcome, Paise, VoucherId};
use ledgerly_gst::compute::TaxHeads;
use ledgerly_gst::pack::load_pack;
use ledgerly_gst_formats::einvoice::{
    DocType as EInvDocType, EInvItem, EInvParty, EInvTotals, EInvoice, SupplyType as EInvSupplyType,
};
use ledgerly_gst_formats::ewb::{DocType, SubSupplyType, Transport, ewb_to_json};
use ledgerly_model::{
    BaseVoucherKind, Books, DeliveryPurpose, RegistrationType, TaxLedgerKind, Voucher,
    VoucherStatus,
};

use crate::einvoice::{item_sums, items_of, party_block};
use crate::error::ApiError;
use crate::eway_bill::{Header, bill_with};
use crate::facade::Api;
use crate::gst::BUNDLED_RATE_PACK;
use crate::registration::{document_registration, with_documents};
use crate::registration_address::own_block;
use crate::voucher_gst::compute_note_for;

/// What the goods of a delivery note are moving for, as the user says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteMovement {
    /// The sub supply type. The user's pick; it is never worked out from the party.
    pub sub_supply: SubSupplyType,
    /// What the movement is, for [`SubSupplyType::Others`] (up to 20 characters); ignored for the
    /// others.
    pub description: Option<String>,
}

impl NoteMovement {
    /// The movement a delivery note's purpose gives (round s94), or `None` when no source maps
    /// the purpose to a sub supply type, so the user must choose.
    ///
    /// Only job work is mapped: rule 55(1)(b) of the CGST Rules lets a challan be issued for
    /// "transportation of goods for job work"
    /// (<https://taxinformation.cbic.gov.in/content/html/tax_repository/gst/rules/cgst_rules/active/chapter6/rule55_v1.00.html>,
    /// read 2026-12-20), and the e-way bill system's matrix gives the sub supply type Job Work
    /// the Delivery Challan (<https://docs.ewaybillgst.gov.in/apidocs/sub-docType-mapping.html>,
    /// read 2026-12-20). No page read ties supply on approval, liquid gas or the other cases to
    /// a sub supply type (an outward Supply takes only a tax invoice or a bill of supply, and
    /// the types a challan goes with are not those cases), so those three give none and the
    /// choice stays the user's. A choice the user made always wins over this.
    #[must_use]
    pub fn from_purpose(purpose: Option<DeliveryPurpose>) -> Option<NoteMovement> {
        match purpose? {
            DeliveryPurpose::JobWork => Some(NoteMovement {
                sub_supply: SubSupplyType::JobWork,
                description: None,
            }),
            DeliveryPurpose::SupplyOnApproval
            | DeliveryPurpose::LiquidGas
            | DeliveryPurpose::Other => None,
        }
    }
}

/// The sub supply types an outward Delivery Challan goes with, in the order the screens list
/// them: Others first (a branch with another GSTIN), then the rest of the matrix.
pub const NOTE_SUB_SUPPLIES: [SubSupplyType; 7] = [
    SubSupplyType::Others,
    SubSupplyType::ForOwnUse,
    SubSupplyType::JobWork,
    SubSupplyType::SkdCkd,
    SubSupplyType::LineSales,
    SubSupplyType::RecipientNotKnown,
    SubSupplyType::ExhibitionOrFairs,
];

/// The tax a note posts to its GST ledgers, by head.
pub(crate) struct Posted {
    pub(crate) cgst: Paise,
    pub(crate) sgst: Paise,
    pub(crate) igst: Paise,
    /// Whether the note posts to any GST ledger.
    pub(crate) any: bool,
}

/// The refusal of a line on a tax ledger an e-way bill and a printed challan have no place for.
fn tax_not_carried(who: &str, ledger: &str) -> String {
    format!(
        "{who} posts to {ledger}, which its e-way bill and its challan do not carry; take that line off the note"
    )
}

/// The refusal of a note to a party no source read covers.
fn party_not_covered(who: &str, label: &str, kind: &str) -> String {
    format!(
        "{who}: {label} is {kind}, and no source read says how a delivery note's e-way bill goes \
         to such a party, so none is made"
    )
}

/// The tax the note's ledger lines post: each line on a GST ledger must be a credit (a supply by
/// the company), and only CGST, SGST and IGST are read. Another kind of tax ledger is refused.
pub(crate) fn posted_tax(books: &Books, v: &Voucher, who: &str) -> Result<Posted, String> {
    let mut posted = Posted {
        cgst: Paise::ZERO,
        sgst: Paise::ZERO,
        igst: Paise::ZERO,
        any: false,
    };
    for line in &v.ledger_lines {
        let Some(tax) = books
            .masters
            .ledgers
            .get(&line.ledger)
            .and_then(|l| l.tax.as_ref())
        else {
            continue;
        };
        let head = match tax.kind {
            TaxLedgerKind::Cgst => &mut posted.cgst,
            TaxLedgerKind::Sgst => &mut posted.sgst,
            TaxLedgerKind::Igst => &mut posted.igst,
            TaxLedgerKind::Utgst => return Err(tax_not_carried(who, "a UTGST ledger")),
            TaxLedgerKind::Cess => return Err(tax_not_carried(who, "a cess ledger")),
            TaxLedgerKind::Tds => return Err(tax_not_carried(who, "a TDS ledger")),
            TaxLedgerKind::Tcs => return Err(tax_not_carried(who, "a TCS ledger")),
            TaxLedgerKind::Other => return Err(tax_not_carried(who, "another duty ledger")),
        };
        if line.amount.side != DrCr::Cr {
            return Err(format!(
                "{who} debits a tax ledger; a note's tax is credited as on a sale. Correct the \
                 note"
            ));
        }
        *head = head
            .checked_add(line.amount.amount)
            .map_err(|e| format!("{who}: {e}"))?;
        posted.any = true;
    }
    Ok(posted)
}

/// The company's block and the party's block of the note, or why the e-way bill cannot name them.
fn note_parties(books: &Books, v: &Voucher, who: &str) -> Result<(EInvParty, EInvParty), String> {
    // The note's own registration (round s110), never the latest of several.
    let reg = document_registration(books, v)
        .map_err(|e| format!("{who}: {e}"))?
        .filter(|r| r.effective_from <= v.date)
        .ok_or_else(|| {
            format!("{who}: the company has no GST registration in force on its date; add one")
        })?;
    let seller = own_block(books, reg).map_err(|e| format!("{who}: {e}"))?;
    let party = v
        .party
        .and_then(|p| books.masters.ledgers.get(&p))
        .ok_or_else(|| format!("{who} has no party; pick the branch or the job worker"))?;
    let details = party
        .party_on(v.date)
        .ok_or_else(|| format!("{who}: {} is not a party ledger", party.name))?;
    let label = format!("the party {}", party.name);
    let block = match details.registration {
        RegistrationType::Regular => {
            let gstin = details
                .gstin
                .clone()
                .ok_or_else(|| format!("{who}: {label} has no GSTIN; add it"))?;
            let state = gstin
                .state()
                .ok_or_else(|| format!("{who}: the GSTIN of {label} has no State code"))?;
            party_block(
                &label,
                party.name.clone(),
                Some(gstin),
                state,
                &details.address,
            )
        }
        RegistrationType::Unregistered | RegistrationType::Consumer => {
            let state = details
                .state
                .ok_or_else(|| format!("{who}: {label} has no State; add it"))?;
            party_block(&label, party.name.clone(), None, state, &details.address)
        }
        RegistrationType::Composition => {
            return Err(party_not_covered(who, &label, "a composition taxpayer"));
        }
        RegistrationType::Sez => {
            return Err(party_not_covered(who, &label, "an SEZ unit or developer"));
        }
        RegistrationType::Uin => {
            return Err(party_not_covered(who, &label, "a UIN holder"));
        }
        RegistrationType::Overseas => {
            return Err(party_not_covered(who, &label, "outside India"));
        }
    };
    Ok((seller, block.map_err(|e| format!("{who}: {e}"))?))
}

/// The items of a note that posts no tax: each line's taxable value is its amount, and no tax is
/// written (rule 55(1): the tax rate and amount are for a transport that is for supply).
fn plain_items(books: &Books, v: &Voucher, who: &str) -> Result<Vec<EInvItem>, String> {
    let mut items = Vec::new();
    for inv in &v.inventory_lines {
        let item = books
            .masters
            .stock_items
            .get(&inv.item)
            .ok_or_else(|| format!("{who}: an item is not in the masters"))?;
        let hsn = item
            .hsn
            .clone()
            .ok_or_else(|| format!("{who}: item {} has no HSN code; add it", item.name))?;
        let unit = books
            .masters
            .units
            .get(&inv.unit)
            .and_then(|u| u.uqc.clone())
            .ok_or_else(|| format!("{who}: the unit of item {} has no UQC code", item.name))?;
        if inv.refs.billed.is_some() {
            return Err(format!(
                "{who}: {}",
                crate::billed::no_eway_quantity(&item.name)
            ));
        }
        items.push(EInvItem {
            description: Some(item.name.clone()),
            is_service: hsn.as_str().starts_with("99"),
            hsn,
            quantity: Some(inv.qty.0),
            free_quantity: None,
            unit: Some(unit),
            unit_price: inv.rate.0,
            gross_amount: inv.amount,
            discount: Paise::ZERO,
            assessable: inv.amount,
            gst_rate: ledgerly_core::Decimal::ZERO,
            igst: Paise::ZERO,
            cgst: Paise::ZERO,
            sgst: Paise::ZERO,
            cess: Paise::ZERO,
            state_cess: Paise::ZERO,
            total: inv.amount,
        });
    }
    if items.is_empty() {
        return Err(format!("{who} has no item lines"));
    }
    Ok(items)
}

/// The items of a note that posts tax: the engine's tax per line, as for an invoice, and the note
/// refused when the tax it posts differs from the engine's, head by head, or does not follow the
/// States of the e-way bill (CGST and SGST within one State, IGST between two).
fn taxed_items(
    books: &Books,
    v: &Voucher,
    who: &str,
    posted: &Posted,
    same_state: bool,
) -> Result<Vec<EInvItem>, String> {
    if v.place_of_supply.is_none() {
        return Err(format!(
            "{who} posts tax but has no place of supply; set it so the tax can be checked"
        ));
    }
    let pack = load_pack(BUNDLED_RATE_PACK).map_err(|e| format!("{who}: {e}"))?;
    let breakup = match compute_note_for(books, v, &pack).map_err(|e| format!("{who}: {e}"))? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(format!("{who}: {}", u.reason)),
    };
    let (follows_states, named) = match breakup.heads {
        TaxHeads::Igst => (!same_state, "IGST"),
        TaxHeads::CgstSgst => (same_state, "CGST and SGST"),
        TaxHeads::CgstUtgst => (same_state, "CGST and UTGST"),
    };
    if !follows_states {
        return Err(format!(
            "{who}: its place of supply gives {named}, but the e-way bill goes between the States \
             of the company and the party; correct the place of supply"
        ));
    }
    let items = items_of(books, v, &breakup).map_err(|e| format!("{who}: {e}"))?;
    let rated = items.iter().filter(|i| !i.gst_rate.is_zero()).count();
    if rated != 0 && rated != items.len() {
        return Err(format!(
            "{who} has lines with tax and lines without; the value of exempt lines is left out \
             of an e-way bill and the note does not say which are exempt. Split the note"
        ));
    }
    let sums = item_sums(&items).ok_or_else(|| format!("{who}: the item amounts overflow"))?;
    let [_, cgst, sgst, igst, _] = sums;
    let heads = [
        ("CGST", cgst, posted.cgst),
        ("SGST", sgst, posted.sgst),
        ("IGST", igst, posted.igst),
    ];
    for (name, worked_out, typed) in heads {
        if worked_out != typed {
            return Err(format!(
                "{who}: the {name} posted is {} but the tax works out to {}; correct the tax \
                 lines of the note",
                format_inr(typed),
                format_inr(worked_out)
            ));
        }
    }
    Ok(items)
}

/// The description for `subSupplyDesc`: required for Others, left out for the rest.
fn description_of(movement: &NoteMovement, who: &str) -> Result<Option<String>, String> {
    match movement.sub_supply {
        SubSupplyType::Others => {
            let text = movement
                .description
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .ok_or_else(|| {
                    format!(
                        "{who}: say what the movement is (up to 20 characters) for Others, for \
                         example Branch transfer"
                    )
                })?;
            Ok(Some(text.to_owned()))
        }
        SubSupplyType::Supply
        | SubSupplyType::Import
        | SubSupplyType::Export
        | SubSupplyType::JobWork
        | SubSupplyType::ForOwnUse
        | SubSupplyType::JobWorkReturns
        | SubSupplyType::SalesReturn
        | SubSupplyType::SkdCkd
        | SubSupplyType::LineSales
        | SubSupplyType::RecipientNotKnown
        | SubSupplyType::ExhibitionOrFairs => Ok(None),
    }
}

/// The e-way bill JSON of delivery note `v`, or the reason it is not made (naming the note).
fn note_json(
    books: &Books,
    v: &Voucher,
    transport: &Transport,
    movement: &NoteMovement,
) -> Result<String, String> {
    let number = v
        .number
        .as_deref()
        .ok_or("the delivery note has no number yet")?;
    let kind = books.masters.voucher_types.get(&v.type_id).map(|t| t.base);
    if kind != Some(BaseVoucherKind::DeliveryNote) {
        return Err(format!("voucher {number} is not a delivery note"));
    }
    let who = format!("Delivery note {number}");
    match v.status {
        VoucherStatus::Cancelled => return Err(format!("{who} is cancelled")),
        VoucherStatus::Optional => {
            return Err(format!("{who}: {}", crate::einvoice::OPTIONAL));
        }
        VoucherStatus::Regular | VoucherStatus::PostDated => {}
    }
    if let Some(why) = crate::delivery_address::no_eway_json(books, v) {
        return Err(format!("{who}: {why}"));
    }
    let desc = description_of(movement, &who)?;
    let (seller, buyer) = note_parties(books, v, &who)?;
    let same_state = seller.state == buyer.state;
    let posted = posted_tax(books, v, &who)?;
    let items = if posted.any {
        taxed_items(books, v, &who, &posted, same_state)?
    } else {
        plain_items(books, v, &who)?
    };
    let sums = item_sums(&items).ok_or_else(|| format!("{who}: the item amounts overflow"))?;
    let [assessable, cgst, sgst, igst, total] = sums;
    let document = EInvoice {
        supply_type: EInvSupplyType::B2b,
        reverse_charge: false,
        ecom_gstin: None,
        igst_on_intra: false,
        doc_type: EInvDocType::Invoice,
        doc_no: number.to_owned(),
        doc_date: v.date,
        place_of_supply: buyer.state,
        ship_to: None,
        seller,
        buyer,
        items,
        totals: EInvTotals {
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
        },
        preceding: Vec::new(),
        export: None,
        ewb: None,
    };
    let header = Header {
        sub_supply_type: movement.sub_supply,
        sub_supply_desc: desc,
        doc_type: DocType::DeliveryChallan,
    };
    let bill = bill_with(&document, transport, header).map_err(|e| format!("{who}: {e}"))?;
    ewb_to_json(&bill).map_err(|e| format!("{who}: {e}"))
}

impl Api {
    /// The e-way bill JSON of delivery note `id` with Part B `transport`, as an outward Delivery
    /// Challan of the sub supply type `movement` names (see the module docs for the tax and the
    /// sub supply types).
    ///
    /// `Unsupported`, naming the note and what to do, when the voucher is not a delivery note, the
    /// sub supply type does not go with a Delivery Challan between these parties, the party or
    /// the company lacks an address, a PIN or a GSTIN, the tax the note posts differs from the
    /// engine's, or no source read settles the case.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`] and [`ApiError::Stale`] or [`ApiError::Store`] when the books
    /// cannot be read.
    pub fn delivery_note_eway_bill_json(
        &self,
        id: VoucherId,
        transport: &Transport,
        movement: &NoteMovement,
    ) -> Result<Outcome<String>, ApiError> {
        self.guard_see(crate::security::Facility::GstReturns)?;
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let v = books
            .vouchers
            .get(&id)
            .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
        Ok(match note_json(books, v, transport, movement) {
            Ok(json) => Outcome::Value(json),
            Err(why) => Outcome::unsupported("e-way bill of a delivery note", why),
        })
    }

    /// What the goods of delivery note `id` move for, when its note says (round s94).
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`] and [`ApiError::Stale`] or [`ApiError::Store`] when the books
    /// cannot be read.
    pub fn delivery_note_purpose(
        &self,
        id: VoucherId,
    ) -> Result<Outcome<Option<DeliveryPurpose>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let v = books
            .vouchers
            .get(&id)
            .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
        Ok(Outcome::Value(v.rare.delivery_purpose))
    }

    /// The saved, not cancelled delivery note numbered `number`; `Unsupported` when there is none
    /// or more than one.
    ///
    /// # Errors
    /// [`ApiError::Store`] and [`ApiError::Stale`].
    pub fn delivery_note_voucher(&self, number: &str) -> Result<Outcome<VoucherId>, ApiError> {
        self.delivery_note_voucher_of(number, None)
    }

    /// As [`Api::delivery_note_voucher`], of the company's GSTIN `own` when one is given: each
    /// GSTIN numbers its own challans.
    ///
    /// # Errors
    /// As [`Api::delivery_note_voucher`].
    pub fn delivery_note_voucher_of(
        &self,
        number: &str,
        own: Option<&Gstin>,
    ) -> Result<Outcome<VoucherId>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let wanted = number.trim();
        let found: Vec<VoucherId> = books
            .vouchers
            .values()
            .filter(|v| {
                v.status != VoucherStatus::Cancelled
                    && v.number.as_deref().map(str::trim) == Some(wanted)
                    && books.masters.voucher_types.get(&v.type_id).map(|t| t.base)
                        == Some(BaseVoucherKind::DeliveryNote)
            })
            .map(|v| v.id)
            .collect();
        Ok(
            match with_documents(books, found, own.map(Gstin::as_str)).as_slice() {
                [one] => Outcome::Value(*one),
                [] => Outcome::unsupported(
                    "voucher",
                    format!("no delivery note {wanted} in the books"),
                ),
                [_, _, ..] => Outcome::unsupported(
                    "voucher",
                    format!("more than one delivery note is numbered {wanted}"),
                ),
            },
        )
    }
}
