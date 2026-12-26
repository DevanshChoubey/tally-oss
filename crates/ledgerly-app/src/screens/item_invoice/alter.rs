//! Altering a saved invoice on the invoice screen (round s33, mock state `sales-invoice.alter`).
//!
//! The product opens a voucher from the Day Book or the last level of a report with Enter
//! ("Press Enter to open the transaction", <https://help.tallysolutions.com/day-book-tally/>, read
//! 2026-12-06) in alteration mode ("Open such master or voucher in alteration mode",
//! <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06), and
//! Ctrl+A saves it. The mode of a saved invoice does not change ("the option to change the type
//! from Item Invoice to Accounting Invoice is not provided in the voucher alteration mode",
//! <https://help.tallysolutions.com/tally-prime/accounting/accounting-faq/>, read 2026-12-06).
//!
//! The screen edits what its draft holds: the date, the party, the place of supply, the sales or
//! purchase ledger, the reference and its date, the stock lines or particulars, the party's bill
//! references, the narration and the Optional mark (round s110). The engine works the tax and the accounting lines out again, as
//! for a new invoice. Everything else is kept from the stored voucher: id, type, number, series,
//! mode and anything a draft does not hold.
//!
//! Two guards keep a figure from changing that the user did not touch:
//! - [`draft_of`] refuses a voucher whose content the draft cannot hold, saying why.
//! - Before the first save, the engine is asked about the invoice exactly as it opened. When its
//!   lines and tax are not the stored ones (an invoice imported with its own figures, an opening
//!   bill carried in without tax), the alteration is refused with the difference named
//!   ([`faithful`]); saving it here would change those figures.

use ledgerly_core::{Decimal, Outcome, Paise};
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, Books, InventoryLine, LedgerLine, Masters, Voucher, VoucherMode,
    VoucherStatus,
};

use super::draft::{
    BillRow, InvoiceDraft, InvoiceRow, ItcChoice, OrderPick, ParticularRow, particular_side,
};
use super::{InvoiceKind, InvoiceMode, place_label};
use crate::screens::gstin_choice::GstinChoice;
use crate::screens::source_tags::is_harmless;
use crate::screens::voucher_entry::format_entry_date;
use crate::worker::Ticket;

/// The `Voucher::extra` keys the invoice screen holds: a sale's export details (round s34), its
/// address of delivery, and what the value of a sale to another GSTIN of the company rests on (round
/// s111).
const EXPORT_KEYS: [&str; 11] = [
    ledgerly_api::RULE_28_KEY,
    ledgerly_api::EXPORT_SHIPPING_BILL_NO_KEY,
    ledgerly_api::EXPORT_SHIPPING_BILL_DATE_KEY,
    ledgerly_api::EXPORT_PORT_CODE_KEY,
    ledgerly_api::EXPORT_SERVICE_PLACE_KEY,
    ledgerly_api::DELIVERY_ADDRESS_KEY,
    ledgerly_api::DELIVERY_STATE_KEY,
    ledgerly_api::DELIVERY_NAME_KEY,
    ledgerly_api::DELIVERY_PLACE_KEY,
    ledgerly_api::DELIVERY_PIN_KEY,
    ledgerly_api::DELIVERY_GSTIN_KEY,
];

/// What the refusals of [`draft_of`] are for.
pub(super) const WHAT: &str = "altering this invoice on the invoice screen";

/// A saved invoice open for alteration: the voucher as stored, the draft it opened as, and what
/// the engine said about that draft.
pub(super) struct InvoiceAlteration {
    /// The voucher as stored.
    pub(super) stored: Voucher,
    /// The voucher as typed, for one that carries TDS or TCS: the stored voucher without the
    /// duty lines and working saving added (round s34). The untouched draft is checked against
    /// it, and saving works the tax out again.
    pub(super) typed: Option<Voucher>,
    /// The draft as it opened, so Esc on it leaves without asking.
    pub(super) opened: InvoiceDraft,
    /// Whether the engine gives the stored lines for the opened draft: `None` until it answered,
    /// then `Ok` or why not.
    pub(super) faithful: Option<Result<(), String>>,
    /// The engine's computation of the opened draft, while it runs.
    pub(super) checking: Option<Ticket<super::compute::ComputeReply>>,
    /// The engine took the alteration: the screen goes back.
    pub(super) saved: bool,
}

