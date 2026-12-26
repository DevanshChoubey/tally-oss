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
//!   engine's alter, so the lock and every check apply; the number it has here is kept);
//! - No, the default: the voucher in the books is kept as it is and the file's is not posted.
//!
//! The FAQ's duplicate under No ("a duplicate voucher gets created") is for a voucher exported
//! from a company and imported back into the same company. For one "Exported from one company &
//! imported to another company" it says "The voucher gets imported once irrespective of whether
//! the option is Yes or No" (read 2026-11-28), so a file imported again never doubles.
//!
//! A voucher this company exported carries this company's identity for it (round s110). Imported
//! back into this company it is the voucher already here: kept under No, overwritten under Yes.
//! Under No the FAQ's program makes a duplicate; this one does not, since a second copy counts
//! every amount twice.
//!
//! A voucher the file gives no GUID, or one whose GUID is not in the books, may still be there from
//! a file that carried none. One that looks the same as a voucher with no GUID that was in the books
//! before the import (`crate::repeats`) is left out and listed in [`FileImportSummary::repeats`],
//! and [`Api::bring_in_repeats`] posts those the user says are separate vouchers.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use ledgerly_core::{BatchId, Outcome, StockItemId, VoucherId};
use ledgerly_model::{BaseVoucherKind, Batch, Books, StockItem, Voucher};
use ledgerly_store::{Actor, Event};
use ledgerly_tally_bridge::file_import::TVoucher;
use ledgerly_tally_bridge::file_import::{
    Exception, ImportMaster, ImportMasterKind, MasterBehaviour, MasterStep, StockItemPlan,
    VoucherPlan, keep_what_the_file_lacks, master_label, master_step, read_masters, read_vouchers,
    voucher_object, voucher_step, without_note,
};
use ledgerly_tally_bridge::own_gstin::OwnGstins;

use crate::facade::Api;
use crate::import_watch::{refuses_one, stopped};
use crate::repeats::{Repeats, repeat_reason};
use crate::security::{Action, Facility};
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

