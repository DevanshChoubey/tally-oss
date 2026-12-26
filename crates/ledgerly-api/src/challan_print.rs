//! Printing a delivery note as a delivery challan, and a sales or purchase order (round s110).
//!
//! Rule 55(1)(vii) of the CGST Rules puts the tax rate and amount on a challan "where the
//! transportation is for supply to the consignee"
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-21), and
//! rule 55(1)(a) names the "supply of liquid gas where the quantity at the time of removal [...]
//! is not known", (b) job work, and (c) "transportation of goods for reasons other than by way of
//! supply". So:
//! * a note that posts tax prints the engine's tax, and is refused when the tax it posts differs,
//!   head by head (as its e-way bill is, [`crate::eway_note`]);
//! * a note for liquid gas that posts none prints the engine's tax, since it is a supply;
//! * any other note that posts none prints its taxable value and says that no tax is charged. The
//!   rule does not say whether goods sent on approval move for supply, so the note's own lines
//!   decide.

use ledgerly_core::format::format_inr;
use ledgerly_core::{DrCr, Outcome, Paise, StateCode};
use ledgerly_gst::compute::LineSource;
use ledgerly_gst::pack::load_pack;
use ledgerly_gst_formats::einvoice::EInvItem;
use ledgerly_model::{BaseVoucherKind, Books, DeliveryPurpose, Voucher, VoucherStatus};
use ledgerly_print::pdf::{
    LineTaxes, PrintedDocument, render_challan_pages, render_goods_pages, render_order_pages,
};
use ledgerly_print::setup::PrintSetup;
use ledgerly_print::template::PrintError;

use crate::einvoice::{item_sums, items_of};
use crate::error::ApiError;
use crate::eway_note::{Posted, posted_tax};
use crate::facade::Api;
use crate::gst::BUNDLED_RATE_PACK;
use crate::voucher_gst::compute_note_for;

/// The State the goods of `v` go to: its place of supply, else its party's State on its date.
fn destination(books: &Books, v: &Voucher) -> Option<StateCode> {
    v.place_of_supply.or_else(|| {
        let party = books.masters.ledgers.get(&v.party?)?.party_on(v.date)?;
        party.state.or(party.address.state)
    })
}

/// The tax of each item line of `v` as a supply by the company, and their sums as [`item_sums`]
/// gives them.
fn worked_out(
    books: &Books,
    v: &Voucher,
    who: &str,
) -> Result<(Vec<LineTaxes>, [Paise; 5]), String> {
    let mut supply = v.clone();
    supply.place_of_supply = destination(books, v);
    let named = |e: &dyn std::fmt::Display| format!("{who}: {e}");
    let pack = load_pack(BUNDLED_RATE_PACK).map_err(|e| named(&e))?;
    let breakup = match compute_note_for(books, &supply, &pack).map_err(|e| named(&e))? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(named(&u.reason)),
    };
    let items = items_of(books, &supply, &breakup).map_err(|e| named(&e))?;
    let sums = item_sums(&items).ok_or_else(|| format!("{who}: the item amounts overflow"))?;
    let mut placed: Vec<(usize, &EInvItem)> = Vec::with_capacity(items.len());
    for (line, item) in breakup.lines.iter().zip(&items) {
        let LineSource::Inventory { index } = line.source else {
            return Err(format!("{who}: a taxed line is not an item line"));
        };
        if item.cess != Paise::ZERO || item.state_cess != Paise::ZERO {
            return Err(format!("{who}: a challan with cess is not printed yet"));
        }
        placed.push((index, item));
    }
    placed.sort_by_key(|(index, _)| *index);
    let one_each = placed.len() == v.inventory_lines.len()
        && placed
            .iter()
            .enumerate()
            .all(|(at, (index, _))| at == *index);
    if !one_each {
        return Err(format!(
            "{who}: the tax was not worked out for every item line"
        ));
    }
    let taxes = placed
        .into_iter()
        .map(|(_, item)| LineTaxes {
            taxable: item.assessable,
            rate: ledgerly_core::Rate(item.gst_rate),
            cgst: item.cgst,
            sgst: item.sgst,
            igst: item.igst,
        })
        .collect();
    Ok((taxes, sums))
}

/// Checks that the tax `v` posts is the tax worked out, head by head.
fn check_posted(who: &str, posted: &Posted, sums: &[Paise; 5]) -> Result<(), String> {
    let [_, cgst, sgst, igst, _] = *sums;
    for (name, worked_out, typed) in [
        ("CGST", cgst, posted.cgst),
        ("SGST", sgst, posted.sgst),
        ("IGST", igst, posted.igst),
    ] {
        if worked_out != typed {
            return Err(format!(
                "{who}: the {name} posted is {} but the tax works out to {}; correct the tax \
                 lines of the note",
                format_inr(typed),
                format_inr(worked_out)
            ));
        }
    }
    Ok(())
}

