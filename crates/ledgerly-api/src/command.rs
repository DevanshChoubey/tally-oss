//! Commands (card W1): one typed variant for every engine command that exists today.
//!
//! The variants mirror the public command functions of `ledgerly-engine` (`masters_accounts`,
//! `masters_stock`, `vouchers`, `locks`), plus the bank match confirmation (spec 6.5), which has
//! no engine function and is checked here. Settings changes have no engine command yet, so they
//! have no variant here; see the card report.
//!
//! [`run`] is the only place a command reaches the engine. Voucher commands always take the
//! period lock (spec section 5, invariant 8) and never call the lock-less engine functions.

use std::collections::BTreeSet;

use ledgerly_core::{
    BatchId, CostCategoryId, CostCentreId, Date, GodownId, GroupId, LedgerId, Outcome,
    StockGroupId, StockItemId, UnitId, VoucherId,
};
use ledgerly_engine::numbering::NumberIndex;
use ledgerly_engine::{EngineError, currency, locks, masters_accounts, masters_stock, vouchers};
use ledgerly_model::{
    BankMatch, Batch, Books, CostCategory, CostCentre, Godown, Group, Ledger, LedgerLine,
    MasterSnapshot, StockGroup, StockItem, Unit, Voucher, VoucherStatus, VoucherType,
};
use ledgerly_store::{CommitReceipt, Event};

use crate::bank_overlap::VoucherTitle;
use crate::voucher_gst;

/// A change requested through the facade. Each variant is one engine command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Create an account group (reserved groups are seeded at creation and cannot be created).
    CreateGroup(Group),
    /// Alter an account group.
    AlterGroup(Group),
    /// Delete an account group.
    DeleteGroup(GroupId),
    /// Create a ledger.
    CreateLedger(Ledger),
    /// Alter a ledger.
    AlterLedger(Ledger),
    /// Delete a ledger.
    DeleteLedger(LedgerId),
    /// Create a unit of measure.
    CreateUnit(Unit),
    /// Alter a unit of measure.
    AlterUnit(Unit),
    /// Delete a unit of measure.
    DeleteUnit(UnitId),
    /// Create a stock group.
    CreateStockGroup(StockGroup),
    /// Alter a stock group.
    AlterStockGroup(StockGroup),
    /// Delete a stock group.
    DeleteStockGroup(StockGroupId),
    /// Create a stock item.
    CreateStockItem(StockItem),
    /// Alter a stock item.
    AlterStockItem(StockItem),
    /// Delete a stock item.
    DeleteStockItem(StockItemId),
    /// Save one price list (round s25): for each item, its slabs at `level` from
    /// `applicable_from`, replacing the list of that level and date it has (no slabs removes it).
    /// The whole list is one change: a refusal of any item saves none of them.
    SetPriceList {
        /// The price level.
        level: String,
        /// The Applicable From date.
        applicable_from: Date,
        /// Each item and its slabs, once each.
        lists: Vec<(StockItemId, Vec<ledgerly_model::PriceSlab>)>,
    },
    /// Create a godown.
    CreateGodown(Godown),
    /// Alter a godown.
    AlterGodown(Godown),
    /// Delete a godown.
    DeleteGodown(GodownId),
    /// Create a batch.
    CreateBatch(Batch),
    /// Alter a batch.
    AlterBatch(Batch),
    /// Delete a batch.
    DeleteBatch(BatchId),
    /// Create a cost category.
    CreateCostCategory(CostCategory),
    /// Alter a cost category.
    AlterCostCategory(CostCategory),
    /// Delete a cost category.
    DeleteCostCategory(CostCategoryId),
    /// Create a cost centre.
    CreateCostCentre(CostCentre),
    /// Alter a cost centre.
    AlterCostCentre(CostCentre),
    /// Delete a cost centre.
    DeleteCostCentre(CostCentreId),
    /// A currency master, its rates of exchange or the currency a ledger is kept in (round s26).
    Currency(CurrencyCommand),
    /// Save the credit limits and overdue checks of party ledgers, all or none (round s110). Terms
    /// with no limit and no check remove what the ledger had.
    SetCreditTerms(Vec<ledgerly_model::CreditTerms>),
    /// Post a new voucher. The number is allocated by the engine when the type numbers vouchers.
    PostVoucher(Voucher),
    /// Alter a voucher type (name, abbreviation, numbering); a voucher type is never deleted.
    AlterVoucherType(VoucherType),
    /// Create a voucher type (round s32: from a masters file's import). Id 0 is numbered.
    CreateVoucherType(VoucherType),
    /// Alter a stored voucher, matched by its id.
    AlterVoucher(Voucher),
    /// Cancel a voucher: it keeps its number and loses its amounts.
    CancelVoucher(VoucherId),
    /// Delete a voucher. When its type renumbers and a voucher that would change number is held
    /// (an e-invoice record, a filed return, a reference that names it), it is refused through
    /// [`crate::Api`] and the user is offered [`Command::DeleteVoucherKeepingNumbers`].
    DeleteVoucher(VoucherId),
    /// Delete a voucher and leave every other number as it is (round s104): the deleted number
    /// stays unused, as for a type set to Retain Original Voucher No.
    DeleteVoucherKeepingNumbers(VoucherId),
    /// Insert a new voucher before a stored one (round s102): the new voucher takes the number
    /// of the one it stands before and the later ones of its type, series and numbering period
    /// move up by one when the type renumbers; otherwise it takes the next free number. One
    /// change: all of it is saved or none. It is checked against the audit log, so it runs
    /// through [`crate::Api`] only.
    InsertVoucher {
        /// The new voucher, with no number. Its type, series and date are those of `before`.
        voucher: Voucher,
        /// The stored voucher the new one goes before.
        before: VoucherId,
    },
    /// Lock the books up to and including this date (an audited event; the lock date may move).
    LockPeriod(Date),
    /// Confirm a bank match: the user accepts a suggested match, and its bank date is set on the
    /// bank lines of the vouchers (spec 6.5: only a user-confirmed match sets the bank date). The
    /// period lock applies to the vouchers, as for any voucher change.
    ConfirmBankMatch(BankMatch),
}

