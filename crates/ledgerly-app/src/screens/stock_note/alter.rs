//! The draft a saved note or order opens as for alteration (round s33, mock states
//! `stock-note.alter` and `order.alter`; the rules are in [`crate::screens::stock_alter`]).

use crate::screens::godown_spread::spread_of;
use ledgerly_model::{BaseVoucherKind, Masters, Voucher};

use super::draft::{NOT_APPLICABLE, NoteDraft, NoteKind, NoteRow};
use crate::screens::stock_alter::{decimal_text, refusal};
use crate::screens::stock_journal::asks_godown;
use crate::screens::voucher_entry::format_entry_date;

/// What the refusals are for.
pub(super) const WHAT: &str = "altering this voucher on the note and order screen";

/// The note kind of base `base`, or `None` for a base the screen does not enter.
#[must_use]
pub(super) fn kind_of(base: BaseVoucherKind) -> Option<NoteKind> {
    match base {
        BaseVoucherKind::DeliveryNote => Some(NoteKind::DeliveryNote),
        BaseVoucherKind::ReceiptNote => Some(NoteKind::ReceiptNote),
        BaseVoucherKind::RejectionIn => Some(NoteKind::RejectionIn),
        BaseVoucherKind::RejectionOut => Some(NoteKind::RejectionOut),
        BaseVoucherKind::SalesOrder => Some(NoteKind::SalesOrder),
        BaseVoucherKind::PurchaseOrder => Some(NoteKind::PurchaseOrder),
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock => None,
    }
}

/// The draft of stored note or order `v` of `kind`, or why the screen's rows cannot hold it. The
/// caller checks that the draft builds `v` back exactly.
///
/// # Errors
/// Why the voucher does not open for alteration.
pub(super) fn draft_of(
    v: &Voucher,
    kind: NoteKind,
    masters: &Masters,
) -> Result<NoteDraft, String> {
    if let Some(why) = refusal(v) {
        return Err(why);
    }
    let Some(party) = v.party.and_then(|p| masters.ledgers.get(&p)) else {
        return Err("the voucher has no party in the masters".to_owned());
    };
    let mut draft = NoteDraft::new(kind, v.type_id, format_entry_date(v.date));
    draft.party = Some(party.id);
    draft.party_text.clone_from(&party.name);
    draft.rows.clear();
    for (i, line) in v.inventory_lines.iter().enumerate() {
        let n = i.saturating_add(1);
        let item = masters
            .stock_items
            .get(&line.item)
            .ok_or_else(|| format!("line {n}: the item is not in the masters"))?;
        if line.refs.billed.is_some() {
            // Round s111: an import can bring one in; this screen has one quantity to a line.
            return Err(format!(
                "line {n} is billed for another quantity than its actual one, which this screen \
                 does not show"
            ));
        }
        let mut row = NoteRow {
            item: Some(item.id),
            item_text: item.name.clone(),
            order_text: line.refs.order.clone().unwrap_or_default(),
            due_text: line.refs.due.map_or_else(String::new, format_entry_date),
            qty_text: decimal_text(line.qty.0),
            rate_text: decimal_text(line.rate.0),
            ..NoteRow::default()
        };
        if let Some(p) = &line.refs.preclose {
            row.preclose_text = decimal_text(p.qty.0);
            row.reason_text.clone_from(&p.reason);
        }
        if !kind.is_order() {
            row.tracking_text = line
                .refs
                .tracking
                .clone()
                .unwrap_or_else(|| NOT_APPLICABLE.to_owned());
            let Some(alloc) = line.godowns.first() else {
                return Err(format!("line {n} has no godown allocation"));
            };
            row.qty_text = decimal_text(alloc.qty.0);
            row.more = spread_of(masters, &line.godowns, Some(line.rate.0));
            if asks_godown(masters) {
                row.godown = Some(alloc.godown);
                row.godown_text = masters
                    .godowns
                    .get(&alloc.godown)
                    .map_or_else(String::new, |g| g.name.clone());
            }
            if let Some(b) = alloc.batch {
                let batch = masters
                    .batches
                    .get(&b)
                    .ok_or_else(|| format!("line {n}: the batch is not in the masters"))?;
                row.batch = Some(batch.id);
                row.batch_text.clone_from(&batch.name);
            }
        }
        draft.rows.push(row);
    }
    (*v.narration).clone_into(&mut draft.narration);
    if kind == NoteKind::DeliveryNote {
        draft.purpose = v.rare.delivery_purpose;
    }
    draft.keep_tail();
    Ok(draft)
}