/// The invoice kind and mode of stored voucher `v` of base `base`, or why the invoice screen does
/// not alter it.
fn kind_and_mode(base: BaseVoucherKind, v: &Voucher) -> Result<(InvoiceKind, InvoiceMode), String> {
    let kind = match InvoiceKind::from_base(base) {
        Outcome::Value(kind) => kind,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let mode = match v.mode {
        VoucherMode::ItemInvoice => InvoiceMode::Item,
        VoucherMode::AccountingInvoice => InvoiceMode::Accounting,
        // The invoice screen saves an as-voucher entry as an accounting invoice
        // (`with_engine_lines`), so a stored one came from elsewhere, with lines it typed itself.
        VoucherMode::AsVoucher => {
            return Err(
                "the invoice was entered as a voucher with its own tax lines; the invoice screen alters item and accounting invoices"
                    .to_owned(),
            );
        }
    };
    Ok((kind, mode))
}

/// Why stored voucher `v` cannot be altered on the invoice screen, if it cannot, before its lines
/// are read.
fn refusal(v: &Voucher) -> Option<&'static str> {
    let simple = [
        (
            v.status == VoucherStatus::Cancelled,
            "a cancelled voucher keeps its number and no amounts; it cannot be altered",
        ),
        (
            v.party.is_none(),
            "the invoice names no party, which the invoice screen needs",
        ),
        (
            !v.rare.additional_costs.is_empty(),
            "the invoice carries additional costs, which the invoice screen does not show",
        ),
        (
            v.rare.extra.iter().any(|(k, value)| {
                !EXPORT_KEYS.contains(&k.as_str())
                    && k != ledgerly_api::tds::voucher::ADVANCE_REPAID_KEY
                    && !is_harmless(k, value)
            }),
            "the invoice carries details another screen made (export, tax or import), which the invoice screen does not show",
        ),
    ];
    simple
        .iter()
        .find(|(refused, _)| *refused)
        .map(|(_, why)| *why)
}

/// The draft of stored invoice `v`, opened for alteration, or why the invoice screen cannot alter
/// it.
#[must_use]
pub(super) fn draft_of(v: &Voucher, books: &Books, manual_number: bool) -> Outcome<InvoiceDraft> {
    let masters = &books.masters;
    let Some(vt) = masters.voucher_types.get(&v.type_id) else {
        return Outcome::unsupported(WHAT, "the voucher's type is not in the masters");
    };
    let (kind, mode) = match kind_and_mode(vt.base, v) {
        Ok(km) => km,
        Err(why) => return Outcome::unsupported(WHAT, why),
    };
    if let Some(why) = refusal(v) {
        return Outcome::unsupported(WHAT, why);
    }
    let Some(party) = v.party else {
        return Outcome::unsupported(WHAT, "the invoice names no party");
    };
    let Some(party_ledger) = masters.ledgers.get(&party) else {
        return Outcome::unsupported(WHAT, "the invoice's party is not in the books");
    };
    let mut draft =
        InvoiceDraft::new(v.type_id, kind, manual_number, format_entry_date(v.date)).in_mode(mode);
    draft.gst_enabled = books.company.features.gst;
    draft.actual_billed = books.company.features.actual_billed;
    draft.registration = GstinChoice::recorded(&books.company, v);
    v.number
        .as_deref()
        .unwrap_or_default()
        .clone_into(&mut draft.number_text);
    draft.status = v.status;
    draft.party = Some(party);
    draft.party_text.clone_from(&party_ledger.name);
    draft.place_text = v.place_of_supply.map_or_else(String::new, place_label);
    v.reference
        .as_deref()
        .unwrap_or_default()
        .clone_into(&mut draft.reference_text);
    draft.reference_date_text = v.reference_date.map_or_else(String::new, format_entry_date);
    (*v.narration).clone_into(&mut draft.narration);
    draft.price_level = v.rare.price_level.as_deref().map(str::to_owned);
    // Round s105: the stated fact of a debit note is kept, and one altered to drop it is rebuilt
    // without it.
    draft.customer_debit_note = v.rare.customer_debit_note;
    draft.paid_back = ledgerly_api::tds::voucher::stored_paid_back(v).and_then(Result::ok);
    // Round s99: the e-commerce operator and section are kept, and a sale altered to name none
    // takes them off (the voucher is rebuilt from the draft).
    if let Some(e) = v.rare.ecommerce {
        draft.ecommerce.operator = Some(e.operator);
        draft.ecommerce.section = Some(e.section);
    }
    // F12 is a purchase's own mark; it is set only when the stored voucher differs from what its
    // lines' masters say.
    draft.supply_date_text = v
        .rare
        .supply_date
        .map_or_else(String::new, format_entry_date);
    draft.acceptance_text = v
        .rare
        .acceptance_date
        .map_or_else(String::new, format_entry_date);
    draft.received_in = match received_in(v, masters, kind) {
        Ok(r) => r,
        Err(why) => return Outcome::unsupported(WHAT, why),
    };
    draft.received_text = draft
        .received_in
        .and_then(|l| masters.ledgers.get(&l))
        .map(|l| l.name.clone());
    match mode {
        InvoiceMode::Item => {
            if let Err(why) = item_lines(&mut draft, v, masters) {
                return Outcome::unsupported(WHAT, why);
            }
        }
        InvoiceMode::Accounting | InvoiceMode::AsVoucher => {
            if let Err(why) = particulars(&mut draft, v, masters) {
                return Outcome::unsupported(WHAT, why);
            }
        }
    }
    if draft.masters_reverse_charge(masters) != v.reverse_charge {
        draft.reverse_charge = Some(v.reverse_charge);
    }
    if let Err(why) = export_of(&mut draft, v) {
        return Outcome::unsupported(WHAT, why);
    }
    if let Err(why) = bills(&mut draft, v, masters) {
        return Outcome::unsupported(WHAT, why);
    }
    Outcome::Value(draft)
}

