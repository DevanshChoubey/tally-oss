//! The invoice as typed: stock rows or particulars, the draft, and the voucher built from it.

use super::allocation::{AllocRow, line_allocations, planned_batches};
use super::ecommerce::EcommerceDraft;
use super::export::{ExportDraft, ZeroRatedParty, zero_rated_party};
use super::forex::{ForeignLine, RateText, bill_forex, foreign_line, parse_rate};
use super::{InvoiceError, InvoiceKind, InvoiceMode, parse_decimal, parse_place};
use crate::screens::gstin_choice::GstinChoice;
use crate::screens::voucher_entry::{UNASSIGNED_VOUCHER_ID, eval_amount, parse_entry_date};
use ledgerly_api::PartyBill;
use ledgerly_api::is_gst_tax_ledger;
use ledgerly_core::{
    Date, Decimal, DrCr, FinancialYear, LedgerId, MoneyError, Paise, Qty, Rate, RoundingRule,
    SignedAmount, StateCode, StockItemId, VoucherTypeId, round_rupees_to_paise,
};
use ledgerly_model::{
    Batch, BillRefKind, ForexAmount, ForexTarget, InventoryLine, ItcMarkReason, LedgerLine,
    LineForex, LineRare, LineRareFields, Masters, Voucher, VoucherMode, VoucherStatus,
};
use std::collections::BTreeMap;

/// One stock line as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InvoiceRow {
    /// The item, once picked.
    pub item: Option<StockItemId>,
    /// The text in the item field (the query, or the picked item's name).
    pub item_text: String,
    /// Quantity in the item's unit: the actual one, when the line has a billed one too.
    pub qty_text: String,
    /// The quantity billed, when it is not the actual one (round s111, `billed`); empty bills the
    /// whole quantity.
    pub billed_text: String,
    /// Rate per unit, in rupees, or in a foreign currency with its rate of exchange (`$10 @ 82`).
    pub rate_text: String,
    /// Discount in percent; empty for none.
    pub discount_text: String,
    /// The line amount typed by the user; empty to use quantity x rate less discount.
    pub amount_text: String,
    /// Stock Item Allocations: the godown and batch rows, when the company has more than one
    /// godown or the item is kept in batches (the `allocation` module).
    pub allocations: Vec<AllocRow>,
    /// What the engine last gave for this line's rate and discount (round s25, the `price`
    /// module); `None` until it was asked. A rate the user typed is never replaced.
    pub listed: Option<ListedFill>,
    /// The line's cost centres as typed (round s47, the `cost` module), when the sales or
    /// purchase ledger takes them.
    pub cost: Vec<super::CostPart>,
    /// The line is not under the invoice's tracking number (round s111): it bills goods the note
    /// did not move, so it moves its own stock.
    pub off_note: bool,
}

/// What the engine gave for a line ([`ledgerly_api::Api::price_for`]), and the text it put in the
/// line, so a later change can tell an untouched engine rate from one the user typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedFill {
    /// What the engine was asked for.
    pub key: PriceKey,
    /// The rate text the engine's answer left in the line (empty when it gave none).
    pub rate_text: String,
    /// The discount text the line held after the answer.
    pub discount_text: String,
    /// Whether that discount text is the engine's (a slab's Disc %), not the user's.
    pub discount_listed: bool,
    /// Where the rate came from and its Applicable From date; `None` when the engine had no
    /// rate for the line.
    pub from: Option<(ledgerly_api::PriceSource, Date)>,
    /// Why the engine could not answer, when it could not.
    pub refused: Option<String>,
}

/// What a line's rate is asked by: the item, the quantity in its unit, the price level and the
/// voucher date (the sales with price list page, <https://help.tallysolutions.com/sales-with-price-list/>,
/// read 2026-11-29).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceKey {
    /// The item.
    pub item: StockItemId,
    /// The quantity, in the item's unit.
    pub qty: Decimal,
    /// The quantity billed, when it is another (round s111).
    pub billed: Option<Decimal>,
    /// The price level; `None` takes the standard selling price.
    pub level: Option<String>,
    /// The voucher date.
    pub date: Date,
}

impl InvoiceRow {
    pub(super) fn is_blank(&self) -> bool {
        self.item.is_none()
            && self.item_text.trim().is_empty()
            && self.qty_text.trim().is_empty()
            && self.billed_text.trim().is_empty()
            && self.rate_text.trim().is_empty()
            && self.discount_text.trim().is_empty()
            && self.amount_text.trim().is_empty()
            && self.allocations.iter().all(AllocRow::is_blank)
    }
}

/// One bill reference of the party line as typed: its type, its name and the part of the invoice
/// value it takes (TallyPrime's Bill-wise Details screen:
/// <https://help.tallysolutions.com/advances-received/>, read 2026-11-25).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BillRow {
    /// The type as typed: any start of New Ref, Agst Ref, Advance or On Account. Empty is a New
    /// Ref.
    pub kind_text: String,
    /// The bill's name. Empty on a New Ref means the voucher number, given when it is saved.
    pub name: String,
    /// The amount in rupees, or in a foreign currency with its rate (`$60 @ 82`) on an invoice
    /// priced in one; empty takes what the other references leave.
    pub amount_text: String,
}

impl BillRow {
    pub(super) fn is_blank(&self) -> bool {
        self.kind_text.trim().is_empty()
            && self.name.trim().is_empty()
            && self.amount_text.trim().is_empty()
    }

    /// The words shown for `kind`: the product's own names for the four types.
    #[must_use]
    pub fn kind_label(kind: BillRefKind) -> &'static str {
        match kind {
            BillRefKind::New => "New Ref",
            BillRefKind::Against => "Agst Ref",
            BillRefKind::Advance => "Advance",
            BillRefKind::OnAccount => "On Account",
        }
    }

    /// Reads a typed type name: any start of the four labels, in any case; `None` when it is
    /// empty or names none of them.
    #[must_use]
    pub fn parse_kind(text: &str) -> Option<BillRefKind> {
        let t = text.trim().to_lowercase();
        if t.is_empty() {
            return None;
        }
        [
            BillRefKind::New,
            BillRefKind::Against,
            BillRefKind::Advance,
            BillRefKind::OnAccount,
        ]
        .into_iter()
        .find(|k| Self::kind_label(*k).to_lowercase().starts_with(&t))
    }
}

