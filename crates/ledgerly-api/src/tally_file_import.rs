//! Import masters or transactions from an XML file in the other program's import form into the
//! open company (S22).
//!
//! [`Api::import_tally_xml_file`] follows the import screen of
//! <https://help.tallysolutions.com/import-data-from-xml-or-json/> (read 2026-11-27): masters or
//! transactions, a file path, and for masters the behaviour when a master already exists. Every
//! object is one change run through the engine and committed on its own, attributed to an import
//! job (`Actor::Import`), so the period lock and every voucher check apply. An object the engine
//! refuses, or that cannot be read or resolved, is an exception: it is listed with its reason and
//! the import goes on with the next object (the getting-started page's "Record Exceptions and
//! Import", <https://help.tallysolutions.com/getting-started-with-importing-data-into-tallyprime/>).
//!
//! Masters are imported by kind so that each comes after the masters it names: groups, units
//! (a compound unit after its units), stock groups, godowns, cost categories, cost centres, stock
//! items, ledgers, voucher types; within a kind, parents first. So a file may list a master
//! before the masters it names. A stock item's openings in named batches, and the batches a
//! voucher receives stock into, are committed together with the item or the voucher. Vouchers
//! are posted in file order. A voucher whose `GUID` is already in the books
//! follows "Overwrite voucher when a voucher with same GUID exists"
//! (<https://help.tallysolutions.com/import-data-faq/>, read 2026-11-27; [`VoucherBehaviour`]):
//! - Yes: "the existing voucher gets overwritten" (the latest one with that GUID, through the
//!   engine's alter, so the lock and every check apply; an automatic number is kept);
//! - No, the default: the voucher in the books is kept as it is and the file's is not posted.
//!
//! The FAQ's duplicate under No ("a duplicate voucher gets created") is for a voucher exported
//! from a company and imported back into the same company. For one "Exported from one company &
//! imported to another company" it says "The voucher gets imported once irrespective of whether
//! the option is Yes or No" (read 2026-11-28). This app writes no GUID of its own on a voucher, so
//! every voucher with a GUID came from another company, and a file imported again never doubles.

use std::fmt;
use std::path::{Path, PathBuf};

use ledgerly_core::{BatchId, Outcome, StockItemId, VoucherId};
use ledgerly_model::{Batch, Books, StockItem, Voucher};
use ledgerly_store::Actor;
use ledgerly_tally_bridge::file_import::{
    Exception, ImportMaster, ImportMasterKind, MasterBehaviour, MasterStep, StockItemPlan,
    VoucherPlan, master_label, master_step, read_masters, read_vouchers, voucher_object,
    voucher_step,
};

use crate::facade::Api;
use crate::{ApiError, Command, command};

/// What to import from the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XmlImport {
    /// Masters (groups, ledgers), treating a master that exists as the behaviour says.
    Masters(MasterBehaviour),
    /// Transactions (vouchers); their masters must be in the company already.
    Transactions(VoucherBehaviour),
}

impl XmlImport {
    /// Transactions with the default configuration: overwrite off.
    #[must_use]
    pub const fn default_transactions() -> Self {
        Self::Transactions(VoucherBehaviour {
            overwrite_same_guid: false,
        })
    }
}

/// The import configuration for transactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VoucherBehaviour {
    /// "Overwrite voucher when a voucher with same GUID exists"
    /// (<https://help.tallysolutions.com/import-data-faq/>, read 2026-11-28). Yes: the voucher in
    /// the books with the file voucher's GUID is overwritten. No (the default): it is kept as it
    /// is and the file's voucher is ignored, since a voucher from another company "gets imported
    /// once" (see the module docs).
    pub overwrite_same_guid: bool,
}

/// The folder, beside the company file, that backups go into when no backup folder is stored.
pub const BACKUP_FOLDER: &str = "Backups";

/// One object that was not imported, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportException {
    /// The object, such as `ledger 'Kumar Textiles'`.
    pub object: String,
    /// Why it was not imported.
    pub reason: String,
}

/// A note on one object of the file: an object left as it was, or a field read but not imported.
/// The object and the note are kept apart so a screen can show them in two columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportNote {
    /// The object or place, such as `ledger 'Kumar Textiles'`,
    /// `Sales voucher SO-12 dated 2026-10-05` or `offset 120`.
    pub object: String,
    /// What happened to it.
    pub note: String,
}