/// The one tracking number the stock lines carry, if any does; a line may carry none (round s111).
fn one_tracking(v: &Voucher) -> Result<Option<String>, String> {
    let mut held: Option<&String> = None;
    for number in v
        .inventory_lines
        .iter()
        .filter_map(|l| l.refs.tracking.as_ref())
    {
        if held.is_some_and(|h| h != number) {
            return Err("the stock lines carry different tracking numbers".to_owned());
        }
        held = Some(number);
    }
    Ok(held.cloned())
}

/// Fills the stock lines, the sales or purchase ledger and the tracking and order numbers of an
/// item invoice.
fn item_lines(draft: &mut InvoiceDraft, v: &Voucher, masters: &Masters) -> Result<(), String> {
    let mut account = None;
    for line in &v.inventory_lines {
        let Some(ledger) = line.ledger else {
            return Err("a stock line names no sales or purchase ledger".to_owned());
        };
        match account {
            None => account = Some(ledger),
            Some(a) if a == ledger => {}
            Some(_) => {
                return Err(
                    "the stock lines go to more than one sales or purchase ledger; the invoice screen takes one"
                        .to_owned(),
                );
            }
        }
    }
    let Some(account) = account else {
        return Err("the invoice has no stock line".to_owned());
    };
    let Some(account_ledger) = masters.ledgers.get(&account) else {
        return Err("the sales or purchase ledger is not in the books".to_owned());
    };
    draft.account = Some(account);
    draft.account_text.clone_from(&account_ledger.name);
    item_marks(draft, v, account)?;
    draft.tracking = one_tracking(v)?;
    let orders: Vec<&String> = v
        .inventory_lines
        .iter()
        .filter_map(|l| l.refs.order.as_ref())
        .collect();
    if let Some(first) = orders.first() {
        if orders.iter().any(|o| o != first) {
            return Err("the stock lines carry different order numbers".to_owned());
        }
        // The lines that carry the Order No. are the order's items: kept as stored, never read
        // again from what the order has pending now, which already counts this invoice.
        draft.order = Some(OrderPick {
            number: (*first).clone(),
            items: v
                .inventory_lines
                .iter()
                .filter(|l| l.refs.order.is_some())
                .map(|l| l.item)
                .collect(),
        });
        if v.inventory_lines.iter().any(|l| {
            l.refs.order.is_none()
                && draft
                    .order
                    .as_ref()
                    .is_some_and(|p| p.items.contains(&l.item))
        }) {
            return Err(
                "an item is on the order on one line and off it on another; the invoice screen marks the order by item"
                    .to_owned(),
            );
        }
    }
    draft.rows = v
        .inventory_lines
        .iter()
        .enumerate()
        .map(|(at, l)| {
            let forex = u32::try_from(at)
                .ok()
                .and_then(|i| v.forex_for(ledgerly_model::ForexTarget::Item(i)));
            let mut row = row_of(l, masters, forex)?;
            row.off_note = draft.tracking.is_some() && l.refs.tracking.is_none();
            Ok(row)
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(())
}

/// Reads the input credit marks of the stored ledger lines of an item invoice into the draft
/// (round s92). The screen holds one choice, for the purchase ledger the items post to, so a
/// mark it cannot hold is refused with its reason rather than lost on saving.
fn item_marks(
    draft: &mut InvoiceDraft,
    v: &Voucher,
    account: ledgerly_core::LedgerId,
) -> Result<(), String> {
    for line in &v.ledger_lines {
        let Some(choice) = ItcChoice::of_line(&line.rare) else {
            return Err(
                "a line carries an input credit reason without an ineligible mark, which the invoice screen cannot show"
                    .to_owned(),
            );
        };
        if choice == ItcChoice::Master {
            continue;
        }
        if !(draft.kind == InvoiceKind::Purchase && draft.gst_enabled) {
            return Err(
                "a line carries an input credit mark, which only a purchase in a company with GST takes"
                    .to_owned(),
            );
        }
        if line.ledger != account {
            return Err(
                "an input credit mark is on a ledger the stock lines do not post to".to_owned(),
            );
        }
        match draft.itc_marks.get(&account) {
            Some(before) if *before != choice => {
                return Err(
                    "two lines of the purchase ledger are marked differently for input credit"
                        .to_owned(),
                );
            }
            Some(_) | None => {
                draft.itc_marks.insert(account, choice);
            }
        }
    }
    Ok(())
}

/// The draft row of stored stock line `l`; `forex` is its amount in a foreign currency, if it was
/// priced in one (round s34: the rate opens as typed, `$10 @ 82`).
fn row_of(
    l: &InventoryLine,
    masters: &Masters,
    forex: Option<&ledgerly_model::ForexAmount>,
) -> Result<InvoiceRow, String> {
    let Some(item) = masters.stock_items.get(&l.item) else {
        return Err("a stock line names an item that is not in the books".to_owned());
    };
    if l.unit != item.unit {
        return Err(format!(
            "a line of '{}' is in another unit than the item's own",
            item.name
        ));
    }
    if !only_tracking_and_order(&l.refs) {
        return Err(format!(
            "a line of '{}' carries references the invoice screen does not show",
            item.name
        ));
    }
    let qty = l.qty.0;
    let rate = l.rate.0;
    let discount = l.discount_percent.map(|d| d.0);
    let mut row = InvoiceRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        qty_text: decimal_text(qty),
        billed_text: billed_text(l),
        rate_text: decimal_text(rate),
        discount_text: discount.map_or_else(String::new, decimal_text),
        cost: cost_parts(&l.refs.cost, masters),
        ..InvoiceRow::default()
    };
    if let Some(f) = forex {
        // The rate in the currency is the rupee rate kept on the line over the rate of exchange
        // (`forex.rs`: the rupee rate is the foreign rate times the rate of exchange). Its amount
        // is worked out from the rate, as on a new line; the untouched check refuses a line it
        // does not give back.
        let foreign = rate
            .checked_div(f.rate.0)
            .ok_or_else(|| format!("a line of '{}' has no rate of exchange", item.name))?;
        row.rate_text = crate::screens::voucher_entry::forex_text(
            masters,
            &ledgerly_model::ForexAmount {
                currency: f.currency,
                amount: foreign,
                rate: f.rate,
            },
        )
        .ok_or_else(|| {
            format!(
                "a line of '{}' is in a currency not in the books",
                item.name
            )
        })?;
    } else if worked_out(l.billed_qty().0, rate, discount) != Some(l.amount) {
        // The amount is typed only when quantity x rate less discount does not give it.
        row.amount_text = plain(l.amount);
    }
    if super::allocation::asks_allocations(masters, item) {
        for g in &l.godowns {
            let godown_text = masters
                .godowns
                .get(&g.godown)
                .map(|m| m.name.clone())
                .ok_or_else(|| "a stock line names a godown that is not in the books".to_owned())?;
            let batch_text = match g.batch {
                Some(b) => masters
                    .batches
                    .get(&b)
                    .map(|m| m.name.clone())
                    .ok_or_else(|| {
                        "a stock line names a batch that is not in the books".to_owned()
                    })?,
                None => String::new(),
            };
            row.allocations.push(super::AllocRow {
                godown: Some(g.godown),
                godown_text,
                qty_text: decimal_text(g.qty.0),
                batch: g.batch,
                batch_text,
                mfg_text: String::new(),
                expiry_text: String::new(),
            });
        }
    }
    Ok(row)
}

/// What the Billed box of a stored line holds: blank when the whole quantity is billed.
fn billed_text(l: &InventoryLine) -> String {
    l.refs
        .billed
        .map_or_else(String::new, |b| decimal_text(b.0))
}

/// The cost centres `cost` of a stored line, by name with their parts, each in its own category
/// (round s47; the category kept since round s49, so a line allocated in parallel opens as saved).
fn cost_parts(cost: &[ledgerly_model::CostAllocation], masters: &Masters) -> Vec<super::CostPart> {
    cost.iter()
        .map(|a| super::CostPart {
            category: Some(a.category),
            centre_text: masters
                .cost_centres
                .get(&a.centre)
                .map_or_else(String::new, |c| c.name.clone()),
            amount_text: plain(a.amount),
        })
        .collect()
}

/// `true` when `refs` carries nothing but a tracking number, an order number, cost centres
/// (round s47) and a billed quantity (round s111).
fn only_tracking_and_order(refs: &ledgerly_model::LineRefs) -> bool {
    let bare = ledgerly_model::LineRefs {
        tracking: refs.tracking.clone(),
        order: refs.order.clone(),
        cost: refs.cost.clone(),
        billed: refs.billed,
        ..ledgerly_model::LineRefs::default()
    };
    &bare == refs
}

/// Quantity x rate less discount percent, when it is whole paise.
fn worked_out(qty: Decimal, rate: Decimal, discount: Option<Decimal>) -> Option<Paise> {
    let d = discount.unwrap_or(Decimal::ZERO);
    let exact = Decimal::ONE_HUNDRED
        .checked_sub(d)
        .and_then(|factor| qty.checked_mul(rate)?.checked_mul(factor))
        .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))?;
    if exact.normalize().scale() > 2 {
        return None;
    }
    ledgerly_core::round_rupees_to_paise(exact, ledgerly_core::RoundingRule::HalfUpToPaise).ok()
}

