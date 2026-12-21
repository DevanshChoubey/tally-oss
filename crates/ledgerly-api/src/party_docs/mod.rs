//! Letters to customers and suppliers, as PDFs, for one party or many at once (round s110): a
//! statement of account for a period, a payment reminder and a balance confirmation.
//!
//! What they are, from the accounting product's public pages: "Reminder letters, outstanding
//! statements and confirmation of accounts" for one or many parties
//! (<https://help.tallysolutions.com/tally/manage-receivables-outstanding-tally/>, as read for the
//! round's research). The wording, layout and rules below are this project's own.
//!
//! No figure is worked out from the books here. Every one is a cell of a report [`Api::report`]
//! gives:
//! - the statement is the ledger vouchers report of the period: its opening balance, each
//!   voucher with the running balance, its debit and credit totals and its closing balance;
//! - the reminder is the party's block of the bills receivable report as on the date. The bills
//!   listed are the ones that report ages (due on or before the date; a bill due on the date is 0
//!   days overdue there and here). The one figure added up here is the total of the bills listed,
//!   and it must equal the report's own ageing columns or the party is skipped. Bills not yet
//!   due, bills with no due date, amounts on account and the net are shown under it, never left
//!   out;
//! - the confirmation is the closing balance of the ledger vouchers report on the date.
//!
//! A party gets no letter, with the reason in [`PartyDocSkip`], when there is nothing to say (no
//! balance, nothing overdue), when a reminder would ask for money the party does not owe on the
//! whole, or when the report refuses it.
//!
//! Nothing is sent anywhere: the PDFs are files in a folder ([`files`]). The letters are in
//! English unless the company words them otherwise ([`wording`]).

mod files;
mod letters;
mod wording;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use ledgerly_core::{CancelToken, Date, LedgerId, Outcome, Period};
use ledgerly_model::{Books, ReservedGroup, Scenario};
use ledgerly_print::letter::{Letter, render_letter};
use ledgerly_print::pdf::PrintedDocument;
use ledgerly_print::template::PrintError;
use ledgerly_reports::{ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};

use crate::error::ApiError;
use crate::facade::Api;
use crate::security::Action;

pub use wording::PartyDocWording;

/// Which letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PartyDocKind {
    /// Statement of account for a period.
    Statement,
    /// Payment reminder: the bills due and not paid.
    Reminder,
    /// Balance confirmation as at a date.
    Confirmation,
}

impl PartyDocKind {
    /// Every kind, in the order they are offered.
    pub const ALL: [Self; 3] = [Self::Statement, Self::Reminder, Self::Confirmation];

    /// The letter's title, which also starts its file name.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Statement => "Statement of account",
            Self::Reminder => "Payment reminder",
            Self::Confirmation => "Balance confirmation",
        }
    }
}

/// A letter and the dates it is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyDocRequest {
    /// Statement of account for this period.
    Statement(Period),
    /// Payment reminder as on this date.
    Reminder(Date),
    /// Balance confirmation as at the end of this date.
    Confirmation(Date),
}

impl PartyDocRequest {
    /// Which letter it is.
    #[must_use]
    pub fn kind(&self) -> PartyDocKind {
        match self {
            Self::Statement(_) => PartyDocKind::Statement,
            Self::Reminder(_) => PartyDocKind::Reminder,
            Self::Confirmation(_) => PartyDocKind::Confirmation,
        }
    }
}

/// Which side of the books a party is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PartySide {
    /// Under Sundry Debtors, at any depth.
    Customer,
    /// Under Sundry Creditors, at any depth.
    Supplier,
}

impl PartySide {
    /// The side `ledger` is on, or `None` when it is under neither party group.
    #[must_use]
    pub fn of(books: &Books, ledger: LedgerId) -> Option<Self> {
        let mut next = books.masters.ledgers.get(&ledger)?.group;
        for _ in 0..=books.masters.groups.len() {
            let group = books.masters.groups.get(&next?)?;
            if group.reserved == Some(ReservedGroup::SundryDebtors) {
                return Some(Self::Customer);
            }
            if group.reserved == Some(ReservedGroup::SundryCreditors) {
                return Some(Self::Supplier);
            }
            next = group.parent;
        }
        None
    }
}

/// A ledger a letter can go to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyDocParty {
    /// The ledger.
    pub ledger: LedgerId,
    /// Its name.
    pub name: String,
    /// Customer or supplier.
    pub side: PartySide,
}

/// Why a party got no letter.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PartyDocSkip {
    /// The ledger is not in the books, or is under neither party group.
    #[error(
        "it is not a customer or a supplier (a ledger under Sundry Debtors or Sundry Creditors)"
    )]
    NotAParty,
    /// A reminder to a supplier.
    #[error("it is a supplier; a payment reminder goes to a customer")]
    Supplier,
    /// The statement would be empty.
    #[error("it has no opening balance and no vouchers in the period")]
    NoEntries,
    /// The balance to confirm is nil.
    #[error("its balance is nil")]
    NilBalance,
    /// The ledger keeps no bills, so nothing has a due date.
    #[error("bill-by-bill details are off for it, so no bill has a due date")]
    NotBillWise,
    /// No bill is due by the date, or credits cover the ones that are.
    #[error("nothing is overdue")]
    NothingOverdue,
    /// Bills are overdue, but amounts on account or other credits cover the whole balance.
    #[error(
        "it has overdue bills, but on the whole it owes nothing; match its payments on account to the bills"
    )]
    OwesNothing,
    /// A report refused, or the letter cannot be printed; the words say why.
    #[error("{0}")]
    Refused(String),
}

