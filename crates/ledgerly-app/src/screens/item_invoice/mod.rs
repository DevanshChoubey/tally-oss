//! Item invoice entry. **Card U5** implements this module.
//!
//! Frozen interface (plan card U5):
//!
//! ```text
//! pub struct <Name>Screen { .. }
//! impl Screen for <Name>Screen { .. }
//! ```
//!
//! Here `<Name>` is `ItemInvoice`. The screen enters sales, purchase, credit-note and debit-note
//! vouchers as item invoices (party, place of supply, a sales or purchase ledger and stock lines).
//! Every other voucher kind answers [`Outcome::Unsupported`] from [`ItemInvoiceScreen::open`].
//!
//! It also enters them as accounting invoices ([`InvoiceMode::Accounting`], opened with
//! [`ItemInvoiceScreen::open_in`]): the party, then ledgers "under Particulars" with their
//! amounts, and no sales or purchase ledger field (help.tallysolutions.com/sales-of-goods-services/
//! and help.tallysolutions.com/tally-prime/sales-process/faq-sales/, read 2026-11-23). The engine
//! adds the party line and the tax lines, as it does for an item invoice.
//!
//! An export also asks the shipping bill and the port (the `export` module, round s23); the
//! s.16(3) choice is the sales ledger's nature of transaction and the country the party's. An
//! export's place of supply is outside India and not asked.
//!
//! # Where the numbers come from (rule C4: the UI never sums anything)
//!
//! * A line amount is quantity times rate, less the discount percent. It is arithmetic on what
//!   the user typed, done with checked decimals. The product is exact in rupees only when it has
//!   at most two decimals; otherwise the screen says so and asks for the amount to be typed
//!   (no rounding rule for a line amount has provenance yet, so none is applied silently).
//!   A typed amount that is a plain number with more than two decimals is refused
//!   (`draft::typed_amount`). A typed expression such as `10/3` is still rounded half up to paise
//!   by `eval_amount` in `voucher_entry.rs`; that rounding is an open item, not refused here.
//! * Tax, round-off, the invoice total and the accounting lines all come from the engine. This
//!   crate cannot call the GST engine (it depends on neither `ledgerly-gst` nor
//!   `ledgerly-engine`), so the host does: it takes [`ItemInvoiceScreen::take_compute_request`],
//!   runs the engine on that voucher and hands the answer back with
//!   [`ItemInvoiceScreen::set_gst`] as a [`GstResult`]. The screen shows exactly that answer.
//! * An answer belongs to the exact voucher it was computed for. Any edit that changes the
//!   voucher makes the answer stale: the block then says "not computed yet", never old figures,
//!   and Save refuses ([`GstStatus`]).
//! * The amount in words is [`ledgerly_core::format::amount_in_words`] of the engine's invoice
//!   total.
//!
//! # Not built here (reported, not guessed)
//!
//! Godown and batch allocation, bill references on a bill-wise party, and units other than the
//! item's own are `Unsupported` ([`InvoiceError::Unsupported`]). Alt+C creates a ledger from the
//! party, sales/purchase ledger or Particulars ledger field (the `create` submodule); it creates
//! no stock item, since
//! the pages read document Alt+C on ledger fields only.
//! The place of supply is never defaulted: the user sets it.
//!
//! # Keys are fixed here (deliberate exception)
//!
//! Ctrl+A and Ctrl+S (save), Enter, Esc, the arrow keys and the Y and N of the discard prompt are
//! hard-coded in the `keys` and `draw` submodules, not read from the keymap. The keymap (card U2, `keymap.rs`)
//! is a frozen stub in this build with no lookup this screen could call, and the other screens
//! read their keys the same way. When the keymap is merged the one key table in `keys` is the
//! place to switch over; until then remapping a key in the keymap does not change this screen.

mod acceptance;
mod alloc_panel;
mod allocation;
mod alter;
mod billed;
mod compute;
mod cost;
mod create;
mod customer_debit;
mod delivery;
mod draft;
mod draw;
mod ecommerce;
mod export;
pub(crate) mod extras;
mod forex;
mod from_bill;
mod keys;
mod own_supply;
pub(crate) use keys::consume_exact;
mod nav;
mod order;
mod party_registration;
mod picker;
mod port_list;
mod price;
mod tax_ledger;
mod tax_missing;
mod tracking;

use self::picker::ledger_hits;
use crate::screens::voucher_entry::{CreateForm, CreateLedgerRequest};
use crate::screens::voucher_entry::{
    EntryDateError, LedgerHit, OpenError, format_entry_date, parse_entry_date,
};
use crate::shell::submit::CommandReply;
use crate::ui::format;
use crate::worker::Ticket;
use ledgerly_api::{EligibleItc, PartyBill};
use ledgerly_core::format::amount_in_words;
use ledgerly_core::{
    Date, Decimal, FinancialYear, LedgerId, MoneyError, Outcome, Paise, SignedAmount, StateCode,
    Unsupported, VoucherTypeId,
};
use ledgerly_model::{
    BaseVoucherKind, Books, LedgerLine, Masters, NumberingMethod, StoredGst, Voucher, VoucherMode,
};
use std::collections::{BTreeMap, VecDeque};
use std::str::FromStr;
use thiserror::Error;

pub(crate) use self::allocation::parse_full_date;
pub use self::allocation::{
    AllocColumn, AllocPanel, AllocRow, BatchHit, GodownHit, alloc_columns, asks_allocations,
    asks_godowns, planned_batches, search_batches, search_godowns,
};
pub use self::cost::{CostBox, CostPanel, CostPart};
pub use self::delivery::{DeliveryDraft, DeliveryPart};
pub use self::draft::{
    BillRow, InvoiceDraft, InvoiceRow, ItcChoice, ListedFill, OrderPick, ParticularRow, PriceKey,
};
pub use self::draw::{LineShown, VoucherRow, place_note_parts, reverse_charge_rows, tax_rows};
pub use self::ecommerce::{EcommerceDraft, operator_ledgers};
pub use self::export::{ExportDraft, ExportField, ZeroRatedParty, export_fields};
pub use self::picker::{ItemHit, search_items};

/// How many type-ahead entries are listed at most.
const PICKER_LIMIT: usize = 50;
/// Longest number text that is parsed.
const MAX_NUMBER_CHARS: usize = 30;

// ---------------------------------------------------------------------------------------------
// Voucher kinds
// ---------------------------------------------------------------------------------------------

/// The voucher kinds this screen enters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceKind {
    /// Sales invoice.
    Sales,
    /// Purchase invoice.
    Purchase,
    /// Credit note.
    CreditNote,
    /// Debit note.
    DebitNote,
}

impl InvoiceKind {
    /// The invoice kind of a voucher type's base, or `Unsupported` for kinds this screen does not
    /// enter.
    #[must_use]
    pub fn from_base(base: BaseVoucherKind) -> Outcome<InvoiceKind> {
        match base {
            BaseVoucherKind::Sales => Outcome::Value(InvoiceKind::Sales),
            BaseVoucherKind::Purchase => Outcome::Value(InvoiceKind::Purchase),
            BaseVoucherKind::CreditNote => Outcome::Value(InvoiceKind::CreditNote),
            BaseVoucherKind::DebitNote => Outcome::Value(InvoiceKind::DebitNote),
            BaseVoucherKind::Contra
            | BaseVoucherKind::Payment
            | BaseVoucherKind::Receipt
            | BaseVoucherKind::Journal
            | BaseVoucherKind::Memorandum
            | BaseVoucherKind::ReversingJournal => Outcome::unsupported(
                format!("{base:?} voucher on the item invoice screen"),
                crate::i18n::lit(
                    "plain debit and credit vouchers are entered on the accounting voucher screen",
                ),
            ),
            BaseVoucherKind::ReceiptNote
            | BaseVoucherKind::DeliveryNote
            | BaseVoucherKind::RejectionIn
            | BaseVoucherKind::RejectionOut
            | BaseVoucherKind::StockJournal
            | BaseVoucherKind::PhysicalStock
            | BaseVoucherKind::SalesOrder
            | BaseVoucherKind::PurchaseOrder => Outcome::unsupported(
                format!("{base:?} voucher on the item invoice screen"),
                crate::i18n::lit(
                    "stock-only and order vouchers have no invoice and no tax; not built yet",
                ),
            ),
        }
    }

    /// The caption of the sales or purchase ledger field.
    #[must_use]
    pub fn account_label(self) -> &'static str {
        match self {
            InvoiceKind::Sales | InvoiceKind::CreditNote => "Sales ledger",
            InvoiceKind::Purchase | InvoiceKind::DebitNote => "Purchase ledger",
        }
    }

    /// The caption of the party field.
    #[must_use]
    pub fn party_label(self) -> &'static str {
        match self {
            InvoiceKind::Sales | InvoiceKind::CreditNote | InvoiceKind::DebitNote => "Party",
            InvoiceKind::Purchase => "Supplier",
        }
    }

    /// The caption of the reference field.
    #[must_use]
    pub fn reference_label(self) -> &'static str {
        match self {
            InvoiceKind::Sales => "Buyer's order no.",
            InvoiceKind::Purchase => "Supplier bill no.",
            InvoiceKind::CreditNote => "Against sales invoice",
            InvoiceKind::DebitNote => "Against purchase bill",
        }
    }

    /// The caption of the reference date field, `None` when the kind has none.
    #[must_use]
    pub fn reference_date_label(self) -> Option<&'static str> {
        match self {
            InvoiceKind::Sales => None,
            InvoiceKind::Purchase => Some("Bill date"),
            InvoiceKind::CreditNote | InvoiceKind::DebitNote => Some("Original invoice date"),
        }
    }
}

/// How the invoice is entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceMode {
    /// Stock lines posted to one sales or purchase ledger.
    Item,
    /// Ledgers under Particulars with their amounts; no stock lines and no sales or purchase
    /// ledger field.
    Accounting,
    /// Ledger lines as in accounting mode, but the user also picks the GST ledgers (CGST and SGST,
    /// or IGST) and the engine fills the party line and every tax amount. Sales and purchase only.
    AsVoucher,
}