/// One particular of an accounting invoice as typed: a ledger and its amount.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParticularRow {
    /// The ledger, once picked.
    pub ledger: Option<LedgerId>,
    /// The text in the ledger field (the query, or the picked ledger's name).
    pub ledger_text: String,
    /// The amount, in rupees.
    pub amount_text: String,
    /// The line's cost centres as typed (round s49, the `cost` module), when its ledger takes
    /// them.
    pub cost: Vec<super::CostPart>,
    /// What the user said about input credit on this line (the `ItcChoice` of the line); the
    /// masters decide until they say something.
    pub itc: ItcChoice,
}

/// What the user chose about input credit for one purchase particular. It goes to the line's own
/// mark, which the engine reads before the masters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItcChoice {
    /// Nothing chosen: the ledger, its groups and the company decide.
    #[default]
    Master,
    /// Marked eligible for input credit on this invoice, whatever the masters say.
    Eligible,
    /// Marked ineligible, with the reason when one was picked; none means blocked credit.
    Ineligible(Option<ItcMarkReason>),
}

impl ItcChoice {
    /// The next choice in the order the key steps through: masters, eligible, ineligible (blocked),
    /// ineligible for the time limit, ineligible for the place of supply, then masters again.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            ItcChoice::Master => ItcChoice::Eligible,
            ItcChoice::Eligible => ItcChoice::Ineligible(None),
            ItcChoice::Ineligible(None | Some(ItcMarkReason::Blocked)) => {
                ItcChoice::Ineligible(Some(ItcMarkReason::TimeLimit))
            }
            ItcChoice::Ineligible(Some(ItcMarkReason::TimeLimit)) => {
                ItcChoice::Ineligible(Some(ItcMarkReason::PlaceOfSupply))
            }
            ItcChoice::Ineligible(Some(ItcMarkReason::PlaceOfSupply)) => ItcChoice::Master,
        }
    }

    /// The line's mark: `None` for the masters, else eligible or ineligible.
    #[must_use]
    pub fn flag(self) -> Option<bool> {
        match self {
            ItcChoice::Master => None,
            ItcChoice::Eligible => Some(false),
            ItcChoice::Ineligible(_) => Some(true),
        }
    }

    /// The reason stored with an ineligible mark; none otherwise.
    #[must_use]
    pub fn reason(self) -> Option<ItcMarkReason> {
        match self {
            ItcChoice::Master | ItcChoice::Eligible => None,
            ItcChoice::Ineligible(reason) => reason,
        }
    }

    /// The choice a stored line holds, or `None` when the line holds a reason without an
    /// ineligible mark, which the screen cannot show.
    #[must_use]
    pub fn of_line(rare: &LineRareFields) -> Option<Self> {
        match (rare.ineligible_itc, rare.ineligible_reason) {
            (None, None) => Some(ItcChoice::Master),
            (Some(false), None) => Some(ItcChoice::Eligible),
            (Some(true), reason) => Some(ItcChoice::Ineligible(reason)),
            (None | Some(false), Some(_)) => None,
        }
    }

    /// The words that say what the choice means for the line.
    #[must_use]
    pub fn words(self) -> String {
        let key = match self {
            ItcChoice::Master => "invoice.itc_master",
            ItcChoice::Eligible => "invoice.itc_eligible",
            ItcChoice::Ineligible(None | Some(ItcMarkReason::Blocked)) => "invoice.itc_blocked",
            ItcChoice::Ineligible(Some(ItcMarkReason::TimeLimit)) => "invoice.itc_time_limit",
            ItcChoice::Ineligible(Some(ItcMarkReason::PlaceOfSupply)) => "invoice.itc_place",
        };
        crate::i18n::t(key)
    }
}

impl ParticularRow {
    pub(super) fn is_blank(&self) -> bool {
        self.ledger.is_none()
            && self.ledger_text.trim().is_empty()
            && self.amount_text.trim().is_empty()
    }
}

/// The side the particulars of `kind` are posted on: a sale credits its income ledger, a
/// purchase debits its expense ledger, a credit note (a sales return) debits and a debit note (a
/// purchase return) credits. The engine posts the tax lines on the same side.
pub(super) fn particular_side(kind: InvoiceKind) -> DrCr {
    match kind {
        InvoiceKind::Sales | InvoiceKind::DebitNote => DrCr::Cr,
        InvoiceKind::Purchase | InvoiceKind::CreditNote => DrCr::Dr,
    }
}

/// Evaluates a line amount the user typed. A plain number with more than two decimals (for
/// example `100.005`) is refused: [`eval_amount`] would round it to paise with no notice, and no
/// rounding rule for a typed line amount has provenance. Expressions (for example `10/3`) go to
/// [`eval_amount`], which rounds half up to paise; that rounding is not refused here.
pub(super) fn typed_amount(text: &str) -> Result<Paise, String> {
    if let Ok(plain) = parse_decimal(text)
        && plain.normalize().scale() > 2
    {
        return Err(format!(
            "'{}' has more than two decimal places; type the amount in whole paise",
            text.trim()
        ));
    }
    // An item line keeps no amount in a foreign currency (s26): its rupees alone would drop the
    // foreign amount the party's outstanding is read from.
    if crate::screens::voucher_entry::is_foreign_amount(text) {
        return Err(format!(
            "'{}' is in a foreign currency; type an item line's amount in rupees",
            text.trim()
        ));
    }
    eval_amount(text).map_err(|e| e.to_string())
}

/// The amount of one line: quantity x rate less discount, or the amount the user typed.
pub(super) fn line_amount(
    masters: &Masters,
    row: &InvoiceRow,
    line: usize,
) -> Result<Paise, InvoiceError> {
    Ok(line_value(masters, row, line)?.0)
}