impl ImportNote {
    fn new(object: impl Into<String>, note: impl Into<String>) -> Self {
        Self {
            object: object.into(),
            note: note.into(),
        }
    }
}

impl fmt::Display for ImportNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.object, self.note)
    }
}

/// What a file import did, for the user to read. Every exception is listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileImportSummary {
    /// What was imported.
    pub what: XmlImport,
    /// The file read.
    pub path: PathBuf,
    /// Objects created.
    pub created: usize,
    /// Existing masters altered (Modify with New Data), or vouchers overwritten (same GUID).
    pub altered: usize,
    /// Existing ledgers whose opening balance was added to (Combine Opening Balance).
    pub combined: usize,
    /// Objects left as they were, each with its reason in `ignored_notes`.
    pub ignored: usize,
    /// Objects not imported: the length of `exceptions`.
    pub errors: usize,
    /// Every object not imported: masters in file order, vouchers in the order met.
    pub exceptions: Vec<ImportException>,
    /// Every object ignored, with why.
    pub ignored_notes: Vec<ImportNote>,
    /// Fields that were read but not imported, and the reader's warnings, each with its object
    /// or place in the file.
    pub warnings: Vec<ImportNote>,
    /// The backup of the company taken before the import, when one was asked for
    /// ([`Api::back_up_and_import_tally_xml_file`]).
    pub backup: Option<PathBuf>,
}

impl fmt::Display for FileImportSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{}: created {}, altered {}, combined {}, ignored {}, errors {}",
            self.path.display(),
            self.created,
            self.altered,
            self.combined,
            self.ignored,
            self.errors
        )?;
        for e in &self.exceptions {
            writeln!(f, "  exception: {}: {}", e.object, e.reason)?;
        }
        for note in &self.ignored_notes {
            writeln!(f, "  ignored: {note}")?;
        }
        Ok(())
    }
}

impl FileImportSummary {
    fn new(what: XmlImport, path: &Path) -> Self {
        Self {
            what,
            path: path.to_owned(),
            created: 0,
            altered: 0,
            combined: 0,
            ignored: 0,
            errors: 0,
            exceptions: Vec::new(),
            ignored_notes: Vec::new(),
            warnings: Vec::new(),
            backup: None,
        }
    }

    fn exception(&mut self, object: String, reason: String) {
        self.errors = self.errors.saturating_add(1);
        self.exceptions.push(ImportException { object, reason });
    }

    fn bridge_exception(&mut self, e: Exception) {
        self.exception(e.object, e.reason);
    }
}

/// What one change came to.
#[derive(Clone, Copy)]
enum Applied {
    Created,
    Altered,
    Combined,
}

impl Api {
    /// Takes a backup of the company, then imports the file as
    /// [`Api::import_tally_xml_file`] does. The import screen asks whether to take one first:
    /// "Select Yes to take a backup of the company data before importing"
    /// (<https://help.tallysolutions.com/import-data-from-xml-or-json/>, read 2026-11-27). The
    /// backup goes into the company's backup folder ([`Api::backup_folder`]: the one stored on
    /// the backup screen, else the `Backups` folder beside the company file, [`BACKUP_FOLDER`];
    /// the help names no folder), never collides with another backup's name, and its path is in
    /// [`FileImportSummary::backup`].
    ///
    /// # Errors
    /// [`ApiError::Store`] when the backup cannot be written or does not verify: nothing is
    /// imported. Then as [`Api::import_tally_xml_file`].
    pub fn back_up_and_import_tally_xml_file(
        &mut self,
        what: XmlImport,
        path: &Path,
    ) -> Result<Outcome<FileImportSummary>, ApiError> {
        let backup = self.back_up_now()?;
        Ok(self.import_tally_xml_file(what, path)?.map(|mut summary| {
            summary.backup = Some(backup);
            summary
        }))
    }