/// A change to the currency masters (round s26): a currency, its rates of exchange, or the
/// currency a ledger is kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurrencyCommand {
    /// Create a currency; an id of 0 takes the next free id.
    Create(ledgerly_model::Currency),
    /// Alter a currency, its rates of exchange included.
    Alter(ledgerly_model::Currency),
    /// Delete a currency no voucher or master uses.
    Delete(ledgerly_core::CurrencyId),
    /// Save the rates of exchange of several currencies for one date (the Rate of Exchange
    /// screen of all currencies).
    SetRates {
        /// The date the rates apply from.
        date: Date,
        /// Each currency's rates for that date.
        rates: Vec<ledgerly_engine::currency::DatedRates>,
    },
    /// Alter a ledger and set the foreign currency it is kept in (`None`: the company's own),
    /// with its opening balance in that currency, in one change.
    SetLedgerCurrency {
        /// The ledger as altered (boxed: a ledger is far larger than the other variants).
        ledger: Box<Ledger>,
        /// The currency it is kept in, or `None`.
        currency: Option<ledgerly_model::LedgerCurrency>,
    },
    /// Save the bills a bill-wise ledger's opening balance is made of, each in the company's
    /// currency or in a foreign one at its own rate, and set the opening balance to their total
    /// (the currency FAQ: opening bill-wise details "in foreign currency", broken up "into
    /// multiple bills"). No bills removes the break-up.
    SetOpeningBills {
        /// The ledger.
        ledger: LedgerId,
        /// The bills, in the order entered.
        bills: Vec<ledgerly_model::OpeningBill>,
    },
    /// Save the voucher classes of a Journal voucher type, replacing those it had; a class may be
    /// a "Class for Forex Gain/Loss Adjustments" with its forex ledger (the help's "Account for
    /// Forex Gain or Loss"). No classes removes them.
    SetVoucherClasses {
        /// The Journal voucher type.
        voucher_type: ledgerly_core::VoucherTypeId,
        /// The classes, in the order entered.
        classes: Vec<ledgerly_model::VoucherClass>,
    },
}

/// [`run`] for a change made by the XML file import (round s78): a voucher is posted or overwritten
/// as the file has it. Where its tax agrees with the engine's the GST block is stored; where it
/// differs the voucher keeps its typed lines with no block and the second value says how it
/// differs. Only the file import calls this: ordinary entry, the spreadsheet import and the
/// assistant keep [`run`], which refuses.
///
/// # Errors
/// [`EngineError`] as for [`run`].
pub(crate) fn run_imported(
    cmd: Command,
    books: &Books,
    lock: Option<Date>,
    numbers: Option<&NumberIndex>,
) -> Result<(Outcome<Vec<Event>>, Option<String>), EngineError> {
    if let Command::PostVoucher(v) = cmd {
        check_post(&v, books)?;
        let (v, warning) = voucher_gst::with_gst_imported(v, books)?;
        return Ok((post_voucher(v, books, lock, numbers)?, warning));
    }
    if let Command::AlterVoucher(v) = cmd {
        check_alter(&v, books)?;
        let (v, warning) = voucher_gst::with_gst_imported(v, books)?;
        return Ok((alter_voucher(v, books, lock, numbers)?, warning));
    }
    Ok((run(cmd, books, lock, numbers)?, None))
}

