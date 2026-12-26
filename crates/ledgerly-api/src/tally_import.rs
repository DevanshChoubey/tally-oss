//! Import from a running Tally into the open company file (spec 6.7, flagship import). **Card W3**
//! implements this module.
//!
//! [`Api::import_tally_http`] pulls the whole voucher history of a Tally company over HTTP,
//! maps it with `ledgerly_tally_bridge::import`, and commits the events in one change attributed to
//! an import job (`Actor::Import`). The raw Tally responses are kept first, in a folder beside the
//! company file named after it with `.tally-capture` appended.
//!
//! # Target company
//!
//! The import only goes into a company that holds exactly what [`Api::create`] seeds: the reserved
//! groups, the default voucher types and Main Location, and nothing else, with no period locked.
//! A company made by [`Api::create_company`] also holds its untouched predefined Cash and
//! Profit & Loss A/c ledgers; the export's own Cash takes the first's place and the second is kept
//! (see `in_place_of_predefined`).
//! Any other company is refused with `Outcome::Unsupported` before Tally is contacted.
//!
//! # Pull again
//!
//! [`Api::repull_tally_http`] pulls the same company again into books that were pulled from it
//! before (books that hold the other program's GUIDs). The export is matched to the books by GUID
//! and only what changed is committed (`ledgerly_tally_bridge::repull` has the rules): the same
//! export pulled twice commits nothing. A backup of the company is taken first, into the
//! `Backups` folder beside the company file, when there is anything to commit. Books with no
//! GUID (never pulled) are refused before the other program is contacted.
//!
//! # Vouchers left out
//!
//! A voucher that cannot be taken does not stop an import or a pull again (round s111): it is in
//! [`ImportSummary::left_out`] with its reason, and the summary says first that the books are not
//! complete. `ledgerly_tally_bridge::left_out` has the rules. The check against the other program's
//! figures compares its balances with these books as they are, so it shows what is missing.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

use ledgerly_core::{CancelToken, Date, LedgerId, Outcome, Period, Unsupported};
use ledgerly_model::seed_godowns::default_godowns;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_ledgers::predefined_ledgers;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Books, Godown, Group, Ledger, MasterSnapshot, ReservedGroup, ReservedLedger, VoucherType,
};
use ledgerly_store::{Actor, Event};
use ledgerly_tally_bridge::discover::{BridgeError, list_companies};
use ledgerly_tally_bridge::import::{
    ImportCounts, ImportError, ImportWarning, ImportedTally, Onto, import_company_watched,
    import_export_file_above, import_range_through, repull_company_watched, repull_export_file,
};
use ledgerly_tally_bridge::left_out::LeftOutVoucher;
use ledgerly_tally_bridge::pull::{PullError, PullWatch};
use ledgerly_tally_bridge::repull::{books_after, holds_guids};
use ledgerly_tally_bridge::transport::HttpTransport;
use ledgerly_tally_bridge::{TallyTransport, TransportError};

use crate::ApiError;
use crate::command::Command;
use crate::facade::Api;
use crate::import_watch::refuses_one;

/// Suffix of the folder that keeps the raw Tally responses, beside the company file.
const CAPTURE_SUFFIX: &str = ".tally-capture";

/// What a Tally import brought in, for the user to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSummary {
    /// Name of the Tally company that was read.
    pub company: String,
    /// The voucher period asked of Tally (inclusive). Vouchers outside it are not in the import.
    pub period: Period,
    /// Masters read from Tally, by kind (`group`, `ledger`, `voucher type`, ...).
    pub masters: BTreeMap<&'static str, usize>,
    /// Vouchers read from Tally, by Tally voucher type name.
    pub vouchers: BTreeMap<String, usize>,
    /// Voucher date windows accepted from Tally.
    pub voucher_windows: usize,
    /// Events committed to the company file.
    pub events: usize,
    /// The vouchers left out, each with why (round s111). When there is one the books are not
    /// complete: their balances and stock differ from the other program's.
    pub left_out: Vec<LeftOutVoucher>,
    /// Each other thing in Tally's export that was not imported, as `place: message`.
    pub warnings: Vec<String>,
    /// The backup taken before a pull again committed anything ([`Api::repull_tally_http`]).
    pub backup: Option<PathBuf>,
    /// `true` for a pull again into books pulled before, `false` for a first import.
    pub pulled_again: bool,
    /// `true` when it was read from a file exported from the other program (round s47):
    /// `company` is then the file's name.
    pub from_file: bool,
}

impl ImportSummary {
    /// "NOT COMPLETE" and what it means, when vouchers were left out: said before anything else.
    fn write_left_out(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.left_out.is_empty() {
            return Ok(());
        }
        writeln!(
            f,
            "NOT COMPLETE: {} voucher(s) of the other program were left out. The balances and \
             stock they change are different here until they are in:",
            self.left_out.len()
        )?;
        for voucher in &self.left_out {
            writeln!(f, "  {voucher}")?;
        }
        writeln!(
            f,
            "Correct them in the other program and pull again, or enter them here. Do not do both. \
             Check the books against the other program's figures before you use them."
        )
    }
}