    /// Imports the masters or transactions in the XML file at `path` into the open company. See
    /// the module docs for the rules.
    ///
    /// # Errors
    /// - [`ApiError::FileImport`] when the file cannot be read or is not a readable XML document;
    ///   nothing is imported.
    /// - [`ApiError::Store`] when a commit fails or the books cannot be reloaded. The objects
    ///   committed before it stay imported.
    pub fn import_tally_xml_file(
        &mut self,
        what: XmlImport,
        path: &Path,
    ) -> Result<Outcome<FileImportSummary>, ApiError> {
        let failed = |reason: String| ApiError::FileImport {
            path: path.to_owned(),
            reason,
        };
        let bytes = std::fs::read(path).map_err(|e| failed(e.to_string()))?;
        if let Outcome::Unsupported(refusal) = self.books()? {
            return Ok(Outcome::Unsupported(refusal));
        }
        let mut summary = FileImportSummary::new(what, path);
        let saved = self.actor().clone();
        let job = import_actor(&saved, self.clock_date());
        self.set_actor(job);
        let result = match what {
            XmlImport::Masters(behaviour) => {
                let contents = read_masters(&bytes).map_err(failed);
                contents.and_then(|c| {
                    summary.warnings.extend(
                        c.warnings
                            .into_iter()
                            .map(|w| ImportNote::new(format!("offset {}", w.offset), w.message)),
                    );
                    self.import_masters(&c.items, behaviour, &mut summary)
                })
            }
            XmlImport::Transactions(behaviour) => {
                let contents = read_vouchers(&bytes).map_err(failed);
                contents.and_then(|c| {
                    summary.warnings.extend(
                        c.warnings
                            .into_iter()
                            .map(|w| ImportNote::new(format!("offset {}", w.offset), w.message)),
                    );
                    self.import_vouchers(&c.items, behaviour, &mut summary)
                })
            }
        };
        self.set_actor(saved);
        result.map(|()| Outcome::Value(summary))
    }

    fn import_masters(
        &mut self,
        masters: &[ImportMaster],
        behaviour: MasterBehaviour,
        summary: &mut FileImportSummary,
    ) -> Result<(), ApiError> {
        // A master is imported after the masters it names: kinds in this order, and within a
        // kind, a master whose parent (or a compound unit's units) the file still has to create
        // waits for the next pass.
        for kind in MASTER_ORDER {
            let mut pending: Vec<&ImportMaster> =
                masters.iter().filter(|m| m.kind == kind).collect();
            loop {
                let before = pending.len();
                let mut waiting = Vec::new();
                for m in pending {
                    if self.waits_for(m)? {
                        waiting.push(m);
                    } else {
                        self.import_master(m, behaviour, summary)?;
                    }
                }
                if waiting.is_empty() {
                    break;
                }
                if waiting.len() == before {
                    // No progress: the rest name masters that are not there and become
                    // exceptions.
                    for m in waiting {
                        self.import_master(m, behaviour, summary)?;
                    }
                    break;
                }
                pending = waiting;
            }
        }
        // Kinds are imported out of file order; the exceptions are listed in file order.
        let position = |object: &str| masters.iter().position(|m| master_label(m) == object);
        summary
            .exceptions
            .sort_by_key(|e| position(&e.object).unwrap_or(usize::MAX));
        Ok(())
    }