/// Fills the particulars of an accounting invoice: every ledger line on the particulars' side that
/// is not the party, a GST ledger or the engine's round-off.
fn particulars(draft: &mut InvoiceDraft, v: &Voucher, masters: &Masters) -> Result<(), String> {
    if !v.inventory_lines.is_empty() {
        return Err(
            "an accounting invoice with stock lines is not one the invoice screen enters"
                .to_owned(),
        );
    }
    let side = particular_side(draft.kind);
    let round_off = v.gst.as_ref().map(|g| g.round_off);
    let mut rows = Vec::new();
    for line in &v.ledger_lines {
        if Some(line.ledger) == v.party || Some(line.ledger) == draft.received_in {
            continue;
        }
        if ledgerly_api::is_gst_tax_ledger(masters, line.ledger) {
            continue;
        }
        let Some(ledger) = masters.ledgers.get(&line.ledger) else {
            return Err("a line names a ledger that is not in the books".to_owned());
        };
        if is_round_off_line(masters, line, round_off) {
            continue;
        }
        if line.amount.side != side {
            return Err(format!(
                "the line on '{}' is on the other side from the particulars",
                ledger.name
            ));
        }
        // Round s49: a particular holds its cost centres.
        if !line.bills.is_empty() || line.rare.bank.is_some() {
            return Err(format!(
                "the line on '{}' carries bills or bank details, which the invoice screen's particulars do not hold",
                ledger.name
            ));
        }
        // Round s92: a line's input credit mark and reason open as stored and are kept unless the
        // user changes them. Only a purchase in a company with GST takes one.
        let Some(itc) = ItcChoice::of_line(&line.rare).filter(|c| {
            *c == ItcChoice::Master || (draft.kind == InvoiceKind::Purchase && draft.gst_enabled)
        }) else {
            return Err(format!(
                "the line on '{}' carries an input credit mark the invoice screen cannot show",
                ledger.name
            ));
        };
        rows.push(ParticularRow {
            ledger: Some(line.ledger),
            ledger_text: ledger.name.clone(),
            amount_text: plain(line.amount.amount),
            cost: cost_parts(&line.cost, masters),
            itc,
        });
    }
    if rows.is_empty() {
        return Err("the invoice has no particulars".to_owned());
    }
    draft.particulars = rows;
    Ok(())
}

