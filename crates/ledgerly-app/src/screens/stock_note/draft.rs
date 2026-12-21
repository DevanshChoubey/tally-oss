//! A delivery note, receipt note or rejection as typed, and the voucher it builds (round s25).
//!
//! The head is the date and the party; each row is an item, its tracking number, its godown
//! (asked only when the company has more than one), a quantity and a rate. A row's amount is its
//! quantity at its rate, worked out as on the stock journal ([`crate::screens::stock_journal::row_amount`]);
//! the note's total comes from the model ([`ledgerly_model::validate::inventory_total`]), and the
//! engine checks the tracking numbers again when it posts the note (rule C4).
//!
//! Sales and purchase orders share the screen (round s25): an order's row is an item, its Order
//! No. and Due on date, a quantity and a rate, with no godown and no tracking number, since an
//! order moves no stock (<https://help.tallysolutions.com/sales-order-tally/>, read 2026-11-29).
//! A delivery or receipt note's row may name the party's pending order it delivers against
//! (<https://help.tallysolutions.com/delivery-note/>, read 2026-11-29).
//!
//! An item kept in batches takes its batch on the row (round s27; sales with batches,
//! <https://help.tallysolutions.com/sales-with-batches/>, and purchase with batches,
//! <https://help.tallysolutions.com/purchase-with-batches/>, read 2026-11-30: "Select an active
//! Batch or create a New Number"). Goods coming in (a receipt note, a rejection in) may name a
//! new batch number, created when the note is saved with the dates typed for it; goods going out
//! name a batch that exists. One row is one batch: a line from two batches is two rows.

use ledgerly_core::{
    BatchId, Date, FinancialYear, GodownId, LedgerId, Paise, Qty, Rate, StockItemId, VoucherTypeId,
};
use ledgerly_model::{
    BaseVoucherKind, Batch, DeliveryPurpose, GodownAllocation, InventoryLine, LineRefs, Masters,
    Preclose, StockItem, Voucher, VoucherMode, VoucherStatus,
};
use thiserror::Error;

use crate::screens::batch_line;
use crate::screens::godown_spread::SpreadAlloc;
use crate::screens::gstin_choice::GstinChoice;
use crate::screens::stock_journal::{JournalRow, asks_godown, number, row_amount};
use crate::screens::voucher_entry::{UNASSIGNED_VOUCHER_ID, parse_entry_date};

/// What the tracking box holds when the line carries no tracking number: the product's Not
/// Applicable (the delivery note and receipt note pages, read 2026-11-29).
pub const NOT_APPLICABLE: &str = "Not Applicable";

/// The four notes and the two orders of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    /// Goods delivered to a customer before the sales invoice.
    DeliveryNote,
    /// Goods received from a supplier before the purchase invoice.
    ReceiptNote,
    /// Goods a customer returns.
    RejectionIn,
    /// Goods returned to a supplier.
    RejectionOut,
    /// Goods a customer orders (round s25).
    SalesOrder,
    /// Goods ordered from a supplier (round s25).
    PurchaseOrder,
}

impl NoteKind {
    /// The voucher kind it posts.
    #[must_use]
    pub fn base(self) -> BaseVoucherKind {
        match self {
            NoteKind::DeliveryNote => BaseVoucherKind::DeliveryNote,
            NoteKind::ReceiptNote => BaseVoucherKind::ReceiptNote,
            NoteKind::RejectionIn => BaseVoucherKind::RejectionIn,
            NoteKind::RejectionOut => BaseVoucherKind::RejectionOut,
            NoteKind::SalesOrder => BaseVoucherKind::SalesOrder,
            NoteKind::PurchaseOrder => BaseVoucherKind::PurchaseOrder,
        }
    }