    /// Whether `m` names a master of its own kind that the books do not have yet: its parent,
    /// or a compound unit's units. A master that exists already never waits.
    fn waits_for(&self, m: &ImportMaster) -> Result<bool, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(_) => return Ok(false),
        };
        let masters = &books.masters;
        let key = |t: &str| {
            t.chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
                .trim()
                .to_lowercase()
        };
        let parent = m.parent.as_deref().map(key).filter(|p| !p.is_empty());
        let has = |names: Vec<&String>, name: &str| names.into_iter().any(|n| key(n) == name);
        let me = key(&m.name);
        Ok(match m.kind {
            ImportMasterKind::Group => {
                !has(masters.groups.values().map(|g| &g.name).collect(), &me)
                    && parent.is_some_and(|p| {
                        p != "primary"
                            && !has(masters.groups.values().map(|g| &g.name).collect(), &p)
                    })
            }
            ImportMasterKind::StockGroup => {
                !has(
                    masters.stock_groups.values().map(|g| &g.name).collect(),
                    &me,
                ) && parent.is_some_and(|p| {
                    p != "primary"
                        && !has(masters.stock_groups.values().map(|g| &g.name).collect(), &p)
                })
            }
            ImportMasterKind::Godown => {
                !has(masters.godowns.values().map(|g| &g.name).collect(), &me)
                    && parent.is_some_and(|p| {
                        p != "primary"
                            && !has(masters.godowns.values().map(|g| &g.name).collect(), &p)
                    })
            }
            ImportMasterKind::CostCentre => {
                !has(
                    masters.cost_centres.values().map(|c| &c.name).collect(),
                    &me,
                ) && parent.is_some_and(|p| {
                    p != "primary"
                        && !has(masters.cost_centres.values().map(|c| &c.name).collect(), &p)
                })
            }
            ImportMasterKind::Unit => {
                !has(masters.units.values().map(|u| &u.symbol).collect(), &me)
                    && ["BASEUNITS", "ADDITIONALUNITS"].iter().any(|tag| {
                        m.extra
                            .iter()
                            .find(|e| e.name == *tag)
                            .map(|e| key(&e.text))
                            .filter(|u| !u.is_empty())
                            .is_some_and(|u| {
                                !has(masters.units.values().map(|x| &x.symbol).collect(), &u)
                            })
                    })
            }
            ImportMasterKind::Ledger
            | ImportMasterKind::StockItem
            | ImportMasterKind::CostCategory
            | ImportMasterKind::VoucherType => false,
        })
    }

    fn import_master(
        &mut self,
        m: &ImportMaster,
        behaviour: MasterBehaviour,
        summary: &mut FileImportSummary,
    ) -> Result<(), ApiError> {
        let object = master_label(m);
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => {
                summary.exception(object, format!("not supported: {}: {}", u.what, u.reason));
                return Ok(());
            }
        };
        let plan = match master_step(m, &books.masters, behaviour, Some(books.company.state)) {
            Ok(plan) => plan,
            Err(e) => {
                summary.bridge_exception(e);
                return Ok(());
            }
        };
        let (command, applied) = match plan.step {
            MasterStep::CreateStockItem(item) => {
                return self.create_stock_item(&books, &item, object, plan.dropped, summary);
            }
            MasterStep::Ignore(why) => {
                summary.ignored = summary.ignored.saturating_add(1);
                summary.warnings.extend(
                    plan.dropped
                        .into_iter()
                        .map(|d| ImportNote::new(object.clone(), d)),
                );
                summary.ignored_notes.push(ImportNote::new(object, why));
                return Ok(());
            }
            MasterStep::CreateGroup(g) => (Command::CreateGroup(g), Applied::Created),
            MasterStep::AlterGroup(g) => (Command::AlterGroup(g), Applied::Altered),
            MasterStep::CreateLedger(l) => (Command::CreateLedger(l), Applied::Created),
            MasterStep::AlterLedger { ledger, combined } => (
                Command::AlterLedger(ledger),
                if combined {
                    Applied::Combined
                } else {
                    Applied::Altered
                },
            ),
            MasterStep::CreateUnit(u) => (Command::CreateUnit(u), Applied::Created),
            MasterStep::AlterUnit(u) => (Command::AlterUnit(u), Applied::Altered),
            MasterStep::CreateStockGroup(g) => (Command::CreateStockGroup(g), Applied::Created),
            MasterStep::AlterStockGroup(g) => (Command::AlterStockGroup(g), Applied::Altered),
            MasterStep::CreateGodown(g) => (Command::CreateGodown(g), Applied::Created),
            MasterStep::AlterGodown(g) => (Command::AlterGodown(g), Applied::Altered),
            MasterStep::CreateCostCategory(c) => (Command::CreateCostCategory(c), Applied::Created),
            MasterStep::AlterCostCategory(c) => (Command::AlterCostCategory(c), Applied::Altered),
            MasterStep::CreateCostCentre(c) => (Command::CreateCostCentre(c), Applied::Created),
            MasterStep::AlterCostCentre(c) => (Command::AlterCostCentre(c), Applied::Altered),
            MasterStep::AlterStockItem(i) => (Command::AlterStockItem(i), Applied::Altered),
            MasterStep::CreateVoucherType(vt) => (Command::CreateVoucherType(vt), Applied::Created),
        };
        if self.run(command, object.clone(), applied, summary)? {
            summary.warnings.extend(
                plan.dropped
                    .into_iter()
                    .map(|d| ImportNote::new(object.clone(), d)),
            );
        }
        Ok(())
    }

    fn import_vouchers(
        &mut self,
        vouchers: &[ledgerly_tally_bridge::file_import::TVoucher],
        behaviour: VoucherBehaviour,
        summary: &mut FileImportSummary,
    ) -> Result<(), ApiError> {
        for v in vouchers {
            let object = voucher_object(v);
            let books = match self.books()? {
                Outcome::Value(b) => b,
                Outcome::Unsupported(u) => {
                    summary.exception(object, format!("not supported: {}: {}", u.what, u.reason));
                    continue;
                }
            };
            let same_guid: Vec<&Voucher> = match v.guid.as_deref() {
                Some(guid) => books
                    .vouchers
                    .values()
                    .filter(|b| b.tally.as_ref().is_some_and(|t| t.guid == guid))
                    .collect(),
                None => Vec::new(),
            };
            let target = match (behaviour.overwrite_same_guid, same_guid.last()) {
                (_, None) => None,
                (true, Some(last)) => Some(*last),
                (false, Some(_)) => {
                    summary.ignored = summary.ignored.saturating_add(1);
                    summary.ignored_notes.push(ImportNote::new(
                        object,
                        "a voucher with the same GUID was imported before; a voucher from another \
                         company is imported once, and with overwrite off the one in the books is \
                         kept as it is",
                    ));
                    continue;
                }
            };
            let id = if let Some(existing) = target {
                existing.id
            } else {
                let next = books
                    .vouchers
                    .keys()
                    .next_back()
                    .map_or(Some(1), |id| id.0.checked_add(1));
                let Some(next) = next else {
                    summary.exception(object, "too many vouchers to number".to_owned());
                    continue;
                };
                VoucherId(next)
            };
            let plan = match voucher_step(v, &books, id) {
                Ok(step) => step,
                Err(e) => {
                    summary.bridge_exception(e);
                    continue;
                }
            };
            let VoucherPlan {
                voucher,
                new_batches,
                enable_batches,
                dropped,
            } = plan;
            let steps = voucher_steps(&books, voucher, target, new_batches, enable_batches);
            if self.run_together(&books, steps, &object, summary)? {
                summary.warnings.extend(
                    dropped
                        .into_iter()
                        .map(|d| ImportNote::new(object.clone(), d)),
                );
            }
        }
        Ok(())
    }

    /// Creates a stock item, then the batches of its openings and the item with those openings,
    /// in one commit.
    fn create_stock_item(
        &mut self,
        books: &Books,
        plan: &StockItemPlan,
        object: String,
        dropped: Vec<String>,
        summary: &mut FileImportSummary,
    ) -> Result<(), ApiError> {
        let item = match command::assign_ids(Command::CreateStockItem(plan.item.clone()), books) {
            Ok(Command::CreateStockItem(item)) => item,
            Ok(other) => {
                summary.exception(object, format!("the item was numbered as {other:?}"));
                return Ok(());
            }
            Err(e) => {
                summary.exception(object, e.to_string());
                return Ok(());
            }
        };
        let mut steps = vec![(Staged::CreateStockItem(item.clone()), Applied::Created)];
        if plan.has_batch_openings() {
            let first = books
                .masters
                .batches
                .keys()
                .next_back()
                .map_or(Some(1), |b| b.0.checked_add(1));
            let Some(first) = first else {
                summary.exception(object, "the batch ids have run out".to_owned());
                return Ok(());
            };
            let (batches, after) = match plan.after_create(&item, BatchId(first)) {
                Ok(x) => x,
                Err(e) => {
                    summary.bridge_exception(e);
                    return Ok(());
                }
            };
            steps.extend(
                batches
                    .into_iter()
                    .map(|b| (Staged::CreateBatch(b), Applied::Created)),
            );
            steps.push((Staged::AlterStockItem(after), Applied::Altered));
        }
        if self.run_together(books, steps, &object, summary)? {
            summary.warnings.extend(
                dropped
                    .into_iter()
                    .map(|d| ImportNote::new(object.clone(), d)),
            );
        }
        Ok(())
    }

    /// Runs `steps` in order, each against the books as the steps before it leave them, and
    /// commits all their changes together; a refusal of any one is an exception for `object` and
    /// commits none. Counts each step and returns whether they were committed.
    fn run_together(
        &mut self,
        books: &Books,
        steps: Vec<(Staged, Applied)>,
        object: &str,
        summary: &mut FileImportSummary,
    ) -> Result<bool, ApiError> {
        let mut staged = books.clone();
        let mut events = Vec::new();
        let mut applied = Vec::new();
        let mut gst_warnings = Vec::new();
        for (step, counted) in steps {
            match command::run_imported(step.command(), &staged, self.lock(), None) {
                Ok((Outcome::Value(mut more), warning)) => {
                    events.append(&mut more);
                    gst_warnings.extend(warning);
                }
                Ok((Outcome::Unsupported(u), _)) => {
                    summary.exception(
                        object.to_owned(),
                        format!("not supported: {}: {}", u.what, u.reason),
                    );
                    return Ok(false);
                }
                Err(e) => {
                    summary.exception(object.to_owned(), e.to_string());
                    return Ok(false);
                }
            }
            step.stage(&mut staged);
            applied.push(counted);
        }
        let actor = self.actor().clone();
        let reason = match self.save_gates(&events, &actor) {
            Ok(reason) => reason,
            Err(e @ ApiError::CreditLimit(_)) => {
                // The stock was gone through first; what it noted is of a voucher not taken.
                drop(self.take_stock_notes());
                summary.exception(object.to_owned(), e.to_string());
                return Ok(false);
            }
            Err(e) => return Err(e),
        };
        self.commit_as_with(&events, &actor, reason)?;
        self.note_passed(object, summary);
        summary.warnings.extend(
            gst_warnings
                .into_iter()
                .map(|w| ImportNote::new(object.to_owned(), w)),
        );
        for counted in applied {
            let counter = match counted {
                Applied::Created => &mut summary.created,
                Applied::Altered => &mut summary.altered,
                Applied::Combined => &mut summary.combined,
            };
            *counter = counter.saturating_add(1);
        }
        Ok(true)
    }

    /// Runs one change and counts it; a refusal becomes an exception. Returns whether it was
    /// committed.
    fn run(
        &mut self,
        command: Command,
        object: String,
        applied: Applied,
        summary: &mut FileImportSummary,
    ) -> Result<bool, ApiError> {
        match self.execute(command) {
            Ok(Outcome::Value(_)) => {
                self.note_passed(&object, summary);
                let counter = match applied {
                    Applied::Created => &mut summary.created,
                    Applied::Altered => &mut summary.altered,
                    Applied::Combined => &mut summary.combined,
                };
                *counter = counter.saturating_add(1);
                Ok(true)
            }
            Ok(Outcome::Unsupported(u)) => {
                summary.exception(object, format!("not supported: {}: {}", u.what, u.reason));
                Ok(false)
            }
            Err(e @ (ApiError::Engine(_) | ApiError::CreditLimit(_))) => {
                drop(self.take_stock_notes());
                summary.exception(object, e.to_string());
                Ok(false)
            }
            Err(other) => Err(other),
        }
    }

    /// Lists what importing `object` did to its party's credit limit and to the stock.
    fn note_passed(&mut self, object: &str, summary: &mut FileImportSummary) {
        summary.warnings.extend(
            self.take_credit_notes()
                .into_iter()
                .chain(self.take_stock_notes())
                .map(|note| ImportNote::new(object.to_owned(), note)),
        );
    }
}