/// `true` when `line` is the round-off line the engine posted: a ledger under Indirect Expenses or
/// Indirect Incomes named for rounding, carrying the stored round-off amount. The faithfulness
/// check catches a line misread here: the engine's lines would then differ from the stored ones.
fn is_round_off_line(
    masters: &Masters,
    line: &ledgerly_model::LedgerLine,
    round_off: Option<Paise>,
) -> bool {
    let Some(r) = round_off.filter(|r| !r.is_zero()) else {
        return false;
    };
    let abs = Paise::new(r.get().abs());
    line.amount.amount == abs
        && masters
            .ledgers
            .get(&line.ledger)
            .is_some_and(|l| l.name.to_lowercase().contains("round"))
}

/// The cash or bank ledger the value of stored invoice `v` of `kind` was received (or paid) in,
/// when it has no line on its party: a cash sale whose Party A/c name was Cash, with the buyer as
/// its party (round s33, mock `sales-invoice.alter-cash`). Exactly one line may be on the party's
/// side apart from the tax and round-off lines, on a cash or bank ledger, with no bills, cost
/// centres or bank details. `Ok(None)` when the invoice has a line on its party.
///
/// # Errors
/// Why the invoice is not one of those.
fn received_in(
    v: &Voucher,
    masters: &Masters,
    kind: InvoiceKind,
) -> Result<Option<ledgerly_core::LedgerId>, String> {
    if v.ledger_lines.iter().any(|l| Some(l.ledger) == v.party) {
        return Ok(None);
    }
    let party_side = particular_side(kind).opposite();
    let round_off = v.gst.as_ref().map(|g| g.round_off);
    let on_party_side: Vec<_> = v
        .ledger_lines
        .iter()
        .filter(|l| l.amount.side == party_side)
        .filter(|l| !ledgerly_api::is_gst_tax_ledger(masters, l.ledger))
        .filter(|l| !is_round_off_line(masters, l, round_off))
        .collect();
    let no_party_line = "the invoice has no line on its party";
    let [line] = on_party_side.as_slice() else {
        return Err(no_party_line.to_owned());
    };
    let Some(ledger) = masters.ledgers.get(&line.ledger) else {
        return Err(no_party_line.to_owned());
    };
    let plain_line = line.bills.is_empty() && line.cost.is_empty() && line.rare.bank.is_none();
    if !plain_line || !crate::screens::voucher_entry::is_cash_or_bank(masters, ledger) {
        return Err(no_party_line.to_owned());
    }
    Ok(Some(ledger.id))
}

