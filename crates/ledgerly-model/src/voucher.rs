use ledgerly_core::{
    BatchId, CostCategoryId, CostCentreId, Date, GodownId, Gstin, LedgerId, Paise, Qty, Rate,
    SignedAmount, StateCode, StockItemId, TallyRef, UnitId, VoucherId, VoucherTypeId,
};
use serde::{Deserialize, Serialize};

use crate::ledger::TaxLedgerKind;
use crate::line_rare::{ItcMarkReason, LineRare, LineRareFields};
use crate::thin_vec::ThinVec;
use crate::voucher_rare::{RareFields, VoucherRare};

/// A voucher (transaction).
///
/// Its rarely used fields are held together in `rare`, behind one pointer (round s65). The stored
/// form and the debug form are the same as before: every field under its own name, in the order
/// of the list below, the rare fields in their old places.
#[derive(Clone, PartialEq, Eq)]
pub struct Voucher {
    /// Identifier.
    pub id: VoucherId,
    /// Voucher type.
    pub type_id: VoucherTypeId,
    /// Number, once allocated.
    pub number: Option<Box<str>>,
    /// Voucher date.
    pub date: Date,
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
    /// Accounting lines. Held as a boxed slice, two words, instead of a `Vec`, three (round s65);
    /// change them by building a new list (`Vec::from(..)`, then `.into()`).
    pub ledger_lines: Box<[LedgerLine]>,
    /// Inventory lines. A list that takes a pointer's room, and no memory while empty (round s32);
    /// stored as a list, as before.
    pub inventory_lines: ThinVec<InventoryLine>,
    /// GST computed by the engine, with the rule pack version used. Held behind a pointer, so a
    /// voucher without one takes a pointer's room (round s32, memory at 1,000,000 vouchers); the
    /// stored form is the same as a value held in line.
    pub gst: Option<Box<StoredGst>>,
    /// Identity in Tally, when imported. Held behind a pointer, as `gst` is.
    pub tally: Option<Box<TallyRef>>,
    /// The rarely used fields: series, supply and payment dates, unknown imported fields, price
    /// level, additional costs and foreign currency amounts (round s65).
    pub rare: VoucherRare,
}

impl Voucher {
    /// Adds an accounting line at the end. The lines are a boxed slice (round s65), so this
    /// builds the longer list and boxes it again.
    pub fn push_ledger_line(&mut self, line: LedgerLine) {
        let mut lines = std::mem::take(&mut self.ledger_lines).into_vec();
        lines.push(line);
        self.ledger_lines = lines.into_boxed_slice();
    }
}

/// A voucher's stored form, read: every field in its old place (round s65).
#[derive(Deserialize)]
struct VoucherIn {
    id: VoucherId,
    type_id: VoucherTypeId,
    number: Option<Box<str>>,
    series: Option<Box<str>>,
    date: Date,
    supply_date: Option<Date>,
    payment_date: Option<Date>,
    status: VoucherStatus,
    mode: VoucherMode,
    party: Option<LedgerId>,
    place_of_supply: Option<StateCode>,
    reverse_charge: bool,
    reference: Option<Box<str>>,
    reference_date: Option<Date>,
    narration: Box<str>,
    ledger_lines: Vec<LedgerLine>,
    inventory_lines: ThinVec<InventoryLine>,
    gst: Option<Box<StoredGst>>,
    tally: Option<Box<TallyRef>>,
    extra: crate::extra_fields::ExtraFields,
    #[serde(default)]
    price_level: Option<Box<str>>,
    #[serde(default)]
    additional_costs: ThinVec<AdditionalCost>,
    #[serde(default)]
    forex: ThinVec<crate::currency::LineForex>,
    #[serde(default)]
    delivery_purpose: Option<crate::delivery_purpose::DeliveryPurpose>,
    #[serde(default)]
    ecommerce: Option<crate::ecommerce::EcommerceSupply>,
    #[serde(default)]
    customer_debit_note: bool,
    #[serde(default)]
    gst_registration: Option<Gstin>,
    #[serde(default)]
    acceptance_date: Option<Date>,
}

