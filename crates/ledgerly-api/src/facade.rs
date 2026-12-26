//! Api facade (card W1, Wave 2). The app, the CLI and the MCP server use only this module.
//!
//! Frozen interface (plan card W1):
//!
//! ```text
//! pub struct Api { .. }
//! impl Api { pub fn execute(&mut self, cmd: Command) -> Result<Outcome<CommandResult>, ApiError>; pub fn report(&self, p: &ReportParams) -> Result<Outcome<Report>, ApiError>; pub fn search(&self, q: &str) -> Vec<SearchHit>; }
//! ```
//!
//! # Construction
//!
//! [`Api::create`] makes a company file and seeds it with the reserved groups and the default
//! voucher types, as audited master events. [`Api::open`] opens one. Both load the books into a
//! cache, which every successful commit refreshes.
//!
//! # Changes
//!
//! [`Api::execute`] runs the engine on the cached books. The engine's events are committed in one
//! store transaction, and the cache is reloaded from the store only after that commit. A refused
//! command or a failed commit leaves the store and the cache unchanged. An unsupported command
//! commits nothing.
//!
//! Changes are attributed to the actor set by [`Api::set_actor`]. Until it is called, the actor
//! is user 1, the local user of a single-user company file. [`Api::open`] stamps audit records
//! with the system clock until [`Api::set_clock`] is called.
//!
//! # Period lock
//!
//! The lock date is the last `PeriodLocked` event in the audit log (spec section 5, invariant 8).
//! Every voucher command uses the lock-aware engine functions with it.
//!
//! # Unsupported input
//!
//! When the store cannot project a voucher (`StoreError::Unsupported`), the books cannot be
//! read. [`Api::report`] and [`Api::execute`] then return `Outcome::Unsupported`, naming the
//! voucher, and never an empty result.

use std::borrow::Cow;
use std::path::Path;

use ledgerly_assist::provider::AiProvider;
use ledgerly_core::{Clock, Date, EventSeq, Outcome, Unsupported, UserId, VoucherId};
use ledgerly_engine::numbering::NumberIndex;
use ledgerly_model::seed_godowns::default_godowns;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_ledgers::predefined_ledgers;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{Books, Company, MasterSnapshot, Voucher};
use ledgerly_reports::{Report, ReportParams};
use ledgerly_store::follow::{Followed, follow};
use ledgerly_store::load::is_journal;
use ledgerly_store::shared::Head;
use ledgerly_store::trail::Trail;
use ledgerly_store::{
    Actor, AuditMeta, AuditRecord, CommitReceipt, Event, SqliteStore, Store, StoreError,
};

use crate::bank::Statements;
use crate::command::{self, Command, CommandResult};
use crate::deleted_names;
use crate::error::ApiError;
use crate::events::{lock_date, read_all};
use crate::report::{self, ExportFormat};
use crate::search::{SearchHit, search_books, search_catalogue};
use crate::security::Action;

/// The app version written to every audit record.
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Another program's records are followed one by one up to this many; for more the file is read
/// again.
const FOLLOWED_AT_ONCE: usize = 1000;

/// The command and query facade over one company file.
#[derive(Debug)]
pub struct Api {
    /// The company file.
    store: SqliteStore,
    /// Why nothing can be saved, when the file is open for reading only (`read_only.rs`).
    pub(crate) read_only: Option<String>,
    /// Source of the audit timestamps.
    clock: Clock,
    /// Who is making the changes.
    actor: Actor,
    /// The loaded books, or why they cannot be loaded.
    pub(crate) cache: Cache,
    /// The voucher numbers the cached books use, kept beside them (round s31): built at every
    /// load, kept current at every save, and compared with one built from a full replay after
    /// every save in a debug build.
    numbers: NumberIndex,
    /// The lock date in force, from the audit log.
    lock: Option<Date>,
    /// The records [`Api::journal`] gives.
    journal: Vec<AuditRecord>,
    /// Where each voucher's records are in the log, and the names of deleted ledgers (round
    /// s31): read at every load, kept current at every save, and compared with one read from the
    /// whole log after every save in a debug build.
    pub(crate) trail: Trail,
    /// The newest record the books hold.
    pub(crate) at: Head,
    /// How this copy reaches the computer that keeps the company; `None` when the file is here.
    pub(crate) upstream: Option<crate::shared::Upstream>,
    /// Bank statements imported in this session (card W5). Not kept in the company file, which
    /// records only the `StatementImported` id; see `bank.rs`.
    pub(crate) bank: Statements,
    /// The assistant's provider, when one is attached ([`Api::attach_assistant`]). Opening a
    /// company attaches none, so it touches no network.
    pub(crate) assistant: Option<Box<dyn AiProvider>>,
    /// How the user's cloud provider is reached, when a transport is attached
    /// ([`Api::attach_cloud_transport`]).
    pub(crate) cloud_transport: Option<crate::ai_settings::SharedTransport>,
    /// Where the cloud key is kept, when a vault is attached ([`Api::attach_key_vault`]). The
    /// company file never holds the key.
    pub(crate) key_vault: Option<std::sync::Arc<dyn ledgerly_assist::cloud::KeyVault>>,
    /// The local bill reader, when one is attached ([`Api::attach_bill_ocr`]).
    bill_ocr: Option<std::sync::Arc<dyn ledgerly_assist::ocr_models::BillOcr>>,
    /// Security control and the signed-in user (S23, `users.rs`).
    pub(crate) session: crate::users::Session,
    /// The end (31 March) of the last financial year the step-by-step import was asked to read
    /// ([`Api::set_import_last_year`], round s67); `None` reads to the end of the current one.
    /// Kept for this session only: the import and the migration check that follows it use it.
    pub(crate) import_last_year: Option<Date>,
    /// Kept up to date by the file and sheet imports ([`Api::set_import_watch`]).
    pub(crate) import_watch: Option<crate::ImportWatch>,
    /// What a voucher past a party's credit terms meets at saving, for this session only
    /// (`credit_limit.rs`).
    pub(crate) credit: crate::credit_limit::CreditGate,
    /// What a voucher that takes stock below zero meets at saving, for this session only
    /// (`stock_gate.rs`).
    pub(crate) stock: crate::stock_gate::StockGate,
}

