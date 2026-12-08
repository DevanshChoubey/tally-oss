use std::collections::BTreeMap;

use ledgerly_core::{
    BatchId, CostCategoryId, CostCentreId, Date, GodownId, LedgerId, Paise, Qty, Rate,
    SignedAmount, StateCode, StockItemId, TallyRef, UnitId, VoucherId, VoucherTypeId,
};
use serde::{Deserialize, Serialize};

use crate::ledger::TaxLedgerKind;
use crate::thin_vec::ThinVec;

/// A voucher (transaction).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voucher {
    /// Identifier.
    pub id: VoucherId,
    /// Voucher type.
    pub type_id: VoucherTypeId,
    /// Number, once allocated.
    pub number: Option<String>,
    /// Numbering series, when the type has several.
    pub series: Option<Box<str>>,
    /// Voucher date.
    pub date: Date,
    /// Date the goods or services were supplied, when different (GST time of supply).
    pub supply_date: Option<Date>,
    /// Date payment was received or made, when known (GST time of supply).
    pub payment_date: Option<Date>,
    /// Status.
    pub status: VoucherStatus,
    /// Entry mode.
    pub mode: VoucherMode,
    /// Party ledger.
    pub party: Option<LedgerId>,
    /// GST place of supply, when set or overridden.
    pub place_of_supply: Option<StateCode>,
    /// Whether tax is payable under reverse charge.
    pub reverse_charge: bool,
    /// Supplier's or other external reference number.
    pub reference: Option<Box<str>>,
    /// Date of the external reference.
    pub reference_date: Option<Date>,
    /// Narration.
    pub narration: Box<str>,
    /// Accounting lines.
    pub ledger_lines: Vec<LedgerLine>,
    /// Inventory lines. A list that takes a pointer's room, and no memory while empty (round s32);
    /// stored as a list, as before.
    pub inventory_lines: ThinVec<InventoryLine>,
    /// GST computed by the engine, with the rule pack version used. Held behind a pointer, so a
    /// voucher without one takes a pointer's room (round s32, memory at 1,000,000 vouchers); the
    /// stored form is the same as a value held in line.
    pub gst: Option<Box<StoredGst>>,
    /// Identity in Tally, when imported. Held behind a pointer, as `gst` is.
    pub tally: Option<Box<TallyRef>>,
    /// Unknown imported fields, kept unchanged (rule A9).
    pub extra: BTreeMap<String, String>,
    /// The Price Level selected on a sales voucher (round s25; the sales with price list page,
    /// <https://help.tallysolutions.com/sales-with-price-list/>, read 2026-11-29), kept so the
    /// invoice shows it and an alteration keeps it. Absent in records written before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_level: Option<Box<str>>,
    /// The additional costs of a manufacturing journal (round s25). Absent in records written
    /// before it.
    #[serde(default, skip_serializing_if = "ThinVec::is_empty")]
    pub additional_costs: ThinVec<AdditionalCost>,
    /// The amounts entered in a foreign currency, each with its rate (round s26). Absent in
    /// records written before it, and in every voucher kept wholly in the company's currency.
    #[serde(default, skip_serializing_if = "ThinVec::is_empty")]
    pub forex: ThinVec<crate::currency::LineForex>,
}

/// An additional cost of manufacture (round s25): a value added to the Effective Cost of a
/// manufacturing journal and so to the cost of the goods made, not posted to the ledger.
///
/// Sources, read 2026-11-29: the Tally.ERP 9 release 4.9 manufacturing journal voucher page
/// (<https://help.tallysolutions.com/docs/te9rel49/03_VOUCHER_ENTRY_IN_TALLY/02_Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>):
/// the additional cost incurred is entered, and the Effective Cost is the Cost of Components plus
/// it; the release 6.5 page
/// (<https://help.tallysolutions.com/docs/te9rel65/Voucher_Entry/Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>):
/// its value "will be added to the stock item cost" and is not posted to the ledger; the
/// manufacturing journal page (<https://help.tallysolutions.com/manufacturing-journal/>): the
/// additional cost ledger is selected. That page's Percentage is not built: it does not say what
/// the percentage is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdditionalCost {
    /// The additional cost ledger (named only; nothing is posted to it).
    pub ledger: LedgerId,
    /// The value added to the Effective Cost.
    pub amount: Paise,
}