    /// The kind's name, as the mock's `STOCK_NOTE` writes it.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            NoteKind::DeliveryNote => "Delivery Note",
            NoteKind::ReceiptNote => "Receipt Note",
            NoteKind::RejectionIn => "Rejection In",
            NoteKind::RejectionOut => "Rejection Out",
            NoteKind::SalesOrder => "Sales Order",
            NoteKind::PurchaseOrder => "Purchase Order",
        }
    }

    /// `true` for a rejection, whose tracking number is one of the party's notes.
    #[must_use]
    pub fn is_rejection(self) -> bool {
        match self {
            NoteKind::RejectionIn | NoteKind::RejectionOut => true,
            NoteKind::DeliveryNote
            | NoteKind::ReceiptNote
            | NoteKind::SalesOrder
            | NoteKind::PurchaseOrder => false,
        }
    }

    /// `true` for the sales side (a delivery note, a rejection in and a sales order).
    #[must_use]
    pub fn is_sales(self) -> bool {
        match self {
            NoteKind::DeliveryNote | NoteKind::RejectionIn | NoteKind::SalesOrder => true,
            NoteKind::ReceiptNote | NoteKind::RejectionOut | NoteKind::PurchaseOrder => false,
        }
    }

    /// `true` for a sales or purchase order, whose rows carry an Order No. and a Due on date and
    /// move no stock.
    #[must_use]
    pub fn is_order(self) -> bool {
        match self {
            NoteKind::SalesOrder | NoteKind::PurchaseOrder => true,
            NoteKind::DeliveryNote
            | NoteKind::ReceiptNote
            | NoteKind::RejectionIn
            | NoteKind::RejectionOut => false,
        }
    }

    /// `true` when a line against a sales order may pre-close the rest of it (round s27): the
    /// pre-close sales order page (<https://help.tallysolutions.com/pre-close-sales-order/>, read
    /// 2026-12-01) shows a Pre-Close Quantity on a delivery note; no page read shows one on a
    /// receipt note or a rejection.
    #[must_use]
    pub fn takes_preclose(self) -> bool {
        match self {
            NoteKind::DeliveryNote => true,
            NoteKind::ReceiptNote
            | NoteKind::RejectionIn
            | NoteKind::RejectionOut
            | NoteKind::SalesOrder
            | NoteKind::PurchaseOrder => false,
        }
    }

    /// `true` for goods coming in (a receipt note, a rejection in), whose rows may name a new
    /// batch number (round s27).
    #[must_use]
    pub fn takes_new_batches(self) -> bool {
        match self {
            NoteKind::ReceiptNote | NoteKind::RejectionIn => true,
            NoteKind::DeliveryNote
            | NoteKind::RejectionOut
            | NoteKind::SalesOrder
            | NoteKind::PurchaseOrder => false,
        }
    }

    /// `true` for a delivery or receipt note, whose rows may be made against an order.
    #[must_use]
    pub fn fulfils_orders(self) -> bool {
        match self {
            NoteKind::DeliveryNote | NoteKind::ReceiptNote => true,
            NoteKind::RejectionIn
            | NoteKind::RejectionOut
            | NoteKind::SalesOrder
            | NoteKind::PurchaseOrder => false,
        }
    }
}

/// One row, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NoteRow {
    /// The item, once picked.
    pub item: Option<StockItemId>,
    /// The text in the item field.
    pub item_text: String,
    /// The tracking number, or [`NOT_APPLICABLE`].
    pub tracking_text: String,
    /// The Order No.: an order's own, or the order a delivery or receipt note line is against
    /// (blank or [`NOT_APPLICABLE`] for none).
    pub order_text: String,
    /// An order line's Due on date, `dd-mm-yyyy`; blank for none.
    pub due_text: String,
    /// The godown, once picked.
    pub godown: Option<GodownId>,
    /// The text in the godown field.
    pub godown_text: String,
    /// The quantity, in the item's unit.
    pub qty_text: String,
    /// The rate per unit, in rupees.
    pub rate_text: String,
    /// The existing batch, once picked; `None` with a name in `batch_text` is a new batch
    /// (round s27).
    pub batch: Option<BatchId>,
    /// The text in the batch field: the query, the picked batch's name or a new batch number.
    pub batch_text: String,
    /// A new batch's manufacturing date, `dd-mm-yyyy`; empty for none.
    pub mfg_text: String,
    /// A new batch's expiry date, `dd-mm-yyyy`; empty for none.
    pub expiry_text: String,
    /// The Pre-Close Quantity of a delivery note line against an order (round s27); empty for
    /// none.
    pub preclose_text: String,
    /// The Reason for Pre-Close of that line.
    pub reason_text: String,
    /// The line's further godown allocations, under the row (round s34); the row's own godown,
    /// batch and quantity are the first.
    pub more: Vec<SpreadAlloc>,
}