/// The books and the journal while others stand in their place ([`Api::put_aside`]).
pub(crate) struct Aside {
    cache: Cache,
    journal: Vec<AuditRecord>,
}

/// The state of the books cache.
#[derive(Debug)]
pub(crate) enum Cache {
    /// The books, loaded from the store.
    Ready(Box<Books>),
    /// The store holds a voucher this build cannot project. Nothing is computed from the books.
    Blocked(Unsupported),
    /// A change was saved but the books could not be reloaded. The next command reloads them.
    Stale,
}

impl Api {
    /// Creates a company file at `path` holding `company`, and seeds it with the reserved groups,
    /// the default voucher types and the default godown, Main Location. Projection maintenance is
    /// switched on. The file must not exist.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the file cannot be created or seeded. A file left half-created by
    /// a failed seed is removed.
    pub fn create(path: &Path, company: &Company, clock: Clock) -> Result<Self, ApiError> {
        let mut store = SqliteStore::create(path, company, clock)?;
        store.keep_checkpoints();
        let actor = default_actor();
        let meta = audit_meta(&actor, clock);
        // Every file the API creates keeps its projection tables current from the first event
        // (owner decision 2026-11-21), so `rebuild_check` can report a match on it.
        let seeded = store
            .enable_projections()
            .and_then(|_| store.commit(&seed_events(), &meta));
        if let Err(e) = seeded {
            drop(store);
            if let Err(remove) = std::fs::remove_file(path) {
                tracing::warn!(error = %remove, "could not remove a half-created company file");
            }
            return Err(e.into());
        }
        let mut api = Self {
            store,
            read_only: None,
            clock,
            actor,
            cache: Cache::Stale,
            numbers: NumberIndex::default(),
            lock: None,
            journal: Vec::new(),
            trail: Trail::default(),
            at: Head {
                seq: EventSeq(0),
                hash: ledgerly_store::commit::GENESIS_HASH,
            },
            upstream: None,
            bank: Statements::default(),
            assistant: None,
            key_vault: None,
            cloud_transport: None,
            bill_ocr: None,
            import_last_year: None,
            import_watch: None,
            session: crate::users::Session::default(),
            credit: crate::credit_limit::CreditGate::default(),
            stock: crate::stock_gate::StockGate::default(),
        };
        api.reload()?;
        Ok(api)
    }

    /// Creates a new company as the setup screen does: [`Api::create`], then the predefined
    /// ledgers (`ledgerly_model::seed_ledgers`: Cash under Cash-in-Hand), each created through the
    /// engine. TallyPrime help, "Ledgers in TallyPrime"
    /// (<https://help.tallysolutions.com/ledgers-in-tallyprime/>, read 2026-11-27), provides Cash
    /// in every company.
    ///
    /// `Outcome::Unsupported` when the engine cannot compute a predefined ledger's creation; the
    /// file is then left with the seed alone.
    ///
    /// # Errors
    /// As [`Api::create`]; [`ApiError::Engine`] or [`ApiError::Store`] when a predefined ledger
    /// cannot be created (the file is then left with the seed alone).
    pub fn create_company(
        path: &Path,
        company: &Company,
        clock: Clock,
    ) -> Result<Outcome<Self>, ApiError> {
        let mut api = Self::create(path, company, clock)?;
        for ledger in predefined_ledgers() {
            if let Outcome::Unsupported(refusal) = api.execute(Command::CreateLedger(ledger))? {
                return Ok(Outcome::Unsupported(refusal));
            }
        }
        Ok(Outcome::Value(api))
    }

    /// Opens the company file at `path`.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the file cannot be opened or read.
    pub fn open(path: &Path) -> Result<Self, ApiError> {
        Self::from_store(SqliteStore::open(path)?)
    }

    /// Opens the company file at `path` to look at it, check it or back it up. Like [`Api::open`],
    /// and also for a file or folder that cannot be written; there, every change fails with an
    /// error that says so, and changes still in a `-wal` file beside the company are refused.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the file cannot be opened or read.
    pub fn open_for_reading(path: &Path) -> Result<Self, ApiError> {
        Self::from_store(SqliteStore::open_for_reading(path)?)
    }

    /// Opens the company file at `path` for reading only (round s108, the members of a group
    /// company): the file is not migrated, not changed and not upgraded.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the file cannot be opened or read (see
    /// `SqliteStore::open_read_only`).
    pub(crate) fn open_read_only(path: &Path) -> Result<Self, ApiError> {
        Self::from_store(SqliteStore::open_read_only(path)?)
    }

    /// An `Api` over an opened store (plain or encrypted), with the books loaded.
    pub(crate) fn from_store(mut store: SqliteStore) -> Result<Self, ApiError> {
        store.keep_checkpoints();
        let read_only = store
            .is_read_only()?
            .then(|| crate::read_only::READ_ONLY.to_owned());
        let mut api = Self {
            store,
            read_only,
            clock: Clock::System,
            actor: default_actor(),
            cache: Cache::Stale,
            numbers: NumberIndex::default(),
            lock: None,
            journal: Vec::new(),
            trail: Trail::default(),
            at: Head {
                seq: EventSeq(0),
                hash: ledgerly_store::commit::GENESIS_HASH,
            },
            upstream: None,
            bank: Statements::default(),
            assistant: None,
            key_vault: None,
            cloud_transport: None,
            bill_ocr: None,
            import_last_year: None,
            import_watch: None,
            session: crate::users::Session::default(),
            credit: crate::credit_limit::CreditGate::default(),
            stock: crate::stock_gate::StockGate::default(),
        };
        api.reload()?;
        Ok(api)
    }

    /// The lock date in force: the date of the last `PeriodLocked` event in the audit log
    /// (spec section 5, invariant 8), or `None` when the books were never locked. Vouchers dated
    /// on or before it are refused.
    #[must_use]
    pub fn lock_date(&self) -> Option<Date> {
        self.lock
    }

    /// Sets the actor recorded on later changes (the signed-in user).
    pub fn set_actor(&mut self, actor: Actor) {
        self.actor = actor;
    }