impl fmt::Display for ImportSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_left_out(f)?;
        self.write_rest(f)
    }
}

/// [`ImportSummary::rest`] as it is written.
struct Rest<'a>(&'a ImportSummary);

impl fmt::Display for Rest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.write_rest(f)
    }
}

impl ImportSummary {
    /// The summary without the vouchers left out, for a screen that lists those in words of its own.
    #[must_use]
    pub fn rest(&self) -> String {
        Rest(self).to_string()
    }

    fn write_rest(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.from_file {
            writeln!(
                f,
                "{} from the file \"{}\" exported from the other program: {} changes committed.",
                if self.pulled_again {
                    "Pulled again"
                } else {
                    "Imported"
                },
                self.company,
                self.events
            )?;
        } else if self.pulled_again {
            writeln!(
                f,
                "Pulled again from the other program's company \"{}\": {} changes committed. \
                 Only what differs from the books is changed.",
                self.company, self.events
            )?;
        } else {
            writeln!(
                f,
                "Imported from the other program's company \"{}\": {} events committed.",
                self.company, self.events
            )?;
        }
        if let Some(backup) = &self.backup {
            writeln!(f, "A backup was taken first: {}", backup.display())?;
        }
        if self.from_file {
            writeln!(
                f,
                "Vouchers of {} to {} were read from the file. \
                 Vouchers dated outside that period are not in this import.",
                self.period.from(),
                self.period.to()
            )?;
        } else {
            writeln!(
                f,
                "Vouchers were requested for {} to {} in {} window(s). \
                 Vouchers dated outside that period are not in this import.",
                self.period.from(),
                self.period.to(),
                self.voucher_windows
            )?;
        }
        writeln!(f, "Read from the other program:")?;
        for (kind, count) in &self.masters {
            writeln!(f, "  {count} {kind}(s)")?;
        }
        for (voucher_type, count) in &self.vouchers {
            writeln!(f, "  {count} {voucher_type} voucher(s)")?;
        }
        if self.warnings.is_empty() {
            if self.left_out.is_empty() {
                writeln!(f, "No warnings.")?;
            }
        } else if self.pulled_again {
            writeln!(f, "{} warning(s):", self.warnings.len())?;
            for warning in &self.warnings {
                writeln!(f, "  {warning}")?;
            }
        } else {
            writeln!(f, "{} not imported:", self.warnings.len())?;
            for warning in &self.warnings {
                writeln!(f, "  {warning}")?;
            }
        }
        Ok(())
    }
}

/// What looking for the other program on a host and port found: the import screen's
/// step-by-step path ([`Api::find_tally_companies_http`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TallyCompanies {
    /// The program answered. `names` are its loaded companies, in the order it gave them (empty
    /// when it has none loaded); `period` is the voucher period an import into these books asks
    /// for: from the books' beginning to the end of the financial year that holds today, as
    /// [`Api::import_tally_http`] uses.
    Listed {
        /// The companies' names.
        names: Vec<String>,
        /// The voucher period of an import into these books.
        period: Period,
    },
    /// Nothing is listening on the port: the program is not running, or its HTTP server is off.
    NotRunning {
        /// The port that was tried.
        port: u16,
    },
}

/// A pull read and mapped from the other program, not yet written: the import screen's map
/// step ([`Api::prepare_tally_import_with`]). [`Api::commit_prepared_import`] writes it, and only
/// while the books stand where they stood when it was read.
#[derive(Debug, Clone)]
pub struct PreparedImport {
    company: String,
    period: Period,
    imported: ImportedTally,
    pulled_again: bool,
    from_file: bool,
    at: ledgerly_store::shared::Head,
}

impl PreparedImport {
    /// What the commit would write, for the map step to show: the counts read, by kind and by
    /// voucher type, the number of changes, and everything that would not be imported. Its
    /// `backup` is `None`: a backup is taken only by the commit.
    #[must_use]
    pub fn preview(&self) -> ImportSummary {
        let mut out = summary(&self.company, self.period, self.imported.clone());
        out.pulled_again = self.pulled_again;
        out.from_file = self.from_file;
        out
    }
}

impl Api {
    /// Forgets the last year chosen with [`Api::set_import_last_year`]: imports read to the end of
    /// the current financial year again (round s67). The one-step import and every new detect
    /// call it, so a choice made step by step does not carry over. Nothing is checked, so this
    /// cannot fail.
    pub fn clear_import_last_year(&mut self) {
        self.import_last_year = None;
    }