/// Masters kinds in import order: each kind names only kinds before it.
const MASTER_ORDER: [ImportMasterKind; 9] = [
    ImportMasterKind::Group,
    ImportMasterKind::Unit,
    ImportMasterKind::StockGroup,
    ImportMasterKind::Godown,
    ImportMasterKind::CostCategory,
    ImportMasterKind::CostCentre,
    ImportMasterKind::StockItem,
    ImportMasterKind::Ledger,
    ImportMasterKind::VoucherType,
];

/// A change committed together with others (see [`Api::run_together`]), with its ids set.
enum Staged {
    CreateStockItem(StockItem),
    AlterStockItem(StockItem),
    CreateBatch(Batch),
    PostVoucher(Voucher),
    AlterVoucher(Voucher),
}

impl Staged {
    fn command(&self) -> Command {
        match self {
            Self::CreateStockItem(i) => Command::CreateStockItem(i.clone()),
            Self::AlterStockItem(i) => Command::AlterStockItem(i.clone()),
            Self::CreateBatch(b) => Command::CreateBatch(b.clone()),
            Self::PostVoucher(v) => Command::PostVoucher(v.clone()),
            Self::AlterVoucher(v) => Command::AlterVoucher(v.clone()),
        }
    }

    /// Applies the change to `books`, as the commit would, so the next step is checked against
    /// it. Every step carries its ids; a voucher is always the last step.
    fn stage(&self, books: &mut Books) {
        match self {
            Self::CreateStockItem(i) | Self::AlterStockItem(i) => {
                books.masters.stock_items.insert(i.id, i.clone());
            }
            Self::CreateBatch(b) => {
                books.masters.batches.insert(b.id, b.clone());
            }
            Self::PostVoucher(_) | Self::AlterVoucher(_) => {}
        }
    }
}