/// A letter written to a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyDocWritten {
    /// The party.
    pub ledger: LedgerId,
    /// Its name.
    pub party: String,
    /// The PDF.
    pub path: PathBuf,
}

/// A party that got no letter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyDocSkipped {
    /// The party.
    pub ledger: LedgerId,
    /// Its name.
    pub party: String,
    /// Why.
    pub reason: PartyDocSkip,
}

/// Why a run ended before the last party. The files already written are whole and stay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyDocsStop {
    /// The user cancelled.
    Cancelled {
        /// How many parties were not reached.
        left: usize,
    },
    /// A file could not be written (a full disk, no permission).
    WriteFailed {
        /// The party whose letter it was.
        party: String,
        /// The system's reason.
        reason: String,
        /// How many parties were not done, this one included.
        left: usize,
    },
}

/// What a run did, in the order the parties were given.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PartyDocsRun {
    /// The letters written.
    pub written: Vec<PartyDocWritten>,
    /// The parties skipped, each with the reason.
    pub skipped: Vec<PartyDocSkipped>,
    /// Why it stopped early, when it did.
    pub stopped: Option<PartyDocsStop>,
}

/// The report a letter reads its figures from.
fn params(request: &PartyDocRequest, ledger: LedgerId) -> Result<ReportParams, ApiError> {
    let day = |d: Date| Period::new(d, d).map_err(ledgerly_reports::ReportError::from);
    let (kind, period, filter) = match request {
        PartyDocRequest::Statement(period) => (
            ReportKind::LedgerVouchers(ledger),
            *period,
            ReportFilter::default(),
        ),
        PartyDocRequest::Confirmation(on) => (
            ReportKind::LedgerVouchers(ledger),
            day(*on)?,
            ReportFilter::default(),
        ),
        PartyDocRequest::Reminder(on) => (
            ReportKind::Outstanding { receivable: true },
            day(*on)?,
            ReportFilter {
                ledgers: vec![ledger],
                ..ReportFilter::default()
            },
        ),
    };
    Ok(ReportParams {
        kind,
        period,
        as_of: period.to(),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter,
        exceptions_only: false,
    })
}

