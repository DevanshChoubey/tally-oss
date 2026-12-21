//! Whether a master, or the company's own record, is still as it was when a form opened it (round
//! s110).
//!
//! An alteration replaces the whole record. Two users who open one ledger, change different fields
//! and save one after the other would leave only the second user's record: the first change would be
//! undone without a word. So a form keeps the record it opened, and the save goes through only
//! while the books still hold that one. Vouchers are looked at by [`Api::changed_since`].

use ledgerly_core::{Date, Outcome, StockItemId};
use ledgerly_model::{Company, CreditTerms, MasterSnapshot, Masters, PriceSlab};

use crate::books_changed::BooksChange;
use crate::command::{Command, CommandResult, CurrencyCommand};
use crate::credit_limit::terms_of;
use crate::error::ApiError;
use crate::facade::{Api, Committed};

/// The master of the kind and id of `like`, as `masters` holds it now. `None` when it is gone.
fn held(masters: &Masters, like: &MasterSnapshot) -> Option<MasterSnapshot> {
    use MasterSnapshot as M;
    match like {
        M::Group(x) => masters.groups.get(&x.id).cloned().map(M::Group),
        M::Ledger(x) => masters.ledgers.get(&x.id).cloned().map(M::Ledger),
        M::VoucherType(x) => masters
            .voucher_types
            .get(&x.id)
            .cloned()
            .map(M::VoucherType),
        M::Unit(x) => masters.units.get(&x.id).cloned().map(M::Unit),
        M::StockGroup(x) => masters.stock_groups.get(&x.id).cloned().map(M::StockGroup),
        M::StockItem(x) => masters.stock_items.get(&x.id).cloned().map(M::StockItem),
        M::Godown(x) => masters.godowns.get(&x.id).cloned().map(M::Godown),
        M::Batch(x) => masters.batches.get(&x.id).cloned().map(M::Batch),
        M::CostCategory(x) => masters
            .cost_categories
            .get(&x.id)
            .cloned()
            .map(M::CostCategory),
        M::CostCentre(x) => masters.cost_centres.get(&x.id).cloned().map(M::CostCentre),
        M::Currency(x) => masters.currencies.get(&x.id).cloned().map(M::Currency),
        // Each is saved whole by a command of its own, not from a form of this kind.
        M::LedgerCurrency(_) | M::OpeningBills(_) | M::VoucherClasses(_) | M::CreditTerms(_) => {
            Some(like.clone())
        }
    }
}

/// What a message calls the master.
fn name_of(master: &MasterSnapshot) -> &str {
    use MasterSnapshot as M;
    match master {
        M::Group(x) => &x.name,
        M::Ledger(x) => &x.name,
        M::VoucherType(x) => &x.name,
        M::Unit(x) => &x.symbol,
        M::StockGroup(x) => &x.name,
        M::StockItem(x) => &x.name,
        M::Godown(x) => &x.name,
        M::Batch(x) => &x.name,
        M::CostCategory(x) => &x.name,
        M::CostCentre(x) => &x.name,
        M::Currency(x) => &x.formal_name,
        M::LedgerCurrency(_) | M::OpeningBills(_) | M::VoucherClasses(_) | M::CreditTerms(_) => "",
    }
}