/// The changes that import a voucher, in order: items to keep in batches and the batches the
/// voucher receives stock into first, committed with the voucher or not at all; then the voucher,
/// posted, or overwriting `target`.
fn voucher_steps(
    books: &Books,
    mut voucher: Voucher,
    target: Option<&Voucher>,
    new_batches: Vec<Batch>,
    enable_batches: Vec<StockItemId>,
) -> Vec<(Staged, Applied)> {
    let mut steps = Vec::new();
    for item in enable_batches {
        if let Some(i) = books.masters.stock_items.get(&item) {
            let mut after = i.clone();
            after.batches_enabled = true;
            steps.push((Staged::AlterStockItem(after), Applied::Altered));
        }
    }
    steps.extend(
        new_batches
            .into_iter()
            .map(|b| (Staged::CreateBatch(b), Applied::Created)),
    );
    steps.push(match target {
        Some(existing) => {
            // An automatic number is the books' own; the overwrite keeps it.
            if voucher.number.is_none() {
                voucher.number.clone_from(&existing.number);
                voucher.rare.series.clone_from(&existing.rare.series);
            }
            // The file's Price Level is not read (round s25), so the one saved here is kept.
            if voucher.rare.price_level.is_none() {
                voucher
                    .rare
                    .price_level
                    .clone_from(&existing.rare.price_level);
            }
            // Nor is what a delivery note's goods move for (round s94): the one saved is kept.
            if voucher.rare.delivery_purpose.is_none() && existing.rare.delivery_purpose.is_some() {
                voucher.rare.delivery_purpose = existing.rare.delivery_purpose;
            }
            // Nor is the e-commerce operator of a sale (round s99): the one saved is kept.
            if voucher.rare.ecommerce.is_none() && existing.rare.ecommerce.is_some() {
                voucher.rare.ecommerce = existing.rare.ecommerce;
            }
            // Nor is the day a supplier's bill was accepted (round s110): the one saved is kept.
            if voucher.rare.acceptance_date.is_none() && existing.rare.acceptance_date.is_some() {
                voucher.rare.acceptance_date = existing.rare.acceptance_date;
            }
            // Nor is it said that a debit note was raised on a customer (round s105): kept while
            // the voucher is still of the type it was stated on.
            if existing.rare.customer_debit_note && voucher.type_id == existing.type_id {
                voucher.rare.customer_debit_note = true;
            }
            (Staged::AlterVoucher(voucher), Applied::Altered)
        }
        None => (Staged::PostVoucher(voucher), Applied::Created),
    });
    steps
}

/// The import job acting for whoever runs the import.
fn import_actor(actor: &Actor, today: ledgerly_core::Date) -> Actor {
    let on_behalf_of = match actor.clone() {
        Actor::User(user) => user,
        Actor::Import { on_behalf_of, .. } | Actor::Assistant { on_behalf_of, .. } => on_behalf_of,
    };
    Actor::Import {
        job: format!("xml-file-import {today}"),
        on_behalf_of,
    }
}