    /// Attaches the assistant's provider for this session. The app attaches the local model or
    /// the user's cloud provider; tests and captures attach the fixed-answer test provider.
    pub fn attach_assistant(&mut self, provider: Box<dyn AiProvider>) {
        self.assistant = Some(provider);
    }

    /// Attaches the local bill reader for this session: with the local tier and no provider
    /// attached, bill reading goes to it. The app attaches the `ocrs` reader over its models
    /// folder; tests attach a recorded one. Attaching loads nothing.
    pub fn attach_bill_ocr(
        &mut self,
        reader: std::sync::Arc<dyn ledgerly_assist::ocr_models::BillOcr>,
    ) {
        self.bill_ocr = Some(reader);
    }

    /// The attached local bill reader, if any.
    #[must_use]
    pub fn bill_ocr(&self) -> Option<&dyn ledgerly_assist::ocr_models::BillOcr> {
        self.bill_ocr.as_deref()
    }

    /// The attached provider, if any.
    #[must_use]
    pub fn assistant(&self) -> Option<&dyn AiProvider> {
        self.assistant.as_deref()
    }

    /// Whether a provider is attached.
    #[must_use]
    pub fn assistant_attached(&self) -> bool {
        self.assistant.is_some()
    }

    /// Sets the clock that stamps later audit records.
    pub fn set_clock(&mut self, clock: Clock) {
        self.clock = clock;
    }

    /// The time by the company's clock.
    pub(crate) fn clock_now(&self) -> time::OffsetDateTime {
        self.clock.now()
    }

    /// Today's date by the company's clock (UTC), for calls that need a day and were not given one.
    pub(crate) fn clock_date(&self) -> Date {
        self.clock.now().date()
    }

    /// Runs a command: the engine computes its events on the cached books, the events are
    /// committed, and the cache is reloaded.
    ///
    /// # Errors
    /// - [`ApiError::Engine`] when the engine refuses the command (nothing is written).
    /// - [`ApiError::BooksChanged`] when another program saved first something the figures of the
    ///   command's voucher rest on (nothing is written; the books held are then the newest).
    /// - [`ApiError::Store`] when the commit fails (nothing is written), or when the commit
    ///   succeeded but the books could not be reloaded. In the second case the change is saved
    ///   and the next command reloads the books.
    pub fn execute(&mut self, cmd: Command) -> Result<Outcome<CommandResult>, ApiError> {
        if let Some(u) = self.pay_head_ledger_guard(&cmd)? {
            return Ok(Outcome::Unsupported(u));
        }
        self.execute_with(cmd, None, |_| Vec::new())
    }

    /// [`Api::execute`], committing `extra(engine events)` in the same transaction after the
    /// engine's events (for example the assistant event that records an accepted draft, which
    /// names the voucher the engine posted). Nothing extra is written when the engine writes
    /// nothing.
    ///
    /// # Errors
    /// As [`Api::execute`].
    pub(crate) fn execute_with(
        &mut self,
        cmd: Command,
        shown: Option<&str>,
        extra: impl Fn(&[Event]) -> Vec<Event>,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        self.reload_if_stale()?;
        // A master is altered whole: when another writer altered it first, working the command out
        // again would undo that change (`record_changed.rs`).
        let before = self.held_before(&cmd)?;
        let worked = if let Command::PostVoucher(v)
        | Command::AlterVoucher(v)
        | Command::InsertVoucher { voucher: v, .. } = &cmd
        {
            vec![v.clone()]
        } else {
            Vec::new()
        };
        let planned = move |api: &Api| {
            if let Some(before) = &before {
                api.refuse_if_altered(before)?;
            }
            api.plan(cmd.clone())
        };
        Ok(match self.commit_planned(shown, extra, &worked, planned)? {
            Outcome::Value(Committed::Nothing) => Outcome::Value(CommandResult::unchanged()),
            Outcome::Value(Committed::Saved(events, receipt)) => {
                Outcome::Value(CommandResult::committed(&events, receipt))
            }
            Outcome::Unsupported(unsupported) => Outcome::Unsupported(unsupported),
        })
    }

    /// Reads the books again when a saved change left them unread.
    pub(crate) fn reload_if_stale(&mut self) -> Result<(), ApiError> {
        if matches!(self.cache, Cache::Stale) {
            self.reload()?;
        }
        Ok(())
    }