/// [`line_amount`], with the line's working in a foreign currency when its rate is in one.
fn line_value(
    masters: &Masters,
    row: &InvoiceRow,
    line: usize,
) -> Result<(Paise, Option<ForeignLine>), InvoiceError> {
    let bad = |reason: String| InvoiceError::Line { line, reason };
    // Text that names no item: say what was typed and where to make the item (the screen cannot
    // create one: Alt+C is documented on ledger fields only).
    let item_id = row.item.ok_or_else(|| {
        let typed = row.item_text.trim();
        if typed.is_empty() {
            bad("choose an item".to_owned())
        } else {
            bad(format!(
                "no item named \"{typed}\". Pick one from the list or create it in Masters."
            ))
        }
    })?;
    let item = masters
        .stock_items
        .get(&item_id)
        .ok_or_else(|| bad("the item is not in the masters".to_owned()))?;
    let unit = masters
        .units
        .get(&item.unit)
        .ok_or_else(|| bad(format!("unit of '{}' is not in the masters", item.name)))?;
    if row.qty_text.trim().is_empty() {
        return Err(bad("quantity is missing".to_owned()));
    }
    let qty = parse_decimal(&row.qty_text).map_err(|e| bad(format!("quantity: {e}")))?;
    if qty.is_zero() {
        return Err(bad("quantity must be more than zero".to_owned()));
    }
    let too_fine = |q: Decimal| q.normalize().scale() > u32::from(unit.decimals);
    // The rate is for the billed quantity (`ledgerly_model::billed`).
    let billed = row
        .billed(qty)
        .map_err(|e| bad(format!("billed quantity: {e}")))?;
    if too_fine(qty) || billed.is_some_and(too_fine) {
        return Err(bad(format!(
            "unit '{}' allows {} decimal places",
            unit.symbol, unit.decimals
        )));
    }
    let qty = billed.unwrap_or(qty);
    let rate = parse_rate(&row.rate_text).map_err(|e| bad(format!("rate: {e}")))?;
    let discount = if row.discount_text.trim().is_empty() {
        Decimal::ZERO
    } else {
        parse_decimal(&row.discount_text).map_err(|e| bad(format!("discount: {e}")))?
    };
    if discount > Decimal::ONE_HUNDRED {
        return Err(bad("discount cannot be more than 100%".to_owned()));
    }
    let rate = match rate {
        RateText::Rupees(rate) => rate,
        RateText::Foreign(t) => {
            // The amount follows from the foreign rate and the rate of exchange (the help enters
            // no amount for such a line); a rupee amount typed over it would part from them.
            if !row.amount_text.trim().is_empty() {
                return Err(bad(
                    "the rate is in a foreign currency, so the amount follows from it; clear the \
                     amount"
                        .to_owned(),
                ));
            }
            let foreign = foreign_line(masters, &t, qty, discount, line)?;
            return Ok((foreign.amount, Some(foreign)));
        }
    };
    if !row.amount_text.trim().is_empty() {
        return typed_amount(&row.amount_text)
            .map(|a| (a, None))
            .map_err(|e| bad(format!("amount: {e}")));
    }
    let exact = Decimal::ONE_HUNDRED
        .checked_sub(discount)
        .and_then(|factor| qty.checked_mul(rate)?.checked_mul(factor))
        .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))
        .ok_or(InvoiceError::Money(MoneyError::Overflow))?;
    if exact.normalize().scale() > 2 {
        return Err(InvoiceError::NeedsAmount { line });
    }
    Ok((
        round_rupees_to_paise(exact, RoundingRule::HalfUpToPaise)?,
        None,
    ))
}