// ---------------------------------------------------------------------------------------------
// Typed input
// ---------------------------------------------------------------------------------------------

/// Why the typed invoice cannot be turned into a voucher yet.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InvoiceError {
    /// The date text is not a date.
    #[error(transparent)]
    Date(#[from] EntryDateError),
    /// A required header field is empty or names nothing.
    #[error("{field} is required")]
    Missing {
        /// The field's label.
        field: &'static str,
    },
    /// The supply date text is not a date.
    #[error("supply date: {0}")]
    SupplyDate(String),
    /// The day of acceptance text is not a date.
    #[error("accepted on: {0}")]
    AcceptanceDate(String),
    /// The address of delivery is typed in part, or its State is not one.
    #[error("address of delivery: {0}")]
    Delivery(String),
    /// The place of supply text is not a state or union territory.
    #[error("place of supply: {0}")]
    Place(String),
    /// A line is incomplete or wrong.
    #[error("line {line}: {reason}")]
    Line {
        /// 1-based line number.
        line: usize,
        /// What is wrong and what to do.
        reason: String,
    },
    /// Quantity times rate has more than two decimals of a rupee.
    #[error(
        "line {line}: quantity x rate gives a fraction of a paisa; type the line amount yourself"
    )]
    NeedsAmount {
        /// 1-based line number.
        line: usize,
    },
    /// An export's port code is longer than the GSTR-1 offline tool takes.
    #[error(
        "Port code {code} has {chars} characters; at most {max} (the GSTR-1 offline tool refuses a \
         longer one).",
        max = ledgerly_api::PORT_CODE_MAX_CHARS
    )]
    PortCode {
        /// The code as it would be saved (trimmed, in capitals).
        code: String,
        /// How many characters it has.
        chars: usize,
    },
    /// The service place of supply is neither Outside India nor In India.
    #[error(
        "Service place of supply \"{text}\": type Outside India or In India (where IGST Act s.13 \
         puts it)."
    )]
    ServicePlace {
        /// The text as typed.
        text: String,
    },
    /// An e-commerce operator is named and the section is not.
    #[error("Choose whether the e-commerce operator collects the tax or pays the GST.")]
    EcommerceSection,
    /// The company has several GSTINs and none is chosen.
    #[error("Choose which GSTIN of the company the voucher belongs to.")]
    Registration,
    /// A bill reference is wrong.
    #[error("bill reference {line}: {reason}")]
    Bill {
        /// 1-based reference number.
        line: usize,
        /// What is wrong.
        reason: String,
    },
    /// An amount does not fit.
    #[error(transparent)]
    Money(#[from] MoneyError),
    /// The input needs behaviour that is not built.
    #[error("not supported yet: {} ({})", .0.what, .0.reason)]
    Unsupported(Unsupported),
}

/// Reads a plain non-negative number: digits and at most one decimal point.
fn parse_decimal(text: &str) -> Result<Decimal, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("type a number".to_owned());
    }
    let plain = t.chars().all(|c| c.is_ascii_digit() || c == '.');
    if !plain || t == "." || t.matches('.').count() > 1 || t.chars().count() > MAX_NUMBER_CHARS {
        return Err(format!(
            "'{t}' is not a plain number; use digits and one decimal point"
        ));
    }
    let mut text = t.to_owned();
    if text.starts_with('.') {
        text.insert(0, '0');
    }
    if text.ends_with('.') {
        text.push('0');
    }
    Decimal::from_str(&text).map_err(|_| format!("'{t}' is not a number"))
}

/// Reads a place of supply: the state code (`27`), the name (`Maharashtra`) or a unique start of
/// the name, in any case; also the `27 Maharashtra` form that [`place_label`] writes.
///
/// # Errors
/// [`InvoiceError::Place`] when the text is empty, names no state or names several.
pub fn parse_place(text: &str) -> Result<StateCode, InvoiceError> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return Err(InvoiceError::Place("type a state code or name".to_owned()));
    }
    if t.chars().all(|c| c.is_ascii_digit()) {
        let code: u8 = t
            .parse()
            .map_err(|_| InvoiceError::Place(format!("'{t}' is not a state code")))?;
        return StateCode::new(code)
            .map_err(|_| InvoiceError::Place(format!("{code} is not a state code")));
    }
    // Codes 25 and 28 are pre-merger codes kept for old invoices; a name never selects them.
    let current = |s: &StateCode| !s.name().contains("(before");
    let exact: Vec<StateCode> = StateCode::all()
        .filter(|s| {
            place_label(*s).to_lowercase() == t || (current(s) && s.name().to_lowercase() == t)
        })
        .collect();
    if let [one] = exact.as_slice() {
        return Ok(*one);
    }
    let starts: Vec<StateCode> = StateCode::all()
        .filter(|s| current(s) && s.name().to_lowercase().starts_with(&t))
        .collect();
    match starts.as_slice() {
        [one] => Ok(*one),
        [] => Err(InvoiceError::Place(format!("'{t}' matches no state"))),
        [..] => Err(InvoiceError::Place(format!(
            "'{t}' matches several states; type more of the name or the code"
        ))),
    }
}

/// `27 Maharashtra`, the form the place field shows after Enter.
#[must_use]
pub fn place_label(state: StateCode) -> String {
    format!("{:02} {}", state.get(), state.name())
}

// ---------------------------------------------------------------------------------------------
// The engine's answer
// ---------------------------------------------------------------------------------------------

/// Tax on one line the engine taxed (an inventory line of an item invoice, a particular of an
/// accounting invoice), as the engine computed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GstBlockLine {
    /// Taxable value of the line.
    pub taxable: Paise,
    /// Total GST rate in percent.
    pub rate_percent: Decimal,
}

/// One tax head's voucher total, as the engine computed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GstTotal {
    /// The head, for example `CGST`.
    pub head: String,
    /// The head's total for the voucher, rounded by the engine.
    pub amount: Paise,
}

/// One row of the tax box: a head at one rate, as the engine computed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GstRateRow {
    /// The head, for example `CGST`.
    pub head: String,
    /// The head's own rate in percent.
    pub rate_percent: Decimal,
    /// The taxable value of the lines at this rate.
    pub taxable: Paise,
    /// The head's tax on them.
    pub amount: Paise,
}

/// What the tax engine answered for a voucher. The host fills it from the engine's output; the
/// screen shows it and adds nothing to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GstBlock {
    /// Rule pack version the engine used.
    pub pack_version: String,
    /// One entry per inventory line, in order.
    pub lines: Vec<GstBlockLine>,
    /// Taxable value of the voucher.
    pub taxable_total: Paise,
    /// Tax heads, in display order.
    pub heads: Vec<GstTotal>,
    /// Each head at each rate, for the tax box; empty when the engine gave only head totals.
    pub rate_rows: Vec<GstRateRow>,
    /// The explicit round-off line.
    pub round_off: Paise,
    /// The invoice value.
    pub invoice_total: Paise,
    /// The accounting lines the engine derived (party, sales or purchase, tax, round-off).
    pub ledger_lines: Vec<LedgerLine>,
    /// What is stored on the voucher; `None` for the invoice of a company without GST, whose
    /// lines are the party and the sales or purchase ledgers alone (round s27).
    pub stored: Option<StoredGst>,
    /// The input credit a purchase draft is eligible for, from the engine; `None` for any other
    /// invoice.
    pub eligible_itc: Option<Box<Outcome<EligibleItc>>>,
    /// The tax the company owes on a purchase marked reverse charge, from the engine; `None` for
    /// any other invoice.
    pub reverse_charge: Option<Box<ledgerly_api::RcmPayable>>,
    /// Why a purchase carries no tax: its supplier is a composition or an unregistered one and
    /// charges none, from the engine; `None` for any other invoice.
    pub no_tax: Option<ledgerly_api::NoTaxSupplier>,
    /// The engine's amounts in a foreign currency for the party line, its bill and the sales or
    /// purchase ledgers, when the stock lines are priced in one (round s26); empty otherwise.
    pub forex: Vec<ledgerly_model::LineForex>,
}

/// The engine's answer to a compute request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GstResult {
    /// Tax was computed.
    Computed(GstBlock),
    /// The engine does not compute this voucher; its reason is shown.
    Unsupported(Unsupported),
    /// The engine failed; the message says what and where.
    Failed(String),
}