    /// Works the events out with `planned`, commits them in one transaction and, when another
    /// writer was first, works them out again on the newest books (round s104: the loop of
    /// [`Api::execute_with`], for callers that plan more than one command).
    ///
    /// The figures in `worked`, the vouchers planned, were worked out by the caller on the books
    /// held here. When what the other writer saved changes what they rest on
    /// ([`Api::changed_since`]), working the command out again would post them as they were, so
    /// nothing is saved (round s110).
    ///
    /// # Errors
    /// [`ApiError::BooksChanged`]; as [`Api::execute`].
    pub(crate) fn commit_planned(
        &mut self,
        shown: Option<&str>,
        extra: impl Fn(&[Event]) -> Vec<Event>,
        worked: &[Voucher],
        planned: impl Fn(&Api) -> Result<Outcome<Vec<Event>>, ApiError>,
    ) -> Result<Outcome<Committed>, ApiError> {
        loop {
            let mut events = match planned(self)? {
                Outcome::Value(events) => events,
                Outcome::Unsupported(unsupported) => return Ok(Outcome::Unsupported(unsupported)),
            };
            if events.is_empty() {
                return Ok(Outcome::Value(Committed::Nothing));
            }
            refuse_another_number(self.shown_number(shown, &events), &events)?;
            let more = extra(&events);
            events.extend(more);
            self.guard_change(&events, &self.actor)?;
            let actor = self.actor.clone();
            let mut meta = audit_meta(&actor, self.clock);
            meta.reason = self.save_gates(&events, &actor)?;
            match self.save(&events, &meta) {
                Ok(receipt) => return Ok(Outcome::Value(Committed::Saved(events, receipt))),
                // Another writer was first: the command is worked out again, on the newest books.
                // Each turn means somebody saved something, so this ends.
                Err(ApiError::Store(StoreError::Moved)) => {
                    let stood_at = self.at;
                    self.read_newest()?;
                    if self.at == stood_at {
                        return Err(StoreError::Moved.into());
                    }
                    for voucher in worked {
                        if let Some(change) = self.changed_since(stood_at, voucher)? {
                            return Err(ApiError::BooksChanged(change));
                        }
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// What a save must answer for before it is written: the stock it leaves (`stock_gate.rs`) and
    /// its parties' credit (`credit_limit.rs`). `Ok` with the reason for its audit record, or the
    /// error that holds it back.
    pub(crate) fn save_gates(
        &mut self,
        events: &[Event],
        actor: &Actor,
    ) -> Result<Option<String>, ApiError> {
        let stock = self.stock_gate(events, actor)?;
        let credit = self.credit_gate(events, actor)?;
        Ok(match (stock, credit) {
            (Some(stock), Some(credit)) => Some(format!("{stock} {credit}")),
            (one, other) => one.or(other),
        })
    }

    /// [`Api::execute`] for a new voucher whose screen shows `shown` as its number. When another
    /// computer took that number first, nothing is saved and the error names the new number, as
    /// the product does ("Voucher Number 1 already used! The new number will be 2!",
    /// <https://help.tallysolutions.com/use-voucher-numbering-methods/>, read 2026-12-05).
    ///
    /// # Errors
    /// [`ApiError::NumberTaken`]; as [`Api::execute`].
    pub fn execute_shown(
        &mut self,
        cmd: Command,
        shown: Option<&str>,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        self.execute_with(cmd, shown, |_| Vec::new())
    }

    /// The events `cmd` would commit, worked out on the cached books with nothing written: the
    /// payroll gate, id assignment and the engine, exactly as [`Api::execute`] runs them. The
    /// save checks of round s29 ([`Api::check_voucher`], [`Api::saved_voucher`]) ask here, so a
    /// command they call saveable is one `execute` takes.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the engine refuses the command; [`ApiError::Stale`] after a
    /// saved change whose reload failed.
    pub(crate) fn plan(&self, cmd: Command) -> Result<Outcome<Vec<Event>>, ApiError> {
        if let Some(u) = self.payroll_refusal(&cmd)? {
            return Ok(Outcome::Unsupported(u));
        }
        let books = match &self.cache {
            Cache::Ready(books) => books,
            Cache::Blocked(unsupported) => return Ok(Outcome::Unsupported(unsupported.clone())),
            Cache::Stale => return Err(ApiError::Stale),
        };
        self.plan_in(books, &self.numbers, cmd)
    }

    /// The payroll gate for a voucher that carries a payroll entry: the refusal, if the company
    /// has no payroll.
    pub(crate) fn payroll_refusal(&self, cmd: &Command) -> Result<Option<Unsupported>, ApiError> {
        if let Command::PostVoucher(v)
        | Command::AlterVoucher(v)
        | Command::InsertVoucher { voucher: v, .. } = cmd
            && v.rare
                .extra
                .contains_key(crate::payroll::vouchers::PAYROLL_KEY)
            && let Outcome::Unsupported(u) =
                self.payroll_gate("Payroll voucher", crate::payroll::masters::Needs::Payroll)?
        {
            return Ok(Some(u));
        }
        Ok(None)
    }

    /// What the engine cannot see about a voucher command, because it lies in the audit log or in
    /// other vouchers: a reclaim above what was reversed, an advance's tax already used, a salary
    /// posted twice or with its tax paid, an active IRN, a return marked filed and a confirmed bank
    /// match. `Value` holds the matches the command
    /// takes back, to commit with it. Every way a voucher is changed asks here, the imports too
    /// (round s110).
    pub(crate) fn voucher_guards(
        &self,
        cmd: &Command,
        books: &Books,
    ) -> Result<Outcome<Vec<ledgerly_model::BankMatch>>, ApiError> {
        if let Command::PostVoucher(v)
        | Command::AlterVoucher(v)
        | Command::InsertVoucher { voucher: v, .. } = cmd
            && v.rare
                .extra
                .contains_key(ledgerly_gst::itc_adjustment::ITC_ADJUSTMENT_KEY)
        {
            crate::itc_adjustment::refuse_over_reclaim(books, v)?;
        }
        if let Some(u) = crate::tds::voucher::advance_in_use_guard(cmd, books) {
            return Ok(Outcome::Unsupported(u));
        }
        if let Some(u) = crate::tds::voucher::caught_up_guard(cmd, books) {
            return Ok(Outcome::Unsupported(u));
        }
        if let Some(u) = crate::payroll::posting_guard(self, cmd, books)? {
            return Ok(Outcome::Unsupported(u));
        }
        if let Some(u) = self.irn_kind_guard(cmd, books)? {
            return Ok(Outcome::Unsupported(u));
        }
        if let Some(u) = self.document_gstin_guard(cmd, books)? {
            return Ok(Outcome::Unsupported(u));
        }
        if let Some(u) = self.optional_guard(cmd, books)? {
            return Ok(Outcome::Unsupported(u));
        }
        if let Some(u) = self.filed_date_guard(cmd, books)? {
            return Ok(Outcome::Unsupported(u));
        }
        self.matched_voucher_guard(cmd, books)
    }

    /// [`Api::voucher_guards`] for a voucher an import overwrites (round s110). The import states a
    /// cancellation as an alteration, so one that cancels a voucher asks what cancelling it here
    /// asks. Here the user decides, with the voucher in view, to cancel an invoice whose IRN or
    /// e-way bill is active or a voucher whose tax a challan paid; an import does not decide that,
    /// so each refuses it. Cancelled here first, the voucher is no change for the import.
    pub(crate) fn import_guards(
        &self,
        cmd: &Command,
        books: &Books,
    ) -> Result<Outcome<Vec<ledgerly_model::BankMatch>>, ApiError> {
        if let Command::AlterVoucher(after) = cmd
            && after.status == ledgerly_model::VoucherStatus::Cancelled
            && let Some(before) = books.vouchers.get(&after.id)
            && crate::bank_voucher::leaves_the_books(before, after)
        {
            if let Outcome::Unsupported(u) =
                self.voucher_guards(&Command::CancelVoucher(after.id), books)?
            {
                return Ok(Outcome::Unsupported(u));
            }
            let status = self.edoc_events_of(after.id)?;
            let why = if let Some(ewb) = status.active_ewb() {
                Some(format!(
                    "its e-way bill {} is active; cancel it on the e-way bill portal and record \
                     that first",
                    ewb.ewb_no
                ))
            } else if let Some(irn) = status.irn.as_ref().filter(|_| status.irn_active()) {
                Some(format!(
                    "its IRN {} is active; cancel the IRN on the IRP and record that first",
                    irn.irn
                ))
            } else {
                crate::tds::voucher::paid_by(books, before)
            };
            if let Some(reason) = why {
                return Ok(Outcome::unsupported(
                    "cancelling a voucher by an import",
                    reason,
                ));
            }
        }
        self.voucher_guards(cmd, books)
    }

    /// [`Api::plan`] on `books` with `numbers` in place of the cached ones: the checks a command
    /// runs, one after another, in one place. A caller that plans several vouchers for one
    /// commit (round s104) passes the books the earlier ones leave and the numbers built from
    /// them.
    pub(crate) fn plan_in(
        &self,
        books: &Books,
        numbers: &NumberIndex,
        cmd: Command,
    ) -> Result<Outcome<Vec<Event>>, ApiError> {
        let removed = match self.voucher_guards(&cmd, books)? {
            Outcome::Value(removed) => removed,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let taken = self.taken_id(&cmd, books)?;
        let cmd = command::assign_ids(cmd, books, taken)?;
        if let Command::InsertVoucher { voucher, before } = cmd {
            // Checked against the audit log as well as the books (round s102).
            let holds = crate::insert_voucher::Holds::read(self, books)?;
            let hold = |w: &ledgerly_model::Voucher| holds.why(w);
            return command::run_insert(voucher, before, books, self.lock, numbers, &hold)
                .map_err(|e| deleted_names::name_deleted_ledger(&self.trail, ApiError::from(e)));
        }
        if let Command::DeleteVoucher(id) = cmd {
            // Checked against the audit log as well as the books (round s104). Saved events are
            // replayed, never planned again, so an old deletion still reads as it was written.
            let holds = crate::insert_voucher::Holds::read(self, books)?;
            let hold = |w: &ledgerly_model::Voucher| holds.why(w);
            return command::run_delete(id, books, self.lock, &hold)
                .map_err(|e| deleted_names::name_deleted_ledger(&self.trail, ApiError::from(e)));
        }
        let planned = command::run(cmd, books, self.lock, Some(numbers))
            .map_err(|e| deleted_names::name_deleted_ledger(&self.trail, ApiError::from(e)))?;
        // An alteration that removed a matched voucher's bank date takes back its matches in
        // the same commit (see `matched_voucher_guard`).
        Ok(planned.map(|mut events| {
            events.extend(removed.into_iter().map(Event::MatchRemoved));
            events
        }))
    }

    /// Where a voucher added on its date goes (round s103): the engine's answer
    /// ([`ledgerly_engine::vouchers::add_placement_indexed`]), with the audit log's holds.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the type or the numbering period cannot be read;
    /// [`ApiError::Stale`] or [`ApiError::Store`] when the books or the log cannot be read.
    pub(crate) fn placement(
        &self,
        voucher: &ledgerly_model::Voucher,
    ) -> Result<Outcome<ledgerly_engine::vouchers::Placement>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let holds = crate::insert_voucher::Holds::read(self, books)?;
        let hold = |w: &ledgerly_model::Voucher| holds.why(w);
        let placed = ledgerly_engine::vouchers::add_placement_indexed(
            voucher,
            books,
            self.lock,
            &hold,
            &self.numbers,
        )?;
        Ok(Outcome::Value(placed))
    }

    /// Runs a report over the cached books.
    ///
    /// # Errors
    /// - [`ApiError::Report`] when the report engine rejects `p`.
    /// - [`ApiError::Store`] when the audit log cannot be read for an audit report.
    /// - [`ApiError::Stale`] after a saved change whose reload failed; run a command to reload.
    pub fn report(&self, p: &ReportParams) -> Result<Outcome<Report>, ApiError> {
        self.guard_report(crate::users::report_facility(&p.kind), Action::Display)?;
        match &self.cache {
            Cache::Ready(books) => report::run(self, books, p),
            Cache::Blocked(unsupported) => Ok(Outcome::Unsupported(unsupported.clone())),
            Cache::Stale => Err(ApiError::Stale),
        }
    }

    /// Runs a report over the cached books and writes it to `path` as CSV or XLSX, atomically
    /// (the file is written whole or not at all). The file holds the same report [`Api::report`]
    /// returns for `p`.
    ///
    /// # Errors
    /// The errors of [`Api::report`], and [`ApiError::Report`] when the file cannot be written.
    pub fn export_report(
        &self,
        p: &ReportParams,
        format: ExportFormat,
        path: &Path,
    ) -> Result<Outcome<()>, ApiError> {
        Ok(self.export_report_naming_gaps(p, format, path)?.map(|_| ()))
    }

    /// [`Api::export_report`], giving why each figure that the file has none for could not be
    /// worked out (its cell says so too): empty when every figure is there. For a caller that
    /// must not take the file as whole, such as a script.
    ///
    /// # Errors
    /// As [`Api::export_report`].
    pub fn export_report_naming_gaps(
        &self,
        p: &ReportParams,
        format: ExportFormat,
        path: &Path,
    ) -> Result<Outcome<Vec<Unsupported>>, ApiError> {
        self.guard_report(crate::users::report_facility(&p.kind), Action::Print)?;
        match &self.cache {
            Cache::Ready(books) => report::export(self, books, p, format, path),
            Cache::Blocked(unsupported) => Ok(Outcome::Unsupported(unsupported.clone())),
            Cache::Stale => Err(ApiError::Stale),
        }
    }

    /// Exports the balance sheet as the screen shows it by default: each group with its
    /// sub-groups and no ledgers. Any other report is `Unsupported`.
    ///
    /// # Errors
    /// The errors of [`Api::export_report`].
    pub fn export_report_by_group(
        &self,
        p: &ReportParams,
        format: ExportFormat,
        path: &Path,
    ) -> Result<Outcome<()>, ApiError> {
        self.guard_report(crate::users::report_facility(&p.kind), Action::Print)?;
        match &self.cache {
            Cache::Ready(books) => report::export_by_group(self, books, p, format, path),
            Cache::Blocked(unsupported) => Ok(Outcome::Unsupported(unsupported.clone())),
            Cache::Stale => Err(ApiError::Stale),
        }
    }

    /// An owned copy of the loaded books, for a caller that draws masters and vouchers on another
    /// thread (the app's worker sends it back to the UI thread after each change).
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed; run a command to reload.
    pub fn books(&self) -> Result<Outcome<Books>, ApiError> {
        self.guard_signed_in()?;
        match &self.cache {
            Cache::Ready(books) => Ok(Outcome::Value(Books::clone(books))),
            Cache::Blocked(unsupported) => Ok(Outcome::Unsupported(unsupported.clone())),
            Cache::Stale => Err(ApiError::Stale),
        }
    }

    /// Searches ledgers, vouchers, reports and settings. The matching rules and hit order are
    /// described in `search.rs`. An empty query gives no hits.
    ///
    /// When the books cannot be loaded, the report and setting hits are still returned, followed
    /// by one [`SearchHit::Unavailable`] that says why ledgers and vouchers are missing.
    pub fn search(&self, q: &str) -> Vec<SearchHit> {
        if q.trim().is_empty() {
            return Vec::new();
        }
        if let Err(e) = self.guard_signed_in() {
            return vec![SearchHit::Unavailable {
                reason: e.to_string(),
            }];
        }
        let mut hits = match &self.cache {
            Cache::Ready(books) => search_books(books, q),
            Cache::Blocked(_) | Cache::Stale => search_catalogue(q),
        };
        if let Some(reason) = self.unavailable_reason() {
            hits.push(SearchHit::Unavailable { reason });
        }
        hits
    }

    /// Why the books are not searchable, or `None` when they are.
    fn unavailable_reason(&self) -> Option<String> {
        match &self.cache {
            Cache::Ready(_) => None,
            Cache::Blocked(unsupported) => {
                Some(format!("{}: {}", unsupported.what, unsupported.reason))
            }
            Cache::Stale => Some(
                "the books need reloading after a saved change; run a command to reload them"
                    .to_owned(),
            ),
        }
    }

    /// Crate-internal access for the Wave 2 extensions in other modules of this crate (bridge
    /// import, GST, banking, maintenance). Reloads first when a saved change left the cache stale.
    ///
    /// Returns the cached books, or `Unsupported` when the store holds a voucher this build cannot
    /// project.
    ///
    /// # Errors
    /// [`ApiError::Store`] when a needed reload fails.
    pub(crate) fn loaded_books(&mut self) -> Result<Outcome<&Books>, ApiError> {
        self.guard_signed_in()?;
        if matches!(self.cache, Cache::Stale) {
            self.reload()?;
        }
        match &self.cache {
            Cache::Ready(books) => Ok(Outcome::Value(books)),
            Cache::Blocked(unsupported) => Ok(Outcome::Unsupported(unsupported.clone())),
            Cache::Stale => Err(ApiError::Stale),
        }
    }

    /// The cached books without reloading, or `Unsupported` / [`ApiError::Stale`] as in
    /// [`Api::report`]. For read-only extensions that take `&self`.
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed.
    pub(crate) fn cached_books(&self) -> Result<Outcome<&Books>, ApiError> {
        self.guard_signed_in()?;
        match &self.cache {
            Cache::Ready(books) => Ok(Outcome::Value(books)),
            Cache::Blocked(unsupported) => Ok(Outcome::Unsupported(unsupported.clone())),
            Cache::Stale => Err(ApiError::Stale),
        }
    }

    /// The company file, for read-only store calls (verify, backup, audit reads).
    pub(crate) fn store(&self) -> &SqliteStore {
        &self.store
    }

    /// The store, for writes outside a command (S23: encrypting the file in place).
    pub(crate) fn store_mut(&mut self) -> &mut SqliteStore {
        &mut self.store
    }

    /// The lock date in force, from the audit log.
    pub(crate) fn lock(&self) -> Option<Date> {
        self.lock
    }

    /// Commits `events` attributed to `actor` with the current clock, then reloads the books.
    /// An empty list commits nothing and returns `None`.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the commit fails (nothing is written) or the reload fails (the
    /// change is saved and the cache is stale).
    pub(crate) fn commit_as(
        &mut self,
        events: &[Event],
        actor: &Actor,
    ) -> Result<Option<CommitReceipt>, ApiError> {
        self.commit_as_with(events, actor, None)
    }

    /// [`Api::commit_as`] with `reason` written in the audit record, when there is one.
    ///
    /// # Errors
    /// As [`Api::commit_as`].
    pub(crate) fn commit_as_with(
        &mut self,
        events: &[Event],
        actor: &Actor,
        reason: Option<String>,
    ) -> Result<Option<CommitReceipt>, ApiError> {
        if events.is_empty() {
            return Ok(None);
        }
        self.guard_change(events, actor)?;
        let mut meta = audit_meta(actor, self.clock);
        meta.reason = reason;
        self.save_or_read_newest(events, &meta)
    }

    /// [`Api::commit_as`] with the current actor and `reason` written in the audit record (the
    /// upgrade of an old company file says why it changed the books).
    ///
    /// # Errors
    /// As [`Api::commit_as`].
    pub(crate) fn commit_with_reason(
        &mut self,
        events: &[Event],
        reason: String,
    ) -> Result<Option<CommitReceipt>, ApiError> {
        if events.is_empty() {
            return Ok(None);
        }
        let mut meta = audit_meta(&self.actor, self.clock);
        meta.reason = Some(reason);
        self.save_or_read_newest(events, &meta)
    }

    /// Saves `events`, which were worked out on the books held. When another writer was first,
    /// nothing is saved, the newest books are read, and the error says to try again.
    fn save_or_read_newest(
        &mut self,
        events: &[Event],
        meta: &AuditMeta,
    ) -> Result<Option<CommitReceipt>, ApiError> {
        match self.save(events, meta) {
            Ok(receipt) => Ok(Some(receipt)),
            Err(e) => {
                if matches!(e, ApiError::Store(StoreError::Moved)) {
                    self.read_newest()?;
                }
                Err(e)
            }
        }
    }

    /// The actor changes are attributed to.
    pub(crate) fn actor(&self) -> &Actor {
        &self.actor
    }

    /// The clock that stamps audit records. Used by the Tally import to find the current
    /// financial year without reading the system clock itself.
    pub(crate) fn clock(&self) -> Clock {
        self.clock
    }

    /// Reloads the cache and the lock date from the store.
    ///
    /// # Errors
    /// [`ApiError::Store`] on a read failure. The cache is then `Stale`.
    pub(crate) fn reload(&mut self) -> Result<(), ApiError> {
        // Read before the books: a record another writer adds in between is then one this copy
        // does not stand at, and the next change is refused and worked out again.
        let at = self.store.head()?;
        let opened = match ledgerly_store::load::open_books(&self.store) {
            Ok(opened) => opened,
            Err(e) => {
                self.cache = Cache::Stale;
                return Err(e.into());
            }
        };
        self.cache = match opened.books {
            Ok(books) => {
                self.numbers = NumberIndex::build(&books);
                Cache::Ready(Box::new(books))
            }
            Err(StoreError::Unsupported { voucher, reason }) => {
                Cache::Blocked(blocked(voucher, &reason))
            }
            Err(e) => {
                self.cache = Cache::Stale;
                return Err(e.into());
            }
        };
        self.journal = opened.journal;
        self.trail = opened.trail;
        self.at = at;
        self.read_journal();
        Ok(())
    }

    /// Reads what another program saved in the file since the books here were read: only the new
    /// records, when the books held can follow them. `true` when there was something.
    ///
    /// # Errors
    /// As [`Api::reload`].
    pub(crate) fn follow_file(&mut self) -> Result<bool, ApiError> {
        let stood_at = self.at;
        if self.store.head()? == stood_at && !matches!(self.cache, Cache::Stale) {
            return Ok(false);
        }
        let mut records = self.store.events(stood_at.seq, FOLLOWED_AT_ONCE)?;
        let known = records
            .first()
            .is_some_and(|r| r.seq == stood_at.seq && r.hash == stood_at.hash);
        if !known || records.len() == FOLLOWED_AT_ONCE {
            self.reload()?;
            return Ok(true);
        }
        records.remove(0);
        let Some(last) = records.last() else {
            self.reload()?;
            return Ok(true);
        };
        let receipt = CommitReceipt {
            seqs: records.iter().map(|r| r.seq).collect(),
            last_hash: last.hash,
        };
        let events: Vec<Event> = records.into_iter().map(|r| r.event).collect();
        self.settle(&events, &receipt)?;
        Ok(true)
    }

    /// Puts `books` in the place of the ones held, with the journal up to record `until`, and
    /// gives what they replaced, for [`Api::put_back`].
    pub(crate) fn put_aside(&mut self, books: Cache, until: EventSeq) -> Aside {
        let journal = self
            .journal
            .iter()
            .filter(|r| r.seq <= until)
            .cloned()
            .collect();
        Aside {
            cache: std::mem::replace(&mut self.cache, books),
            journal: std::mem::replace(&mut self.journal, journal),
        }
    }

    /// Takes the books [`Api::put_aside`] gave as the ones held again.
    pub(crate) fn put_back(&mut self, kept: Aside) {
        self.cache = kept.cache;
        self.journal = kept.journal;
    }

    /// Re-reads what is kept from the journal: the lock date and the security settings.
    fn read_journal(&mut self) {
        self.lock = lock_date(&self.journal);
        self.session.refresh(&self.journal);
    }

    /// The books after `events` were committed: the events applied to the books held, or the file
    /// read again when that cannot give the same books.
    ///
    /// # Errors
    /// As [`Api::reload`].
    pub(crate) fn settle(
        &mut self,
        events: &[Event],
        receipt: &CommitReceipt,
    ) -> Result<(), ApiError> {
        // Another program on the same file may have written before this commit.
        let next = self.at.seq.0.checked_add(1).map(EventSeq);
        let alone = receipt.seqs.first().copied() == next;
        let followed = match &mut self.cache {
            Cache::Ready(books) if alone => {
                // The numbers of each voucher the events change are taken out as the books hold
                // it, and put back as the books hold it after.
                let changed = changed_vouchers(events);
                for id in &changed {
                    if let Some(v) = books.vouchers.get(id) {
                        self.numbers.forget(v, books);
                    }
                }
                let current = matches!(follow(books, events), Ok(Followed::Current));
                if current {
                    for id in &changed {
                        if let Some(v) = books.vouchers.get(id) {
                            self.numbers.note(v, books);
                        }
                    }
                }
                current
            }
            Cache::Ready(_) | Cache::Blocked(_) | Cache::Stale => false,
        };
        if !followed {
            return self.reload();
        }
        for (seq, event) in receipt.seqs.iter().zip(events) {
            self.trail.note(*seq, event);
        }
        if let (Some(first), Some(last)) = (receipt.seqs.first(), receipt.seqs.last()) {
            if events.iter().any(is_journal) {
                let records = match self.store.events(*first, events.len()) {
                    Ok(records) => records,
                    Err(e) => {
                        self.cache = Cache::Stale;
                        return Err(e.into());
                    }
                };
                self.journal
                    .extend(records.into_iter().filter(|r| is_journal(&r.event)));
                self.read_journal();
            }
            self.at = Head {
                seq: *last,
                hash: receipt.last_hash,
            };
        }
        #[cfg(debug_assertions)]
        self.compare_with_the_log()?;
        Ok(())
    }

    /// A debug build reads the whole log after every commit and refuses books that differ from it.
    #[cfg(debug_assertions)]
    fn compare_with_the_log(&mut self) -> Result<(), ApiError> {
        let opened = ledgerly_store::load::open_books(&self.store)?;
        let same = match (&self.cache, &opened.books) {
            (Cache::Ready(held), Ok(books)) => {
                **held == *books && self.numbers == NumberIndex::build(books)
            }
            (Cache::Ready(_) | Cache::Blocked(_) | Cache::Stale, Ok(_) | Err(_)) => false,
        };
        if same
            && self.journal == opened.journal
            && self.trail == opened.trail
            && self.at.seq == opened.last
        {
            return Ok(());
        }
        self.cache = Cache::Stale;
        Err(
            StoreError::Encoding("the books held differ from the log after a commit".to_owned())
                .into(),
        )
    }

    /// The journal and every record about `vouchers`, in sequence order: what the voucher view
    /// and the day book read from the log (round s31). Only those records are read from the
    /// file, where the trail kept beside the books says they are; a copy whose books are stale
    /// reads the whole log.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub(crate) fn records_about(
        &self,
        vouchers: impl IntoIterator<Item = VoucherId>,
    ) -> Result<Vec<AuditRecord>, ApiError> {
        match &self.cache {
            Cache::Ready(_) | Cache::Blocked(_) => {
                crate::records_about::records_about(&self.journal, &self.trail, vouchers, |seq| {
                    crate::records_about::record_at(&self.store, seq)
                })
            }
            Cache::Stale => Ok(read_all(&self.store)?),
        }
    }

    /// The records that are not about a master or a voucher (settings, locks, statements,
    /// matches, returns, documents), oldest first.
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`] while a company with security control waits for a user: the
    /// settings hold salaries, tax details and the assistant's answers. [`ApiError::Store`] when
    /// the log has to be read and cannot be.
    pub(crate) fn journal(&self) -> Result<Cow<'_, [AuditRecord]>, ApiError> {
        self.guard_signed_in()?;
        self.journal_before_sign_in()
    }

    /// [`Api::journal`] for what the file needs before anybody signs in: its own backups and
    /// upgrade. Nothing read with it goes to a screen.
    pub(crate) fn journal_before_sign_in(&self) -> Result<Cow<'_, [AuditRecord]>, ApiError> {
        match &self.cache {
            Cache::Ready(_) | Cache::Blocked(_) => Ok(Cow::Borrowed(&self.journal)),
            Cache::Stale => {
                let mut records = read_all(&self.store)?;
                records.retain(|r| is_journal(&r.event));
                Ok(Cow::Owned(records))
            }
        }
    }
}

/// The vouchers `events` post, alter, cancel or delete, each once.
fn changed_vouchers(events: &[Event]) -> std::collections::BTreeSet<VoucherId> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::VoucherPosted(v)
            | Event::VoucherAltered { after: v, .. }
            | Event::VoucherCancelled { before: v }
            | Event::VoucherDeleted { before: v } => Some(v.id),
            Event::MatchConfirmed(_)
            | Event::MatchRemoved(_)
            | Event::MasterCreated(_)
            | Event::MasterAltered { .. }
            | Event::MasterDeleted(_)
            | Event::SettingChanged { .. }
            | Event::PeriodLocked { .. }
            | Event::StatementImported(_)
            | Event::BankStatementStored { .. }
            | Event::Gstr2bImported { .. }
            | Event::ImsActionRecorded { .. }
            | Event::Gstr3bFiled { .. }
            | Event::DuplicateDismissed { .. }
            | Event::AiActivityRecorded(_)
            | Event::EDocRecorded(_)
            | Event::AiProposalRecorded(_) => None,
        })
        .collect()
}

impl Api {
    /// The voucher numbers the cached books use, for the save checks that work on them.
    pub(crate) fn numbers(&self) -> &NumberIndex {
        &self.numbers
    }
}

impl Api {
    /// The number the screen showed, as the refusal of another number reads it: none for a
    /// Multi-User Auto type, whose screen shows `N<Auto>` and whose number is given when the
    /// voucher is saved ("`1<Auto>` will be saved as 1 in the data",
    /// help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-07; round s38).
    fn shown_number<'a>(&self, shown: Option<&'a str>, events: &[Event]) -> Option<&'a str> {
        let Cache::Ready(books) = &self.cache else {
            return shown;
        };
        let multi_user = events.iter().any(|event| {
            matches!(event, Event::VoucherPosted(v)
            if books.masters.voucher_types.get(&v.type_id).is_some_and(|t| {
                t.numbering.method == ledgerly_model::NumberingMethod::MultiUserAuto
            }))
        });
        shown.filter(|_| !multi_user)
    }
}

/// Refuses `events` when they post a voucher under another number than the one its screen shows.
fn refuse_another_number(shown: Option<&str>, events: &[Event]) -> Result<(), ApiError> {
    let given = events.iter().find_map(|event| {
        if let Event::VoucherPosted(voucher) = event {
            voucher.number.as_deref()
        } else {
            None
        }
    });
    match (shown, given) {
        (Some(shown), Some(given)) if shown != given => Err(ApiError::NumberTaken {
            shown: shown.to_owned(),
            given: given.to_owned(),
        }),
        (Some(_) | None, Some(_) | None) => Ok(()),
    }
}

/// What [`Api::commit_planned`] did.
pub(crate) enum Committed {
    /// The planned events were none: nothing was written.
    Nothing,
    /// The events (the planned ones and the extra ones) were committed with this receipt.
    Saved(Vec<Event>, CommitReceipt),
}

/// Who changes are attributed to until [`Api::set_actor`] is called.
fn default_actor() -> Actor {
    Actor::User(UserId(1))
}

/// The audit metadata of a change made now.
pub(crate) fn audit_meta(actor: &Actor, clock: Clock) -> AuditMeta {
    AuditMeta {
        actor: actor.clone(),
        at: clock.now(),
        reason: None,
        app_version: APP_VERSION.to_owned(),
    }
}

/// The reserved groups and default voucher types of a new company, as master creations.
fn seed_events() -> Vec<Event> {
    reserved_groups()
        .into_iter()
        .map(|group| Event::MasterCreated(MasterSnapshot::Group(group)))
        .chain(
            default_voucher_types()
                .into_iter()
                .map(|kind| Event::MasterCreated(MasterSnapshot::VoucherType(kind))),
        )
        .chain(
            default_godowns()
                .into_iter()
                .map(|godown| Event::MasterCreated(MasterSnapshot::Godown(godown))),
        )
        .collect()
}

/// The unsupported state of a store that holds a voucher it cannot project.
fn blocked(voucher: VoucherId, reason: &str) -> Unsupported {
    Unsupported {
        what: format!("voucher {}", voucher.0),
        reason: format!(
            "{reason}; no figures or changes are computed from the books until this is resolved"
        ),
    }
}