/// An invoice being entered, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each says one thing of the invoice, independent of the others"
)]
pub struct InvoiceDraft {
    /// The voucher type.
    pub type_id: VoucherTypeId,
    /// The kind of invoice.
    pub kind: InvoiceKind,
    /// Whether the voucher type asks the user for the number.
    pub number_required: bool,
    /// Date text, `dd-mm-yyyy` after Enter.
    pub date_text: String,
    /// The Voucher no. box as typed: the number of a Manual type, or of an Automatic (Manual
    /// Override) type over the prefilled one (round s40).
    pub number_text: String,
    /// The number the screen last prefilled in the box (Automatic (Manual Override)); a box still
    /// holding it leaves the number to the engine, so the save takes the next free one.
    pub number_prefill: Option<String>,
    /// Regular, or Optional once Ctrl+L marked it (round s110).
    pub status: VoucherStatus,
    /// The party, once picked.
    pub party: Option<LedgerId>,
    /// Party field text.
    pub party_text: String,
    /// Place of supply text.
    pub place_text: String,
    /// The sales or purchase ledger, once picked.
    pub account: Option<LedgerId>,
    /// Sales or purchase ledger field text.
    pub account_text: String,
    /// Supplier invoice number, original invoice number or order reference.
    pub reference_text: String,
    /// Supplier bill date or original invoice date, as typed (purchase, credit and debit notes).
    pub reference_date_text: String,
    /// How the invoice is entered.
    pub mode: InvoiceMode,
    /// The stock lines (item invoice).
    pub rows: Vec<InvoiceRow>,
    /// The particulars (accounting invoice).
    pub particulars: Vec<ParticularRow>,
    /// Narration.
    pub narration: String,
    /// The bill references typed for the party line. Empty means the default: for a bill-wise
    /// party one New Ref for the whole value, named by the voucher number.
    pub bills: Vec<BillRow>,
    /// The zero-rated choice and export details (a sale to a party outside India or to an SEZ).
    pub export: ExportDraft,
    /// The e-commerce operator a sale went through and the section that applies (round s99).
    pub ecommerce: EcommerceDraft,
    /// What the value of an invoice to another GSTIN of the company rests on (round s111).
    pub own_supply: Option<ledgerly_api::Rule28Value>,
    /// Which of the company's GSTINs the invoice belongs to (round s110).
    pub registration: GstinChoice,
    /// A debit note stated to be raised on a customer's invoice (round s105): an outward
    /// document, not a purchase return. Read through `customer_debit`, which ignores it on any
    /// other kind.
    pub customer_debit_note: bool,
    /// Whether a sum the party paid back of an advance counts towards the year's TDS limits, as the
    /// TDS card (Alt+T) of this purchase was answered (round s111).
    pub paid_back: Option<ledgerly_api::tds::rules::PaidBack>,
    /// "Applicable for Reverse Charge" set for this purchase alone with F12; `None` follows the
    /// ledgers and items of the lines (<https://help.tallysolutions.com/gst-reverse-charge-mechanism/>,
    /// read 2026-11-29).
    pub reverse_charge: Option<bool>,
    /// The date of supply as typed, asked only on a purchase marked reverse charge: the time of
    /// supply then follows CGST Act s.12(3)/13(3), not the voucher date.
    pub supply_date_text: String,
    /// The day the goods or services of a purchase bill were accepted, as typed (round s110,
    /// `acceptance`); empty when it is the invoice date.
    pub acceptance_text: String,
    /// The address of delivery of a sale, where it is not the buyer's (round s111, `delivery`).
    pub delivery: super::delivery::DeliveryDraft,
    /// The tracking number of a delivery or receipt note the invoice bills (round s25,
    /// `tracking`): every stock line carries it and so moves no stock, the note moved it, except
    /// a line marked [`InvoiceRow::off_note`].
    pub tracking: Option<String>,
    /// The sales or purchase order the invoice bills, with the items the engine lists as pending
    /// on it (round s25, `order`): the stock lines of those items carry its Order No.
    pub order: Option<OrderPick>,
    /// The Price Level of a sales invoice (round s25, the `price` module): the party's
    /// "Pricing level applicable" when the party is picked, and changeable; `None` is Not
    /// Applicable. The voucher does not record it; it only chooses the rates offered.
    pub price_level: Option<String>,
    /// Whether the company has GST enabled (round s27). A company without GST enters its
    /// invoices with no tax: no place of supply is asked or read, and the accounting lines are
    /// the party and the sales or purchase ledgers alone
    /// (<https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>,
    /// read 2026-11-30). `true` for a new draft; the screen sets it from the company.
    pub gst_enabled: bool,
    /// Whether the company uses separate Actual and Billed quantity columns (round s111,
    /// `billed`). `false` for a new draft; the screen sets it from the company.
    pub actual_billed: bool,
    /// The cash or bank ledger the invoice value was received (or paid) in, when the party is
    /// the buyer (or supplier) and not the ledger the value is on: a cash sale entered with Cash
    /// as the Party A/c name and the buyer in Party Details
    /// (<https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>,
    /// read 2026-12-06). An alteration sets it from the stored voucher (round s33); a new sale sets
    /// it when Cash or a bank is typed as the Party A/c name (round s34). Such an invoice takes no
    /// bill references.
    pub received_in: Option<LedgerId>,
    /// The text of the Received in box of a sale, while the box is shown (round s34): `None`
    /// when the sale never had a cash or bank ledger there; empty after it was cleared to make a
    /// credit sale.
    pub received_text: Option<String>,
    /// The input credit choice of an item purchase, by the purchase ledger its items post to
    /// (round s92): one choice covers every item on that ledger, as the engine makes one line
    /// of them. Only the ledger the invoice now posts to is stored; a choice for another ledger
    /// is kept here but never reaches the voucher.
    pub itc_marks: BTreeMap<LedgerId, ItcChoice>,
}

/// The order an invoice is made against: its Order No. and the items the engine lists as
/// pending on it for the party.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderPick {
    /// The Order No.
    pub number: String,
    /// The order's items still pending; only lines of these items carry the Order No.
    pub items: Vec<ledgerly_core::StockItemId>,
}

/// What [`InvoiceDraft`] puts in a voucher: its mode, ledger lines, stock lines and the amounts
/// in a foreign currency.
type EntryLines = (
    VoucherMode,
    Vec<LedgerLine>,
    Vec<InventoryLine>,
    Vec<LineForex>,
);

impl InvoiceDraft {
    /// An empty item invoice of `kind` dated `date_text`, with one blank line.
    #[must_use]
    pub fn new(
        type_id: VoucherTypeId,
        kind: InvoiceKind,
        number_required: bool,
        date_text: String,
    ) -> Self {
        InvoiceDraft {
            type_id,
            kind,
            number_required,
            date_text,
            number_text: String::new(),
            number_prefill: None,
            status: VoucherStatus::Regular,
            party: None,
            party_text: String::new(),
            place_text: String::new(),
            account: None,
            account_text: String::new(),
            reference_text: String::new(),
            reference_date_text: String::new(),
            mode: InvoiceMode::Item,
            rows: vec![InvoiceRow::default()],
            particulars: vec![ParticularRow::default()],
            narration: String::new(),
            bills: Vec::new(),
            export: ExportDraft::default(),
            ecommerce: EcommerceDraft::default(),
            own_supply: None,
            registration: GstinChoice::default(),
            customer_debit_note: false,
            paid_back: None,
            reverse_charge: None,
            supply_date_text: String::new(),
            acceptance_text: String::new(),
            delivery: super::delivery::DeliveryDraft::default(),
            tracking: None,
            order: None,
            price_level: None,
            gst_enabled: true,
            actual_billed: false,
            received_in: None,
            received_text: None,
            itc_marks: BTreeMap::new(),
        }
    }

    /// The same invoice entered in `mode`.
    #[must_use]
    pub fn in_mode(self, mode: InvoiceMode) -> Self {
        InvoiceDraft { mode, ..self }
    }

    /// Whether the party line takes bill references: the party tracks bills and the value is
    /// on the party, not received in cash or a bank.
    #[must_use]
    pub fn takes_bills(&self, masters: &Masters) -> bool {
        self.received_in.is_none()
            && self
                .party
                .and_then(|p| masters.ledgers.get(&p))
                .is_some_and(|l| l.bill_wise.is_some())
    }

    /// The number typed in the Voucher no. box: none when blank or still the prefilled number.
    pub(super) fn typed_number(&self) -> Option<String> {
        let typed = self.number_text.trim();
        if self.number_prefill.as_deref() == Some(typed) {
            return None;
        }
        nonblank(typed)
    }