/// Fills the export details of a sale from its stored keys (round s34), as typed.
fn export_of(draft: &mut InvoiceDraft, v: &Voucher) -> Result<(), String> {
    let get = |key: &str| v.rare.extra.get(key).cloned().unwrap_or_default();
    draft.delivery = super::delivery::DeliveryDraft::of(v);
    draft.export.shipping_bill_no = get(ledgerly_api::EXPORT_SHIPPING_BILL_NO_KEY);
    draft.export.port_code = get(ledgerly_api::EXPORT_PORT_CODE_KEY);
    draft.export.service_place = v
        .rare
        .extra
        .get(ledgerly_api::EXPORT_SERVICE_PLACE_KEY)
        .map_or_else(String::new, |s| super::ExportDraft::service_place_shown(s));
    if let Some(mark) = v.rare.extra.get(ledgerly_api::RULE_28_KEY) {
        let value = ledgerly_api::Rule28Value::from_mark(mark)
            .ok_or_else(|| format!("what its value rests on, '{mark}', is not known here"))?;
        draft.own_supply = Some(value);
    }
    if let Some(iso) = v
        .rare
        .extra
        .get(ledgerly_api::EXPORT_SHIPPING_BILL_DATE_KEY)
    {
        let format = time::macros::format_description!("[year]-[month]-[day]");
        let date = time::Date::parse(iso, &format)
            .map_err(|_| format!("the shipping bill date '{iso}' is not a date"))?;
        draft.export.shipping_bill_date_text = format_entry_date(date);
    }
    Ok(())
}