/// A voucher's stored form, written: every field in its old place (round s65). The price level,
/// additional costs and foreign currency amounts are left out while empty, as before.
#[derive(Serialize)]
struct VoucherOut<'a> {
    id: &'a VoucherId,
    type_id: &'a VoucherTypeId,
    number: &'a Option<Box<str>>,
    series: &'a Option<Box<str>>,
    date: &'a Date,
    supply_date: &'a Option<Date>,
    payment_date: &'a Option<Date>,
    status: &'a VoucherStatus,
    mode: &'a VoucherMode,
    party: &'a Option<LedgerId>,
    place_of_supply: &'a Option<StateCode>,
    reverse_charge: &'a bool,
    reference: &'a Option<Box<str>>,
    reference_date: &'a Option<Date>,
    narration: &'a str,
    ledger_lines: &'a [LedgerLine],
    inventory_lines: &'a ThinVec<InventoryLine>,
    gst: &'a Option<Box<StoredGst>>,
    tally: &'a Option<Box<TallyRef>>,
    extra: &'a crate::extra_fields::ExtraFields,
    #[serde(skip_serializing_if = "is_none_ref")]
    price_level: &'a Option<Box<str>>,
    #[serde(skip_serializing_if = "is_empty_ref")]
    additional_costs: &'a ThinVec<AdditionalCost>,
    #[serde(skip_serializing_if = "is_empty_ref")]
    forex: &'a ThinVec<crate::currency::LineForex>,
    #[serde(skip_serializing_if = "is_none_purpose")]
    delivery_purpose: &'a Option<crate::delivery_purpose::DeliveryPurpose>,
    #[serde(skip_serializing_if = "is_none_ecommerce")]
    ecommerce: &'a Option<crate::ecommerce::EcommerceSupply>,
    #[serde(skip_serializing_if = "is_false_ref")]
    customer_debit_note: &'a bool,
    #[serde(skip_serializing_if = "is_none_gstin")]
    gst_registration: &'a Option<Gstin>,
    #[serde(skip_serializing_if = "is_none_date")]
    acceptance_date: &'a Option<Date>,
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference to the field, itself a reference"
)]
fn is_false_ref(v: &&bool) -> bool {
    !**v
}

#[allow(
    clippy::ref_option_ref,
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference to the field, itself a reference"
)]
fn is_none_ref(v: &&Option<Box<str>>) -> bool {
    v.is_none()
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference to the field, itself a reference"
)]
fn is_none_date(v: &&Option<Date>) -> bool {
    v.is_none()
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference to the field, itself a reference"
)]
fn is_none_purpose(v: &&Option<crate::delivery_purpose::DeliveryPurpose>) -> bool {
    v.is_none()
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference to the field, itself a reference"
)]
fn is_none_ecommerce(v: &&Option<crate::ecommerce::EcommerceSupply>) -> bool {
    v.is_none()
}

#[allow(
    clippy::ref_option_ref,
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference to the field, itself a reference"
)]
fn is_none_gstin(v: &&Option<Gstin>) -> bool {
    v.is_none()
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference to the field, itself a reference"
)]
fn is_empty_ref<T>(v: &&ThinVec<T>) -> bool {
    v.is_empty()
}

impl From<VoucherIn> for Voucher {
    fn from(v: VoucherIn) -> Self {
        Voucher {
            id: v.id,
            type_id: v.type_id,
            number: v.number,
            date: v.date,
            status: v.status,
            mode: v.mode,
            party: v.party,
            place_of_supply: v.place_of_supply,
            reverse_charge: v.reverse_charge,
            reference: v.reference,
            reference_date: v.reference_date,
            narration: v.narration,
            ledger_lines: v.ledger_lines.into_boxed_slice(),
            inventory_lines: v.inventory_lines,
            gst: v.gst,
            tally: v.tally,
            rare: VoucherRare::from(RareFields {
                series: v.series,
                supply_date: v.supply_date,
                payment_date: v.payment_date,
                extra: v.extra,
                price_level: v.price_level,
                additional_costs: v.additional_costs,
                forex: v.forex,
                delivery_purpose: v.delivery_purpose,
                ecommerce: v.ecommerce,
                customer_debit_note: v.customer_debit_note,
                gst_registration: v.gst_registration,
                acceptance_date: v.acceptance_date,
            }),
        }
    }
}