impl NoteRow {
    /// `true` when nothing is typed in the row.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.item.is_none()
            && self.godown.is_none()
            && self.batch.is_none()
            && self.more.is_empty()
            && [
                &self.item_text,
                &self.tracking_text,
                &self.order_text,
                &self.due_text,
                &self.godown_text,
                &self.qty_text,
                &self.rate_text,
                &self.batch_text,
                &self.mfg_text,
                &self.expiry_text,
                &self.preclose_text,
                &self.reason_text,
            ]
            .iter()
            .all(|t| t.trim().is_empty())
    }

    /// The row as the stock journal's, whose amount rule it shares.
    fn as_journal(&self) -> JournalRow {
        JournalRow {
            item: self.item,
            item_text: self.item_text.clone(),
            godown: self.godown,
            godown_text: self.godown_text.clone(),
            qty_text: self.qty_text.clone(),
            rate_text: self.rate_text.clone(),
            ..JournalRow::default()
        }
    }

    /// The amount of the row, or what is wrong.
    ///
    /// # Errors
    /// What is missing or does not read.
    pub fn amount(&self, masters: &Masters) -> Result<Paise, String> {
        row_amount(masters, &self.as_journal())
    }
}

/// Why the typed note does not build a voucher.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NoteError {
    /// The date does not read as a date of the year.
    #[error("date: {0}")]
    Date(String),
    /// No party is picked.
    #[error("party: choose the party")]
    Party,
    /// A row is incomplete or does not read.
    #[error("inventory line {line}: {reason}")]
    Line {
        /// The line, from 1.
        line: usize,
        /// What is wrong.
        reason: String,
    },
    /// No row is typed.
    #[error("enter at least one item")]
    Empty,
}

/// A note being entered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteDraft {
    /// The kind of note.
    pub kind: NoteKind,
    /// The voucher type.
    pub type_id: VoucherTypeId,
    /// Date text, `dd-mm-yyyy`.
    pub date_text: String,
    /// The party, once picked.
    pub party: Option<LedgerId>,
    /// The text in the party field.
    pub party_text: String,
    /// The rows; the last is always blank.
    pub rows: Vec<NoteRow>,
    /// The narration.
    pub narration: String,
    /// What the goods of a delivery note move for (round s94): the row of GSTR-1 Table 13 its
    /// challan is counted in. `None` for no answer, and always for the other kinds.
    pub purpose: Option<DeliveryPurpose>,
    /// Which of the company's GSTINs a delivery note belongs to (round s110).
    pub registration: GstinChoice,
}

impl NoteDraft {
    /// An empty note of `kind` and `type_id` dated `date_text`.
    #[must_use]
    pub fn new(kind: NoteKind, type_id: VoucherTypeId, date_text: String) -> Self {
        Self {
            kind,
            type_id,
            date_text,
            party: None,
            party_text: String::new(),
            rows: vec![NoteRow::default()],
            narration: String::new(),
            purpose: None,
            registration: GstinChoice::default(),
        }
    }

    /// Keeps exactly one blank row at the end.
    pub fn keep_tail(&mut self) {
        while self.rows.len() > 1 && self.rows.iter().rev().take(2).all(NoteRow::is_blank) {
            self.rows.pop();
        }
        if self.rows.last().is_none_or(|r| !r.is_blank()) {
            self.rows.push(NoteRow::default());
        }
    }