/// The master `cmd` alters, when it alters one whole.
pub(crate) fn altered_by(cmd: &Command) -> Option<MasterSnapshot> {
    use MasterSnapshot as M;
    Some(match cmd {
        Command::AlterGroup(x) => M::Group(x.clone()),
        Command::AlterLedger(x) => M::Ledger(x.clone()),
        Command::AlterVoucherType(x) => M::VoucherType(x.clone()),
        Command::AlterUnit(x) => M::Unit(x.clone()),
        Command::AlterStockGroup(x) => M::StockGroup(x.clone()),
        Command::AlterStockItem(x) => M::StockItem(x.clone()),
        Command::AlterGodown(x) => M::Godown(x.clone()),
        Command::AlterBatch(x) => M::Batch(x.clone()),
        Command::AlterCostCategory(x) => M::CostCategory(x.clone()),
        Command::AlterCostCentre(x) => M::CostCentre(x.clone()),
        Command::Currency(CurrencyCommand::Alter(x)) => M::Currency(x.clone()),
        Command::CreateGroup(_)
        | Command::DeleteGroup(_)
        | Command::CreateLedger(_)
        | Command::DeleteLedger(_)
        | Command::CreateUnit(_)
        | Command::DeleteUnit(_)
        | Command::CreateStockGroup(_)
        | Command::DeleteStockGroup(_)
        | Command::CreateStockItem(_)
        | Command::DeleteStockItem(_)
        | Command::SetPriceList { .. }
        | Command::CreateGodown(_)
        | Command::DeleteGodown(_)
        | Command::CreateBatch(_)
        | Command::DeleteBatch(_)
        | Command::CreateCostCategory(_)
        | Command::DeleteCostCategory(_)
        | Command::CreateCostCentre(_)
        | Command::DeleteCostCentre(_)
        | Command::Currency(_)
        | Command::SetCreditTerms(_)
        | Command::PostVoucher(_)
        | Command::CreateVoucherType(_)
        | Command::AlterVoucher(_)
        | Command::CancelVoucher(_)
        | Command::DeleteVoucher(_)
        | Command::DeleteVoucherKeepingNumbers(_)
        | Command::InsertVoucher { .. }
        | Command::LockPeriod(_)
        | Command::ConfirmBankMatch(_) => return None,
    })
}

/// The refusal of a save of `name`, which somebody changed since it was opened.
fn changed(name: &str) -> ApiError {
    ApiError::BooksChanged(BooksChange::ThisRecord(name.to_owned()))
}

/// One item's price list as a screen showed it and as it is to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceListChange {
    /// The item.
    pub item: StockItemId,
    /// The slabs shown when the screen read the list; empty when it had none.
    pub opened: Vec<PriceSlab>,
    /// The slabs to keep; empty takes the list away.
    pub slabs: Vec<PriceSlab>,
}

impl Api {
    /// [`Api::execute`] for an alteration of the master a form showed as `opened`: saved only while
    /// the books still hold it as it was opened.
    ///
    /// # Errors
    /// [`ApiError::BooksChanged`] with [`BooksChange::ThisRecord`] when it was altered or deleted
    /// since (nothing is written); as [`Api::execute`].
    pub fn execute_alteration(
        &mut self,
        opened: &MasterSnapshot,
        cmd: &Command,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        self.execute_while(cmd, |api| api.refuse_if_altered(opened))
    }

    /// Runs `cmd` only while `unchanged` finds what the user saw. It is asked each time the command
    /// is worked out: again when another writer was first.
    fn execute_while(
        &mut self,
        cmd: &Command,
        unchanged: impl Fn(&Api) -> Result<(), ApiError>,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        self.reload_if_stale()?;
        let planned = |api: &Api| {
            unchanged(api)?;
            api.plan(cmd.clone())
        };
        Ok(
            match self.commit_planned(None, |_| Vec::new(), &[], planned)? {
                Outcome::Value(Committed::Nothing) => Outcome::Value(CommandResult::unchanged()),
                Outcome::Value(Committed::Saved(events, receipt)) => {
                    Outcome::Value(CommandResult::committed(&events, receipt))
                }
                Outcome::Unsupported(u) => Outcome::Unsupported(u),
            },
        )
    }

    /// Saves the credit `terms` of the parties whose terms a screen showed as `opened`: only while
    /// each of them still has those terms.
    ///
    /// # Errors
    /// [`ApiError::BooksChanged`] with [`BooksChange::ThisRecord`] and the first party whose terms
    /// were changed since (nothing is written); as [`Api::execute`].
    pub fn set_credit_terms_from(
        &mut self,
        opened: &[CreditTerms],
        terms: Vec<CreditTerms>,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        self.execute_while(&Command::SetCreditTerms(terms), |api| {
            let Outcome::Value(books) = api.cached_books()? else {
                return Ok(());
            };
            let masters = &books.masters;
            opened
                .iter()
                .find(|shown| terms_of(masters, shown.ledger) != **shown)
                .map_or(Ok(()), |shown| {
                    Err(changed(
                        masters
                            .ledgers
                            .get(&shown.ledger)
                            .map_or("", |l| l.name.as_str()),
                    ))
                })
        })
    }