impl Serialize for Voucher {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let rare = self.rare.fields();
        VoucherOut {
            id: &self.id,
            type_id: &self.type_id,
            number: &self.number,
            series: &rare.series,
            date: &self.date,
            supply_date: &rare.supply_date,
            payment_date: &rare.payment_date,
            status: &self.status,
            mode: &self.mode,
            party: &self.party,
            place_of_supply: &self.place_of_supply,
            reverse_charge: &self.reverse_charge,
            reference: &self.reference,
            reference_date: &self.reference_date,
            narration: &self.narration,
            ledger_lines: &self.ledger_lines,
            inventory_lines: &self.inventory_lines,
            gst: &self.gst,
            tally: &self.tally,
            extra: &rare.extra,
            price_level: &rare.price_level,
            additional_costs: &rare.additional_costs,
            forex: &rare.forex,
            delivery_purpose: &rare.delivery_purpose,
            ecommerce: &rare.ecommerce,
            customer_debit_note: &rare.customer_debit_note,
            gst_registration: &rare.gst_registration,
            acceptance_date: &rare.acceptance_date,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Voucher {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        VoucherIn::deserialize(deserializer).map(Voucher::from)
    }
}

impl std::fmt::Debug for Voucher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let rare = self.rare.fields();
        let mut out = f.debug_struct("Voucher");
        out.field("id", &self.id)
            .field("type_id", &self.type_id)
            .field("number", &self.number)
            .field("series", &rare.series)
            .field("date", &self.date)
            .field("supply_date", &rare.supply_date)
            .field("payment_date", &rare.payment_date)
            .field("status", &self.status)
            .field("mode", &self.mode)
            .field("party", &self.party)
            .field("place_of_supply", &self.place_of_supply)
            .field("reverse_charge", &self.reverse_charge)
            .field("reference", &self.reference)
            .field("reference_date", &self.reference_date)
            .field("narration", &self.narration)
            .field("ledger_lines", &self.ledger_lines)
            .field("inventory_lines", &self.inventory_lines)
            .field("gst", &self.gst)
            .field("tally", &self.tally)
            .field("extra", &rare.extra)
            .field("price_level", &rare.price_level)
            .field("additional_costs", &rare.additional_costs)
            .field("forex", &rare.forex);
        // Printed only when set, as it is stored: a voucher without it prints as before.
        if let Some(purpose) = &rare.delivery_purpose {
            out.field("delivery_purpose", purpose);
        }
        if let Some(supply) = &rare.ecommerce {
            out.field("ecommerce", supply);
        }
        if rare.customer_debit_note {
            out.field("customer_debit_note", &rare.customer_debit_note);
        }
        if let Some(gstin) = &rare.gst_registration {
            out.field("gst_registration", gstin);
        }
        if let Some(accepted) = &rare.acceptance_date {
            out.field("acceptance_date", accepted);
        }
        out.finish()
    }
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
///
/// Its bank details and input-credit choice are held together in `rare`, behind one pointer
/// (round s65). The stored form and the debug form are the same as before: every field under its
/// own name, in the order of the list below, the rare fields in their old places.
#[derive(Clone, PartialEq, Eq)]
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
    /// The bank instrument details and the invoice-level input-credit choice (round s65).
    pub rare: LineRare,
}

/// A ledger line's stored form, read: every field in its old place (round s65).
#[derive(Deserialize)]
struct LineIn {
    ledger: LedgerId,
    amount: SignedAmount,
    bills: ThinVec<BillAllocation>,
    cost: ThinVec<CostAllocation>,
    bank: Option<BankAllocation>,
    #[serde(default)]
    ineligible_itc: Option<bool>,
    #[serde(default)]
    ineligible_reason: Option<ItcMarkReason>,
}