/// Runs `cmd` against `books` with the period lock `lock` and returns the events to commit.
///
/// Nothing is written here. Every variant is listed, so a new engine command fails to compile
/// until it is wired.
///
/// # Errors
/// [`EngineError`] when the engine refuses the command.
///
/// `numbers`, when given, must be built from and kept current with `books`: voucher numbers are
/// then read from it rather than from every voucher, with the same outcome.
#[allow(
    clippy::too_many_lines,
    reason = "one match arm per command, read top to bottom"
)]
pub(crate) fn run(
    cmd: Command,
    books: &Books,
    lock: Option<Date>,
    numbers: Option<&NumberIndex>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    match cmd {
        Command::CreateGroup(g) => masters_accounts::create_group(g, books),
        Command::AlterGroup(g) => masters_accounts::alter_group(g, books),
        Command::DeleteGroup(id) => masters_accounts::delete_group(id, books),
        Command::CreateLedger(l) => masters_accounts::create_ledger(l, books),
        Command::AlterLedger(l) => alter_ledger(l, books),
        Command::DeleteLedger(id) => delete_ledger(id, books),
        Command::CreateUnit(u) => masters_stock::create_unit(u, books),
        Command::AlterUnit(u) => masters_stock::alter_unit(u, books),
        Command::DeleteUnit(id) => masters_stock::delete_unit(id, books),
        Command::CreateStockGroup(g) => masters_stock::create_stock_group(g, books),
        Command::AlterStockGroup(g) => masters_stock::alter_stock_group(g, books),
        Command::DeleteStockGroup(id) => masters_stock::delete_stock_group(id, books),
        Command::CreateStockItem(it) => {
            check_prices(&it)?;
            check_boms(&it, books)?;
            masters_stock::create_stock_item(it, books)
        }
        Command::AlterStockItem(it) => {
            check_prices(&it)?;
            check_boms(&it, books)?;
            check_journals_after_alter(&it, books)?;
            let mut masters = books.masters.clone();
            masters.stock_items.insert(it.id, it.clone());
            check_counts(&masters, &books.vouchers)?;
            masters_stock::alter_stock_item(it, books)
        }
        Command::DeleteStockItem(id) => {
            check_not_in_bom(
                &ledgerly_stock::manufacture::boms_naming_item(&books.masters, id),
                "stock item",
            )?;
            masters_stock::delete_stock_item(id, books)
        }
        Command::SetPriceList {
            level,
            applicable_from,
            lists,
        } => set_price_list(&level, applicable_from, lists, books),
        Command::CreateGodown(g) => masters_stock::create_godown(g, books),
        Command::AlterGodown(g) => masters_stock::alter_godown(g, books),
        Command::DeleteGodown(id) => {
            check_not_in_bom(
                &ledgerly_stock::manufacture::boms_naming_godown(&books.masters, id),
                "godown",
            )?;
            masters_stock::delete_godown(id, books)
        }
        Command::CreateBatch(b) => masters_stock::create_batch(b, books),
        Command::AlterBatch(b) => masters_stock::alter_batch(b, books),
        Command::DeleteBatch(id) => masters_stock::delete_batch(id, books),
        Command::CreateCostCategory(c) => masters_stock::create_cost_category(c, books),
        Command::AlterCostCategory(c) => masters_stock::alter_cost_category(c, books),
        Command::DeleteCostCategory(id) => masters_stock::delete_cost_category(id, books),
        Command::CreateCostCentre(c) => masters_stock::create_cost_centre(c, books),
        Command::AlterCostCentre(c) => masters_stock::alter_cost_centre(c, books),
        Command::DeleteCostCentre(id) => masters_stock::delete_cost_centre(id, books),
        Command::Currency(c) => run_currency(c, books),
        Command::SetCreditTerms(terms) => {
            ledgerly_engine::credit_limit::set_credit_terms(&terms, books)
        }
        Command::PostVoucher(v) => {
            check_post(&v, books)?;
            post_voucher(voucher_gst::with_gst(v, books)?, books, lock, numbers)
        }
        Command::AlterVoucherType(vt) => {
            ledgerly_engine::masters_voucher_type::alter_voucher_type(vt, books)
        }
        Command::CreateVoucherType(vt) => {
            ledgerly_engine::masters_voucher_type::create_voucher_type(vt, books)
        }
        Command::AlterVoucher(v) => {
            check_alter(&v, books)?;
            // A voucher that has no stored GST block (imported) and is altered in nothing the GST
            // depends on is kept as it is, so its narration can be changed (round s78).
            let v = if voucher_gst::unchanged_without_block(&v, books) {
                v
            } else {
                voucher_gst::with_gst(v, books)?
            };
            alter_voucher(v, books, lock, numbers)
        }
        Command::CancelVoucher(id) => {
            check_cancel(id, books)?;
            vouchers::cancel_voucher_with_lock(id, books, lock)
        }
        Command::DeleteVoucher(id) => {
            check_delete(id, books)?;
            vouchers::delete_voucher_with_lock(id, books, lock)
        }
        Command::DeleteVoucherKeepingNumbers(id) => {
            check_delete(id, books)?;
            vouchers::delete_voucher_keeping_numbers(id, books, lock)
        }
        Command::InsertVoucher { .. } => Err(EngineError::Invalid {
            field: "command".to_owned(),
            reason: "an insertion is checked against the audit log, which only the facade reads"
                .to_owned(),
        }),
        Command::LockPeriod(until) => locks::lock_period(until, books),
        Command::ConfirmBankMatch(matched) => confirm_bank_match(matched, books, lock),
    }
}

/// Inserts `v` before the stored voucher `before` (round s102), `hold` saying why a voucher that
/// would be renumbered cannot be. The stock and tax checks of a posting apply to `v`.
///
/// # Errors
/// [`EngineError`] as for posting; the engine's refusal of the insertion is `Unsupported`.
pub(crate) fn run_insert(
    v: Voucher,
    before: VoucherId,
    books: &Books,
    lock: Option<Date>,
    numbers: &NumberIndex,
    hold: &dyn Fn(&Voucher) -> Option<String>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    check_post(&v, books)?;
    let v = voucher_gst::with_gst(v, books)?;
    vouchers::insert_voucher_indexed(v, before, books, lock, hold, numbers)
}

/// Deletes the stored voucher `id`, `hold` saying why a voucher that would be renumbered cannot be
/// (round s104).
///
/// # Errors
/// [`EngineError`] as for [`ledgerly_engine::vouchers::delete_voucher_with_lock`]; a held voucher
/// is `Unsupported`, naming it.
pub(crate) fn run_delete(
    id: VoucherId,
    books: &Books,
    lock: Option<Date>,
    hold: &dyn Fn(&Voucher) -> Option<String>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    check_delete(id, books)?;
    vouchers::delete_voucher_held(id, books, lock, hold)
}

/// Posts `v`, its number read from `numbers` when given.
fn post_voucher(
    v: Voucher,
    books: &Books,
    lock: Option<Date>,
    numbers: Option<&NumberIndex>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    match numbers {
        Some(numbers) => vouchers::post_voucher_indexed(v, books, lock, numbers),
        None => vouchers::post_voucher_with_lock(v, books, lock),
    }
}

/// Alters `v`, its number checked against `numbers` when given.
fn alter_voucher(
    v: Voucher,
    books: &Books,
    lock: Option<Date>,
    numbers: Option<&NumberIndex>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    match numbers {
        Some(numbers) => vouchers::alter_voucher_indexed(v, books, lock, numbers),
        None => vouchers::alter_voucher_with_lock(v, books, lock),
    }
}