/// Fills the party's bill references from the stored party line; none for an invoice received in
/// cash or a bank. A bill with an amount in a foreign currency opens as typed (round s34).
fn bills(draft: &mut InvoiceDraft, v: &Voucher, masters: &Masters) -> Result<(), String> {
    if draft.received_in.is_some() {
        return Ok(());
    }
    let Some((party_at, party_line)) = v
        .ledger_lines
        .iter()
        .enumerate()
        .find(|(_, l)| Some(l.ledger) == v.party)
    else {
        return Err("the invoice has no line on its party".to_owned());
    };
    // One reference for the whole value takes the value: its amount is left to the engine, so it
    // follows an altered value as a new invoice's single reference does.
    let whole = party_line.bills.len() == 1;
    for (j, b) in party_line.bills.iter().enumerate() {
        let forex = u32::try_from(party_at)
            .ok()
            .zip(u32::try_from(j).ok())
            .and_then(|(i, j)| v.forex_for(ledgerly_model::ForexTarget::Bill(i, j)));
        let typed = match forex {
            Some(f) => crate::screens::voucher_entry::forex_text(masters, f)
                .ok_or_else(|| "a bill is in a currency not in the books".to_owned())?,
            None => plain(b.amount.amount),
        };
        if b.amount.side != party_line.amount.side {
            return Err("a bill reference of the party is on the other side".to_owned());
        }
        draft.bills.push(BillRow {
            kind_text: BillRow::kind_label(b.kind).to_owned(),
            name: match b.kind {
                BillRefKind::OnAccount => String::new(),
                BillRefKind::New | BillRefKind::Against | BillRefKind::Advance => b.name.clone(),
            },
            amount_text: if whole && b.amount.amount == party_line.amount.amount {
                String::new()
            } else {
                typed
            },
        });
    }
    Ok(())
}

/// `d` as typed: no trailing zeros.
fn decimal_text(d: Decimal) -> String {
    d.normalize().to_string()
}