/// A ledger line's stored form, written: every field in its old place (round s65). The
/// input-credit choice is left out while unset, as before.
#[derive(Serialize)]
struct LineOut<'a> {
    ledger: &'a LedgerId,
    amount: &'a SignedAmount,
    bills: &'a ThinVec<BillAllocation>,
    cost: &'a ThinVec<CostAllocation>,
    bank: &'a Option<BankAllocation>,
    #[serde(skip_serializing_if = "is_unset_ref")]
    ineligible_itc: &'a Option<bool>,
    #[serde(skip_serializing_if = "reason_unset_ref")]
    ineligible_reason: &'a Option<ItcMarkReason>,
}

#[allow(
    clippy::ref_option_ref,
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference to the field, itself a reference"
)]
fn reason_unset_ref(v: &&Option<ItcMarkReason>) -> bool {
    v.is_none()
}

#[allow(
    clippy::ref_option_ref,
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference to the field, itself a reference"
)]
fn is_unset_ref(v: &&Option<bool>) -> bool {
    v.is_none()
}

impl From<LineIn> for LedgerLine {
    fn from(l: LineIn) -> Self {
        LedgerLine {
            ledger: l.ledger,
            amount: l.amount,
            bills: l.bills,
            cost: l.cost,
            rare: LineRare::from(LineRareFields {
                bank: l.bank,
                ineligible_itc: l.ineligible_itc,
                ineligible_reason: l.ineligible_reason,
            }),
        }
    }
}

impl Serialize for LedgerLine {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let rare = self.rare.fields();
        LineOut {
            ledger: &self.ledger,
            amount: &self.amount,
            bills: &self.bills,
            cost: &self.cost,
            bank: &rare.bank,
            ineligible_itc: &rare.ineligible_itc,
            ineligible_reason: &rare.ineligible_reason,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for LedgerLine {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        LineIn::deserialize(deserializer).map(LedgerLine::from)
    }
}

impl std::fmt::Debug for LedgerLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let rare = self.rare.fields();
        let mut shown = f.debug_struct("LedgerLine");
        shown
            .field("ledger", &self.ledger)
            .field("amount", &self.amount)
            .field("bills", &self.bills)
            .field("cost", &self.cost)
            .field("bank", &rare.bank)
            .field("ineligible_itc", &rare.ineligible_itc);
        // shown only when set, so a line without a reason prints as it always did
        if let Some(reason) = &rare.ineligible_reason {
            shown.field("ineligible_reason", reason);
        }
        shown.finish()
    }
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
    /// Quantity in `unit`: the actual one, which the stock moves by. The rate multiplies
    /// [`InventoryLine::billed_qty`].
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
    /// The quantity the rate multiplies: the billed one, which is the actual one unless the line
    /// says otherwise ([`crate::billed`], round s111).
    #[must_use]
    pub fn billed_qty(&self) -> Qty {
        self.refs.billed.unwrap_or(self.qty)
    }

    /// Whether this line moves stock on a voucher of `kind`. A sales or purchase invoice line
    /// with a tracking number moves none: its goods move with the delivery or receipt note of
    /// that number, which updates the stock (<https://help.tallysolutions.com/delivery-note/>,
    /// read 2026-11-29; round s25). Nor does a debit note line with one: its goods went back with
    /// the rejection out of that number (round s111, `ledgerly_stock::tracking`).
    #[must_use]
    pub fn moves_stock(&self, kind: crate::BaseVoucherKind) -> bool {
        let bill = matches!(
            kind,
            crate::BaseVoucherKind::Sales
                | crate::BaseVoucherKind::Purchase
                | crate::BaseVoucherKind::DebitNote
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
    /// The quantity billed, in the line's unit, when it is not the quantity that moved
    /// (round s111, [`crate::billed`]): free goods or a short bill. `None`, as on every line
    /// stored before, bills the whole of [`InventoryLine::qty`]. Read it through
    /// [`InventoryLine::billed_qty`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub billed: Option<Qty>,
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
            && self.billed.is_none()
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