    /// `true` when nothing is typed.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.party.is_none()
            && self.party_text.trim().is_empty()
            && self.rows.iter().all(NoteRow::is_blank)
            && self.narration.trim().is_empty()
            && self.purpose.is_none()
    }

    /// What row `i`'s batch cell reads while it is not being typed in, when the row names a new
    /// batch number: "HS-02 · New Number" (mock `stock-note.batch-new`). `None` for an existing
    /// batch, an empty batch, a row whose item is not kept in batches, and goods going out.
    #[must_use]
    pub fn new_number_label(&self, masters: &Masters, i: usize) -> Option<String> {
        let row = self.rows.get(i)?;
        let item = batch_item(masters, row)?;
        batch_line::new_number_label(
            masters,
            item,
            row.batch,
            &row.batch_text,
            self.kind.takes_new_batches(),
        )
    }

    /// The new batch numbers the rows name, in row order, each once per item, with ids after the
    /// last batch the books hold. Saving the note creates them before the voucher (round s27).
    /// Only goods coming in name new batches; elsewhere this is empty.
    ///
    /// # Errors
    /// [`NoteError::Line`] when a new batch's date is not a date, or its expiry is before its
    /// manufacturing date.
    pub fn planned_batches(&self, masters: &Masters) -> Result<Vec<Batch>, NoteError> {
        let mut out: Vec<Batch> = Vec::new();
        if !self.kind.takes_new_batches() {
            return Ok(out);
        }
        for (i, row) in self.rows.iter().enumerate() {
            let Some(item) = batch_item(masters, row) else {
                continue;
            };
            if !batch_line::is_unplanned(masters, &out, item, row.batch, &row.batch_text) {
                continue;
            }
            let bad = |reason: String| NoteError::Line {
                line: i.saturating_add(1),
                reason,
            };
            let id = batch_line::next_id(masters, &out).map_err(bad)?;
            let batch =
                batch_line::new_batch(item, id, &row.batch_text, &row.mfg_text, &row.expiry_text)
                    .map_err(bad)?;
            out.push(batch);
        }
        Ok(out)
    }

    /// The typed rows as inventory lines. Blank rows are skipped.
    ///
    /// # Errors
    /// [`NoteError::Line`] for the first row that does not build.
    pub fn lines(
        &self,
        masters: &Masters,
        fy: FinancialYear,
    ) -> Result<Vec<InventoryLine>, NoteError> {
        let planned = self.planned_batches(masters)?;
        let mut out = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            if row.is_blank() {
                continue;
            }
            let line = row_line(masters, self.kind, fy, &planned, row).map_err(|reason| {
                NoteError::Line {
                    line: i.saturating_add(1),
                    reason,
                }
            })?;
            out.push(line);
        }
        Ok(out)
    }

    /// The voucher to post: id 0 and no number, so the API gives the next number of the series.
    ///
    /// # Errors
    /// [`NoteError`] for a bad date, no party, a row that does not build, or no row at all.
    pub fn build(&self, masters: &Masters, fy: FinancialYear) -> Result<Voucher, NoteError> {
        let date: Date =
            parse_entry_date(&self.date_text, fy).map_err(|e| NoteError::Date(e.to_string()))?;
        let party = self.party.ok_or(NoteError::Party)?;
        let lines = self.lines(masters, fy)?;
        if lines.is_empty() {
            return Err(NoteError::Empty);
        }
        let mut rare = ledgerly_model::VoucherRare::new();
        if let Some(purpose) = self.purpose
            && self.kind == NoteKind::DeliveryNote
        {
            rare.delivery_purpose = Some(purpose);
        }
        if let Some(gstin) = self.registration.chosen() {
            rare.gst_registration = Some(gstin.clone());
        }
        Ok(Voucher {
            id: UNASSIGNED_VOUCHER_ID,
            type_id: self.type_id,
            number: None,
            rare,
            date,
            status: VoucherStatus::Regular,
            mode: VoucherMode::ItemInvoice,
            party: Some(party),
            place_of_supply: None,
            reverse_charge: false,
            reference: None,
            reference_date: None,
            narration: self.narration.trim().to_owned().into(),
            ledger_lines: Vec::new().into(),
            inventory_lines: lines.into(),
            gst: None,
            tally: None,
        })
    }
}

/// The tracking number a row's text names: `None` for Not Applicable.
///
/// # Errors
/// An empty box.
pub fn tracking_of(text: &str) -> Result<Option<String>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err(format!("choose a tracking number, or {NOT_APPLICABLE}"));
    }
    if t.eq_ignore_ascii_case(NOT_APPLICABLE) {
        return Ok(None);
    }
    Ok(Some(t.to_owned()))
}

/// The Order No. a delivery or receipt note row's text names: `None` for blank or Not
/// Applicable.
#[must_use]
pub fn order_of(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.eq_ignore_ascii_case(NOT_APPLICABLE) {
        return None;
    }
    Some(t.to_owned())
}