/// Runs a currency command (round s26).
fn run_currency(cmd: CurrencyCommand, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError> {
    match cmd {
        CurrencyCommand::Create(c) => currency::create_currency(c, books),
        CurrencyCommand::Alter(c) => currency::alter_currency(c, books),
        CurrencyCommand::Delete(id) => currency::delete_currency(id, books),
        CurrencyCommand::SetRates { date, rates } => {
            currency::set_rates_of_exchange(date, &rates, books)
        }
        CurrencyCommand::SetLedgerCurrency { ledger, currency } => {
            currency::set_ledger_currency(*ledger, currency, books)
        }
        CurrencyCommand::SetOpeningBills { ledger, bills } => {
            ledgerly_engine::opening_bills::set_opening_bills(ledger, bills, books)
        }
        CurrencyCommand::SetVoucherClasses {
            voucher_type,
            classes,
        } => ledgerly_engine::voucher_class::set_voucher_classes(voucher_type, classes, books),
    }
}

/// Alters a ledger after checking it against the currency it is kept in (round s26).
fn alter_ledger(l: Ledger, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError> {
    let entry = books.masters.ledger_currencies.get(&l.id);
    ledgerly_engine::opening_bills::check_ledger_opening(&l, books)?;
    match currency::check_ledger_currency(&l, entry, books)? {
        Outcome::Value(()) => masters_accounts::alter_ledger(l, books),
        Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
    }
}

/// Deletes a ledger and the record of the currency it is kept in (round s26).
fn delete_ledger(id: LedgerId, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError> {
    let mut out = masters_accounts::delete_ledger(id, books)?;
    if let (Outcome::Value(events), Some(entry)) =
        (&mut out, books.masters.ledger_currencies.get(&id))
    {
        events.push(Event::MasterDeleted(MasterSnapshot::LedgerCurrency(*entry)));
    }
    if let (Outcome::Value(events), Some(entry)) = (&mut out, books.masters.opening_bills.get(&id))
    {
        events.push(Event::MasterDeleted(MasterSnapshot::OpeningBills(
            entry.clone(),
        )));
    }
    if let (Outcome::Value(events), Some(entry)) = (&mut out, books.masters.credit_terms.get(&id)) {
        events.push(Event::MasterDeleted(MasterSnapshot::CreditTerms(*entry)));
    }
    Ok(out)
}

/// The stock checks before a voucher is posted (round s25).
fn check_post(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    check_manufacture(v, books)?;
    check_stock_journal(v, books)?;
    check_billed(v, books)?;
    check_tracking(v, books)?;
    check_orders(v, books)?;
    check_counts_with(books, &lines_items(Some(v)), |vouchers| {
        let mut new = v.clone();
        if new.id.0 == 0 || vouchers.contains_key(&new.id) {
            // An id the engine assigns on posting: the next one, so that a count comes after what
            // was entered before it on its date.
            let free = vouchers
                .keys()
                .map(|k| k.0)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            new.id = ledgerly_core::VoucherId(free);
        }
        vouchers.insert(new.id, new);
    })?;
    Ok(())
}

/// The stock checks before a voucher is altered (round s25).
fn check_alter(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    check_manufacture(v, books)?;
    check_stock_journal(v, books)?;
    check_billed(v, books)?;
    check_tracking(v, books)?;
    check_orders(v, books)?;
    check_orders_with(books, |vouchers| {
        vouchers.insert(v.id, v.clone());
    })?;
    check_debit_notes_with(books, |vouchers| {
        vouchers.insert(v.id, v.clone());
    })?;
    let mut items = lines_items(Some(v));
    items.append(&mut lines_items(books.vouchers.get(&v.id)));
    check_counts_with(books, &items, |vouchers| {
        vouchers.insert(v.id, v.clone());
    })?;
    Ok(())
}

/// The stock items on the lines of `v`, if there is such a voucher.
fn lines_items(v: Option<&Voucher>) -> BTreeSet<ledgerly_core::StockItemId> {
    v.into_iter()
        .flat_map(|v| v.inventory_lines.iter().map(|l| l.item))
        .collect()
}

/// The stock checks before a voucher is cancelled (round s25).
fn check_cancel(id: ledgerly_core::VoucherId, books: &Books) -> Result<(), EngineError> {
    // A cancelled voucher keeps no stock lines (load.rs, "amounts removed").
    check_orders_with(books, |vouchers| {
        if let Some(v) = vouchers.get_mut(&id) {
            v.status = ledgerly_model::VoucherStatus::Cancelled;
        }
    })?;
    check_debit_notes_with(books, |vouchers| {
        if let Some(v) = vouchers.get_mut(&id) {
            v.status = ledgerly_model::VoucherStatus::Cancelled;
        }
    })?;
    check_counts_with(books, &lines_items(books.vouchers.get(&id)), |vouchers| {
        if let Some(v) = vouchers.get_mut(&id) {
            v.inventory_lines.clear();
        }
    })?;
    Ok(())
}

/// The stock checks before a voucher is deleted (round s25).
fn check_delete(id: ledgerly_core::VoucherId, books: &Books) -> Result<(), EngineError> {
    check_orders_with(books, |vouchers| {
        vouchers.remove(&id);
    })?;
    check_debit_notes_with(books, |vouchers| {
        vouchers.remove(&id);
    })?;
    check_counts_with(books, &lines_items(books.vouchers.get(&id)), |vouchers| {
        vouchers.remove(&id);
    })?;
    Ok(())
}

/// The model's check of billed quantities (round s111, `ledgerly_model::billed`), before the checks
/// of tracking numbers and orders, so that a line both concern is refused for its billed quantity.
fn check_billed(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    match books.masters.voucher_types.get(&v.type_id) {
        Some(kind) => Ok(ledgerly_model::billed::check(v, kind.base)?),
        // The engine refuses a voucher type that does not exist.
        None => Ok(()),
    }
}

/// Refuses a stock journal whose stock could not be valued (round s25,
/// `ledgerly_stock::journal::check_entry`). Model validation runs first, so a line without a
/// side is reported as such rather than as a valuation refusal.
fn check_stock_journal(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    let journal = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| t.base == ledgerly_model::BaseVoucherKind::StockJournal);
    if !journal {
        return Ok(());
    }
    ledgerly_model::validate::validate_voucher(v, &books.masters, &books.company)?;
    ledgerly_stock::journal::check_entry(v, &books.masters)
        .map_err(|e| crate::manufacture::stock_invalid("stock lines", e))?;
    crate::own_transfers::refuse_supply(v, books)
}

/// Refuses a voucher change that leaves a physical stock count the stock engine cannot apply
/// (round s25, `ledgerly_store::stock_load`): an excess over the book quantity whose value no
/// page gives, a movement entered after the count on its date, or a negative count. `change` edits a copy of the books' vouchers.
///
/// `items` are the items on the lines the change adds, alters or removes: when no count has one of
/// them every count stays as it was, and the counts are not worked out again (over a large
/// company's vouchers that costs more than the rest of a save).
fn check_counts_with(
    books: &Books,
    items: &BTreeSet<ledgerly_core::StockItemId>,
    change: impl FnOnce(&mut ledgerly_model::shared_rows::SharedMap<ledgerly_core::VoucherId, Voucher>),
) -> Result<(), EngineError> {
    if items.is_empty() {
        return Ok(());
    }
    let mut vouchers = books.vouchers.clone();
    change(&mut vouchers);
    if !ledgerly_store::follow::counts_any_of(&books.masters, &vouchers, items) {
        return Ok(());
    }
    check_counts(&books.masters, &vouchers)
}

/// One price list for many items (round s25), as one change: every item is checked and altered
/// against the same books, and the events of all of them are committed together, so a refusal of
/// any item saves none.
fn set_price_list(
    level: &str,
    from: Date,
    lists: Vec<(StockItemId, Vec<ledgerly_model::PriceSlab>)>,
    books: &Books,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    let mut seen = std::collections::BTreeSet::new();
    let mut masters = books.masters.clone();
    let mut events = Vec::new();
    for (id, slabs) in lists {
        let Some(item) = books.masters.stock_items.get(&id) else {
            return Err(EngineError::NotFound {
                what: format!("stock item {}", id.0),
            });
        };
        if !seen.insert(id) {
            return Err(EngineError::Invalid {
                field: "prices".to_owned(),
                reason: format!("{} is given twice in the price list", item.name),
            });
        }
        let mut item = item.clone();
        ledgerly_stock::prices::replace_list(&mut item, level, from, slabs);
        ledgerly_stock::prices::check_item(&item).map_err(|e| EngineError::Invalid {
            field: "prices".to_owned(),
            reason: format!("{}: {e}", item.name),
        })?;
        check_journals_after_alter(&item, books)?;
        masters.stock_items.insert(item.id, item.clone());
        match masters_stock::alter_stock_item(item, books)? {
            Outcome::Value(mut ev) => events.append(&mut ev),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    }
    check_counts(&masters, &books.vouchers)?;
    Ok(Outcome::Value(events))
}

/// A manufacturing journal's amounts against its % of Cost Allocation (round s25,
/// `ledgerly_stock::manufacture::check_voucher`). It runs before the stock journal checks so an
/// allocation on a consumed line is reported as such. Only a stock journal's line made takes an
/// allocation.
fn check_manufacture(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    if !ledgerly_stock::manufacture::is_manufacturing(v) {
        return Ok(());
    }
    let journal = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| t.base == ledgerly_model::BaseVoucherKind::StockJournal);
    if !journal {
        return Err(EngineError::Invalid {
            field: "% of Cost Allocation".to_owned(),
            reason: "only a stock journal used for manufacturing takes a % of Cost Allocation"
                .to_owned(),
        });
    }
    ledgerly_stock::manufacture::check_voucher(v, &books.masters)
        .map_err(|e| crate::manufacture::stock_invalid("% of Cost Allocation", e))
}

/// The item's bills of materials (round s25), checked against the masters before it is saved.
fn check_boms(it: &ledgerly_model::StockItem, books: &Books) -> Result<(), EngineError> {
    ledgerly_stock::manufacture::check_boms(it, &books.masters)
        .map_err(|e| crate::manufacture::stock_invalid("bill of materials", e))
}

/// Refuses deleting a stock item or godown that a bill of materials names (round s25): the BOM
/// would name what is gone.
fn check_not_in_bom(items: &[String], what: &str) -> Result<(), EngineError> {
    if items.is_empty() {
        return Ok(());
    }
    Err(EngineError::Invalid {
        field: "bill of materials".to_owned(),
        reason: format!(
            "the {what} is named in the bill of materials of {}; remove it there first",
            items.join(", ")
        ),
    })
}

/// The item's price lists (round s25), checked by the stock engine before the item is saved.
fn check_prices(it: &ledgerly_model::StockItem) -> Result<(), EngineError> {
    ledgerly_stock::prices::check_item(it).map_err(|e| EngineError::Invalid {
        field: "prices".to_owned(),
        reason: e.to_string(),
    })
}

/// As [`check_counts_with`] for a set of vouchers and masters as they would be. Only a refusal
/// that names a physical stock voucher is reported here; any other projection problem is the
/// business of the checks that own it.
fn check_counts(
    masters: &ledgerly_model::Masters,
    vouchers: &ledgerly_model::shared_rows::SharedMap<ledgerly_core::VoucherId, Voucher>,
) -> Result<(), EngineError> {
    let is_count = |v: &Voucher| {
        !v.inventory_lines.is_empty()
            && masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.base == ledgerly_model::BaseVoucherKind::PhysicalStock)
    };
    if !vouchers.values().any(is_count) {
        return Ok(());
    }
    // The help (te9rel64 rectify_closing_bal_mismatch, read 2026-11-29): "The quantity in a
    // physical stock voucher cannot be a negative value." Checked here, before the store sees it.
    for v in vouchers.values().filter(|v| is_count(v)) {
        let negative = v.inventory_lines.iter().any(|l| {
            l.qty.0.is_sign_negative() || l.godowns.iter().any(|g| g.qty.0.is_sign_negative())
        });
        if negative {
            return Err(EngineError::Invalid {
                field: "stock lines".to_owned(),
                reason: format!(
                    "{}: a physical count cannot be negative",
                    count_name(v.number.as_deref())
                ),
            });
        }
    }
    match ledgerly_store::stock_load::moves_from_vouchers(masters, vouchers) {
        Err(ledgerly_store::StoreError::Unsupported { voucher, reason })
            if vouchers.get(&voucher).is_some_and(is_count) =>
        {
            let name = count_name(vouchers.get(&voucher).and_then(|v| v.number.as_deref()));
            Err(EngineError::Invalid {
                field: "stock lines".to_owned(),
                reason: format!("{name}: {reason}"),
            })
        }
        Ok(_) | Err(_) => Ok(()),
    }
}

/// How a refusal names a physical stock voucher: by its number, or, before it has one (a new
/// voucher the API has not numbered yet), as "the physical stock voucher".
fn count_name(number: Option<&str>) -> String {
    number.map_or_else(
        || "the physical stock voucher".to_owned(),
        |n| format!("physical stock {n}"),
    )
}

/// Refuses order numbers that do not fit the books (round s25,
/// `ledgerly_stock::orders::check_voucher`).
fn check_orders(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    ledgerly_stock::orders::check_voucher(v, books)
        .map_err(|e| crate::manufacture::stock_invalid("stock lines", e))
}

/// Refuses a change that would leave a note or invoice against an order that no longer has its
/// number, party or item (an order altered, cancelled or deleted). `change` edits a copy of the
/// books' vouchers.
fn check_orders_with(
    books: &Books,
    change: impl FnOnce(&mut ledgerly_model::shared_rows::SharedMap<ledgerly_core::VoucherId, Voucher>),
) -> Result<(), EngineError> {
    let referenced = books
        .vouchers
        .values()
        .any(|v| v.inventory_lines.iter().any(|l| l.refs.order.is_some()));
    if !referenced {
        return Ok(());
    }
    let mut copy = books.clone();
    change(&mut copy.vouchers);
    ledgerly_stock::orders::check_books(&copy)
        .map_err(|e| crate::manufacture::stock_invalid("stock lines", e))
}

/// Refuses a change that would leave a debit note under a tracking number without the rejection out,
/// the bill or the receipt note it rests on (round s111,
/// `ledgerly_stock::tracking::check_debit_notes`). `change` edits a copy of the books' vouchers.
fn check_debit_notes_with(
    books: &Books,
    change: impl FnOnce(&mut ledgerly_model::shared_rows::SharedMap<ledgerly_core::VoucherId, Voucher>),
) -> Result<(), EngineError> {
    let tracked = |v: &Voucher| {
        v.inventory_lines.iter().any(|l| l.refs.tracking.is_some())
            && books
                .masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.base == ledgerly_model::BaseVoucherKind::DebitNote)
    };
    if !books.vouchers.values().any(tracked) {
        return Ok(());
    }
    let mut copy = books.clone();
    change(&mut copy.vouchers);
    ledgerly_stock::tracking::check_debit_notes(books, &copy)
        .map_err(|e| crate::manufacture::stock_invalid("stock lines", e))
}