/// `amount` as an amount field reads it back: rupees and two places, no grouping.
fn plain(amount: Paise) -> String {
    let abs = amount.get().unsigned_abs();
    let sign = if amount.is_negative() { "-" } else { "" };
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

/// The voucher an alteration of `stored` sends, from `computed` (the draft's voucher with the
/// engine's lines): what the draft holds from `computed`, everything else as stored.
#[must_use]
pub(super) fn merged(stored: &Voucher, mut computed: Voucher) -> Voucher {
    let mut out = stored.clone();
    out.date = computed.date;
    out.status = computed.status;
    out.rare.supply_date = computed.rare.supply_date;
    if out.rare.gst_registration != computed.rare.gst_registration {
        out.rare.gst_registration = computed.rare.gst_registration.take();
    }
    out.rare.acceptance_date = computed.rare.acceptance_date;
    out.party = computed.party;
    out.place_of_supply = computed.place_of_supply;
    out.reverse_charge = computed.reverse_charge;
    out.reference = computed.reference;
    out.reference_date = computed.reference_date;
    out.narration = computed.narration;
    out.ledger_lines = computed.ledger_lines;
    keep_bill_terms(stored, &mut out);
    out.inventory_lines = computed.inventory_lines;
    out.gst = computed.gst;
    // The screen's own keys come from the draft; the tags an import kept (round s110) stay.
    let mut extra = std::mem::take(&mut computed.rare.extra);
    for (key, value) in &stored.rare.extra {
        if is_harmless(key, value) {
            extra.insert(key.clone(), value.clone());
        }
    }
    out.rare.extra = extra;
    // Held by the draft (rounds s99 and s105), so a changed answer is saved.
    out.rare.ecommerce = computed.rare.ecommerce;
    out.rare.customer_debit_note = computed.rare.customer_debit_note;
    out.rare.price_level = computed.rare.price_level.take();
    out.rare.forex = std::mem::take(&mut computed.rare.forex);
    out.rare.shrink();
    // A New Ref left without a name is named by the engine when the alteration is saved, as a new
    // invoice's is (round s34: a cash sale altered to a credit sale has its first bill).
    out
}

/// Puts back the due date and credit days of the party's stored bills (round s110). The screen
/// shows neither, and the engine gives a New Ref the days the party's ledger has now: once those
/// changed, every earlier invoice would come out with other terms than it was agreed on.
fn keep_bill_terms(stored: &Voucher, out: &mut Voucher) {
    if stored.party != out.party {
        return;
    }
    let of_party = |l: &&LedgerLine| Some(l.ledger) == stored.party;
    let Some(before) = stored.ledger_lines.iter().find(of_party) else {
        return;
    };
    for line in &mut out.ledger_lines {
        if line.ledger != before.ledger {
            continue;
        }
        for bill in &mut line.bills {
            let same = |b: &&ledgerly_model::BillAllocation| {
                b.kind == bill.kind && !b.name.is_empty() && b.name == bill.name
            };
            if let Some(kept) = before.bills.iter().find(same) {
                bill.due_date = kept.due_date;
                bill.credit_days = kept.credit_days;
            }
        }
    }
}

/// Whether the engine's voucher for the invoice as it opened, `untouched` (already [`merged`]),
/// is the stored voucher; if not, what differs, in words.
///
/// An imported invoice (round s110) is held to its amounts, not to the way the source lays them
/// out: its ledger lines may be in another order or split by item, and it has no tax details of
/// its own when it was pulled. When the engine posts the same amounts to the same ledgers, tax
/// ledgers included, no figure changes.
pub(super) fn faithful(stored: &Voucher, untouched: &Voucher) -> Result<(), String> {
    if stored == untouched {
        return Ok(());
    }
    if is_imported(stored) && same_postings(&stored.ledger_lines, &untouched.ledger_lines) {
        let mut laid_out = untouched.clone();
        laid_out.ledger_lines.clone_from(&stored.ledger_lines);
        if stored.gst.is_none() {
            laid_out.gst = None;
        }
        if *stored == laid_out {
            return Ok(());
        }
    }
    let what = if stored.gst != untouched.gst {
        "its tax as stored is not what the engine works out for the same lines"
    } else if stored.ledger_lines != untouched.ledger_lines {
        "its accounting lines as stored are not the ones the engine makes from the same entries"
    } else if stored.inventory_lines != untouched.inventory_lines {
        "its stock lines as stored are not the ones the screen makes from the same entries"
    } else {
        "a detail the screen does not show would change"
    };
    Err(format!(
        "{what}, so saving it here would change figures nobody touched"
    ))
}

/// Whether `v` came from the other program: it carries that program's identity or its tags.
fn is_imported(v: &Voucher) -> bool {
    v.tally.is_some() || v.rare.extra.iter().any(|(k, value)| is_harmless(k, value))
}

/// Whether `a` and `b` are the same lines in some order, once lines of one ledger and side that
/// hold nothing but an amount are added up.
fn same_postings(a: &[LedgerLine], b: &[LedgerLine]) -> bool {
    let (Some(a), Some(mut left)) = (added_up(a), added_up(b)) else {
        return false;
    };
    a.len() == left.len()
        && a.iter().all(|line| {
            let found = left.iter().position(|l| l == line);
            found.map(|at| left.swap_remove(at)).is_some()
        })
}

/// `lines` with those of one ledger and side that hold nothing but an amount added up; `None`
/// when a sum overflows.
fn added_up(lines: &[LedgerLine]) -> Option<Vec<LedgerLine>> {
    let plain = |l: &LedgerLine| l.bills.is_empty() && l.cost.is_empty() && l.rare.is_empty();
    let mut out: Vec<LedgerLine> = Vec::with_capacity(lines.len());
    for line in lines {
        let held = out.iter_mut().find(|h| {
            plain(h) && plain(line) && h.ledger == line.ledger && h.amount.side == line.amount.side
        });
        match held {
            Some(h) => h.amount.amount = h.amount.amount.checked_add(line.amount.amount).ok()?,
            None => out.push(line.clone()),
        }
    }
    Some(out)
}