    /// Chooses the last financial year the step-by-step import reads, by its end (31 March);
    /// `None` reads to the end of the current one. The first year is always the books' own.
    /// Every import, pull again and file read after this, and the migration check, use it until
    /// it is chosen again (round s67). Returns the period the import will ask for.
    ///
    /// # Errors
    /// [`ApiError::Import`] with [`ImportError::LastYear`] when `last` is not a 31 March from the
    /// books' beginning to the end of the current financial year (the choice is then unchanged);
    /// store errors from loading the books.
    pub fn set_import_last_year(
        &mut self,
        last: Option<Date>,
    ) -> Result<Outcome<Period>, ApiError> {
        let today = self.clock().now().date();
        let books_begin = match self.loaded_books()? {
            Outcome::Value(books) => books.company.books_begin,
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        let period = import_range_through(books_begin, today, last)?;
        self.import_last_year = last;
        Ok(Outcome::Value(period))
    }

    /// Reads and maps company `company` from the other program on `host` and `port`, writing
    /// nothing: the import screen's map step. A first import into a new company, or a pull
    /// again when these books were pulled from it before; [`PreparedImport::preview`] says what
    /// [`Api::commit_prepared_import`] would write.
    ///
    /// # Errors
    /// As [`Api::prepare_tally_import_watched`].
    pub fn prepare_tally_import_http(
        &mut self,
        host: &str,
        port: u16,
        company: &str,
    ) -> Result<Outcome<PreparedImport>, ApiError> {
        let transport = HttpTransport::new(host, port);
        self.prepare_tally_import_watched(
            &transport,
            company,
            &CancelToken::new(),
            &PullWatch::new(),
        )
    }

    /// [`Api::prepare_tally_import_http`] with a cancel token and a watch (round s47): `watch`
    /// holds the counts read so far while it runs, and a cancel stops the read between requests
    /// ([`ApiError::is_cancelled_import`]). Nothing is written either way.
    ///
    /// # Errors
    /// As [`Api::prepare_tally_import_watched`].
    pub fn prepare_tally_import_http_watched(
        &mut self,
        host: &str,
        port: u16,
        company: &str,
        cancel: &CancelToken,
        watch: &PullWatch,
    ) -> Result<Outcome<PreparedImport>, ApiError> {
        let transport = HttpTransport::new(host, port);
        self.prepare_tally_import_watched(&transport, company, cancel, watch)
    }

    /// [`Api::prepare_tally_import_http`] over any transport, with a cancel token.
    ///
    /// # Errors
    /// As [`Api::prepare_tally_import_watched`].
    pub fn prepare_tally_import_with(
        &mut self,
        transport: &dyn TallyTransport,
        company: &str,
        cancel: &CancelToken,
    ) -> Result<Outcome<PreparedImport>, ApiError> {
        self.prepare_tally_import_watched(transport, company, cancel, &PullWatch::new())
    }

    /// Reads and maps `company` over any transport, writing nothing, keeping `watch` up to date.
    ///
    /// # Errors
    /// [`ApiError::Import`] when the other program cannot be read, a reply is not its XML, or an
    /// object cannot be mapped, and when `cancel` stops the read
    /// ([`ApiError::is_cancelled_import`]); store errors from loading the books.
    pub fn prepare_tally_import_watched(
        &mut self,
        transport: &dyn TallyTransport,
        company: &str,
        cancel: &CancelToken,
        watch: &PullWatch,
    ) -> Result<Outcome<PreparedImport>, ApiError> {
        let pulled = match self.loaded_books()? {
            Outcome::Value(books) => holds_guids(books),
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        if pulled {
            self.prepare_again(transport, company, cancel, watch)
        } else {
            self.prepare_first(transport, company, cancel, watch)
        }
    }

    /// Writes a read and mapped import as one change, attributed to an import job; for a pull
    /// again, a backup is taken first when there is anything to write. Refused, writing nothing,
    /// when the books changed after the read.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the backup or the commit fails (nothing is written then).
    pub fn commit_prepared_import(
        &mut self,
        prepared: PreparedImport,
    ) -> Result<Outcome<ImportSummary>, ApiError> {
        if self.store().head()? != prepared.at {
            return Ok(Outcome::Unsupported(Unsupported {
                what: "Import from the other program".to_owned(),
                reason: "the books changed after the other program was read; read it again. \
                         Nothing was imported"
                    .to_owned(),
            }));
        }
        let today = self.clock().now().date();
        let PreparedImport {
            company,
            period,
            imported,
            pulled_again,
            from_file,
            at: _,
        } = prepared;
        let mut backup = None;
        if pulled_again && !imported.events.is_empty() {
            // The folder of the backup screen, and a name no other backup has (round s110).
            backup = Some(self.back_up_now()?);
        }
        let actor = import_actor(self.actor(), today);
        let before = self.without_gstin()?;
        self.commit_as(&imported.events, &actor)?;
        let mut out = summary(&company, period, imported);
        out.backup = backup;
        out.pulled_again = pulled_again;
        out.from_file = from_file;
        // The pull copies the books as they are, so nothing in it is held back; what it leaves
        // past a party's credit terms, or below zero in stock, is said.
        out.warnings.extend(self.credit_standing_notes()?);
        out.warnings.extend(self.stock_standing_notes()?);
        out.warnings.extend(self.note_without_gstin(before)?);
        Ok(Outcome::Value(out))
    }

    /// The step-by-step path's detect for a file exported from the other program (spec 6.7 step
    /// 5, round s47): the file, named by its file name, as the one thing to choose, with the
    /// period an import into these books asks for. The file is only checked to be readable here;
    /// [`Api::prepare_tally_export_file`] reads it.
    ///
    /// # Errors
    /// [`ApiError::FileImport`] when the file cannot be opened; [`ApiError::Import`] when the
    /// period cannot be formed; store errors from loading the books.
    pub fn find_in_export_file(
        &mut self,
        path: &Path,
    ) -> Result<Outcome<TallyCompanies>, ApiError> {
        let today = self.clock().now().date();
        let books_begin = match self.loaded_books()? {
            Outcome::Value(books) => books.company.books_begin,
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        let period = import_range_through(books_begin, today, self.import_last_year)?;
        std::fs::File::open(path).map_err(|e| ApiError::FileImport {
            path: path.to_owned(),
            reason: e.to_string(),
        })?;
        Ok(Outcome::Value(TallyCompanies::Listed {
            names: vec![export_label(path)],
            period,
        }))
    }

    /// Reads and maps a file exported from the other program (masters and vouchers in its XML,
    /// for one: a transactions export with its dependent masters), writing nothing: the map step
    /// of the step-by-step path from a file (round s47). The same parsers, mapping and rules as
    /// [`Api::prepare_tally_import_http`]: a first import goes only into a new, empty company, and
    /// books pulled before are matched by GUID; vouchers outside the import period are left out
    /// and named. [`Api::commit_prepared_import`] writes it.
    ///
    /// # Errors
    /// [`ApiError::FileImport`] when the file cannot be read; [`ApiError::Import`] when it is not
    /// the other program's XML or an object cannot be mapped; store errors.
    pub fn prepare_tally_export_file(
        &mut self,
        path: &Path,
    ) -> Result<Outcome<PreparedImport>, ApiError> {
        let label = export_label(path);
        let pulled = match self.loaded_books()? {
            Outcome::Value(books) => holds_guids(books),
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        let read = |path: &Path| {
            std::fs::read(path).map_err(|e| ApiError::FileImport {
                path: path.to_owned(),
                reason: e.to_string(),
            })
        };
        let today = self.clock().now().date();
        if pulled {
            let lock = self.lock();
            let base = match self.loaded_books()? {
                Outcome::Value(books) => books.clone(),
                Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
            };
            let at = self.store().head()?;
            let period =
                import_range_through(base.company.books_begin, today, self.import_last_year)?;
            self.guard_kept_here("import")?;
            let bytes = read(path)?;
            let used = self.used_ids(&base)?;
            let onto = Onto {
                base: &base,
                lock,
                used,
            };
            let mut imported = match repull_export_file(&bytes, &label, period, onto)? {
                Outcome::Value(imported) => imported,
                Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
            };
            if let Some(refusal) = self.pull_refusal(&imported.events, &base)? {
                return Ok(Outcome::Unsupported(refusal));
            }
            name_bill_problems(&mut imported, &base);
            return Ok(Outcome::Value(PreparedImport {
                company: label,
                period,
                imported,
                pulled_again: true,
                from_file: true,
                at,
            }));
        }
        let books_begin = match self.import_target()? {
            Outcome::Value(begin) => begin,
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        let at = self.store().head()?;
        let period = import_range_through(books_begin, today, self.import_last_year)?;
        self.guard_kept_here("import")?;
        let bytes = read(path)?;
        let used = self.used_ids_now()?;
        let mut imported = match import_export_file_above(&bytes, &label, period, used)? {
            Outcome::Value(imported) => imported,
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        let state = self.company_state()?;
        imported.settle_state_heads(state);
        if self.holds_predefined_ledgers()? {
            imported.events = in_place_of_predefined(imported.events);
        }
        match self.loaded_books()? {
            Outcome::Value(books) => {
                imported.record_own_gstins(&books.company);
                name_bill_problems(&mut imported, books);
            }
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        }
        Ok(Outcome::Value(PreparedImport {
            company: label,
            period,
            imported,
            pulled_again: false,
            from_file: true,
            at,
        }))
    }

    /// Lists the companies the other program running at `host:port` has loaded, with the period
    /// an import into these books would ask for. Nothing is written.
    ///
    /// # Errors
    /// As [`Api::find_tally_companies_with`].
    pub fn find_tally_companies_http(
        &mut self,
        host: &str,
        port: u16,
    ) -> Result<Outcome<TallyCompanies>, ApiError> {
        let transport = HttpTransport::new(host, port);
        self.find_tally_companies_with(&transport)
    }

    /// [`Api::find_tally_companies_http`] over any transport.
    ///
    /// # Errors
    /// [`ApiError::Detect`] when the program answers with an HTTP error or a reply that cannot be
    /// read; [`ApiError::Import`] when the period cannot be formed; store errors from loading the
    /// books.
    pub fn find_tally_companies_with(
        &mut self,
        transport: &dyn TallyTransport,
    ) -> Result<Outcome<TallyCompanies>, ApiError> {
        let today = self.clock().now().date();
        let books_begin = match self.loaded_books()? {
            Outcome::Value(books) => books.company.books_begin,
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        let period = import_range_through(books_begin, today, self.import_last_year)?;
        match list_companies(transport) {
            Ok(names) => Ok(Outcome::Value(TallyCompanies::Listed { names, period })),
            Err(BridgeError::Transport(TransportError::TallyNotRunning { port })) => {
                Ok(Outcome::Value(TallyCompanies::NotRunning { port }))
            }
            Err(
                e @ (BridgeError::Transport(
                    TransportError::Http { .. }
                    | TransportError::Timeout { .. }
                    | TransportError::Io(_),
                )
                | BridgeError::Xml(_)
                | BridgeError::MalformedResponse { .. }
                | BridgeError::UnexpectedResponse { .. }
                | BridgeError::TallyReported { .. }
                | BridgeError::Cancelled
                | BridgeError::Io { .. }
                | BridgeError::Pull(_)
                | BridgeError::Report { .. }),
            ) => Err(ApiError::Detect(e)),
        }
    }

    /// Imports the whole voucher history of Tally company `company`, read from Tally on
    /// `host` and `port` (Tally's HTTP server, port 9000 by default).
    ///
    /// Nothing is contacted or written unless the company is empty (see the module docs). On
    /// success the events are committed as one change and the books are reloaded.
    ///
    /// # Errors
    /// - [`ApiError::Import`] when Tally cannot be read, a response is not valid Tally XML, or a
    ///   master or voucher cannot be mapped. Nothing is committed.
    /// - [`ApiError::Store`] when the commit fails (nothing is written), or when the commit
    ///   succeeded but the books could not be reloaded.
    pub fn import_tally_http(
        &mut self,
        host: &str,
        port: u16,
        company: &str,
    ) -> Result<Outcome<ImportSummary>, ApiError> {
        let transport = HttpTransport::new(host, port);
        self.import_tally_with(&transport, company, &CancelToken::new())
    }

    /// [`Api::import_tally_http`] over any transport, with a cancel token that stops the pull
    /// between requests (a cancelled import commits nothing). The tests serve recorded fixtures
    /// through this; the app passes a token its cancel button sets.
    ///
    /// # Errors
    /// As [`Api::import_tally_http`]; a cancel is [`ApiError::Import`] wrapping a cancelled pull.
    pub fn import_tally_with(
        &mut self,
        transport: &dyn TallyTransport,
        company: &str,
        cancel: &CancelToken,
    ) -> Result<Outcome<ImportSummary>, ApiError> {
        match self.prepare_first(transport, company, cancel, &PullWatch::new())? {
            Outcome::Value(prepared) => self.commit_prepared_import(prepared),
            Outcome::Unsupported(refusal) => Ok(Outcome::Unsupported(refusal)),
        }
    }

    /// Pulls company `company` again from the other program on `host` and `port` into these
    /// books, which were pulled from it before. See the module docs, "Pull again".
    ///
    /// # Errors
    /// As [`Api::import_tally_http`], and [`ApiError::Store`] when the backup cannot be taken
    /// (nothing is committed then).
    pub fn repull_tally_http(
        &mut self,
        host: &str,
        port: u16,
        company: &str,
    ) -> Result<Outcome<ImportSummary>, ApiError> {
        let transport = HttpTransport::new(host, port);
        self.repull_tally_with(&transport, company, &CancelToken::new())
    }

    /// [`Api::repull_tally_http`] over any transport, with a cancel token.
    ///
    /// # Errors
    /// As [`Api::repull_tally_http`].
    pub fn repull_tally_with(
        &mut self,
        transport: &dyn TallyTransport,
        company: &str,
        cancel: &CancelToken,
    ) -> Result<Outcome<ImportSummary>, ApiError> {
        match self.prepare_again(transport, company, cancel, &PullWatch::new())? {
            Outcome::Value(prepared) => self.commit_prepared_import(prepared),
            Outcome::Unsupported(refusal) => Ok(Outcome::Unsupported(refusal)),
        }
    }

    /// Pulls `company` again when these books were pulled from the other program before (they
    /// hold its GUIDs), and imports it otherwise: the one button of the import screen.
    /// [`ImportSummary::pulled_again`] says which was done.
    ///
    /// # Errors
    /// As [`Api::import_tally_http`] and [`Api::repull_tally_http`].
    pub fn import_or_pull_again_tally_http(
        &mut self,
        host: &str,
        port: u16,
        company: &str,
    ) -> Result<Outcome<ImportSummary>, ApiError> {
        let transport = HttpTransport::new(host, port);
        self.import_or_pull_again_tally_with(&transport, company, &CancelToken::new())
    }

    /// [`Api::import_or_pull_again_tally_http`] over any transport, with a cancel token.
    ///
    /// # Errors
    /// As [`Api::import_or_pull_again_tally_http`].
    pub fn import_or_pull_again_tally_with(
        &mut self,
        transport: &dyn TallyTransport,
        company: &str,
        cancel: &CancelToken,
    ) -> Result<Outcome<ImportSummary>, ApiError> {
        let pulled = match self.loaded_books()? {
            Outcome::Value(books) => holds_guids(books),
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        if pulled {
            self.repull_tally_with(transport, company, cancel)
        } else {
            self.import_tally_with(transport, company, cancel)
        }
    }

    /// The beginning of the books, when the company is empty enough to import into.
    /// Reads and maps a first import into a new company (see [`Api::import_tally_with`]),
    /// writing nothing.
    fn prepare_first(
        &mut self,
        transport: &dyn TallyTransport,
        company: &str,
        cancel: &CancelToken,
        watch: &PullWatch,
    ) -> Result<Outcome<PreparedImport>, ApiError> {
        let books_begin = match self.import_target()? {
            Outcome::Value(begin) => begin,
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        let at = self.store().head()?;
        let today = self.clock().now().date();
        let period = import_range_through(books_begin, today, self.import_last_year)?;
        self.guard_kept_here("import")?;
        let capture = self.capture_dir();
        let used = self.used_ids_now()?;
        let mut imported = match import_company_watched(
            transport, company, period, &capture, cancel, used, watch,
        )? {
            Outcome::Value(imported) => imported,
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        let state = self.company_state()?;
        imported.settle_state_heads(state);
        if self.holds_predefined_ledgers()? {
            imported.events = in_place_of_predefined(imported.events);
        }
        match self.loaded_books()? {
            Outcome::Value(books) => {
                imported.record_own_gstins(&books.company);
                name_bill_problems(&mut imported, books);
            }
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        }
        Ok(Outcome::Value(PreparedImport {
            company: company.to_owned(),
            period,
            imported,
            pulled_again: false,
            from_file: false,
            at,
        }))
    }

    /// Reads and maps a pull again into books pulled before (see [`Api::repull_tally_with`]),
    /// writing nothing.
    fn prepare_again(
        &mut self,
        transport: &dyn TallyTransport,
        company: &str,
        cancel: &CancelToken,
        watch: &PullWatch,
    ) -> Result<Outcome<PreparedImport>, ApiError> {
        let lock = self.lock();
        let base = match self.loaded_books()? {
            Outcome::Value(books) => books.clone(),
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        if !holds_guids(&base) {
            return Ok(Outcome::Unsupported(Unsupported {
                what: "Pull again from the other program".to_owned(),
                reason: "these books were never pulled from the other program (nothing in them \
                         carries its GUID), so there is nothing to match the export to. Import \
                         into a new company instead. Nothing was imported"
                    .to_owned(),
            }));
        }
        let at = self.store().head()?;
        let today = self.clock().now().date();
        let period = import_range_through(base.company.books_begin, today, self.import_last_year)?;
        self.guard_kept_here("import")?;
        let capture = self.capture_dir();
        let onto = Onto {
            base: &base,
            lock,
            used: self.used_ids(&base)?,
        };
        let mut imported = match repull_company_watched(
            transport, company, period, &capture, cancel, onto, watch,
        )? {
            Outcome::Value(imported) => imported,
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        if let Some(refusal) = self.pull_refusal(&imported.events, &base)? {
            return Ok(Outcome::Unsupported(refusal));
        }
        name_bill_problems(&mut imported, &base);
        Ok(Outcome::Value(PreparedImport {
            company: company.to_owned(),
            period,
            imported,
            pulled_again: true,
            from_file: false,
            at,
        }))
    }

    /// Why a pull again cannot be written: it alters a voucher in a way the voucher screen refuses
    /// ([`Api::import_guards`]), such as making an invoice with an active IRN another kind of
    /// document, or a ledger in a way its screen does: an opening balance that its opening bills no
    /// longer add up to (round s110). The whole pull is one change, so one such object refuses it,
    /// as a voucher in a locked period does.
    fn pull_refusal(
        &self,
        events: &[Event],
        base: &Books,
    ) -> Result<Option<Unsupported>, ApiError> {
        // The export can bring the voucher's new type with it.
        let mut books = base.clone();
        books.masters = books_after(base, events).masters;
        for event in events {
            if let Event::MasterAltered {
                after: MasterSnapshot::Ledger(l),
                ..
            } = event
                && let Err(e) = ledgerly_engine::opening_bills::check_ledger_opening(l, base)
            {
                return Ok(Some(Unsupported {
                    what: format!("Pull again: ledger '{}'", l.name),
                    reason: format!("{e}. Nothing was imported."),
                }));
            }
            let Event::VoucherAltered { after, .. } = event else {
                continue;
            };
            let reason = match self.import_guards(&Command::AlterVoucher(after.clone()), &books) {
                Ok(Outcome::Value(_)) => continue,
                Ok(Outcome::Unsupported(u)) => format!("{}: {}", u.what, u.reason),
                Err(e) if refuses_one(&e) => e.to_string(),
                Err(e) => return Err(e),
            };
            return Ok(Some(Unsupported {
                what: format!(
                    "Pull again: voucher {} dated {}",
                    after.number.as_deref().unwrap_or("(no number)"),
                    after.date
                ),
                reason: format!("{reason}. Nothing was imported."),
            }));
        }
        Ok(None)
    }

    fn import_target(&mut self) -> Result<Outcome<Date>, ApiError> {
        let locked = self.lock().is_some();
        let books = match self.loaded_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        if locked || !is_seed_only(books) {
            return Ok(Outcome::Unsupported(Unsupported {
                what: "Import from the other program into this company".to_owned(),
                reason: "the company already holds data, or a period is locked. An import needs \
                         a new company file, so that nothing is merged or overwritten. Nothing \
                         was imported"
                    .to_owned(),
            }));
        }
        Ok(Outcome::Value(books.company.books_begin))
    }

    /// The company's own State, which settles an `SGST/UTGST` ledger of an import (round s78);
    /// `None` when the books cannot be read.
    fn company_state(&mut self) -> Result<Option<ledgerly_core::StateCode>, ApiError> {
        Ok(match self.loaded_books()? {
            Outcome::Value(books) => Some(books.company.state),
            Outcome::Unsupported(_) => None,
        })
    }

    /// Whether the company holds the predefined ledgers [`Api::create_company`] makes.
    fn holds_predefined_ledgers(&mut self) -> Result<bool, ApiError> {
        Ok(match self.loaded_books()? {
            Outcome::Value(books) => !books.masters.ledgers.is_empty(),
            Outcome::Unsupported(_) => false,
        })
    }

    /// The folder for the raw Tally responses: `<company file>.tally-capture`, beside the file.
    /// The folder beside the company file that keeps the other program's raw replies (the
    /// company file's name with `.tally-capture` appended): what a cancelled read leaves.
    #[must_use]
    pub fn tally_capture_folder(&self) -> PathBuf {
        self.capture_dir()
    }

    pub(crate) fn capture_dir(&self) -> PathBuf {
        let path = self.store().path();
        let mut name: OsString = path
            .file_name()
            .map_or_else(|| OsString::from("company"), std::ffi::OsStr::to_os_string);
        name.push(CAPTURE_SUFFIX);
        path.parent().unwrap_or_else(|| Path::new("")).join(name)
    }
}

/// Warns about every bill reference that `base` would hold after the import and could not apply
/// (round s110). The import writes its vouchers without the engine's bill checks, so a reference
/// on the bill's own side, for more than is open, or to a bill that is not there would otherwise
/// be met only later, on a screen that names the bill and not the voucher.
fn name_bill_problems(imported: &mut ImportedTally, base: &Books) {
    let after = books_after(base, &imported.events);
    let found = ledgerly_engine::bills::bill_problems(&after);
    imported
        .warnings
        .extend(found.into_iter().map(|p| ImportWarning {
            message: format!(
                "{}. It is imported as the other program has it, but until it is corrected the \
                 bills of {} cannot be worked out: its outstanding bills, the overdue figure on \
                 Home and new bill references on it",
                p.reason, p.ledger
            ),
            place: p.object,
        }));
}

/// The import's events for a company that holds the predefined ledgers: the other program's
/// export carries its own predefined Cash (TallyPrime help, "Ledgers in TallyPrime",
/// <https://help.tallysolutions.com/ledgers-in-tallyprime/>, read 2026-11-27), numbered with the
/// rest of its ledgers from 1. So the untouched predefined ledgers are removed first, and the
/// export's `Cash` under Cash-in-Hand takes the reserved Cash role: the company ends with one Cash,
/// and every imported ledger id is the mapping's.
///
/// The predefined Profit & Loss A/c "cannot be deleted"
/// (<https://help.tallysolutions.com/tally-prime/accounting/ledgers-and-groups-in-tallyprime/>, read
/// 2026-11-27). The export's own, which the mapping keeps under Primary with its reserved role,
/// takes its place; an export without one gets it back, under Primary, with the next id after
/// every imported ledger.
fn in_place_of_predefined(events: Vec<Event>) -> Vec<Event> {
    let cash_in_hand = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(ReservedGroup::CashInHand))
        .map(|g| g.id);
    let mut out: Vec<Event> = predefined_ledgers()
        .into_iter()
        .map(|l| Event::MasterDeleted(MasterSnapshot::Ledger(l)))
        .collect();
    let mut cash_taken = false;
    for mut event in events {
        if let Event::MasterCreated(MasterSnapshot::Ledger(ledger)) = &mut event
            && !cash_taken
            && ledger.name == "Cash"
            && ledger.group == cash_in_hand
            && ledger.reserved.is_none()
        {
            cash_taken = true;
            ledger.reserved = Some(ReservedLedger::Cash);
        }
        out.push(event);
    }
    let next_id = out
        .iter()
        .filter_map(|e| {
            if let Event::MasterCreated(MasterSnapshot::Ledger(l)) = e {
                Some(l.id.0)
            } else {
                None
            }
        })
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let imports_profit_and_loss = out.iter().any(|e| {
        matches!(e, Event::MasterCreated(MasterSnapshot::Ledger(l))
            if l.reserved == Some(ReservedLedger::ProfitAndLoss))
    });
    for mut ledger in predefined_ledgers() {
        if ledger.reserved == Some(ReservedLedger::ProfitAndLoss) && !imports_profit_and_loss {
            ledger.id = LedgerId(next_id);
            out.push(Event::MasterCreated(MasterSnapshot::Ledger(ledger)));
        }
    }
    out
}

/// Whether `types` are the seed voucher types as some round created them: today's seeds, where a
/// type may also read Retain for "When a voucher is deleted", as every seed type written before
/// round s37 does (the field did not exist and reads Retain; today's seeds start at Renumber).
fn seed_voucher_types_only(types: &[VoucherType]) -> bool {
    let seeds = default_voucher_types();
    types.len() == seeds.len()
        && types.iter().zip(&seeds).all(|(t, seed)| {
            *t == *seed
                || (t.renumber == ledgerly_model::Renumbering::Retain
                    && VoucherType {
                        renumber: seed.renumber,
                        ..t.clone()
                    } == *seed)
        })
}

/// True when `books` holds only what [`Api::create`] or [`Api::create_company`] seeds: the
/// reserved groups, the default voucher types, Main Location, no ledger or only the untouched
/// predefined ones, and no other master, posting or voucher.
fn is_seed_only(books: &Books) -> bool {
    let masters = &books.masters;
    let groups: Vec<Group> = masters.groups.values().cloned().collect();
    let voucher_types: Vec<VoucherType> = masters.voucher_types.values().cloned().collect();
    let godowns: Vec<Godown> = masters.godowns.values().cloned().collect();
    groups == reserved_groups()
        && seed_voucher_types_only(&voucher_types)
        && godowns == default_godowns()
        && (masters.ledgers.is_empty()
            || masters.ledgers.values().cloned().collect::<Vec<Ledger>>() == predefined_ledgers())
        && masters.units.is_empty()
        && masters.stock_groups.is_empty()
        && masters.stock_items.is_empty()
        && masters.batches.is_empty()
        && masters.cost_categories.is_empty()
        && masters.cost_centres.is_empty()
        && books.vouchers.is_empty()
        && books.postings.is_empty()
        && books.stock_moves.is_empty()
}

/// The actor the import commits as: the user the session acts for, with a job description that
/// names the day and not the company.
fn import_actor(actor: &Actor, today: Date) -> Actor {
    let on_behalf_of = match actor.clone() {
        Actor::User(user) => user,
        Actor::Import { on_behalf_of, .. } | Actor::Assistant { on_behalf_of, .. } => on_behalf_of,
    };
    Actor::Import {
        job: format!("tally-import {today}"),
        on_behalf_of,
    }
}

/// The summary of an import, from what the bridge returned.
fn summary(company: &str, period: Period, imported: ImportedTally) -> ImportSummary {
    let ImportCounts {
        masters,
        vouchers,
        voucher_windows,
    } = imported.counts;
    ImportSummary {
        company: company.to_owned(),
        period,
        masters,
        vouchers,
        voucher_windows,
        events: imported.events.len(),
        left_out: imported.left_out,
        warnings: imported
            .warnings
            .into_iter()
            .map(|w| format!("{}: {}", w.place, w.message))
            .collect(),
        backup: None,
        pulled_again: false,
        from_file: false,
    }
}

impl ApiError {
    /// `true` when this is a read from the other program stopped by its cancel token (round
    /// s47): nothing was written, and the screen says so rather than showing an error.
    #[must_use]
    pub fn is_cancelled_import(&self) -> bool {
        matches!(
            self,
            ApiError::Import(ImportError::Pull(PullError::Cancelled { .. }))
        )
    }
}

/// How an exported file is named on the screen and in the summary: its file name.
fn export_label(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