/// Refuses tracking numbers that do not fit the books (round s25,
/// `ledgerly_stock::tracking::check_voucher`).
fn check_tracking(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    ledgerly_stock::tracking::check_voucher(v, books)
        .map_err(|e| crate::manufacture::stock_invalid("stock lines", e))
}

/// Refuses an item alteration that would leave a posted stock journal in a shape the stock
/// engine cannot value (production of an item valued at last purchase cost), naming the journal.
fn check_journals_after_alter(it: &StockItem, books: &Books) -> Result<(), EngineError> {
    let mut masters = books.masters.clone();
    masters.stock_items.insert(it.id, it.clone());
    for v in books.vouchers.values() {
        let journal = masters
            .voucher_types
            .get(&v.type_id)
            .is_some_and(|t| t.base == ledgerly_model::BaseVoucherKind::StockJournal);
        if !journal || !v.inventory_lines.iter().any(|l| l.item == it.id) {
            continue;
        }
        if let Err(e) = ledgerly_stock::journal::check_entry(v, &masters) {
            let number = v
                .number
                .as_deref()
                .map_or_else(|| format!("id {}", v.id.0), str::to_owned);
            return Err(EngineError::Invalid {
                field: "stock item".to_owned(),
                reason: format!(
                    "stock journal {number} on {} would no longer hold: {e}",
                    v.date
                ),
            });
        }
    }
    Ok(())
}