/// Status of a voucher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VoucherStatus {
    /// In the books.
    Regular,
    /// Optional: kept out of the books.
    Optional,
    /// Post-dated: enters the books on its date.
    PostDated,
    /// Cancelled: number kept, no amounts.
    Cancelled,
}

/// How the voucher was entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VoucherMode {
    /// Plain Dr/Cr lines.
    AsVoucher,
    /// Invoice with ledger lines only.
    AccountingInvoice,
    /// Invoice with stock items.
    ItemInvoice,
}

/// One accounting line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerLine {
    /// Ledger.
    pub ledger: LedgerId,
    /// Amount and side.
    pub amount: SignedAmount,
    /// Bill allocations; must sum to the line on bill-wise ledgers. A list that takes a pointer's
    /// room, and no memory while empty (round s32); stored as a list, as before.
    pub bills: ThinVec<BillAllocation>,
    /// Cost centre allocations, held as `bills` is.
    pub cost: ThinVec<CostAllocation>,
    /// Bank instrument details on bank lines. Held behind a pointer, so a line without them takes
    /// a pointer's room (round s32); the stored form is the same as a value held in line.
    pub bank: Option<Box<BankAllocation>>,
    /// Invoice-level "ineligible for input credit" for this line, as the user set it on the
    /// invoice. `None` means the master value applies. Only purchase lines use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ineligible_itc: Option<bool>,
}

/// A bill reference on a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillAllocation {
    /// Kind of reference.
    pub kind: BillRefKind,
    /// Bill name (usually the invoice number).
    pub name: String,
    /// Due date.
    pub due_date: Option<Date>,
    /// Credit period in days.
    pub credit_days: Option<u32>,
    /// Amount and side.
    pub amount: SignedAmount,
}

/// Kind of bill reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BillRefKind {
    /// Opens a new bill.
    New,
    /// Settles an existing bill.
    Against,
    /// Advance against a future bill.
    Advance,
    /// Not linked to a bill.
    OnAccount,
}

/// A cost centre allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostAllocation {
    /// Category.
    pub category: CostCategoryId,
    /// Centre.
    pub centre: CostCentreId,
    /// Amount.
    pub amount: Paise,
}

/// Bank instrument on a bank line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankAllocation {
    /// Instrument.
    pub instrument: InstrumentKind,
    /// Cheque or reference number.
    pub instrument_number: Option<String>,
    /// Instrument date.
    pub instrument_date: Option<Date>,
    /// Date cleared by the bank; set only by a user-confirmed match (spec 6.5).
    pub bank_date: Option<Date>,
    /// Payee name for cheques.
    pub favouring: Option<String>,
}

/// Payment instrument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InstrumentKind {
    /// Cheque.
    Cheque,
    /// NEFT.
    Neft,
    /// RTGS.
    Rtgs,
    /// IMPS.
    Imps,
    /// UPI.
    Upi,
    /// Card.
    Card,
    /// Other electronic transfer.
    Other,
}

/// One inventory line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryLine {
    /// Item.
    pub item: StockItemId,
    /// Quantity in `unit`.
    pub qty: Qty,
    /// Unit the quantity is in.
    pub unit: UnitId,
    /// Rate per `unit`, in rupees.
    pub rate: Rate,
    /// Discount in percent.
    pub discount_percent: Option<Rate>,
    /// Line amount.
    pub amount: Paise,
    /// Sales/purchase ledger the amount is posted to.
    pub ledger: Option<LedgerId>,
    /// Godown and batch allocations; quantities sum to `qty`.
    pub godowns: Vec<GodownAllocation>,
    /// What the line refers to beyond the item (round s25): the stock journal side. Empty on
    /// every line stored before round s25, and left out of the stored form while empty.
    #[serde(default, skip_serializing_if = "LineRefs::is_empty")]
    pub refs: LineRefs,
}

impl InventoryLine {
    /// Whether this line moves stock on a voucher of `kind`. A sales or purchase invoice line
    /// with a tracking number moves none: its goods move with the delivery or receipt note of
    /// that number, which updates the stock (<https://help.tallysolutions.com/delivery-note/>,
    /// read 2026-11-29; round s25).
    #[must_use]
    pub fn moves_stock(&self, kind: crate::BaseVoucherKind) -> bool {
        let bill = matches!(
            kind,
            crate::BaseVoucherKind::Sales | crate::BaseVoucherKind::Purchase
        );
        !(bill && self.refs.tracking.is_some())
    }
}