/// One typed order row as an inventory line: its Order No. and Due on date, and no godown, since
/// an order moves no stock.
fn order_line(
    masters: &Masters,
    fy: FinancialYear,
    row: &NoteRow,
) -> Result<InventoryLine, String> {
    let amount = row.amount(masters)?;
    let item = row
        .item
        .and_then(|id| masters.stock_items.get(&id))
        .ok_or_else(|| "choose an item".to_owned())?;
    let order = order_of(&row.order_text).ok_or_else(|| "enter the Order No.".to_owned())?;
    let due = if row.due_text.trim().is_empty() {
        None
    } else {
        Some(parse_entry_date(&row.due_text, fy).map_err(|e| format!("due on: {e}"))?)
    };
    let qty = number("quantity", &row.qty_text)?;
    let rate = number("rate", &row.rate_text)?;
    Ok(InventoryLine {
        refs: LineRefs {
            order: Some(order),
            due,
            ..LineRefs::default()
        },
        item: item.id,
        qty: Qty(qty),
        unit: item.unit,
        rate: Rate(rate),
        discount_percent: None,
        amount,
        ledger: None,
        godowns: Vec::new(),
    })
}

/// The pre-close a delivery note row names (round s27): `None` when its Pre-Close Qty and reason
/// are blank. It counts from the note's date, so it has no Closed on date.
///
/// # Errors
/// A reason without a quantity, a quantity that does not read, or a quantity on a row against no
/// order (`against` false).
fn preclose_of(row: &NoteRow, against: bool) -> Result<Option<Preclose>, String> {
    let qty = row.preclose_text.trim();
    let reason = row.reason_text.trim();
    if qty.is_empty() {
        if reason.is_empty() {
            return Ok(None);
        }
        return Err("enter the Pre-Close Qty, or clear the Reason for Pre-Close".to_owned());
    }
    if !against {
        return Err("a Pre-Close Qty needs the Order No. the line is against".to_owned());
    }
    Ok(Some(Preclose {
        qty: Qty(number("Pre-Close Qty", qty)?),
        reason: reason.to_owned(),
        on: None,
    }))
}

/// The row's item when it is kept in batches.
fn batch_item<'m>(masters: &'m Masters, row: &NoteRow) -> Option<&'m StockItem> {
    row.item
        .and_then(|id| masters.stock_items.get(&id))
        .filter(|i| i.batches_enabled)
}

/// The existing batch of `item` the row names: the one picked, or the one of the typed name
/// (case-insensitive).
#[must_use]
pub fn existing_batch<'m>(
    masters: &'m Masters,
    item: &StockItem,
    row: &NoteRow,
) -> Option<&'m Batch> {
    batch_line::existing(masters, item, row.batch, &row.batch_text)
}

/// One typed row as an inventory line.
fn row_line(
    masters: &Masters,
    kind: NoteKind,
    fy: FinancialYear,
    planned: &[Batch],
    row: &NoteRow,
) -> Result<InventoryLine, String> {
    if kind.is_order() {
        return order_line(masters, fy, row);
    }
    let amount = row.amount(masters)?;
    let item = row
        .item
        .and_then(|id| masters.stock_items.get(&id))
        .ok_or_else(|| "choose an item".to_owned())?;
    let batch = if item.batches_enabled {
        Some(batch_line::resolve(
            masters,
            planned,
            item,
            row.batch,
            &row.batch_text,
            kind.takes_new_batches(),
        )?)
    } else {
        None
    };
    let tracking = tracking_of(&row.tracking_text)?;
    let qty = number("quantity", &row.qty_text)?;
    let rate = number("rate", &row.rate_text)?;
    let order = if kind.fulfils_orders() {
        order_of(&row.order_text)
    } else {
        None
    };
    let preclose = if kind.takes_preclose() {
        preclose_of(row, order.is_some())?
    } else {
        None
    };
    let godown = if asks_godown(masters) {
        row.godown.ok_or_else(|| {
            let typed = row.godown_text.trim();
            if typed.is_empty() {
                "choose a godown".to_owned()
            } else {
                format!("no godown named \"{typed}\"")
            }
        })?
    } else {
        *masters
            .godowns
            .keys()
            .next()
            .ok_or_else(|| "the company has no godown".to_owned())?
    };
    let first = GodownAllocation {
        godown,
        batch,
        qty: Qty(qty),
        amount,
    };
    let (godowns, qty, amount) =
        crate::screens::godown_spread::spread_line(masters, item, first, &row.more, rate, false)?;
    Ok(InventoryLine {
        refs: LineRefs {
            side: None,
            tracking,
            order,
            preclose,
            ..LineRefs::default()
        },
        item: item.id,
        qty,
        unit: item.unit,
        rate: Rate(rate),
        discount_percent: None,
        amount,
        ledger: None,
        godowns,
    })
}
