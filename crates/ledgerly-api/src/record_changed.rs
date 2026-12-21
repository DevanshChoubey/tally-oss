//! Whether a master, or the company's own record, is still as it was when a form opened it (round
//! s110).
//!
//! An alteration replaces the whole record. Two users who open one ledger, change different fields
//! and save one after the other would leave only the second user's record: the first change would be
//! undone without a word. So a form keeps the record it opened, and the save goes through only
//! while the books still hold that one. Vouchers are looked at by [`Api::changed_since`].

use ledgerly_core::Outcome;
use ledgerly_model::{Company, MasterSnapshot, Masters};

use crate::books_changed::BooksChange;
use crate::command::{Command, CommandResult, CurrencyCommand};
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
        self.reload_if_stale()?;
        // Looked at each time the command is worked out: again when another writer was first.
        let planned = |api: &Api| {
            api.refuse_if_altered(opened)?;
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

    /// Refuses when the books do not hold `opened` as it is.
    pub(crate) fn refuse_if_altered(&self, opened: &MasterSnapshot) -> Result<(), ApiError> {
        let Outcome::Value(books) = self.cached_books()? else {
            // Nothing is saved on such books: the command says so itself.
            return Ok(());
        };
        if held(&books.masters, opened).as_ref() == Some(opened) {
            return Ok(());
        }
        Err(ApiError::BooksChanged(BooksChange::ThisRecord(
            name_of(opened).to_owned(),
        )))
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
            return Err(ApiError::BooksChanged(BooksChange::ThisRecord(
                books.company.name.clone(),
            )));
        }
        self.alter_company(company)
    }
}