/// References an inventory line carries beyond the item, quantity and amount (round s25).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineRefs {
    /// The side of a stock journal line. Only a stock journal's lines have one, and each of
    /// them must.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<JournalSide>,
    /// The tracking number linking a delivery or receipt note, a rejection and their invoices
    /// (<https://help.tallysolutions.com/delivery-note/>, read 2026-11-29). `None` is the
    /// product's Not Applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking: Option<String>,
    /// The Order No. of a sales or purchase order's line, or of a delivery note, receipt note or
    /// invoice line made against that order (<https://help.tallysolutions.com/sales-order-tally/>
    /// and <https://help.tallysolutions.com/delivery-note/>, read 2026-11-29). `None` is the
    /// product's Not Applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    /// The Due on date of an order line (the sales order page's Stock Item Allocations).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Date>,
    /// The % of Cost Allocation of a co-product, by-product or scrap line of a manufacturing
    /// journal (a stock journal's Destination line; the manufacturing journal page,
    /// <https://help.tallysolutions.com/manufacturing-journal/>, read 2026-11-29). The primary
    /// item's line has none and takes the rest of the cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_allocation: Option<Rate>,
    /// The quantity of a sales order line pre-closed, with its reason (round s27): on the order
    /// line itself, or on a delivery note line against the order. The pending quantity of the
    /// order no longer counts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preclose: Option<Preclose>,
    /// The cost centres of an item invoice line's value (round s47): the Cost Centre
    /// Allocations of the line's sales or purchase ledger, made for the item after the ledger is
    /// chosen (<https://help.tallysolutions.com/tally-prime/sales-process/salesperson-details-collection-commission-tally/>,
    /// read 2026-12-07). In each category the parts add up to the line's amount; the ledger line
    /// the invoice posts takes the parts of all its lines. Empty on every line stored before.
    #[serde(default, skip_serializing_if = "ThinVec::is_empty")]
    pub cost: ThinVec<CostAllocation>,
}

impl LineRefs {
    /// No reference is set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.side.is_none()
            && self.tracking.is_none()
            && self.order.is_none()
            && self.due.is_none()
            && self.cost_allocation.is_none()
            && self.preclose.is_none()
            && self.cost.is_empty()
    }
}

/// A pre-closed quantity of a sales order line (round s27; the pre-close page,
/// <https://help.tallysolutions.com/pre-close-sales-order/>, read 2026-12-01: a Pre-Close Quantity
/// and a Reason for Pre-Close, entered on the order, on a delivery note against it, or from the
/// Sales Orders report; the Nett Balance then shows the balance quantity).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preclose {
    /// The quantity no longer pending, in the item's unit.
    pub qty: Qty,
    /// The Reason for Pre-Close.
    pub reason: String,
    /// The Closed on date of a pre-close kept on the order line: the order outstandings count it
    /// from that date. A delivery note's pre-close has none and counts from the note's date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<Date>,
}

/// The side of a stock journal line, as the product's stock journal names them
/// (<https://help.tallysolutions.com/stock-journal/>, read 2026-11-29).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JournalSide {
    /// Source (Consumption): the goods leave the godown.
    Source,
    /// Destination (Production): the goods arrive in the godown.
    Destination,
}

/// Godown/batch allocation of an inventory line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GodownAllocation {
    /// Godown.
    pub godown: GodownId,
    /// Batch.
    pub batch: Option<BatchId>,
    /// Quantity.
    pub qty: Qty,
    /// Amount.
    pub amount: Paise,
}

/// GST on a voucher as computed by the engine (rule: user overrides are logged separately).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredGst {
    /// Rule pack version used.
    pub pack_version: String,
    /// Tax lines.
    pub lines: Vec<GstLine>,
    /// Explicit round-off amount.
    pub round_off: Paise,
}

/// One tax line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GstLine {
    /// Tax ledger posted to.
    pub ledger: LedgerId,
    /// Which tax.
    pub kind: TaxLedgerKind,
    /// Taxable value.
    pub taxable: Paise,
    /// Rate in percent.
    pub rate_percent: Rate,
    /// Tax amount.
    pub tax: Paise,
}