    /// `true` when nothing but the date has been entered.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.party.is_none()
            && self.account.is_none()
            && self.party_text.trim().is_empty()
            && self.account_text.trim().is_empty()
            && self.place_text.trim().is_empty()
            && self.typed_number().is_none()
            && self.reference_text.trim().is_empty()
            && self.narration.trim().is_empty()
            && self.rows.iter().all(InvoiceRow::is_blank)
            && self.particulars.iter().all(ParticularRow::is_blank)
            && self.bills.iter().all(BillRow::is_blank)
            && self.export.is_blank()
            && self.delivery.is_blank()
            && self.ecommerce.is_blank()
            && !self.customer_debit_note
    }

    /// The bill references to hand the engine with the invoice; rows with nothing typed are
    /// skipped. An amount may be typed in a foreign currency, `$60 @ 82` (round s26), for an
    /// invoice priced in one: the bill then carries that amount and its value in rupees.
    ///
    /// # Errors
    /// [`InvoiceError::Bill`] when a type names none of the four or an amount is neither a plain
    /// amount nor a complete one in a currency of `masters`.
    pub fn party_bills(&self, masters: &Masters) -> Result<Vec<PartyBill>, InvoiceError> {
        // Cash and bank ledgers keep no bills.
        if self.received_in.is_some() {
            return Ok(Vec::new());
        }
        let mut out = Vec::with_capacity(self.bills.len());
        for (index, row) in self.bills.iter().enumerate() {
            if row.is_blank() {
                continue;
            }
            let line = index.saturating_add(1);
            let kind = if row.kind_text.trim().is_empty() {
                BillRefKind::New
            } else {
                BillRow::parse_kind(&row.kind_text).ok_or_else(|| InvoiceError::Bill {
                    line,
                    reason: format!(
                        "'{}' is not New Ref, Agst Ref, Advance or On Account",
                        row.kind_text.trim()
                    ),
                })?
            };
            let (amount, forex) = if row.amount_text.trim().is_empty() {
                (None, None)
            } else if let Some(typed) = bill_forex(masters, &row.amount_text, line) {
                let (rupees, forex) = typed?;
                (Some(rupees), Some(forex))
            } else {
                let rupees =
                    typed_amount(&row.amount_text).map_err(|reason| InvoiceError::Bill {
                        line,
                        reason: format!("amount: {reason}"),
                    })?;
                (Some(rupees), None)
            };
            out.push(PartyBill {
                kind,
                name: row.name.trim().to_owned(),
                amount,
                credit_days: None,
                due_date: None,
                forex,
            });
        }
        Ok(out)
    }

    /// `true` when a line's ledger (accounting invoice, as voucher) or stock item (item invoice)
    /// is marked "Applicable for Reverse Charge". Only a purchase is ever marked.
    #[must_use]
    pub fn masters_reverse_charge(&self, masters: &Masters) -> bool {
        self.reverse_charge_source(masters).is_some()
    }

    /// The name of the first line's ledger or stock item marked "Applicable for Reverse Charge";
    /// `None` when there is none or the invoice is not a purchase.
    #[must_use]
    pub fn reverse_charge_source(&self, masters: &Masters) -> Option<String> {
        match self.kind {
            InvoiceKind::Purchase => {}
            InvoiceKind::Sales | InvoiceKind::CreditNote | InvoiceKind::DebitNote => return None,
        }
        match self.mode {
            InvoiceMode::Item => self
                .rows
                .iter()
                .filter_map(|r| r.item.and_then(|id| masters.stock_items.get(&id)))
                .find(|i| i.reverse_charge)
                .map(|i| i.name.clone()),
            InvoiceMode::Accounting | InvoiceMode::AsVoucher => self
                .particulars
                .iter()
                .filter_map(|r| r.ledger.and_then(|id| masters.ledgers.get(&id)))
                .find(|l| l.gst.as_ref().is_some_and(|g| g.reverse_charge))
                .map(|l| l.name.clone()),
        }
    }

    /// `true` when this purchase is marked reverse charge: the F12 choice when one is made, else
    /// the lines' ledgers or items. A sale or a note is never marked, nor is any invoice of a
    /// company without GST: reverse charge is a GST rule (round s27).
    #[must_use]
    pub fn is_reverse_charge(&self, masters: &Masters) -> bool {
        if !self.gst_enabled {
            return false;
        }
        match self.kind {
            InvoiceKind::Purchase => self
                .reverse_charge
                .unwrap_or_else(|| self.masters_reverse_charge(masters)),
            InvoiceKind::Sales | InvoiceKind::CreditNote | InvoiceKind::DebitNote => false,
        }
    }

    /// The typed supply date: `None` when nothing is typed.
    ///
    /// # Errors
    /// [`InvoiceError::SupplyDate`] when the text is not a date.
    pub fn supply_date(&self, fy: FinancialYear) -> Result<Option<Date>, InvoiceError> {
        if self.supply_date_text.trim().is_empty() {
            return Ok(None);
        }
        parse_entry_date(&self.supply_date_text, fy)
            .map(Some)
            .map_err(|e| InvoiceError::SupplyDate(e.to_string()))
    }

    /// The typed reference date: `None` when nothing is typed. A day and month with no year is the
    /// latest such day that is not after the invoice's own: the supplier's bill, the order or the
    /// invoice a note corrects was there first. "28-3" on an invoice of 5 April is last week, not
    /// the end of the financial year (round s110); its rate of tax follows it.
    ///
    /// # Errors
    /// [`InvoiceError::Date`] when the text is not a date.
    pub fn reference_date(&self, fy: FinancialYear) -> Result<Option<Date>, InvoiceError> {
        if self.reference_date_text.trim().is_empty() {
            return Ok(None);
        }
        let typed = parse_entry_date(&self.reference_date_text, fy)?;
        let no_year = self.reference_date_text.trim().split(['-', '/']).count() == 2;
        let entered = parse_entry_date(&self.date_text, fy).ok();
        if !no_year || entered.is_none_or(|day| typed <= day) {
            return Ok(Some(typed));
        }
        let earlier = typed
            .year()
            .checked_sub(1)
            .and_then(|year| Date::from_calendar_date(year, typed.month(), typed.day()).ok());
        Ok(Some(earlier.unwrap_or(typed)))
    }

    /// The voucher to hand to the tax engine: the header and the inventory lines (item invoice)
    /// or the particulars (accounting invoice), and nothing else. The party line, the tax lines
    /// and the stored GST are the engine's to produce.
    ///
    /// # Errors
    /// An [`InvoiceError`] naming the first thing that is missing or wrong.
    pub fn build_voucher(
        &self,
        masters: &Masters,
        fy: FinancialYear,
    ) -> Result<Voucher, InvoiceError> {
        self.build(masters, fy, false)
    }

    /// The new batches the invoice's allocations name, which saving creates before the voucher
    /// (round s25; see the `allocation` module).
    ///
    /// # Errors
    /// [`InvoiceError::Line`] when a new batch's dates are wrong.
    pub fn planned_batches(&self, masters: &Masters) -> Result<Vec<Batch>, InvoiceError> {
        planned_batches(masters, &self.rows)
    }

    /// The voucher of the lines that are valid, leaving out each line that has a problem (an
    /// item with no quantity, text that names no item). The engine is asked about it so the
    /// valid lines can show their own amount and rate while another line is still being fixed;
    /// it is never saved. An error when the header is incomplete or no line is valid.
    ///
    /// # Errors
    /// An [`InvoiceError`] naming the first thing that is missing or wrong outside the lines.
    pub fn build_partial(
        &self,
        masters: &Masters,
        fy: FinancialYear,
    ) -> Result<Voucher, InvoiceError> {
        self.build(masters, fy, true)
    }

    /// Every line problem, in line order, each worded for the red box ("Line 2: quantity: type a
    /// number."), and the box's summary when there is more than one.
    #[must_use]
    pub fn validation_summary(&self, masters: &Masters) -> Option<String> {
        let problems = self.line_problems(masters);
        match problems.as_slice() {
            [] => None,
            [one] => Some(one.clone()),
            many => Some(format!(
                "{} things to fix before saving\n{}",
                many.len(),
                many.join("\n")
            )),
        }
    }

    /// The problem of each invalid line, as a sentence.
    fn line_problems(&self, masters: &Masters) -> Vec<String> {
        let sentence = |e: &InvoiceError| {
            let text = e.to_string();
            let mut chars = text.chars();
            let head: String = chars
                .next()
                .map_or_else(String::new, |c| c.to_uppercase().collect());
            let mut out = format!("{head}{}", chars.as_str());
            if !out.ends_with('.') {
                out.push('.');
            }
            out
        };
        match self.mode {
            InvoiceMode::Item => self
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| !row.is_blank())
                .filter_map(|(i, row)| {
                    line_amount(masters, row, i.saturating_add(1))
                        .err()
                        .map(|e| sentence(&e))
                })
                .collect(),
            InvoiceMode::Accounting | InvoiceMode::AsVoucher => self
                .particulars
                .iter()
                .enumerate()
                .filter(|(_, row)| !row.is_blank())
                .filter_map(|(i, row)| {
                    self.particular_problem(masters, i, row).map(|reason| {
                        sentence(&InvoiceError::Line {
                            line: i.saturating_add(1),
                            reason,
                        })
                    })
                })
                .collect(),
        }
    }

    /// The place of supply as typed: none for an export, whose place is outside India and not
    /// read (IGST Act s.7(5)), and none for a company without GST, which is not asked one.
    fn place(&self, zero_rated: Option<ZeroRatedParty>) -> Result<Option<StateCode>, InvoiceError> {
        if !self.gst_enabled {
            return Ok(None);
        }
        match zero_rated {
            Some(ZeroRatedParty::Overseas) => Ok(None),
            Some(ZeroRatedParty::Sez) | None => Ok(Some(parse_place(&self.place_text)?)),
        }
    }

    /// The voucher's mode with its ledger lines, stock lines and foreign currency amounts, for the
    /// mode the invoice is entered in.
    fn entry_lines(&self, masters: &Masters, lenient: bool) -> Result<EntryLines, InvoiceError> {
        Ok(match self.mode {
            InvoiceMode::Item => {
                let account = self.account.ok_or(InvoiceError::Missing {
                    field: self.kind.account_label(),
                })?;
                let (lines, forex) = self.inventory_lines(masters, account, lenient)?;
                (
                    VoucherMode::ItemInvoice,
                    self.item_mark_lines(account),
                    lines,
                    forex,
                )
            }
            InvoiceMode::Accounting => (
                VoucherMode::AccountingInvoice,
                self.particular_lines(masters, lenient)?,
                Vec::new(),
                Vec::new(),
            ),
            InvoiceMode::AsVoucher => (
                VoucherMode::AsVoucher,
                self.particular_lines(masters, lenient)?,
                Vec::new(),
                Vec::new(),
            ),
        })
    }

    /// The Price Level, which only a sales invoice has.
    fn sale_price_level(&self) -> Option<&str> {
        match self.kind {
            InvoiceKind::Sales => self.price_level.as_deref(),
            InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => None,
        }
    }

    fn build(
        &self,
        masters: &Masters,
        fy: FinancialYear,
        lenient: bool,
    ) -> Result<Voucher, InvoiceError> {
        let date = parse_entry_date(&self.date_text, fy)?;
        let reference_date = self.reference_date(fy)?;
        if self.customer_debit() && self.mode == InvoiceMode::Item {
            // A price rise has no quantity and no rate (the product's page), and this sheet asks
            // for both on a stock line, so the increase is entered under Particulars.
            return Err(InvoiceError::Line {
                line: 1,
                reason: "a debit note on a customer's invoice has no quantity: press Ctrl+H, choose Accounting mode and enter the increase as the amount".to_owned(),
            });
        }
        if self.number_required && self.number_text.trim().is_empty() {
            return Err(InvoiceError::Missing {
                field: "voucher number",
            });
        }
        let missing_party = InvoiceError::Missing {
            field: self.kind.party_label(),
        };
        let party = self.party.ok_or_else(|| missing_party.clone())?;
        if !masters.ledgers.contains_key(&party) {
            return Err(missing_party);
        }
        if self.registration.is_missing() {
            return Err(InvoiceError::Registration);
        }
        let zero_rated = zero_rated_party(self.supply_party(masters, fy).as_deref());
        // An export's place of supply is outside India: it is not asked, and the engine does not
        // read one (IGST Act s.7(5)).
        let place = self.place(zero_rated)?;
        let mut extra = match self.kind {
            InvoiceKind::Sales => {
                let mut extra = self.export.extra(zero_rated, fy)?;
                extra.extend(self.delivery.extra()?);
                extra
            }
            InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => {
                BTreeMap::new()
            }
        };
        extra.extend(self.own_supply_field(masters));
        let ecommerce = self.ecommerce_supply()?;
        let (mode, ledger_lines, inventory_lines, forex) = self.entry_lines(masters, lenient)?;
        // The supply date is the engine's to check: an empty one goes through, and the engine
        // refuses the purchase with its own reason.
        let reverse_charge = self.is_reverse_charge(masters);
        let supply_date = if reverse_charge {
            self.supply_date(fy)?
        } else {
            None
        };
        let mut voucher = Voucher {
            id: UNASSIGNED_VOUCHER_ID,
            type_id: self.type_id,
            number: self.typed_number().map(Into::into),
            rare: ledgerly_model::RareFields {
                supply_date,
                extra: extra.into(),
                // The Price Level is a sales invoice's (the sales with price list page); kept on
                // the voucher so it shows when the voucher is opened and an alteration keeps it.
                price_level: self.sale_price_level().map(Into::into),
                // The stock lines priced in a foreign currency; the engine adds the party's when
                // it builds the accounting lines.
                forex: forex.into(),
                ecommerce,
                // Not `customer_debit()`: a stored note keeps the fact in a company without GST,
                // whose sheet does not show it.
                customer_debit_note: self.kind == InvoiceKind::DebitNote
                    && self.customer_debit_note,
                gst_registration: self.registration.chosen().cloned(),
                acceptance_date: self.acceptance_date(fy)?,
                ..ledgerly_model::RareFields::EMPTY
            }
            .into(),
            date,
            status: self.status,
            mode,
            party: Some(party),
            place_of_supply: place,
            reverse_charge,
            reference: nonblank(&self.reference_text).map(Into::into),
            reference_date,
            narration: self.narration.trim().to_owned().into(),
            ledger_lines: ledger_lines.into(),
            inventory_lines: inventory_lines.into(),
            gst: None,
            tally: None,
        };
        crate::screens::voucher_entry::repaid::mark(&mut voucher, self.paid_back);
        Ok(voucher)
    }

    /// Why particular `index` (`row`) cannot be a ledger line yet; `None` when it can.
    pub(super) fn particular_problem(
        &self,
        masters: &Masters,
        index: usize,
        row: &ParticularRow,
    ) -> Option<String> {
        let _ = index;
        let Some(ledger) = row.ledger.filter(|id| masters.ledgers.contains_key(id)) else {
            return Some("choose a ledger".to_owned());
        };
        // As voucher: a GST ledger needs no amount, the engine fills it (a typed one is
        // replaced). A company without GST has no engine to fill it (round s27).
        if self.mode == InvoiceMode::AsVoucher
            && self.gst_enabled
            && row.amount_text.trim().is_empty()
            && is_gst_tax_ledger(masters, ledger)
        {
            return None;
        }
        match typed_amount(&row.amount_text) {
            Err(e) => Some(format!("amount: {e}")),
            Ok(amount) if amount.is_zero() || amount.is_negative() => {
                Some("the amount must be more than zero".to_owned())
            }
            Ok(_) => None,
        }
    }

    /// Whether the invoice can carry an input credit choice: a purchase entered as an item or an
    /// accounting invoice in a company with GST. The engine reads the mark on the purchase
    /// ledger line it makes: of a particular for an accounting invoice, of the ledger the items
    /// post to for an item invoice.
    #[must_use]
    pub fn takes_itc_choice(&self) -> bool {
        let purchase = match self.kind {
            InvoiceKind::Purchase => true,
            InvoiceKind::Sales | InvoiceKind::CreditNote | InvoiceKind::DebitNote => false,
        };
        let by_lines = match self.mode {
            InvoiceMode::Item | InvoiceMode::Accounting => true,
            InvoiceMode::AsVoucher => false,
        };
        purchase && self.gst_enabled && by_lines
    }

    /// The choice that covers the items of an item purchase: the purchase ledger and what the
    /// user chose for it. `None` when the invoice takes no choice there or no ledger is picked.
    #[must_use]
    pub fn item_itc_choice(&self) -> Option<(LedgerId, ItcChoice)> {
        if !self.takes_itc_choice() || self.mode != InvoiceMode::Item {
            return None;
        }
        let account = self.account?;
        Some((
            account,
            self.itc_marks.get(&account).copied().unwrap_or_default(),
        ))
    }

    /// The mark-only line an item purchase's draft voucher carries for its purchase ledger when
    /// the user chose something. The engine reads it and replaces it with the ledger line it
    /// makes, so the mark is stored on that line alone.
    fn item_mark_lines(&self, account: LedgerId) -> Vec<LedgerLine> {
        let Some((ledger, choice)) = self.item_itc_choice().filter(|(l, _)| *l == account) else {
            return Vec::new();
        };
        if choice == ItcChoice::Master {
            return Vec::new();
        }
        vec![LedgerLine {
            ledger,
            amount: SignedAmount {
                amount: Paise::ZERO,
                side: particular_side(self.kind),
            },
            bills: Vec::new().into(),
            cost: Vec::new().into(),
            rare: LineRare::from(LineRareFields {
                bank: None,
                ineligible_itc: choice.flag(),
                ineligible_reason: choice.reason(),
            }),
        }]
    }

    /// The rare fields of the ledger line made from `row`: its input credit choice, when the
    /// invoice takes one.
    fn particular_rare(&self, row: &ParticularRow) -> LineRare {
        if !self.takes_itc_choice() || self.mode != InvoiceMode::Accounting {
            return LineRare::new();
        }
        LineRare::from(LineRareFields {
            bank: None,
            ineligible_itc: row.itc.flag(),
            ineligible_reason: row.itc.reason(),
        })
    }

    /// The non-blank particulars as ledger lines on the kind's side, in typed order. When
    /// `lenient`, a particular with a problem is left out.
    fn particular_lines(
        &self,
        masters: &Masters,
        lenient: bool,
    ) -> Result<Vec<LedgerLine>, InvoiceError> {
        let side = particular_side(self.kind);
        let mut lines = Vec::new();
        for (index, row) in self.particulars.iter().enumerate() {
            if row.is_blank() {
                continue;
            }
            if let Some(reason) = self.particular_problem(masters, index, row) {
                if lenient {
                    continue;
                }
                return Err(InvoiceError::Line {
                    line: index.saturating_add(1),
                    reason,
                });
            }
            let engine_fills = self.mode == InvoiceMode::AsVoucher
                && self.gst_enabled
                && row.amount_text.trim().is_empty()
                && row.ledger.is_some_and(|l| is_gst_tax_ledger(masters, l));
            let amount = if engine_fills {
                Paise::ZERO
            } else {
                typed_amount(&row.amount_text).map_err(|reason| InvoiceError::Line {
                    line: index.saturating_add(1),
                    reason: format!("amount: {reason}"),
                })?
            };
            let ledger = row
                .ledger
                .ok_or(InvoiceError::Missing { field: "a ledger" })?;
            // Round s49: the particular's cost centres, when its ledger takes them. A line being
            // typed (lenient) shows its tax without them.
            let takes_cost = masters
                .ledgers
                .get(&ledger)
                .is_some_and(|l| l.cost_centres_applicable);
            let cost = if takes_cost {
                match super::cost::line_cost(masters, &row.cost, index.saturating_add(1), true) {
                    Ok(cost) => cost,
                    Err(_) if lenient => Vec::new(),
                    Err(e) => return Err(e),
                }
            } else {
                Vec::new()
            };
            lines.push(LedgerLine {
                ledger,
                amount: SignedAmount { amount, side },
                bills: Vec::new().into(),
                cost: cost.into(),
                rare: self.particular_rare(row),
            });
        }
        if lines.is_empty() {
            return Err(InvoiceError::Missing { field: "a ledger" });
        }
        Ok(lines)
    }

    fn inventory_lines(
        &self,
        masters: &Masters,
        account: LedgerId,
        lenient: bool,
    ) -> Result<(Vec<InventoryLine>, Vec<LineForex>), InvoiceError> {
        let mut lines = Vec::new();
        let mut forex = Vec::new();
        let planned = planned_batches(masters, &self.rows)?;
        for (index, row) in self.rows.iter().enumerate() {
            if row.is_blank() {
                continue;
            }
            match inventory_line(masters, &planned, row, index.saturating_add(1), account) {
                Ok((mut line, foreign)) => {
                    if let Some(amount) = foreign {
                        let at = u32::try_from(lines.len()).map_err(|_| InvoiceError::Line {
                            line: index.saturating_add(1),
                            reason: "the invoice has too many lines".to_owned(),
                        })?;
                        forex.push(LineForex {
                            target: ForexTarget::Item(at),
                            amount,
                        });
                    }
                    // Round s47: the line's cost centres, when its ledger takes them. A line
                    // being typed (lenient) shows its tax without them.
                    let takes_cost = masters
                        .ledgers
                        .get(&account)
                        .is_some_and(|l| l.cost_centres_applicable);
                    if takes_cost {
                        match super::cost::line_cost(
                            masters,
                            &row.cost,
                            index.saturating_add(1),
                            false,
                        ) {
                            Ok(cost) => line.refs.cost = cost.into(),
                            Err(_) if lenient => {}
                            Err(e) => return Err(e),
                        }
                    }
                    if !row.off_note {
                        line.refs.tracking.clone_from(&self.tracking);
                    }
                    if let Some(pick) = self.order.as_ref().filter(|p| p.items.contains(&line.item))
                    {
                        line.refs.order = Some(pick.number.clone());
                    }
                    lines.push(line);
                }
                Err(InvoiceError::Line { .. } | InvoiceError::NeedsAmount { .. }) if lenient => {}
                Err(e) => return Err(e),
            }
        }
        if lines.is_empty() {
            return Err(InvoiceError::Missing { field: "an item" });
        }
        Ok((lines, forex))
    }
}