/// A voucher left out because it looks like one already in the books, kept as the file gave it so
/// that the user can still bring it in ([`Api::bring_in_repeats`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepeatedVoucher {
    /// The voucher in the file and the one in the books it looks like.
    pub note: ImportNote,
    voucher: TVoucher,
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
    /// Vouchers left out because they look like ones that were in the books before the import, and
    /// the file gives no identity that settles it.
    pub repeats: Vec<RepeatedVoucher>,
    /// Vouchers whose number here is not the one the file gives, with both and why.
    pub renumbered: Vec<ImportNote>,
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
        for r in &self.repeats {
            writeln!(f, "  looks like a repeat: {}", r.note)?;
        }
        for note in &self.renumbered {
            writeln!(f, "  another number: {note}")?;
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
            repeats: Vec::new(),
            renumbered: Vec::new(),
            backup: None,
        }
    }

    /// How many changes the import has saved.
    fn saved(&self) -> usize {
        self.created
            .saturating_add(self.altered)
            .saturating_add(self.combined)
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
    /// - [`ApiError::AccessDenied`] when the user's level lets them write nothing it brings in.
    /// - [`ApiError::Store`] when a commit fails or the books cannot be reloaded, before anything
    ///   was imported; after that [`ApiError::ImportStopped`], which counts what stays imported.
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
        self.may_import(what)?;
        let mut summary = FileImportSummary::new(what, path);
        let mut total = 0;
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
                    total = c.items.len();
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
                    total = c.items.len().saturating_add(c.unread.len());
                    for e in c.unread {
                        summary.bridge_exception(e);
                    }
                    self.import_vouchers(&c.items, behaviour, true, &mut summary)
                })
            }
        };
        self.set_actor(saved);
        match result {
            Ok(()) => Ok(Outcome::Value(summary)),
            Err(why) => Err(stopped(why, summary.saved(), total, again(what))),
        }
    }

    /// Refuses an import by a user whose level lets them write nothing of what it brings in, before
    /// any of it goes in. One who may write some of it gets the rest listed, object by object.
    fn may_import(&self, what: XmlImport) -> Result<(), ApiError> {
        let can = |f: Facility| self.may(f, Action::Create) || self.may(f, Action::Alter);
        let any = match what {
            XmlImport::Masters(_) => {
                can(Facility::AccountsMasters) || can(Facility::InventoryMasters)
            }
            XmlImport::Transactions(_) => {
                can(Facility::Vouchers)
                    || self.cached_books()?.value().is_some_and(|b| {
                        let mut types = b.masters.voucher_types.keys();
                        types.any(|t| can(Facility::VoucherType(*t)))
                    })
            }
        };
        if any {
            return Ok(());
        }
        self.guard_facility(
            match what {
                XmlImport::Masters(_) => Facility::AccountsMasters,
                XmlImport::Transactions(_) => Facility::Vouchers,
            },
            Action::Create,
        )
    }

    /// Posts `repeats`, vouchers an import left out as look-alikes, because the user says each is a
    /// voucher of its own. Only these are posted, so nothing else in the file comes in again.
    ///
    /// # Errors
    /// [`ApiError::Store`] as [`Api::import_tally_xml_file`].
    pub fn bring_in_repeats(
        &mut self,
        path: &Path,
        repeats: Vec<RepeatedVoucher>,
    ) -> Result<Outcome<FileImportSummary>, ApiError> {
        if let Outcome::Unsupported(refusal) = self.books()? {
            return Ok(Outcome::Unsupported(refusal));
        }
        let what = XmlImport::default_transactions();
        let mut summary = FileImportSummary::new(what, path);
        let vouchers: Vec<TVoucher> = repeats.into_iter().map(|r| r.voucher).collect();
        let saved = self.actor().clone();
        self.set_actor(import_actor(&saved, self.clock_date()));
        let result =
            self.import_vouchers(&vouchers, VoucherBehaviour::default(), false, &mut summary);
        self.set_actor(saved);
        match result {
            Ok(()) => Ok(Outcome::Value(summary)),
            Err(why) => {
                let total = vouchers.len();
                Err(stopped(why, summary.saved(), total, again(what)))
            }
        }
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
        self.import_begins(masters.len());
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
        self.import_steps();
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

    /// This company's own vouchers, by the identity it exports them with; read only when the file
    /// gives any voucher an identity.
    fn own_vouchers(&self, file: &[TVoucher]) -> Result<BTreeMap<String, VoucherId>, ApiError> {
        if file.iter().all(|v| v.guid.is_none()) {
            return Ok(BTreeMap::new());
        }
        let all = self.voucher_identities()?;
        Ok(all.into_iter().map(|(id, guid)| (guid, id)).collect())
    }

    fn import_vouchers(
        &mut self,
        vouchers: &[TVoucher],
        behaviour: VoucherBehaviour,
        look_for_repeats: bool,
        summary: &mut FileImportSummary,
    ) -> Result<(), ApiError> {
        let own = self.own_vouchers(vouchers)?;
        let mut repeats = match self.books()? {
            Outcome::Value(b) if look_for_repeats => Repeats::of(&b, |v| v.tally.is_none()),
            Outcome::Value(_) | Outcome::Unsupported(_) => Repeats::none(),
        };
        let held: BTreeSet<VoucherId> = match self.books()? {
            Outcome::Value(b) => b.vouchers.keys().copied().collect(),
            Outcome::Unsupported(_) => BTreeSet::new(),
        };
        let before = self.without_gstin()?;
        self.import_begins(vouchers.len());
        let mut gstins = OwnGstins::default();
        let untold = self.cached_books()?.value().map_or_default(|b| {
            ledgerly_tally_bridge::file_import::untold_movements(vouchers, &b.masters)
        });
        for (at, v) in vouchers.iter().enumerate() {
            if let Some(why) = untold.get(&at) {
                summary.exception(voucher_object(v), why.clone());
                self.import_steps();
                continue;
            }
            self.import_voucher(v, behaviour, &own, (&mut repeats, &mut gstins), summary)?;
            self.import_steps();
        }
        self.note_without_notes(vouchers, &held, summary)?;
        let notes = gstins.warnings().into_iter();
        summary
            .warnings
            .extend(notes.map(|w| ImportNote::new(w.place, w.message)));
        let unsaid = self.note_without_gstin(before)?;
        let unsaid = unsaid.map(|note| ImportNote::new("GSTIN".to_owned(), note));
        summary.warnings.extend(unsaid);
        Ok(())
    }

    /// Names each invoice of the file whose tracking number no note in the books has, once every
    /// voucher of the file is in: it moves no stock (round s111). `held` are the vouchers there
    /// before.
    fn note_without_notes(
        &mut self,
        file: &[TVoucher],
        held: &BTreeSet<VoucherId>,
        summary: &mut FileImportSummary,
    ) -> Result<(), ApiError> {
        let Outcome::Value(books) = self.books()? else {
            return Ok(());
        };
        let guids: BTreeSet<&str> = file.iter().filter_map(|v| v.guid.as_deref()).collect();
        let of_file = |v: &Voucher| {
            let guid = v.tally.as_ref().map(|t| t.guid.as_str());
            !held.contains(&v.id) || guid.is_some_and(|g| guids.contains(g))
        };
        let said = without_note(&books.masters, &books.vouchers, of_file);
        summary
            .warnings
            .extend(said.into_iter().map(|(o, n)| ImportNote::new(o, n)));
        Ok(())
    }

    /// Posts one voucher of the file, overwrites the one it is, or lists why neither was done.
    fn import_voucher(
        &mut self,
        v: &TVoucher,
        behaviour: VoucherBehaviour,
        own: &BTreeMap<String, VoucherId>,
        (repeats, gstins): (&mut Repeats, &mut OwnGstins),
        summary: &mut FileImportSummary,
    ) -> Result<(), ApiError> {
        let object = voucher_object(v);
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => {
                summary.exception(object, format!("not supported: {}: {}", u.what, u.reason));
                return Ok(());
            }
        };
        let held = held_voucher(&books, v.guid.as_deref(), own);
        if let Some(b) = held
            && !behaviour.overwrite_same_guid
        {
            summary.ignored = summary.ignored.saturating_add(1);
            let note = ImportNote::new(object, kept_note(b.tally.is_none()));
            summary.ignored_notes.push(note);
            return Ok(());
        }
        // Above a deleted voucher's id that something still names, too ([`crate::taken_ids`]).
        let last = books.vouchers.keys().next_back().map(|id| id.0);
        let last = last.max(self.taken_voucher(&books)?);
        let next = last.map_or(Some(1), |id| id.checked_add(1));
        let Some(id) = held.map(|b| b.id).or(next.map(VoucherId)) else {
            summary.exception(object, "too many vouchers to number".to_owned());
            return Ok(());
        };
        let plan = match voucher_step(v, &books, id) {
            Ok(step) => step,
            Err(e) => {
                summary.bridge_exception(e);
                return Ok(());
            }
        };
        let VoucherPlan {
            mut voucher,
            new_batches,
            enable_batches,
            dropped,
        } = plan;
        let number = v.number.as_deref().map(str::trim).filter(|n| !n.is_empty());
        if held.is_none()
            && let Some(like) = repeats.take(&voucher, number)
        {
            summary.repeats.push(RepeatedVoucher {
                note: ImportNote::new(object, repeat_reason(&books, like)),
                voucher: v.clone(),
            });
            return Ok(());
        }
        let mut dropped = dropped;
        if let Some(existing) = held {
            match keep_what_the_file_lacks(&books.masters, existing, &mut voucher) {
                Ok(notes) => dropped.extend(notes),
                Err(why) => {
                    summary.exception(object, format!("it was not overwritten: {why}"));
                    return Ok(());
                }
            }
        }
        gstins.record(&books.company, &mut voucher, held, || object.clone());
        let not_kept = match (held, number) {
            (None, Some(n)) => keep_number(&books, &mut voucher, n),
            (Some(_), _) | (None, None) => None,
        };
        let steps = voucher_steps(&books, voucher, held, new_batches, enable_batches);
        if self.run_together(&books, steps, &object, summary)? {
            if let Some(n) = number {
                let changed = self.number_changed(id, n, not_kept)?;
                summary
                    .renumbered
                    .extend(changed.map(|note| ImportNote::new(object.clone(), note)));
            }
            summary.warnings.extend(
                dropped
                    .into_iter()
                    .map(|d| ImportNote::new(object.clone(), d)),
            );
        }
        Ok(())
    }

    /// What to say when voucher `id`, `number` in the file, is numbered otherwise here; `why` when
    /// its number was tried and refused.
    fn number_changed(
        &self,
        id: VoucherId,
        number: &str,
        why: Option<String>,
    ) -> Result<Option<String>, ApiError> {
        let here = match self.cached_books()? {
            Outcome::Value(b) => b.vouchers.get(&id).and_then(|v| v.number.clone()),
            Outcome::Unsupported(_) => None,
        };
        let here = here.as_deref().unwrap_or("(no number)");
        if here == number {
            return Ok(None);
        }
        let why = why.unwrap_or_else(|| "its voucher type numbers its own vouchers".to_owned());
        Ok(Some(format!(
            "it is number {number} in the file and number {here} here: {why}"
        )))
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
        let item =
            match command::assign_ids(Command::CreateStockItem(plan.item.clone()), books, None) {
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
            let command = step.command();
            // The guards of the voucher screen (round s110): the engine sees neither the audit log
            // nor what other vouchers rest on.
            match self.import_guards(&command, &staged) {
                Ok(Outcome::Value(removed)) => {
                    events.extend(removed.into_iter().map(Event::MatchRemoved));
                }
                Ok(Outcome::Unsupported(u)) => {
                    summary.exception(
                        object.to_owned(),
                        format!("not supported: {}: {}", u.what, u.reason),
                    );
                    return Ok(false);
                }
                Err(e) if refuses_one(&e) => {
                    summary.exception(object.to_owned(), e.to_string());
                    return Ok(false);
                }
                Err(e) => return Err(e),
            }
            match command::run_imported(command, &staged, self.lock(), None) {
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
            Err(e) if refuses_one(&e) => {
                // The stock was gone through first; what it noted is of a voucher not taken.
                drop(self.take_stock_notes());
                summary.exception(object.to_owned(), e.to_string());
                return Ok(false);
            }
            Err(e) => return Err(e),
        };
        match self.commit_as_with(&events, &actor, reason) {
            Ok(_) => {}
            // A level may refuse one voucher type or a back-dated entry: that voucher is listed and
            // the others go in, as from a sheet (round s110).
            Err(e) if refuses_one(&e) => {
                drop(self.take_stock_notes());
                drop(self.take_credit_notes());
                summary.exception(object.to_owned(), e.to_string());
                return Ok(false);
            }
            Err(e) => return Err(e),
        }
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
            Err(e) if refuses_one(&e) => {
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

/// What importing the same file again does with what a stopped import saved.
fn again(what: XmlImport) -> &'static str {
    match what {
        XmlImport::Masters(MasterBehaviour::CombineOpeningBalance) => {
            "Do not import the same file again with Combine Opening Balances: the openings already \
             added would be added twice"
        }
        XmlImport::Masters(
            MasterBehaviour::IgnoreDuplicates | MasterBehaviour::ModifyWithNewData,
        ) => {
            "Import the same file again for the rest: a master that is in the books is not made twice"
        }
        XmlImport::Transactions(_) => {
            "Import the same file again for the rest: a voucher that is in the books is left out \
             and named"
        }
    }
}

/// The voucher of `books` that a file's voucher with `guid` is: the latest that carries it from
/// another company, or the one this company exports with it (`own`).
fn held_voucher<'a>(
    books: &'a Books,
    guid: Option<&str>,
    own: &BTreeMap<String, VoucherId>,
) -> Option<&'a Voucher> {
    let guid = guid?;
    books.vouchers.values().rfind(|b| match &b.tally {
        Some(t) => t.guid == guid,
        None => own.get(guid) == Some(&b.id),
    })
}