/// Checks a confirmed bank match against the books and the period lock, and returns the
/// `MatchConfirmed` event that the store applies (it sets the bank date on the bank lines).
///
/// Every voucher must exist, be `Regular` or `PostDated`, lie outside the lock, and have at least one
/// line on the match's bank ledger, none with a bank date yet. The line needs no bank details of its
/// own: an imported voucher has none, and the matcher offers it all the same. Nothing is changed
/// here.
fn confirm_bank_match(
    matched: BankMatch,
    books: &Books,
    lock: Option<Date>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    if matched.vouchers.is_empty() {
        return Err(EngineError::Invalid {
            field: "bank match".to_owned(),
            reason: "the match names no voucher".to_owned(),
        });
    }
    let on_bank = |l: &&LedgerLine| match matched.ledger {
        Some(bank) => l.ledger == bank,
        None => l.rare.bank.is_some(),
    };
    for id in &matched.vouchers {
        let voucher = books
            .vouchers
            .get(id)
            .ok_or_else(|| EngineError::NotFound {
                what: "a voucher of the bank match".to_owned(),
            })?;
        let refused = |reason: &str| EngineError::Invalid {
            field: VoucherTitle::of(books, voucher).to_string(),
            reason: reason.to_owned(),
        };
        match voucher.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => {}
            VoucherStatus::Optional | VoucherStatus::Cancelled => {
                return Err(refused(
                    "only a regular or post-dated voucher can be matched to the bank",
                ));
            }
        }
        locks::check_unlocked(voucher.date, lock)?;
        let mut lines = voucher.ledger_lines.iter().filter(on_bank).peekable();
        if lines.peek().is_none() {
            return Err(refused("the voucher has no line on this bank to match"));
        }
        if lines.any(|l| l.rare.bank.as_ref().is_some_and(|b| b.bank_date.is_some())) {
            return Err(refused(
                "the bank has already cleared this voucher; a match cannot be changed here",
            ));
        }
    }
    Ok(Outcome::Value(vec![Event::MatchConfirmed(matched)]))
}