/// One typed row as an inventory line posted to `account`, with its amount in a foreign
/// currency when its rate is in one.
fn inventory_line(
    masters: &Masters,
    planned: &[Batch],
    row: &InvoiceRow,
    line: usize,
    account: LedgerId,
) -> Result<(InventoryLine, Option<ForexAmount>), InvoiceError> {
    let (amount, foreign) = line_value(masters, row, line)?;
    let Some(item) = row.item.and_then(|id| masters.stock_items.get(&id)) else {
        return Err(InvoiceError::Line {
            line,
            reason: "choose an item".to_owned(),
        });
    };
    let number = |label: &str, text: &str| {
        parse_decimal(text).map_err(|reason| InvoiceError::Line {
            line,
            reason: format!("{label}: {reason}"),
        })
    };
    let qty = number("quantity", &row.qty_text)?;
    let billed = row.billed(qty).map_err(|reason| InvoiceError::Line {
        line,
        reason: format!("billed quantity: {reason}"),
    })?;
    let rate = match foreign {
        Some(f) => f.rupee_rate,
        None => number("rate", &row.rate_text)?,
    };
    let discount = if row.discount_text.trim().is_empty() {
        None
    } else {
        Some(number("discount", &row.discount_text)?)
    };
    let godowns = line_allocations(
        masters,
        item,
        planned,
        row,
        line,
        qty,
        rate,
        discount.unwrap_or(Decimal::ZERO),
        amount,
    )?;
    let line = InventoryLine {
        refs: ledgerly_model::LineRefs {
            billed: billed.map(Qty),
            ..ledgerly_model::LineRefs::default()
        },
        item: item.id,
        qty: Qty(qty),
        unit: item.unit,
        rate: Rate(rate),
        discount_percent: discount.map(Rate),
        amount,
        ledger: Some(account),
        godowns,
    };
    Ok((line, foreign.map(|f| f.forex)))
}

fn nonblank(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty()).then(|| t.to_owned())
}