/// Gives a new `voucher` the file's `number` when it is a sales invoice, a credit note or a debit
/// note, and says why not when the engine refuses it.
///
/// The import FAQ has an automatic voucher type number what it imports
/// (<https://help.tallysolutions.com/import-data-faq/>, "How are Voucher Numbers imported?", read
/// 2026-12-21), and every other type follows it. These three are documents already issued: "a
/// consecutive serial number not exceeding sixteen characters ... unique for a financial year" is a
/// particular of a tax invoice (CGST Rules, rule 46(b)) and, in the same words, of a credit or debit
/// note under section 34 (rule 53(1A)(c)); both read 2026-12-21 in
/// <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, the rules as amended to
/// 1 June 2021. GSTR-1 reports the number, and the copy the customer holds shows it. A new number
/// would make all three wrong, so the law comes before the FAQ.
fn keep_number(books: &Books, voucher: &mut Voucher, number: &str) -> Option<String> {
    let base = books.masters.voucher_types.get(&voucher.type_id)?.base;
    let issued = matches!(
        base,
        BaseVoucherKind::Sales | BaseVoucherKind::CreditNote | BaseVoucherKind::DebitNote
    );
    if voucher.number.is_some() || !issued {
        return None;
    }
    voucher.number = Some(number.into());
    let refused = ledgerly_engine::vouchers::check_new_number(voucher, books).err()?;
    voucher.number = None;
    Some(format!("the file's number cannot be used ({refused})"))
}

/// Why a voucher whose identity is in the books was not posted; `ours` when it was entered here.
fn kept_note(ours: bool) -> &'static str {
    if ours {
        "this company exported this voucher and still has it; with overwrite off the one in the \
         books is kept as it is"
    } else {
        "a voucher with the same GUID was imported before; a voucher from another company is \
         imported once, and with overwrite off the one in the books is kept as it is"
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
            // This company's own voucher stays its own: it does not become another program's.
            if existing.tally.is_none() {
                voucher.tally = None;
            }
            // An automatic number is the books' own; the overwrite keeps it.
            if voucher.number.is_none() {
                voucher.number.clone_from(&existing.number);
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