/// What the GST block shows now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GstStatus<'a> {
    /// The invoice is not complete enough to compute; the text says what is missing.
    Incomplete(String),
    /// Complete, but no answer for this exact voucher yet (none asked for, or the one held is for
    /// an earlier version of the invoice).
    NotComputedYet,
    /// The engine's answer for exactly this voucher.
    Computed(&'a GstBlock),
    /// The engine does not compute this voucher.
    Unsupported(&'a Unsupported),
    /// The engine failed.
    Failed(&'a str),
}

/// The line under a purchase's tax box that says why it carries no tax; `None` unless the engine
/// found the supplier charges none (round s75).
pub(super) fn no_tax_line(block: &GstBlock) -> Option<String> {
    let key = match block.no_tax? {
        ledgerly_api::NoTaxSupplier::Composition => "invoice.no_tax.composition",
        ledgerly_api::NoTaxSupplier::Unregistered => "invoice.no_tax.unregistered",
    };
    Some(crate::i18n::t(key))
}

/// The caption and value of the eligible-credit line for `block`; `None` when the engine gave
/// none (not a purchase).
pub(super) fn itc_line_text(block: &GstBlock) -> Option<(String, String)> {
    let value = match block.eligible_itc.as_deref()? {
        Outcome::Value(itc) if itc.not_claimable.is_zero() => format::amount(itc.eligible),
        Outcome::Value(itc) => format!(
            "{} ({} not claimable)",
            format::amount(itc.eligible),
            format::amount(itc.not_claimable)
        ),
        // The engine's reason alone, in place of the figure (copy guide, round s29).
        Outcome::Unsupported(u) => u.reason.clone(),
    };
    Some((
        "Input credit eligible before the 2B match".to_owned(),
        value,
    ))
}

/// The voucher with the engine's accounting lines and stored GST on it. An as-voucher entry is
/// stored as an accounting invoice: the engine's lines are the whole voucher then, and the GST
/// returns read that mode.
pub(super) fn with_engine_lines(mut voucher: Voucher, block: &GstBlock) -> Voucher {
    voucher.ledger_lines = block.ledger_lines.clone().into();
    // The stock lines keep their own foreign amounts; the engine's lines take the engine's.
    voucher
        .rare
        .forex
        .retain(|f| matches!(f.target, ledgerly_model::ForexTarget::Item(_)));
    voucher.rare.forex.extend(block.forex.iter().copied());
    voucher.gst = block.stored.clone().map(Box::new);
    match voucher.mode {
        VoucherMode::AsVoucher => voucher.mode = VoucherMode::AccountingInvoice,
        VoucherMode::ItemInvoice | VoucherMode::AccountingInvoice => {}
    }
    voucher
}

/// Checks that a block describes `voucher` (same lines, party amount equals the invoice total).
/// The engine's lines are the inventory lines of an item invoice and the particulars of an
/// accounting invoice. For an invoice received in cash or a bank, `received_in`, the invoice
/// total is on that ledger instead of the party.
fn check_block(
    voucher: &Voucher,
    block: &GstBlock,
    received_in: Option<LedgerId>,
) -> Result<(), String> {
    let typed: Vec<Paise> = if voucher.inventory_lines.is_empty() {
        voucher
            .ledger_lines
            .iter()
            .map(|l| l.amount.amount)
            .collect()
    } else {
        voucher.inventory_lines.iter().map(|l| l.amount).collect()
    };
    let same_lines = match voucher.mode {
        // As voucher: the engine taxes the lines that are not GST ledgers, so its lines are some
        // of the typed ones, in the typed order.
        VoucherMode::AsVoucher => {
            let mut rest = typed.iter();
            block.lines.iter().all(|b| rest.any(|v| b.taxable == *v))
        }
        VoucherMode::ItemInvoice | VoucherMode::AccountingInvoice => {
            block.lines.len() == typed.len()
                && block.lines.iter().zip(&typed).all(|(b, v)| b.taxable == *v)
        }
    };
    if !same_lines {
        return Err(
            "the engine's lines do not match the invoice lines; nothing is shown".to_owned(),
        );
    }
    let party_ok = received_in.or(voucher.party).is_some_and(|party| {
        block
            .ledger_lines
            .iter()
            .any(|l| l.ledger == party && l.amount.amount == block.invoice_total)
    });
    if !party_ok {
        return Err(
            "the engine's party line does not equal its invoice total; nothing is shown".to_owned(),
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------------------------

/// A place the keyboard can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Voucher date.
    Date,
    /// Voucher number (manual numbering only).
    Number,
    /// The cash or bank ledger a sale's value is received in (round s34): shown for a cash sale,
    /// and on the alteration of one.
    ReceivedIn,
    /// Party.
    Party,
    /// Place of supply.
    Place,
    /// Sales or purchase ledger.
    Account,
    /// Reference.
    Reference,
    /// Date of the reference: the supplier's bill date, or the original invoice's date.
    ReferenceDate,
    /// The date of supply of a purchase marked reverse charge.
    SupplyDate,
    /// The day a purchase bill's goods or services were accepted (More details).
    Accepted,
    /// The address of delivery of a sale, in More details (round s111).
    DeliveryAddress,
    /// The State of the address of delivery.
    DeliveryState,
    /// Another particular of the address of delivery, which an e-invoice asks for.
    Delivery(DeliveryPart),
    /// Item of a line.
    Item(usize),
    /// Quantity of a line.
    Qty(usize),
    /// Billed quantity of a line, beside the actual one.
    Billed(usize),
    /// Rate of a line.
    Rate(usize),
    /// Discount percent of a line.
    Discount(usize),
    /// Typed amount of a line.
    Amount(usize),
    /// Ledger of a particular (accounting invoice).
    Ledger(usize),
    /// Amount of a particular (accounting invoice).
    LedgerAmount(usize),
    /// Narration.
    Narration,
    /// Type of bill reference `n` of the party line (More details).
    BillKind(usize),
    /// Name of bill reference `n`.
    BillName(usize),
    /// Amount of bill reference `n`.
    BillAmount(usize),
    /// A field of the export details of a sale to a party outside India or to an SEZ.
    Export(ExportField),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Notice {
    Error(String),
    Info(String),
}

/// What Enter does next.
enum Step {
    Next,
    Stay,
    Goto(Field),
}

/// Which type-ahead list is open.
#[derive(Clone, Copy)]
enum Pick {
    Party,
    Account,
    Item(usize),
    Particular(usize),
}

enum UiEvent {
    Focus(Field),
    Typed(Field),
    Submit { field: Field, back: bool },
    Pick(usize),
}

#[derive(Clone, Copy)]
enum KeyCmd {
    Save,
    DeleteLine,
    RecallNarration,
    ToggleDiscount,
    More,
    /// F12: reverse charge for this purchase.
    ReverseCharge,
    /// Alt+U: a debit note raised on a customer's invoice (round s105).
    CustomerDebit,
    /// Alt+I: the input credit choice of the particular the keyboard is on.
    InputCredit,
    /// Alt+T: opens or closes the TDS or TCS working.
    TaxWorking,
    ConfirmSave,
    PickUp,
    PickDown,
    Escape,
    DiscardYes,
    DiscardNo,
    Create,
    /// Ctrl+H: opens or closes the mode list.
    ChangeMode,
    /// Enter in the open mode list.
    ConfirmMode,
    /// Ctrl+L: marks the invoice Optional, or regular again (round s110).
    Mark(ledgerly_model::VoucherStatus),
}

/// Whether the company maintains inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stock {
    /// Maintain Inventory is on: the item mode has stock items to pick.
    Kept,
    /// Maintain Inventory is off: the item mode has nothing to pick.
    NotKept,
}

impl Stock {
    /// Whether the company of `books` keeps stock.
    fn of(books: &Books) -> Self {
        if books.company.features.inventory {
            Self::Kept
        } else {
            Self::NotKept
        }
    }
}

/// The item invoice entry screen (card U5).
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent screen modes (focus pending, discard prompt, save prompt, bill panel); a state enum would not model them"
)]
pub struct ItemInvoiceScreen {
    /// The language of the screen's words, set from the context on each frame.
    tr: crate::i18n::Tr,
    type_name: String,
    /// Whether the item mode has stock items to pick.
    stock: Stock,
    fy: FinancialYear,
    draft: InvoiceDraft,
    balances: BTreeMap<LedgerId, SignedAmount>,
    recents: Vec<LedgerId>,
    focus: Field,
    focus_pending: bool,
    /// Keys typed while the keyboard moves to the next field (UX review F-23).
    type_ahead: crate::ui::form::TypeAhead,
    /// The field that had the keyboard when the last frame drew it.
    keyboard_on: Option<Field>,
    pick_index: usize,
    confirm_discard: bool,
    /// The place of supply filled in from the party, until the user types another.
    filled_place: Option<String>,
    /// The party the place of supply was last settled for. A place typed for one party is not the
    /// next one's, so choosing another party fills it in again.
    place_party: Option<LedgerId>,
    /// The invoice as it stood right after the last save (the party and place carried over), so
    /// Esc on it closes without asking (UX review F-07, repro B). `None` until a save.
    saved_start: Option<InvoiceDraft>,
    /// Set by Enter on the narration: the screen asks "Save this invoice?" and waits for a second
    /// Enter (or Yes), so a save is never one stray key away (mock `sales-invoice.save-confirm`).
    confirming_save: bool,
    /// The period lock date the host passes in each frame; `None` when none is known.
    lock_date: Option<Date>,
    notice: Option<Notice>,
    /// The new batches of the queued voucher (see [`Self::take_new_batches`]).
    new_batches: Vec<ledgerly_model::Batch>,
    requested: Option<Voucher>,
    /// The bill references the last tax request was made with.
    requested_bills: Vec<PartyBill>,
    answer: Option<(Voucher, GstResult)>,
    /// The bill references the held answer was computed with.
    answer_bills: Vec<PartyBill>,
    /// The tax ledgers chosen for heads that several ledgers fit (round s77), and the ones the
    /// last request and the held answer were made with.
    tax_picks: ledgerly_api::TaxLedgerPicks,
    requested_picks: ledgerly_api::TaxLedgerPicks,
    answer_picks: ledgerly_api::TaxLedgerPicks,
    /// The questions of the held answer: the heads several ledgers fit, with the choice so far.
    tax_questions: Vec<ledgerly_api::TaxLedgerQuestion>,
    /// The heads of the held answer no ledger can take, and the offer to create them.
    missing_tax: tax_missing::MissingTax,
    /// Whether the party's ledger was asked for, to open over the invoice.
    party_wanted: bool,
    outbox: Option<Voucher>,
    /// The bill the form was filled from (round s112, `from_bill`), until it is saved.
    from_bill: Option<from_bill::FromBill>,
    /// The post the worker is running for this screen, if any. While it runs the screen shows
    /// "Saving..." and takes no keys, so a second save cannot start.
    posting: Option<Ticket<CommandReply>>,
    /// The tax computation the worker is running, with the voucher it is for.
    computing: Option<(Voucher, Ticket<compute::ComputeReply>)>,
    /// Whether the discount and typed-amount columns are shown (Alt+D). They are also shown while
    /// any line has a value in them.
    show_discount: bool,
    /// Whether the More details panel (bill references) is open (Ctrl+I).
    more_open: bool,
    /// Whether the type-ahead list was asked for with an arrow key on a field with no text yet.
    list_open: bool,
    /// The open mode list (Ctrl+H) and its highlighted row; `None` when it is closed.
    mode_list: Option<usize>,
    /// What the worker told the screen for the title and the balance line.
    extras: extras::Extras,
    /// The company's own state, for the note under the head.
    home_state: StateCode,
    /// The narration of the party's last voucher of this type, for Alt+R.
    last_narration: Option<(Option<LedgerId>, Option<String>)>,
    /// The create-ledger form Alt+C opened, with the field it is for.
    create: Option<(create::CreateFor, CreateForm)>,
    /// The form itself, drawn on top of the invoice while `create` is set.
    on_top: Option<Box<crate::screens::create_on_top::CreateOnTop>>,
    /// Ledgers the user asked to create, not yet sent to the worker or taken by the host.
    master_requests: Vec<CreateLedgerRequest>,
    /// Requests waiting for the worker, oldest first.
    create_queue: VecDeque<CreateLedgerRequest>,
    /// The ledger create the worker is running: the name asked for, and the ticket.
    creating: Option<(String, Ticket<CommandReply>)>,
    /// Fields waiting for a ledger the engine has not named yet, with the name asked for.
    waiting: Vec<(create::CreateFor, String)>,
    /// Where parts of the screen were drawn in the last frame.
    shown: draw::Shown,
    /// Ctrl+P: the voucher saved last and its print preview.
    entry_print: crate::screens::entry_print::EntryPrint,
    /// The open company's keys (round s35): Save is read from them.
    keymap: crate::keymap::Keymap,
    /// Alt+T: the engine's TDS or TCS working for the invoice on screen (round s27).
    tax_card: crate::screens::voucher_entry::tds_card::TdsCard,
    /// What the e-Invoice cell says about the invoice on screen.
    einvoice: EInvoiceState,
    /// Whether the party is one the zero-rated choice is asked for, as last read from the
    /// masters.
    zero_rated: Option<ZeroRatedParty>,
    /// The draft's reverse-charge mark as last read with the masters; the Enter order asks the
    /// supply date when it is set.
    marked: bool,
    /// The open Stock Item Allocations panel, if any (the `allocation` module).
    alloc: Option<allocation::AllocPanel>,
    /// The open cost centres popup of a stock line, if any (round s47, the `cost` module).
    cost: Option<cost::CostPanel>,
    /// What is typed in the popup's Cost category box, `None` while untouched (round s49).
    cost_typed: Option<String>,
    /// The highlighted row of the Cost category box's list (round s49).
    cost_pick: usize,
    /// The engine's bills pending list, for the Tracking No. (the `tracking` module).
    tracking: tracking::TrackingState,
    /// The engine's order outstandings, for the Order No. (the `order` module).
    order: order::OrderState,
    /// The price levels and the rate asked of the engine, for a sales invoice (the `price`
    /// module).
    prices: price::PriceState,
    /// The saved invoice this screen alters, if it alters one (round s33, the `alter` module).
    alteration: Option<Box<alter::InvoiceAlteration>>,
    /// How the voucher type numbers its vouchers (round s40: the Voucher no. box and heading).
    numbering: NumberingMethod,
}

/// The API's answer on whether the invoice on screen maps to e-invoice JSON (INV-01).
#[derive(Debug)]
enum EInvoiceState {
    /// Not asked: no tax answer yet, or the invoice changed since the last answer.
    Unknown,
    /// Asked; the worker has not answered.
    Checking(Ticket<Result<Outcome<()>, String>>),
    /// The API mapped the invoice and the schema check passed.
    Ready,
    /// The API said why it cannot, in words.
    NotReady(String),
}

impl ItemInvoiceScreen {
    /// Opens an item invoice for voucher type `type_id`, dated `today` (in financial year `fy`).
    ///
    /// Returns `Unsupported` for voucher kinds this screen does not enter.
    ///
    /// # Errors
    /// [`OpenError`] when the voucher type is missing or inactive.
    pub fn open(
        books: &Books,
        type_id: VoucherTypeId,
        fy: FinancialYear,
        today: Date,
    ) -> Result<Outcome<Self>, OpenError> {
        Self::open_in(books, type_id, fy, today, InvoiceMode::Item)
    }

    /// Opens an invoice for voucher type `type_id` in `mode`, dated `today` (in financial year
    /// `fy`).
    ///
    /// Returns `Unsupported` for voucher kinds this screen does not enter.
    ///
    /// # Errors
    /// [`OpenError`] when the voucher type is missing or inactive.
    #[expect(
        clippy::too_many_lines,
        reason = "one struct literal that starts every field of the screen"
    )]
    pub fn open_in(
        books: &Books,
        type_id: VoucherTypeId,
        fy: FinancialYear,
        today: Date,
        mode: InvoiceMode,
    ) -> Result<Outcome<Self>, OpenError> {
        let vt = books
            .masters
            .voucher_types
            .get(&type_id)
            .ok_or(OpenError::UnknownVoucherType(type_id))?;
        if !vt.active {
            return Err(OpenError::Inactive(vt.name.clone()));
        }
        let kind = match InvoiceKind::from_base(vt.base) {
            Outcome::Value(kind) => kind,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let manual = vt.numbering.method == NumberingMethod::Manual;
        let mut screen = ItemInvoiceScreen {
            tr: crate::i18n::Tr::default(),
            type_name: vt.name.clone(),
            stock: Stock::of(books),
            fy,
            draft: InvoiceDraft {
                gst_enabled: books.company.features.gst,
                actual_billed: books.company.features.actual_billed,
                registration: crate::screens::gstin_choice::GstinChoice::of(&books.company),
                ..InvoiceDraft::new(type_id, kind, manual, format_entry_date(today)).in_mode(mode)
            },
            balances: BTreeMap::new(),
            recents: Vec::new(),
            focus: Field::Party,
            focus_pending: true,
            type_ahead: crate::ui::form::TypeAhead::default(),
            keyboard_on: None,
            pick_index: 0,
            confirm_discard: false,
            filled_place: None,
            place_party: None,
            saved_start: None,
            notice: None,
            new_batches: Vec::new(),
            requested: None,
            requested_bills: Vec::new(),
            answer: None,
            answer_bills: Vec::new(),
            tax_picks: ledgerly_api::TaxLedgerPicks::default(),
            requested_picks: ledgerly_api::TaxLedgerPicks::default(),
            answer_picks: ledgerly_api::TaxLedgerPicks::default(),
            tax_questions: Vec::new(),
            missing_tax: tax_missing::MissingTax::default(),
            party_wanted: false,
            show_discount: false,
            more_open: false,
            list_open: false,
            mode_list: None,
            extras: extras::Extras::default(),
            home_state: books.company.state,
            last_narration: None,
            outbox: None,
            posting: None,
            computing: None,
            confirming_save: false,
            lock_date: None,
            create: None,
            on_top: None,
            master_requests: Vec::new(),
            create_queue: VecDeque::new(),
            creating: None,
            waiting: Vec::new(),
            shown: draw::Shown::default(),
            entry_print: crate::screens::entry_print::EntryPrint::default(),
            keymap: crate::keymap::classic(),
            tax_card: crate::screens::voucher_entry::tds_card::TdsCard::default(),
            einvoice: EInvoiceState::Unknown,
            zero_rated: None,
            alloc: None,
            cost: None,
            cost_typed: None,
            cost_pick: 0,
            tracking: tracking::TrackingState::default(),
            order: order::OrderState::default(),
            prices: price::PriceState::default(),
            marked: false,
            alteration: None,
            from_bill: None,
            numbering: vt.numbering.method,
        };
        screen.focus = screen.first_field();
        Ok(Outcome::Value(screen))
    }

    /// Opens saved invoice `id` for alteration (round s33; the `alter` module): the draft holds
    /// its party, place, lines, bill references and narration in its own mode, and saving sends
    /// `AlterVoucher` for the same id with the tax the engine works out again.
    ///
    /// `Unsupported` when the screen does not enter the voucher's kind, or cannot hold the voucher
    /// without losing something; the caller shows the voucher for display instead.
    ///
    /// # Errors
    /// [`OpenError`] when the voucher or its type is missing, or the type is inactive.
    pub fn alter(
        books: &Books,
        id: ledgerly_core::VoucherId,
        fy: FinancialYear,
    ) -> Result<Outcome<Self>, OpenError> {
        let stored = books
            .vouchers
            .get(&id)
            .ok_or(OpenError::UnknownVoucher(id))?;
        Self::alter_from(books, stored, fy, None)
    }

    /// [`Self::alter`] for a sale or purchase that carries TDS or TCS (round s34, mock
    /// `sales-invoice.alter-tcs`): `typed` is the voucher as it was typed, from
    /// [`ledgerly_api::Api::tax_at_source_alteration`], without the duty lines and working saving
    /// added. The draft holds `typed`; the untouched check compares the engine's lines with
    /// `typed`, and saving works the tax out again
    /// ([`ledgerly_api::Api::apply_tax_at_source_altered`]).
    ///
    /// # Errors
    /// As [`Self::alter`].
    pub fn alter_as_typed(
        books: &Books,
        id: ledgerly_core::VoucherId,
        fy: FinancialYear,
        typed: &Voucher,
    ) -> Result<Outcome<Self>, OpenError> {
        let stored = books
            .vouchers
            .get(&id)
            .ok_or(OpenError::UnknownVoucher(id))?;
        if typed.id != stored.id || typed.type_id != stored.type_id || typed.mode != stored.mode {
            return Ok(Outcome::unsupported(
                alter::WHAT,
                "the voucher as typed is not the stored voucher",
            ));
        }
        Self::alter_from(books, stored, fy, Some(typed))
    }

    /// The alteration of `stored`, its draft made from `typed` when given (see
    /// [`Self::alter_as_typed`]).
    fn alter_from(
        books: &Books,
        stored: &Voucher,
        fy: FinancialYear,
        typed: Option<&Voucher>,
    ) -> Result<Outcome<Self>, OpenError> {
        let mode = match stored.mode {
            VoucherMode::ItemInvoice => InvoiceMode::Item,
            VoucherMode::AccountingInvoice | VoucherMode::AsVoucher => InvoiceMode::Accounting,
        };
        let mut screen = match Self::open_in(books, stored.type_id, fy, stored.date, mode)? {
            Outcome::Value(screen) => screen,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let draft =
            match alter::draft_of(typed.unwrap_or(stored), books, screen.draft.number_required) {
                Outcome::Value(draft) => draft,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
        screen.draft = draft.clone();
        screen.place_party = screen.draft.party;
        // The invoice opens with the tax ledgers it was saved with.
        screen.tax_picks = ledgerly_api::saved_tax_picks(&books.masters, stored);
        screen.extras.altering = Some(stored.id);
        screen.focus = screen.first_field();
        screen.alteration = Some(Box::new(alter::InvoiceAlteration {
            stored: stored.clone(),
            typed: typed.cloned(),
            opened: draft,
            faithful: None,
            checking: None,
            saved: false,
        }));
        // The tax saving added is worked out again on the draft: the card shows it, as the entry
        // screen's alteration does.
        if typed.is_some_and(|t| t != stored) {
            screen.tax_card.toggle();
        }
        Ok(Outcome::Value(screen))
    }

    /// Whether the TDS or TCS card (Alt+T) is open.
    #[must_use]
    pub fn tax_card_open(&self) -> bool {
        self.tax_card.is_open()
    }

    /// The saved invoice this screen alters, if it alters one.
    #[must_use]
    pub fn altering(&self) -> Option<&Voucher> {
        self.alteration.as_ref().map(|a| &a.stored)
    }

    /// Why the invoice open for alteration cannot be saved here: the engine's lines for it, as it
    /// opened, are not the stored ones (the `alter` module). `None` while the engine has not
    /// answered, and for an invoice it reproduces.
    #[must_use]
    pub fn alteration_refused(&self) -> Option<&str> {
        match self.alteration.as_ref()?.faithful.as_ref()? {
            Ok(()) => None,
            Err(why) => Some(why),
        }
    }

    /// The invoice being entered.
    #[must_use]
    pub fn draft(&self) -> &InvoiceDraft {
        &self.draft
    }

    /// The invoice being entered, for editing.
    pub fn draft_mut(&mut self) -> &mut InvoiceDraft {
        &mut self.draft
    }

    /// Whether the head has a Voucher no. box: a Manual type's voucher (new or altered), or a new
    /// voucher of an Automatic (Manual Override) type, as on the accounting voucher screen (round
    /// s40; help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-07). An
    /// automatically numbered voucher being altered keeps its number.
    #[must_use]
    pub fn shows_number_box(&self) -> bool {
        self.draft.number_required
            || (self.numbering == NumberingMethod::AutomaticManualOverride
                && self.alteration.is_none())
    }

    /// The line under the Voucher no. box of a new voucher of an Automatic (Manual Override)
    /// type, naming the prefilled number (mock `sales-invoice.manual-override`); `None` for any
    /// other voucher.
    #[must_use]
    pub fn number_hint(&self) -> Option<String> {
        if self.alteration.is_some() || self.numbering != NumberingMethod::AutomaticManualOverride {
            return None;
        }
        let prefill = self.draft.number_prefill.as_deref()?;
        Some(crate::i18n::tf(
            "entry.number_hint",
            &[("number", prefill), ("type", &self.type_name)],
        ))
    }

    /// The page head's bold title and the number drawn after it in the lighter span. An
    /// alteration's head is "{type} alteration" and its number (mock `sales-invoice.alter`, round s52); a new
    /// voucher's is the title and [`Self::number_heading`].
    #[must_use]
    pub fn heading(&self, tr: &crate::i18n::Tr) -> (String, Option<String>) {
        match &self.alteration {
            Some(a) => crate::ui::page_head::alteration_head(
                tr,
                &tr.lit(&self.type_name),
                a.stored.number.as_deref(),
            ),
            None => (crate::Screen::page_title(self, tr), self.number_heading()),
        }
    }

    /// The number the page heading shows: the next number, written `N<Auto>` for a Multi-user
    /// Auto type ("the voucher number appears as `1<Auto>`", same page), the box's number for a
    /// type that has one; none when altering, whose title names the number.
    #[must_use]
    pub fn number_heading(&self) -> Option<String> {
        use NumberingMethod as M;
        // An alteration's title already names its number ("Payment alteration PY/0305"), as
        // the stock screens' do, so the heading draws no second one (round s51).
        if self.alteration.is_some() {
            return None;
        }
        match self.numbering {
            M::MultiUserAuto => self.extras.number.as_ref().map(|n| format!("{n}<Auto>")),
            M::Manual | M::AutomaticManualOverride => {
                let typed = self.draft.number_text.trim();
                (!typed.is_empty()).then(|| typed.to_owned())
            }
            M::Automatic | M::None => self.extras.number.clone(),
        }
    }

    /// Puts the next number in the box of an Automatic (Manual Override) type, unless the user
    /// has typed over the number last put there ("The next voucher number that appears
    /// prefilled", same page).
    fn prefill_number(&mut self) {
        if self.numbering != NumberingMethod::AutomaticManualOverride || self.alteration.is_some() {
            return;
        }
        let Some(next) = self.extras.number.clone() else {
            return;
        };
        let untouched = self.draft.number_text.is_empty()
            || self.draft.number_prefill.as_deref() == Some(self.draft.number_text.as_str());
        if untouched && self.draft.number_prefill.as_deref() != Some(next.as_str()) {
            self.draft.number_text.clone_from(&next);
            self.draft.number_prefill = Some(next);
        }
    }

    /// Where the keyboard is.
    #[must_use]
    pub fn focus(&self) -> Field {
        self.focus
    }

    /// The error under the form, if any.
    #[must_use]
    pub fn error_text(&self) -> Option<&str> {
        match &self.notice {
            Some(Notice::Error(s)) => Some(s),
            Some(Notice::Info(_)) | None => None,
        }
    }

    /// The note under the form, if any.
    #[must_use]
    pub fn info_text(&self) -> Option<&str> {
        match &self.notice {
            Some(Notice::Info(s)) => Some(s),
            Some(Notice::Error(_)) | None => None,
        }
    }

    /// Ledger balances the host wants shown in the type-ahead; a ledger without one shows none.
    pub fn set_balances(&mut self, balances: BTreeMap<LedgerId, SignedAmount>) {
        self.balances = balances;
    }

    /// Recently used ledgers, most recent first.
    pub fn set_recents(&mut self, recents: Vec<LedgerId>) {
        self.recents = recents;
    }

    /// The ledgers the party or sales/purchase type-ahead lists for `query`.
    #[must_use]
    pub fn ledger_choices(&self, masters: &Masters, query: &str) -> Vec<LedgerHit> {
        ledger_hits(masters, query, &self.recents, &self.balances)
    }

    // ---- typing ------------------------------------------------------------------------------

    /// Types into the Received in box (round s34); the ledger is read again with Enter.
    pub fn set_received_text(&mut self, text: &str) {
        self.draft.received_text = Some(text.to_owned());
    }

    /// Types into the party field; the party is chosen again with Enter.
    pub fn set_party_text(&mut self, text: &str) {
        text.clone_into(&mut self.draft.party_text);
        self.draft.party = None;
        self.pick_index = 0;
    }

    /// Types into the sales/purchase ledger field.
    pub fn set_account_text(&mut self, text: &str) {
        text.clone_into(&mut self.draft.account_text);
        self.draft.account = None;
        self.draft.itc_marks.clear();
        self.pick_index = 0;
    }

    /// Types into the ledger field of particular `row`.
    pub fn set_particular_text(&mut self, row: usize, text: &str) {
        if let Some(r) = self.draft.particulars.get_mut(row) {
            text.clone_into(&mut r.ledger_text);
            r.ledger = None;
        }
        self.pick_index = 0;
    }

    /// How the invoice is entered.
    #[must_use]
    pub fn mode(&self) -> InvoiceMode {
        self.draft.mode
    }

    /// Types into the item field of line `row`.
    pub fn set_item_text(&mut self, row: usize, text: &str) {
        if let Some(r) = self.draft.rows.get_mut(row) {
            text.clone_into(&mut r.item_text);
            r.item = None;
        }
        self.pick_index = 0;
    }

    // ---- the engine's answer -----------------------------------------------------------------

    /// The voucher the host should run the tax engine on, once, when the invoice is complete and
    /// no answer or request for exactly this voucher exists.
    pub fn take_compute_request(&mut self, masters: &Masters) -> Option<Voucher> {
        // While a line is invalid the engine is asked about the valid lines alone, so they can
        // show their amount and rate; that answer is never saved (`saveable` needs the whole).
        let voucher = self
            .draft
            .build_voucher(masters, self.fy)
            .or_else(|_| self.draft.build_partial(masters, self.fy))
            .ok()?;
        let bills = self.draft.party_bills(masters).ok()?;
        let answered = self.answer.as_ref().is_some_and(|(v, _)| {
            *v == voucher && self.answer_bills == bills && self.answer_picks == self.tax_picks
        });
        let asked = self.requested.as_ref() == Some(&voucher)
            && self.requested_bills == bills
            && self.requested_picks == self.tax_picks;
        if answered || asked {
            return None;
        }
        self.requested = Some(voucher.clone());
        self.requested_bills = bills;
        self.requested_picks.clone_from(&self.tax_picks);
        Some(voucher)
    }

    /// Hands in the engine's answer for `voucher` (the one from [`Self::take_compute_request`]).
    /// A computed block that does not describe `voucher` is turned into a failure and not shown.
    pub fn set_gst(&mut self, voucher: Voucher, result: GstResult) {
        let result = match result {
            GstResult::Computed(block) => {
                match check_block(&voucher, &block, self.draft.received_in) {
                    Ok(()) => GstResult::Computed(block),
                    Err(message) => GstResult::Failed(message),
                }
            }
            GstResult::Unsupported(u) => GstResult::Unsupported(u),
            GstResult::Failed(m) => GstResult::Failed(m),
        };
        self.answer = Some((voucher, result));
        self.answer_bills.clone_from(&self.requested_bills);
        self.answer_picks.clone_from(&self.requested_picks);
        self.tax_questions.clear();
        self.missing_tax.set(Vec::new());
    }

    /// Hands in the questions that came with the answer just given to [`Self::set_gst`] (the
    /// heads that several tax ledgers fit, each with the ledger chosen so far).
    pub fn set_tax_questions(&mut self, questions: Vec<ledgerly_api::TaxLedgerQuestion>) {
        self.tax_questions = questions;
    }

    /// The heads of the invoice as it stands that several tax ledgers fit, each with its
    /// candidates and the choice so far; empty until the engine has answered for exactly this
    /// invoice and these choices, and when every head has one ledger.
    #[must_use]
    pub fn tax_ledger_questions(&self, masters: &Masters) -> &[ledgerly_api::TaxLedgerQuestion] {
        let Ok(voucher) = self.draft.build_voucher(masters, self.fy) else {
            return &[];
        };
        let Ok(bills) = self.draft.party_bills(masters) else {
            return &[];
        };
        match self.answer_for(&voucher, &bills) {
            Some(_) => &self.tax_questions,
            None => &[],
        }
    }

    /// Chooses `ledger` (`None` clears the choice) for the head and rates `question` covers.
    pub fn choose_tax_ledger(
        &mut self,
        question: &ledgerly_api::TaxLedgerQuestion,
        ledger: Option<ledgerly_core::LedgerId>,
    ) {
        let picks = std::mem::take(&mut self.tax_picks);
        self.tax_picks = picks.answering(question, ledger);
    }

    /// The tax ledgers chosen so far.
    #[must_use]
    pub fn tax_picks(&self) -> &ledgerly_api::TaxLedgerPicks {
        &self.tax_picks
    }

    /// The bill references the tax request taken last was made with; the host hands them to the
    /// engine with the voucher.
    #[must_use]
    pub fn requested_bills(&self) -> &[PartyBill] {
        &self.requested_bills
    }

    /// What the GST block shows for the invoice as it stands now.
    #[must_use]
    pub fn gst_status(&self, masters: &Masters) -> GstStatus<'_> {
        let voucher = match self.draft.build_voucher(masters, self.fy) {
            Ok(v) => v,
            Err(e) => return GstStatus::Incomplete(e.to_string()),
        };
        let bills = match self.draft.party_bills(masters) {
            Ok(b) => b,
            Err(e) => return GstStatus::Incomplete(e.to_string()),
        };
        match self.answer_for(&voucher, &bills) {
            Some(GstResult::Computed(block)) => GstStatus::Computed(block),
            Some(GstResult::Unsupported(u)) => GstStatus::Unsupported(u),
            Some(GstResult::Failed(m)) => GstStatus::Failed(m),
            None => GstStatus::NotComputedYet,
        }
    }

    /// The engine's block for the lines that show their figures: the whole invoice's, or, while
    /// a line is invalid, the one for the valid lines alone.
    pub(super) fn shown_block(&self, masters: &Masters) -> Option<&GstBlock> {
        let voucher = self
            .draft
            .build_voucher(masters, self.fy)
            .or_else(|_| self.draft.build_partial(masters, self.fy))
            .ok()?;
        let bills = self.draft.party_bills(masters).ok()?;
        match self.answer_for(&voucher, &bills) {
            Some(GstResult::Computed(block)) => Some(block),
            Some(GstResult::Unsupported(_) | GstResult::Failed(_)) | None => None,
        }
    }

    /// The held answer, when it is for exactly `voucher` with exactly `bills`.
    fn answer_for(&self, voucher: &Voucher, bills: &[PartyBill]) -> Option<&GstResult> {
        match &self.answer {
            Some((for_voucher, result))
                if for_voucher == voucher
                    && self.answer_bills == bills
                    && self.answer_picks == self.tax_picks =>
            {
                Some(result)
            }
            Some(_) | None => None,
        }
    }

    /// The line under a purchase's tax box: its caption and the engine's eligible input credit,
    /// or the engine's reason. `None` unless the engine's answer for this
    /// exact invoice is on screen and it is a purchase. The figure is the engine's; the screen
    /// only formats it. It is the credit before the 2B match: the s.16(2) conditions cannot be
    /// known on a draft.
    #[must_use]
    pub fn eligible_itc_line(&self, masters: &Masters) -> Option<(String, String)> {
        let GstStatus::Computed(block) = self.gst_status(masters) else {
            return None;
        };
        itc_line_text(block)
    }

    /// What a note's answer is asked for: its kind, the party, the reference typed and the company's
    /// GSTIN chosen, when it has several. `None` for
    /// an invoice, or a note without a party or a reference.
    pub(super) fn invoiced_key(&self) -> Option<extras::InvoicedKey> {
        // A debit note raised on a customer is against a sales invoice, as a credit note is.
        let kind = match self.draft.caption_kind() {
            InvoiceKind::CreditNote => BaseVoucherKind::CreditNote,
            InvoiceKind::DebitNote => BaseVoucherKind::DebitNote,
            InvoiceKind::Sales | InvoiceKind::Purchase => return None,
        };
        let reference = self.draft.reference_text.trim();
        let party = self.draft.party?;
        let own = self.draft.registration.chosen().cloned();
        (!reference.is_empty()).then(|| (kind, party, reference.to_owned(), own))
    }

    /// The line a note shows about the invoice it is against: the invoice's number and date, then
    /// the quantity invoiced of each item on the note (every item of the invoice while the note
    /// has none yet). All of it is the engine's: the screen only words it. `None` until the engine
    /// has found the invoice.
    #[must_use]
    pub fn invoiced_line(&self, masters: &Masters) -> Option<String> {
        let key = self.invoiced_key()?;
        let found = self.extras.invoiced_for(&key)?;
        let amount = |q: &ledgerly_api::InvoicedLine| {
            format!("{} {} of {}", q.qty.0.normalize(), q.unit_symbol, q.name)
        };
        let items: Vec<_> = self.draft.rows.iter().filter_map(|r| r.item).collect();
        let parts: Vec<String> = if items.is_empty() {
            found.lines.iter().map(amount).collect()
        } else {
            let mut seen = Vec::new();
            let mut parts = Vec::new();
            for item in items {
                if seen.contains(&item) {
                    continue;
                }
                seen.push(item);
                if let Some(line) = found.lines.iter().find(|l| l.item == item) {
                    parts.push(amount(line));
                } else {
                    let name = masters
                        .stock_items
                        .get(&item)
                        .map_or("an item", |i| i.name.as_str());
                    parts.push(crate::i18n::tf("s110.say.not_on_it", &[("item", name)]));
                }
            }
            parts
        };
        let head = crate::i18n::tf(
            "s110.say.invoiced_on",
            &[
                ("number", &found.number),
                ("date", &format::date(found.date)),
            ],
        );
        Some(if parts.is_empty() {
            head
        } else {
            format!("{head}: {}", parts.join(", "))
        })
    }

    /// The invoice total in words, from the engine's total; `None` unless the engine's answer for
    /// this exact invoice is on screen.
    #[must_use]
    pub fn invoice_total_in_words(&self, masters: &Masters) -> Option<String> {
        match self.gst_status(masters) {
            GstStatus::Computed(block) => Some(amount_in_words(block.invoice_total)),
            GstStatus::Incomplete(_)
            | GstStatus::NotComputedYet
            | GstStatus::Unsupported(_)
            | GstStatus::Failed(_) => None,
        }
    }

    // ---- save --------------------------------------------------------------------------------

    /// The period lock, when the invoice is dated on or before the lock date the host passed in:
    /// the invoice date and the lock date. `None` when no lock date is known or the date is not
    /// valid text yet.
    #[must_use]
    pub(super) fn locked_on(&self) -> Option<(Date, Date)> {
        let lock = self.lock_date?;
        let date = parse_entry_date(&self.draft.date_text, self.fy).ok()?;
        (date <= lock).then_some((date, lock))
    }

    /// Whether the Save button is enabled: no line of the invoice is invalid, and a purchase
    /// marked reverse charge has its supply date (the engine refuses it without one).
    #[must_use]
    pub fn save_enabled(&self, masters: &Masters) -> bool {
        let supply_date_missing =
            self.draft.is_reverse_charge(masters) && self.draft.supply_date_text.trim().is_empty();
        self.draft.validation_summary(masters).is_none() && !supply_date_missing
    }

    /// The voucher a save would post, or the reason it cannot be saved yet. Every check a save
    /// makes is here, so Ctrl+A and the Enter confirmation refuse the same invoices.
    fn saveable(&self, masters: &Masters) -> Result<Voucher, String> {
        if let Some(summary) = self.draft.validation_summary(masters) {
            return Err(summary);
        }
        // The Received in box is read on Enter (round s34): text typed since then names another
        // ledger than the one the value would go to, so nothing is saved until it is read.
        if let Some(text) = &self.draft.received_text {
            let shown = self
                .draft
                .received_in
                .and_then(|l| masters.ledgers.get(&l))
                .map_or("", |l| l.name.as_str());
            if text.trim() != shown {
                return Err(crate::i18n::t("invoice.received_in.unread"));
            }
        }
        let voucher = self
            .draft
            .build_voucher(masters, self.fy)
            .map_err(|e| e.to_string())?;
        if let Some((date, lock)) = self.locked_on() {
            return Err(format!(
                "the period is locked: {} is on or before the lock date {}",
                format::date(date),
                format::date(lock)
            ));
        }
        let bills = self.draft.party_bills(masters).map_err(|e| e.to_string())?;
        let block = match self.answer_for(&voucher, &bills) {
            Some(GstResult::Computed(block)) => block,
            Some(GstResult::Unsupported(_)) if !self.missing_tax.heads().is_empty() => {
                return Err(self.missing_tax.text(&crate::i18n::current(), masters));
            }
            Some(GstResult::Unsupported(u)) => {
                return Err(format!("Not supported yet: {} ({})", u.what, u.reason));
            }
            Some(GstResult::Failed(m)) => {
                return Err(format!("The tax engine failed: {m}"));
            }
            None => {
                return Err(crate::i18n::lit(
                    "Tax has not been computed for this invoice yet.",
                ));
            }
        };
        let computed = with_engine_lines(voucher, block);
        match &self.alteration {
            None => Ok(computed),
            Some(a) => match &a.faithful {
                Some(Ok(())) => Ok(alter::merged(&a.stored, computed)),
                Some(Err(why)) => Err(why.clone()),
                None => Err(crate::i18n::t("invoice.alter.checking")),
            },
        }
    }

    /// Ctrl+A: queues the voucher for the host when the engine's answer for this exact invoice is
    /// a computed block and the period is open; otherwise says why not. Saves at once: the
    /// Enter-on-narration path asks first through [`Self::ask_save`].
    pub fn save(&mut self, masters: &Masters) {
        // Nothing is saved while "Discard?" waits for its answer, whatever asked for the save.
        if self.confirm_discard {
            return;
        }
        self.confirming_save = false;
        match self.saveable(masters) {
            Ok(voucher) => {
                self.new_batches = match self.draft.planned_batches(masters) {
                    Ok(batches) => batches,
                    Err(e) => return self.fail(e.to_string()),
                };
                self.outbox = Some(voucher);
                self.notice = Some(Notice::Info(crate::i18n::lit("Saving...")));
            }
            Err(message) => self.fail_or_offer(masters, message),
        }
    }

    /// Enter on the narration: when the invoice could be saved, asks "Save this invoice?" and
    /// waits for Enter or Yes; when it could not, says why, exactly as [`Self::save`] does.
    pub fn ask_save(&mut self, masters: &Masters) {
        match self.saveable(masters) {
            Ok(_) => {
                self.notice = None;
                self.confirming_save = true;
            }
            Err(message) => self.fail_or_offer(masters, message),
        }
    }

    /// What the e-Invoice cell says once the API has answered: "JSON ready (INV-01)", or why the
    /// invoice cannot be written as e-invoice JSON. `None` until it has answered, and for an
    /// invoice that is not a sale.
    #[must_use]
    pub fn einvoice_note(&self, masters: &Masters) -> Option<&str> {
        // The answer is about the invoice that was checked: while the draft is not the complete,
        // computed invoice (a quantity cleared, a line added) the cell says nothing, as the tax
        // box shows dashes.
        if !matches!(self.gst_status(masters), GstStatus::Computed(_)) {
            return None;
        }
        match &self.einvoice {
            EInvoiceState::Ready => Some("JSON ready (INV-01)"),
            EInvoiceState::NotReady(reason) => Some(reason),
            EInvoiceState::Unknown | EInvoiceState::Checking(_) => None,
        }
    }

    /// The pages the print preview shows, when it is open.
    #[must_use]
    pub fn print_preview(&self) -> Option<&ledgerly_api::PrintedDocument> {
        self.entry_print.preview()
    }

    /// Replaces the save dialog the print preview opens.
    pub fn set_print_picker(&mut self, picker: crate::screens::print_job::SavePicker) {
        self.entry_print.set_picker(picker);
    }

    /// `true` while lines are typed that are not saved: Ctrl+P then asks to save first.
    fn has_unsaved_lines(&self) -> bool {
        !self.draft.rows.iter().all(InvoiceRow::is_blank)
            || !self.draft.particulars.iter().all(ParticularRow::is_blank)
    }

    /// The voucher queued by [`Self::save`], for the host to post.
    pub fn take_save_request(&mut self) -> Option<Voucher> {
        self.outbox.take()
    }

    /// The new batches the voucher queued by [`Self::save`] names (round s25), for the host to
    /// create before it posts the voucher. Empty when its lines name only existing batches.
    pub fn take_new_batches(&mut self) -> Vec<ledgerly_model::Batch> {
        std::mem::take(&mut self.new_batches)
    }

    /// The host posted the voucher: a fresh invoice of the same type starts, with the same date.
    pub fn confirm_saved(&mut self) {
        self.from_bill = None;
        self.extras.forget_number();
        // A posted invoice changes what is still pending on the party's orders: ask again.
        self.order = order::OrderState::default();
        // The party, the place of supply and the GSTIN (round s110) carry over, as the mock's saved state shows (a run of
        // invoices to one buyer); the lines, the number and the narration start empty.
        let (gst_enabled, actual_billed) = (self.draft.gst_enabled, self.draft.actual_billed);
        let registration = self.draft.registration.clone();
        // The next note does not state that it is on a customer's invoice until the user says so,
        // and a place of supply and tax ledgers chosen for such a note are not a return's.
        if self.draft.customer_debit() {
            self.draft.place_text.clear();
            self.tax_picks = ledgerly_api::TaxLedgerPicks::default();
        }
        let (party, party_text, place_text) = (
            self.draft.party,
            std::mem::take(&mut self.draft.party_text),
            std::mem::take(&mut self.draft.place_text),
        );
        self.draft = InvoiceDraft::new(
            self.draft.type_id,
            self.draft.kind,
            self.draft.number_required,
            self.draft.date_text.clone(),
        )
        .in_mode(self.draft.mode);
        self.draft.gst_enabled = gst_enabled;
        self.draft.actual_billed = actual_billed;
        self.draft.registration = registration;
        self.draft.party = party;
        self.draft.party_text = party_text;
        self.draft.place_text = place_text;
        self.place_party = party;
        self.saved_start = Some(self.draft.clone());
        self.requested = None;
        self.answer = None;
        self.outbox = None;
        self.focus = Field::Party;
        self.focus_pending = true;
        self.pick_index = 0;
        self.confirming_save = false;
        self.notice = Some(Notice::Info(crate::i18n::lit("Saved.")));
    }

    /// Whether the discount and typed-amount columns show: Alt+D turned them on, or a line has a
    /// value in them (hiding a typed discount would hide a figure that changes the amount).
    #[must_use]
    pub fn discount_columns(&self) -> bool {
        self.show_discount
            || self
                .draft
                .rows
                .iter()
                .any(|r| !r.discount_text.trim().is_empty() || !r.amount_text.trim().is_empty())
    }

    /// Alt+D: shows or hides the discount and typed-amount columns. They stay while a line has a
    /// value in them; the keyboard leaves them when they go.
    pub fn toggle_discount(&mut self) {
        self.show_discount = !self.show_discount;
        if !self.discount_columns()
            && let Field::Discount(i) | Field::Amount(i) = self.focus
        {
            self.focus = Field::Rate(i);
            self.focus_pending = true;
        }
        self.notice = Some(Notice::Info(if self.discount_columns() {
            crate::i18n::lit("Discount and typed amount columns shown.")
        } else {
            crate::i18n::lit("Discount and typed amount columns hidden.")
        }));
    }

    /// F12 on a purchase: sets "Applicable for Reverse Charge" for this purchase alone, the
    /// opposite of what it is now (<https://help.tallysolutions.com/gst-reverse-charge-mechanism/>,
    /// read 2026-11-29). A sale or a note is never marked, so it does nothing there; nor does it
    /// in a company without GST (round s27).
    pub fn toggle_reverse_charge(&mut self, masters: &Masters) {
        if !self.draft.gst_enabled {
            return;
        }
        match self.draft.kind {
            InvoiceKind::Purchase => {}
            InvoiceKind::Sales | InvoiceKind::CreditNote | InvoiceKind::DebitNote => return,
        }
        let now = self.draft.is_reverse_charge(masters);
        self.draft.reverse_charge = Some(!now);
        self.marked = !now;
        if !self.marked && self.focus == Field::SupplyDate {
            self.move_to(Field::Narration);
        }
    }

    /// Alt+I on a line of a purchase: steps the input credit choice (masters, eligible,
    /// ineligible, then the reasons). On a particular of an accounting invoice it is that line's;
    /// on an item row it is the purchase ledger's, which covers every item posted to it. Does
    /// nothing where the engine would not read the choice: a sale, a note, a company without GST,
    /// or a line with no ledger.
    pub fn step_itc_choice(&mut self) {
        if !self.draft.takes_itc_choice() {
            return;
        }
        match self.draft.mode {
            InvoiceMode::Accounting => self.step_particular_itc(),
            InvoiceMode::Item => self.step_item_itc(),
            InvoiceMode::AsVoucher => {}
        }
    }

    /// Alt+I on an item row: steps the choice of the purchase ledger the items post to.
    fn step_item_itc(&mut self) {
        let on_item = matches!(
            self.focus,
            Field::Item(_)
                | Field::Qty(_)
                | Field::Billed(_)
                | Field::Rate(_)
                | Field::Discount(_)
                | Field::Amount(_)
        );
        let Some((ledger, now)) = self.draft.item_itc_choice().filter(|_| on_item) else {
            return;
        };
        let next = now.next();
        if next == ItcChoice::Master {
            self.draft.itc_marks.remove(&ledger);
        } else {
            self.draft.itc_marks.insert(ledger, next);
        }
        self.confirming_save = false;
        self.notice = Some(Notice::Info(next.words()));
    }

    /// Alt+I on a particular: steps that line's choice.
    fn step_particular_itc(&mut self) {
        let (Field::Ledger(at) | Field::LedgerAmount(at)) = self.focus else {
            return;
        };
        let Some(row) = self
            .draft
            .particulars
            .get_mut(at)
            .filter(|r| r.ledger.is_some())
        else {
            return;
        };
        row.itc = row.itc.next();
        self.confirming_save = false;
        self.notice = Some(Notice::Info(row.itc.words()));
    }

    /// `true` when this invoice is a purchase marked reverse charge.
    #[must_use]
    pub fn is_reverse_charge(&self, masters: &Masters) -> bool {
        self.draft.is_reverse_charge(masters)
    }

    /// Ctrl+I: opens or closes More details, the bill references of the party line.
    pub fn toggle_more(&mut self, masters: &Masters) {
        self.more_open = !self.more_open;
        if self.more_open {
            let bill_wise = self.draft.takes_bills(masters);
            if bill_wise && self.draft.bills.is_empty() {
                self.draft.bills.push(BillRow::default());
            }
            if bill_wise {
                self.move_to(Field::BillKind(0));
            } else if self.draft.takes_acceptance() {
                self.move_to(Field::Accepted);
            }
        } else if matches!(
            self.focus,
            Field::BillKind(_)
                | Field::BillName(_)
                | Field::BillAmount(_)
                | Field::Accepted
                | Field::DeliveryAddress
                | Field::DeliveryState
                | Field::Delivery(_)
        ) {
            self.move_to(Field::Narration);
        }
    }

    /// Ctrl+D: removes the line the keyboard is on (a lone line, and the party on line 1 of an as-voucher entry, are only emptied).
    pub fn delete_line(&mut self) {
        // As voucher: line 1 is the party and cannot be removed (the engine needs one), so it is
        // emptied, like a lone line.
        if self.focus == Field::Party && self.draft.mode == InvoiceMode::AsVoucher {
            self.draft.party = None;
            self.draft.party_text.clear();
            self.focus_pending = true;
            self.pick_index = 0;
            self.confirming_save = false;
            return;
        }
        match self.focus {
            Field::Item(i)
            | Field::Qty(i)
            | Field::Billed(i)
            | Field::Rate(i)
            | Field::Discount(i)
            | Field::Amount(i) => {
                if self.draft.rows.len() > 1 {
                    if i < self.draft.rows.len() {
                        self.draft.rows.remove(i);
                    }
                    let last = self.draft.rows.len().saturating_sub(1);
                    self.focus = Field::Item(i.min(last));
                } else {
                    self.draft.rows = vec![InvoiceRow::default()];
                    self.focus = Field::Item(0);
                }
            }
            Field::Ledger(i) | Field::LedgerAmount(i) => {
                if self.draft.particulars.len() > 1 {
                    if i < self.draft.particulars.len() {
                        self.draft.particulars.remove(i);
                    }
                    let last = self.draft.particulars.len().saturating_sub(1);
                    self.focus = Field::Ledger(i.min(last));
                } else {
                    self.draft.particulars = vec![ParticularRow::default()];
                    self.focus = Field::Ledger(0);
                }
            }
            Field::Date
            | Field::Number
            | Field::ReceivedIn
            | Field::Party
            | Field::Place
            | Field::Account
            | Field::Reference
            | Field::ReferenceDate
            | Field::SupplyDate
            | Field::Accepted
            | Field::DeliveryAddress
            | Field::DeliveryState
            | Field::Delivery(_)
            | Field::BillKind(_)
            | Field::BillName(_)
            | Field::BillAmount(_)
            | Field::Export(_)
            | Field::Narration => return,
        }
        self.focus_pending = true;
        self.pick_index = 0;
        self.confirming_save = false;
    }

    /// Alt+R on the narration: fills it with the narration of the party's last voucher of this
    /// type, when there is one.
    pub fn recall_narration(&mut self) {
        if self.focus != Field::Narration {
            return;
        }
        if let Some((party, Some(text))) = &self.last_narration
            && *party == self.draft.party
        {
            text.clone_into(&mut self.draft.narration);
        }
    }

    /// The host could not post the voucher.
    pub fn save_failed(&mut self, reason: &str) {
        self.outbox = None;
        self.fail(format!("Not saved: {reason}"));
    }

    /// The modes Ctrl+H lists, in the order the accounting product's sales page names them: Item
    /// Invoice, Accounting Invoice, As Voucher (help.tallysolutions.com/sales-of-goods-services/,
    /// read 2026-11-26). As Voucher is offered on a sales or purchase invoice only: the engine
    /// taxes an as-voucher entry for those, and a note keeps its two modes (product choice).
    #[must_use]
    pub fn mode_choices(&self) -> Vec<InvoiceMode> {
        // The mode of a saved invoice does not change in alteration (the accounting FAQ,
        // help.tallysolutions.com/tally-prime/accounting/accounting-faq/, read 2026-12-06).
        if self.alteration.is_some() {
            return vec![self.draft.mode];
        }
        match self.draft.kind {
            InvoiceKind::Sales | InvoiceKind::Purchase => vec![
                InvoiceMode::Item,
                InvoiceMode::Accounting,
                InvoiceMode::AsVoucher,
            ],
            InvoiceKind::CreditNote | InvoiceKind::DebitNote => {
                vec![InvoiceMode::Item, InvoiceMode::Accounting]
            }
        }
    }

    /// The highlighted row of the open mode list, or `None` when the list is closed.
    #[must_use]
    pub fn mode_list(&self) -> Option<usize> {
        self.mode_list
    }

    /// Ctrl+H: opens the list of modes with the current mode highlighted, or closes it when it is
    /// open. TallyPrime: "Press Ctrl+H (Change Mode) > select" the mode
    /// (help.tallysolutions.com/sales-of-goods-services/ and
    /// help.tallysolutions.com/tally-prime/purchase-process/purchase-goods-and-services-tally/,
    /// read 2026-11-26). The pages do not describe the list; this is our own chooser.
    pub fn open_mode_list(&mut self) {
        if self.alteration.is_some() {
            self.mode_list = None;
            return self.fail(crate::i18n::t("invoice.alter.mode_stays"));
        }
        if self.mode_list.is_some() {
            self.mode_list = None;
            return;
        }
        let at = self
            .mode_choices()
            .iter()
            .position(|m| *m == self.draft.mode)
            .unwrap_or(0);
        self.mode_list = Some(at);
        self.create = None;
    }

    /// Up and Down in the open mode list.
    pub fn step_mode_list(&mut self, down: bool) {
        let last = self.mode_choices().len().saturating_sub(1);
        if let Some(at) = self.mode_list.as_mut() {
            *at = if down {
                at.saturating_add(1).min(last)
            } else {
                at.saturating_sub(1)
            };
        }
    }

    /// Enter in the open mode list: picks the highlighted mode.
    pub fn pick_listed_mode(&mut self) {
        let choices = self.mode_choices();
        let picked = self.mode_list.and_then(|at| choices.get(at).copied());
        if let Some(mode) = picked {
            self.choose_mode(mode);
        }
    }

    /// Picks `next` from the mode list and closes it.
    ///
    /// Product choices (the pages read are silent on them): the header is kept, each mode keeps
    /// its own lines so switching back brings them back, and the keyboard moves to the first line
    /// field of the new mode when it was on a field the new mode does not have. A company that does
    /// not maintain inventory refuses the item mode: it has no stock items to pick. A mode the
    /// list does not offer for this kind of voucher is refused with the reason.
    pub fn choose_mode(&mut self, next: InvoiceMode) {
        self.mode_list = None;
        if !self.mode_choices().contains(&next) {
            return self.fail(
                crate::i18n::lit("As voucher is for sales and purchase invoices; a note has item and accounting mode."),
            );
        }
        if next == InvoiceMode::Item && self.stock == Stock::NotKept {
            return self.fail(crate::i18n::lit(
                "Item invoice needs stock items: this company does not maintain inventory.",
            ));
        }
        if next != self.draft.mode {
            self.set_mode(next);
        }
    }

    /// Makes `next` the mode: the header and each mode's lines stay, the keyboard moves to the
    /// first line field when it was on a field the new mode does not have.
    fn set_mode(&mut self, next: InvoiceMode) {
        self.draft.mode = next;
        self.pick_index = 0;
        self.confirming_save = false;
        self.create = None;
        let (moved, label) = match next {
            InvoiceMode::Accounting | InvoiceMode::AsVoucher => (
                matches!(
                    self.focus,
                    Field::Account
                        | Field::Item(_)
                        | Field::Qty(_)
                        | Field::Billed(_)
                        | Field::Rate(_)
                        | Field::Discount(_)
                        | Field::Amount(_)
                ),
                match next {
                    InvoiceMode::AsVoucher => "As voucher",
                    InvoiceMode::Accounting | InvoiceMode::Item => "Accounting invoice",
                },
            ),
            InvoiceMode::Item => (
                matches!(self.focus, Field::Ledger(_) | Field::LedgerAmount(_)),
                "Item invoice",
            ),
        };
        if moved {
            self.focus = match next {
                InvoiceMode::Accounting | InvoiceMode::AsVoucher => Field::Ledger(0),
                InvoiceMode::Item => Field::Account,
            };
        }
        self.focus_pending = true;
        self.notice = Some(Notice::Info(format!("{label}.")));
    }

    fn fail(&mut self, message: String) {
        self.notice = Some(Notice::Error(message));
    }

    // ---- leaving -----------------------------------------------------------------------------

    /// Esc: returns `true` when the screen can close now; otherwise asks "discard?" first.
    pub fn request_leave(&mut self) -> bool {
        if self.untouched() {
            true
        } else {
            self.confirm_discard = true;
            false
        }
    }

    /// `true` when nothing was typed since the screen opened or since the last save: Esc then
    /// closes without asking (UX review F-07).
    pub(super) fn untouched(&self) -> bool {
        if let Some(a) = &self.alteration {
            // An alteration is untouched while the draft is as it opened.
            return a.opened == self.draft;
        }
        self.draft.is_blank() || self.saved_start.as_ref() == Some(&self.draft)
    }

    /// `true` while the screen asks "discard this invoice?".
    #[must_use]
    pub fn is_confirming_discard(&self) -> bool {
        self.confirm_discard
    }

    /// Answers the "discard?" question; `true` means leave.
    pub fn answer_discard(&mut self, discard: bool) -> bool {
        self.confirm_discard = false;
        discard
    }
}