/// The id the API assigned to a master that a `Create*` command made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreatedId {
    /// A new account group.
    Group(GroupId),
    /// A new ledger.
    Ledger(LedgerId),
    /// A new unit of measure.
    Unit(UnitId),
    /// A new stock group.
    StockGroup(StockGroupId),
    /// A new stock item.
    StockItem(StockItemId),
    /// A new godown.
    Godown(GodownId),
    /// A new batch.
    Batch(BatchId),
    /// A new cost category.
    CostCategory(CostCategoryId),
    /// A new cost centre.
    CostCentre(CostCentreId),
    /// A new currency (round s26).
    Currency(ledgerly_core::CurrencyId),
}

/// The next free master or voucher id (`None` when none is in use): one more than the largest id in use,
/// and at least 1, because id 0 means "unassigned".
fn next_id(largest: Option<u64>) -> Result<u64, EngineError> {
    match largest {
        None => Ok(1),
        Some(last) => last.checked_add(1).ok_or_else(|| EngineError::Invalid {
            field: "id".to_owned(),
            reason: "the company file has no free id left".to_owned(),
        }),
    }
}

/// Gives a `Create*` command or a `PostVoucher` whose id is 0 (unassigned) the next free id of its
/// kind, taken from `books`, and always above `taken`: the highest id of that kind that a deleted
/// one had and that something outside the books still names ([`crate::taken_ids`]). A non-zero id is kept as given (imports and tests name their ids). Other commands pass
/// through unchanged.
///
/// # Errors
/// [`EngineError::Invalid`] when the largest id in use leaves no next id.
#[expect(
    clippy::too_many_lines,
    reason = "one arm per Create command, and every other command is listed so a new one fails to compile"
)]
pub(crate) fn assign_ids(
    cmd: Command,
    books: &Books,
    taken: Option<u64>,
) -> Result<Command, EngineError> {
    let m = &books.masters;
    Ok(match cmd {
        Command::CreateGroup(mut g) => {
            if g.id.0 == 0 {
                g.id = GroupId(next_id(m.groups.keys().next_back().map(|k| k.0))?);
            }
            Command::CreateGroup(g)
        }
        Command::CreateLedger(mut l) => {
            if l.id.0 == 0 {
                l.id = LedgerId(next_id(
                    m.ledgers.keys().next_back().map(|k| k.0).max(taken),
                )?);
            }
            Command::CreateLedger(l)
        }
        Command::CreateUnit(mut u) => {
            if u.id.0 == 0 {
                u.id = UnitId(next_id(m.units.keys().next_back().map(|k| k.0))?);
            }
            Command::CreateUnit(u)
        }
        Command::CreateStockGroup(mut g) => {
            if g.id.0 == 0 {
                g.id = StockGroupId(next_id(m.stock_groups.keys().next_back().map(|k| k.0))?);
            }
            Command::CreateStockGroup(g)
        }
        Command::CreateStockItem(mut i) => {
            if i.id.0 == 0 {
                i.id = StockItemId(next_id(m.stock_items.keys().next_back().map(|k| k.0))?);
            }
            Command::CreateStockItem(i)
        }
        Command::CreateGodown(mut g) => {
            if g.id.0 == 0 {
                g.id = GodownId(next_id(m.godowns.keys().next_back().map(|k| k.0))?);
            }
            Command::CreateGodown(g)
        }
        Command::CreateBatch(mut b) => {
            if b.id.0 == 0 {
                b.id = BatchId(next_id(m.batches.keys().next_back().map(|k| k.0))?);
            }
            Command::CreateBatch(b)
        }
        Command::CreateCostCategory(mut c) => {
            if c.id.0 == 0 {
                c.id = CostCategoryId(next_id(m.cost_categories.keys().next_back().map(|k| k.0))?);
            }
            Command::CreateCostCategory(c)
        }
        Command::CreateVoucherType(mut vt) => {
            if vt.id.0 == 0 {
                vt.id = ledgerly_core::VoucherTypeId(next_id(
                    m.voucher_types.keys().next_back().map(|k| k.0),
                )?);
            }
            Command::CreateVoucherType(vt)
        }
        Command::CreateCostCentre(mut c) => {
            if c.id.0 == 0 {
                c.id = CostCentreId(next_id(m.cost_centres.keys().next_back().map(|k| k.0))?);
            }
            Command::CreateCostCentre(c)
        }
        Command::Currency(CurrencyCommand::Create(mut c)) => {
            if c.id.0 == 0 {
                c.id = ledgerly_core::CurrencyId(next_id(
                    m.currencies.keys().next_back().map(|k| k.0),
                )?);
            }
            Command::Currency(CurrencyCommand::Create(c))
        }
        Command::PostVoucher(mut v) => {
            if v.id.0 == 0 {
                v.id = VoucherId(next_id(
                    books.vouchers.keys().next_back().map(|k| k.0).max(taken),
                )?);
            }
            Command::PostVoucher(v)
        }
        Command::InsertVoucher {
            mut voucher,
            before,
        } => {
            if voucher.id.0 == 0 {
                voucher.id = VoucherId(next_id(
                    books.vouchers.keys().next_back().map(|k| k.0).max(taken),
                )?);
            }
            Command::InsertVoucher { voucher, before }
        }
        other @ (Command::AlterGroup(_)
        | Command::DeleteGroup(_)
        | Command::AlterLedger(_)
        | Command::DeleteLedger(_)
        | Command::AlterUnit(_)
        | Command::DeleteUnit(_)
        | Command::AlterStockGroup(_)
        | Command::DeleteStockGroup(_)
        | Command::AlterStockItem(_)
        | Command::DeleteStockItem(_)
        | Command::SetPriceList { .. }
        | Command::AlterGodown(_)
        | Command::DeleteGodown(_)
        | Command::AlterBatch(_)
        | Command::DeleteBatch(_)
        | Command::AlterCostCategory(_)
        | Command::DeleteCostCategory(_)
        | Command::AlterCostCentre(_)
        | Command::DeleteCostCentre(_)
        | Command::Currency(
            CurrencyCommand::Alter(_)
            | CurrencyCommand::Delete(_)
            | CurrencyCommand::SetRates { .. }
            | CurrencyCommand::SetLedgerCurrency { .. }
            | CurrencyCommand::SetOpeningBills { .. }
            | CurrencyCommand::SetVoucherClasses { .. },
        )
        | Command::SetCreditTerms(_)
        | Command::AlterVoucherType(_)
        | Command::AlterVoucher(_)
        | Command::CancelVoucher(_)
        | Command::DeleteVoucher(_)
        | Command::DeleteVoucherKeepingNumbers(_)
        | Command::LockPeriod(_)
        | Command::ConfirmBankMatch(_)) => other,
    })
}