    /// Saves the price lists of `level` from `applicable_from`, each of which a screen showed as
    /// its [`PriceListChange::opened`]: only while every one of them is still so.
    ///
    /// # Errors
    /// [`ApiError::BooksChanged`] with [`BooksChange::ThisRecord`] and the first item whose list
    /// was changed since (nothing is written); as [`Api::execute`].
    pub fn set_price_list_from(
        &mut self,
        level: &str,
        applicable_from: Date,
        changes: &[PriceListChange],
    ) -> Result<Outcome<CommandResult>, ApiError> {
        let cmd = Command::SetPriceList {
            level: level.to_owned(),
            applicable_from,
            lists: changes.iter().map(|c| (c.item, c.slabs.clone())).collect(),
        };
        self.execute_while(&cmd, |api| {
            let Outcome::Value(books) = api.cached_books()? else {
                return Ok(());
            };
            for change in changes {
                let Some(item) = books.masters.stock_items.get(&change.item) else {
                    // The command refuses an item that is gone.
                    continue;
                };
                let now = item
                    .prices
                    .iter()
                    .find(|p| p.level == level.trim() && p.applicable_from == applicable_from)
                    .map_or(&[][..], |p| p.slabs.as_slice());
                if now != change.opened {
                    return Err(changed(&item.name));
                }
            }
            Ok(())
        })
    }

    /// Runs `save` for a screen that showed `opened`, which `now` reads from the books: only while
    /// they still hold that. For what is kept as settings and saved whole. `name` is what the
    /// message calls it.
    ///
    /// `save` commits on the books looked at here: when another writer is first in between, it is
    /// refused by [`ledgerly_store::StoreError::Moved`] and nothing of that writer's is undone.
    ///
    /// # Errors
    /// [`ApiError::BooksChanged`] with [`BooksChange::ThisRecord`] when it was changed since
    /// (`save` is not run); those of `now` and `save`.
    pub fn save_if_unchanged<T: PartialEq, R>(
        &mut self,
        name: &str,
        opened: &T,
        now: impl FnOnce(&Api) -> Result<T, ApiError>,
        save: impl FnOnce(&mut Api) -> Result<R, ApiError>,
    ) -> Result<R, ApiError> {
        self.catch_up()?;
        if now(self)? != *opened {
            return Err(changed(name));
        }
        save(self)
    }

    /// Refuses when the books do not hold `opened` as it is.
    pub(crate) fn refuse_if_altered(&self, opened: &MasterSnapshot) -> Result<(), ApiError> {
        let Outcome::Value(books) = self.cached_books()? else {
            // Nothing is saved on such books: the command says so itself.
            return Ok(());
        };
        if held(&books.masters, opened).as_ref() == Some(opened) {
            return Ok(());
        }
        Err(changed(name_of(opened)))
    }

    /// The master `cmd` alters, as the books held here have it.
    pub(crate) fn held_before(&self, cmd: &Command) -> Result<Option<MasterSnapshot>, ApiError> {
        let Some(altered) = altered_by(cmd) else {
            return Ok(None);
        };
        Ok(match self.cached_books()? {
            Outcome::Value(books) => held(&books.masters, &altered),
            Outcome::Unsupported(_) => None,
        })
    }

    /// [`Api::alter_company`] from a form that opened the record as `opened`: saved only while the
    /// books still hold that one.
    ///
    /// # Errors
    /// [`ApiError::BooksChanged`] with [`BooksChange::ThisRecord`] when it was changed since; as
    /// [`Api::alter_company`].
    pub fn alter_company_from(
        &mut self,
        opened: &Company,
        company: &Company,
    ) -> Result<Outcome<()>, ApiError> {
        self.catch_up()?;
        if let Outcome::Value(books) = self.cached_books()?
            && books.company != *opened
        {
            return Err(changed(&books.company.name));
        }
        self.alter_company(company)
    }
}