/// Checks that a note with ledger lines posts to its party what the challan totals: a charge the
/// challan does not show would make its total another figure than the books'.
fn check_total(v: &Voucher, who: &str, total: Paise) -> Result<(), String> {
    if v.ledger_lines.is_empty() {
        return Ok(());
    }
    let too_large = || format!("{who}: the amounts are too large to add");
    let mut net: i64 = 0;
    for line in v.ledger_lines.iter().filter(|l| Some(l.ledger) == v.party) {
        let amount = line.amount.amount.get();
        net = match line.amount.side {
            DrCr::Dr => net.checked_add(amount),
            DrCr::Cr => net.checked_sub(amount),
        }
        .ok_or_else(too_large)?;
    }
    if net == total.get() {
        Ok(())
    } else {
        Err(format!(
            "{who}: its items and their tax come to {}, but it posts another amount to its party; \
             a charge other than the items is not printed on a challan yet",
            format_inr(total)
        ))
    }
}

/// The tax of each item line of delivery note `v` as its challan prints it, none when it charges
/// none; or why the challan is not printed.
fn challan_taxes(books: &Books, v: &Voucher) -> Result<Vec<LineTaxes>, String> {
    let who = format!(
        "Delivery note {}",
        v.number.as_deref().unwrap_or("not numbered")
    );
    let posted = posted_tax(books, v, &who)?;
    let gas = v.rare.delivery_purpose == Some(DeliveryPurpose::LiquidGas);
    if !posted.any && !gas {
        let value = v
            .inventory_lines
            .iter()
            .try_fold(Paise::ZERO, |sum, l| sum.checked_add(l.amount))
            .map_err(|e| format!("{who}: {e}"))?;
        check_total(v, &who, value)?;
        return Ok(Vec::new());
    }
    let (taxes, sums) = worked_out(books, v, &who)?;
    if posted.any {
        check_posted(&who, &posted, &sums)?;
        let [_, _, _, _, total] = sums;
        check_total(v, &who, total)?;
    }
    Ok(taxes)
}

impl Api {
    /// Renders delivery note, order, receipt note, rejection, stock journal or physical stock voucher
    /// `v` of kind `kind` with the company's own printed matter.
    pub(crate) fn render_stock_document(
        &self,
        books: &Books,
        v: &Voucher,
        kind: BaseVoucherKind,
        setup: &PrintSetup,
    ) -> Result<Result<PrintedDocument, PrintError>, ApiError> {
        let refuse = |reason| Ok(Err(PrintError::Unsupported { reason }));
        if crate::delivery_address::is_recorded(v) {
            return refuse(
                "the voucher records an address of delivery, which this print has no place for"
                    .to_owned(),
            );
        }
        let own = match self.letterhead(books, false)? {
            Ok(own) => own,
            Err(reason) => return refuse(reason),
        };
        match kind {
            BaseVoucherKind::DeliveryNote => {}
            BaseVoucherKind::ReceiptNote
            | BaseVoucherKind::RejectionIn
            | BaseVoucherKind::RejectionOut
            | BaseVoucherKind::StockJournal
            | BaseVoucherKind::PhysicalStock => {
                return Ok(render_goods_pages(v, books, &own, setup));
            }
            // An order, and any other kind, which the order's renderer refuses.
            BaseVoucherKind::SalesOrder
            | BaseVoucherKind::PurchaseOrder
            | BaseVoucherKind::Contra
            | BaseVoucherKind::Payment
            | BaseVoucherKind::Receipt
            | BaseVoucherKind::Journal
            | BaseVoucherKind::Sales
            | BaseVoucherKind::Purchase
            | BaseVoucherKind::CreditNote
            | BaseVoucherKind::DebitNote
            | BaseVoucherKind::Memorandum
            | BaseVoucherKind::ReversingJournal => {
                return Ok(render_order_pages(v, books, &own, setup));
            }
        }
        // A cancelled or optional note is refused by the renderer, before its tax matters.
        let taxes = match v.status {
            VoucherStatus::Cancelled | VoucherStatus::Optional => Vec::new(),
            VoucherStatus::Regular | VoucherStatus::PostDated => match challan_taxes(books, v) {
                Ok(taxes) => taxes,
                Err(reason) => return refuse(reason),
            },
        };
        Ok(render_challan_pages(v, books, &taxes, &own, setup))
    }
}