impl Api {
    /// The customers and suppliers a letter can go to, by name.
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`] and [`ApiError::Stale`].
    pub fn party_doc_parties(&self) -> Result<Outcome<Vec<PartyDocParty>>, ApiError> {
        self.guard_signed_in()?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut out: Vec<PartyDocParty> = books
            .masters
            .ledgers
            .values()
            .filter_map(|l| {
                PartySide::of(books, l.id).map(|side| PartyDocParty {
                    ledger: l.id,
                    name: l.name.clone(),
                    side,
                })
            })
            .collect();
        out.sort_by(|a, b| (&a.name, a.ledger).cmp(&(&b.name, b.ledger)));
        Ok(Outcome::Value(out))
    }

    /// The letter `request` asks for, to `ledger`, as a printed document. A party that gets none
    /// is `Unsupported` with the reason of [`PartyDocSkip`]. Nothing is written.
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`] or [`ApiError::AccessDenied`] when the user may not print the
    /// report the letter comes from, [`ApiError::BadSetting`] for a stored wording this build
    /// cannot read, [`ApiError::Store`] and [`ApiError::Stale`].
    pub fn party_doc(
        &self,
        ledger: LedgerId,
        request: &PartyDocRequest,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        self.guard_party_doc(request)?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let wording = self.party_doc_wording(request.kind())?;
        Ok(
            match self.party_document(books, ledger, request, &wording)? {
                Ok(doc) => Outcome::Value(doc),
                Err(skip) => Outcome::unsupported(request.kind().title(), skip.to_string()),
            },
        )
    }

    /// Writes the letter `request` asks for to each of `parties`, one PDF a party, into `folder`
    /// (see the module docs, and [`files`] for the names: no file already there is replaced). A
    /// party named twice gets one letter. `progress` is told how many parties are done, of how
    /// many, before each one and at the end.
    ///
    /// `cancel` is read before each party: the letters already written are whole and stay, and
    /// the run says how many parties are left. A file that cannot be written also ends the run.
    ///
    /// `Unsupported` when no party is given or `folder` is not an existing folder.
    ///
    /// # Errors
    /// As [`Api::party_doc`], before anything is written.
    pub fn write_party_docs(
        &self,
        parties: &[LedgerId],
        request: &PartyDocRequest,
        folder: &Path,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Outcome<PartyDocsRun>, ApiError> {
        let _span = tracing::info_span!("party_docs", kind = ?request.kind()).entered();
        self.guard_party_doc(request)?;
        let title = request.kind().title();
        if parties.is_empty() {
            return Ok(Outcome::unsupported(title, "no party is chosen"));
        }
        if !folder.is_dir() {
            return Ok(Outcome::unsupported(
                title,
                format!("the folder {} does not exist", folder.display()),
            ));
        }
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let wording = self.party_doc_wording(request.kind())?;
        let mut seen = BTreeSet::new();
        let parties: Vec<LedgerId> = parties
            .iter()
            .copied()
            .filter(|id| seen.insert(*id))
            .collect();
        let total = parties.len();
        let mut run = PartyDocsRun::default();
        let mut names = files::Names::default();
        for (done, &ledger) in parties.iter().enumerate() {
            let left = total.saturating_sub(done);
            progress(done, total);
            if cancel.is_cancelled() {
                run.stopped = Some(PartyDocsStop::Cancelled { left });
                return Ok(Outcome::Value(run));
            }
            let party = party_name(books, ledger);
            let doc = match self.party_document(books, ledger, request, &wording)? {
                Ok(doc) => doc,
                Err(reason) => {
                    run.skipped.push(PartyDocSkipped {
                        ledger,
                        party,
                        reason,
                    });
                    continue;
                }
            };
            match names.write(folder, &party, request, &doc.pdf) {
                Ok(path) => run.written.push(PartyDocWritten {
                    ledger,
                    party,
                    path,
                }),
                Err(e) => {
                    run.stopped = Some(PartyDocsStop::WriteFailed {
                        party,
                        reason: e.to_string(),
                        left,
                    });
                    return Ok(Outcome::Value(run));
                }
            }
        }
        progress(total, total);
        Ok(Outcome::Value(run))
    }

    /// Refuses unless the user may print the report the letter comes from.
    fn guard_party_doc(&self, request: &PartyDocRequest) -> Result<(), ApiError> {
        // The facility goes by the report's kind; the ledger in it plays no part.
        let kind = params(request, LedgerId(0))?.kind;
        self.guard_report(crate::users::report_facility(&kind), Action::Print)
    }

    /// The letter to `ledger` as a printed document, or why it gets none.
    fn party_document(
        &self,
        books: &Books,
        ledger: LedgerId,
        request: &PartyDocRequest,
        wording: &PartyDocWording,
    ) -> Result<Result<PrintedDocument, PartyDocSkip>, ApiError> {
        let letter = match self.party_letter(books, ledger, request, wording)? {
            Ok(letter) => letter,
            Err(skip) => return Ok(Err(skip)),
        };
        Ok(render_letter(&letter).map_err(|e| {
            PartyDocSkip::Refused(if let PrintError::Unsupported { reason } = e {
                reason
            } else {
                e.to_string()
            })
        }))
    }

    /// The letter to `ledger`, or why it gets none.
    fn party_letter(
        &self,
        books: &Books,
        ledger: LedgerId,
        request: &PartyDocRequest,
        wording: &PartyDocWording,
    ) -> Result<Result<Letter, PartyDocSkip>, ApiError> {
        let (Some(master), Some(side)) = (
            books.masters.ledgers.get(&ledger),
            PartySide::of(books, ledger),
        ) else {
            return Ok(Err(PartyDocSkip::NotAParty));
        };
        if request.kind() == PartyDocKind::Reminder {
            if side == PartySide::Supplier {
                return Ok(Err(PartyDocSkip::Supplier));
            }
            if master.bill_wise.is_none() {
                return Ok(Err(PartyDocSkip::NotBillWise));
            }
        }
        let report = match self.party_report(ledger, request)? {
            Ok(report) => report,
            Err(skip) => return Ok(Err(skip)),
        };
        Ok(match request {
            PartyDocRequest::Statement(period) => {
                letters::statement(books, master, &report, *period, wording)
            }
            PartyDocRequest::Reminder(on) => {
                letters::reminder(books, master, &report, *on, wording)
            }
            PartyDocRequest::Confirmation(on) => {
                letters::confirmation(books, master, &report, *on, wording)
            }
        })
    }

    /// The report the letter reads, or the report's own refusal for this party.
    fn party_report(
        &self,
        ledger: LedgerId,
        request: &PartyDocRequest,
    ) -> Result<Result<Report, PartyDocSkip>, ApiError> {
        match self.report(&params(request, ledger)?) {
            Ok(Outcome::Value(report)) => Ok(Ok(report)),
            Ok(Outcome::Unsupported(u)) => Ok(Err(PartyDocSkip::Refused(format!(
                "{}: {}",
                u.what, u.reason
            )))),
            Err(ApiError::Report(e)) => Ok(Err(PartyDocSkip::Refused(e.to_string()))),
            Err(other) => Err(other),
        }
    }
}

/// The party's name, or its id in words when the books do not hold it.
fn party_name(books: &Books, ledger: LedgerId) -> String {
    books
        .masters
        .ledgers
        .get(&ledger)
        .map_or_else(|| format!("ledger {}", ledger.0), |l| l.name.clone())
}