/// The id of the master a committed `MasterCreated` event made, if it is one of the kinds a
/// `Create*` command makes (a created voucher type is found by its name, so it has none).
fn created_id(event: &Event) -> Option<CreatedId> {
    let Event::MasterCreated(snapshot) = event else {
        return None;
    };
    match snapshot {
        MasterSnapshot::Group(g) => Some(CreatedId::Group(g.id)),
        MasterSnapshot::Ledger(l) => Some(CreatedId::Ledger(l.id)),
        MasterSnapshot::VoucherType(_)
        | MasterSnapshot::LedgerCurrency(_)
        | MasterSnapshot::OpeningBills(_)
        | MasterSnapshot::VoucherClasses(_)
        | MasterSnapshot::CreditTerms(_) => None,
        MasterSnapshot::Unit(u) => Some(CreatedId::Unit(u.id)),
        MasterSnapshot::StockGroup(g) => Some(CreatedId::StockGroup(g.id)),
        MasterSnapshot::StockItem(i) => Some(CreatedId::StockItem(i.id)),
        MasterSnapshot::Godown(g) => Some(CreatedId::Godown(g.id)),
        MasterSnapshot::Batch(b) => Some(CreatedId::Batch(b.id)),
        MasterSnapshot::CostCategory(c) => Some(CreatedId::CostCategory(c.id)),
        MasterSnapshot::CostCentre(c) => Some(CreatedId::CostCentre(c.id)),
        MasterSnapshot::Currency(c) => Some(CreatedId::Currency(c.id)),
    }
}

/// What a successful [`crate::Api::execute`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandResult {
    /// The commit that saved the change, or `None` when the command changed nothing (for example
    /// an alteration with no difference).
    pub receipt: Option<CommitReceipt>,
    /// The voucher a post created, exactly as stored (with the number the engine allocated).
    pub posted: Option<Voucher>,
    /// The id of the master a `Create*` command made (the assigned one when the command carried
    /// id 0).
    pub created: Option<CreatedId>,
}

impl CommandResult {
    /// The result of a command that changed nothing.
    pub(crate) fn unchanged() -> Self {
        Self {
            receipt: None,
            posted: None,
            created: None,
        }
    }

    /// The result of committing `events` with `receipt`.
    pub(crate) fn committed(events: &[Event], receipt: CommitReceipt) -> Self {
        let posted = events.iter().find_map(|event| {
            if let Event::VoucherPosted(v) = event {
                Some(v.clone())
            } else {
                None
            }
        });
        Self {
            receipt: Some(receipt),
            posted,
            created: events.iter().find_map(created_id),
        }
    }
}
