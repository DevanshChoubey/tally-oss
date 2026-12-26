//! Errors of the facade (card W1). Each variant wraps one crate's typed error.
//!
//! A refused change is `Err(ApiError::Engine(..))`. Input this build cannot compute is not an
//! error: it is `Ok(Outcome::Unsupported(..))` (rule A1).

use ledgerly_bank::BankError;
use ledgerly_bank::statement::StatementError;
use ledgerly_bankfmt::BankFmtError;
use ledgerly_engine::EngineError;
use ledgerly_gst::GstError;
use ledgerly_gst_formats::FormatError;
use ledgerly_reports::ReportError;
use ledgerly_store::StoreError;
use thiserror::Error;

/// Why a facade call could not complete.
#[derive(Debug, Error)]
pub enum ApiError {
    /// The engine refused the command. Nothing was written.
    #[error(transparent)]
    Engine(#[from] EngineError),
    /// A line names a ledger that was deleted; the name is the one it had when it was deleted,
    /// from the audit log. Nothing was written.
    #[error("ledger '{name}' was deleted; choose another ledger")]
    DeletedLedger {
        /// The ledger's id.
        ledger: ledgerly_core::LedgerId,
        /// Its name when it was deleted.
        name: String,
    },
    /// The change would take a party past its credit limit, or gives credit to a party with
    /// overdue bills. Nothing was written; the text has the figures and says whether it may be
    /// confirmed.
    #[error("{0}")]
    CreditLimit(crate::credit_limit::CreditRefusal),
    /// The change would take stock below zero. Nothing was written; the text has the quantities
    /// and says whether it may be confirmed.
    #[error("{0}")]
    StockBelowZero(crate::stock_gate::StockRefusal),
    /// The company is open for reading only, because its file or folder cannot be written (round
    /// s111). Nothing was written. The text is in the language of the screen that asked.
    #[error("{0}")]
    ReadOnly(String),
    /// The store failed. When a commit failed, nothing was written.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Another computer saved a voucher under the number this voucher's screen shows. Nothing was
    /// saved.
    #[error(
        "Voucher number {shown} is already used. The new number will be {given}. Save again to use it."
    )]
    NumberTaken {
        /// The number the screen shows.
        shown: String,
        /// The number the voucher gets now.
        given: String,
    },
    /// Somebody else changed what this voucher's figures rest on after they were worked out. Nothing
    /// was saved, and the books held are the newest.
    #[error("{0}")]
    BooksChanged(crate::books_changed::BooksChange),
    /// A company kept by another computer: that computer refused or did not answer, or it is the
    /// one to do this on. The text says which.
    #[error("{0}")]
    Shared(String),
    /// A report engine rejected its parameters or its input.
    #[error(transparent)]
    Report(#[from] ReportError),
    /// A Tally import did not finish (Tally unreachable, a response that cannot be read, or a
    /// cancel). Nothing was committed.
    #[error(transparent)]
    Import(#[from] ledgerly_tally_bridge::import::ImportError),
    /// Looking for the other program's companies did not finish: it answered with an HTTP error
    /// or something that cannot be read, or the connection failed for another reason than the
    /// program not running (that is [`crate::TallyCompanies::NotRunning`]).
    #[error(transparent)]
    Detect(#[from] ledgerly_tally_bridge::discover::BridgeError),
    /// An XML file to import could not be read, or is not an XML document of masters or
    /// vouchers. Nothing was imported.
    #[error("cannot import {}: {reason}", path.display())]
    FileImport {
        /// The file.
        path: std::path::PathBuf,
        /// Why it could not be read.
        reason: String,
    },
    /// An import that saves each object on its own ended before the last one, after some were saved
    /// (round s110). The text says how many and what importing the same file again does.
    #[error(
        "{why}. The import stopped there. {saved} change(s) from it were saved and stay in the books; the file has {total} object(s) in all. {again}"
    )]
    ImportStopped {
        /// How many changes were saved (an object with a new batch is two).
        saved: usize,
        /// How many objects or vouchers the import had to go through.
        total: usize,
        /// What stopped it.
        why: Box<ApiError>,
        /// What importing the same file again does with those saved.
        again: &'static str,
    },
    /// An export file could not be written, or a value in the books cannot be written as XML.
    /// No file of the export is left half-written.
    #[error("cannot export {}: {reason}", path.display())]
    FileExport {
        /// The file.
        path: std::path::PathBuf,
        /// Why it could not be written.
        reason: String,
    },
    /// The files of an e-invoice export were written, and recording the export failed in a way that
    /// may have saved the record (round s111): the files are kept.
    #[error(
        "the e-invoices were written to {}, but recording the export did not finish, so it may or may not be in the books: {reason}. Open the company again and see the e-Invoice report: under Exported, the files are recorded; under Pending, delete them and export again",
        shown(files)
    )]
    ExportNotConfirmed {
        /// The files, all still on disk.
        files: Vec<std::path::PathBuf>,
        /// What went wrong.
        reason: String,
    },
    /// The file of mapping templates saved for all companies (round s32) could not be read or
    /// written, or is not a list of templates. Nothing was written over it.
    #[error("the mapping templates for all companies in {} cannot be used: {reason}", path.display())]
    SharedTemplates {
        /// The file.
        path: std::path::PathBuf,
        /// Why.
        reason: String,
    },
    /// A GST computation failed: a rule pack is malformed, a master is missing or arithmetic
    /// overflowed.
    #[error(transparent)]
    Gst(#[from] GstError),
    /// The GST format writer refused a value (for example a document number of the wrong length).
    #[error(transparent)]
    Format(#[from] FormatError),
    /// A bank request was refused: the ledger is not a bank ledger, or a bank rule failed.
    #[error(transparent)]
    Bank(#[from] BankError),
    /// A statement file failed its checks (duplicate file, missing balance, bad line, balance
    /// mismatch). Nothing was kept.
    #[error(transparent)]
    StatementImport(#[from] StatementError),
    /// A statement file could not be read in the chosen format.
    #[error(transparent)]
    BankFormat(#[from] BankFmtError),
    /// The format id is not in the built-in format registry.
    #[error("bank format '{0}' is not in the format registry")]
    UnknownBankFormat(String),
    /// This session does not hold the statement. Statements are not kept in the company file, so
    /// a statement imported before the file was reopened must be imported again.
    #[error("bank statement {id} is not held by this session; import the statement file again")]
    UnknownBankStatement {
        /// The statement id.
        id: u64,
    },
    /// The current suggestions for the statement do not list this match: it was already matched,
    /// or the statement or the books changed. Run the suggestions again.
    #[error(
        "the match on statement line(s) {lines:?} is not among the current suggestions; run the suggestions again"
    )]
    MatchNotSuggested {
        /// The statement lines of the refused match.
        lines: Vec<u32>,
    },
    /// The company file holds an AI tier word this build does not know. The tier is not guessed.
    #[error("the company file holds the AI tier '{value}', which this build does not know")]
    UnknownAiTier {
        /// The stored word.
        value: String,
    },
    /// The company file holds a GST filing word this build does not know. It is not guessed.
    #[error(
        "the company file holds the GST filing frequency '{value}', which this build does not know"
    )]
    UnknownGstFiling {
        /// The stored word.
        value: String,
    },
    /// A company setting holds a value this build cannot read.
    #[error("the company file holds '{value}' for setting {key}, which this build cannot read")]
    BadSetting {
        /// The setting key.
        key: String,
        /// The stored value.
        value: String,
    },
    /// A TDS or TCS input that can never be right, or arithmetic overflow in the working.
    #[error(transparent)]
    Tds(#[from] ledgerly_tds::TdsError),
    /// A payroll input that can never be right, or arithmetic overflow in the pay working.
    #[error(transparent)]
    Payroll(#[from] ledgerly_payroll::PayrollError),
    /// The 2B file is for another GSTIN than the company's. Nothing was imported.
    #[error("this 2B file is for GSTIN {file}, not {company}")]
    Gstr2bWrongGstin {
        /// The GSTIN the file states.
        file: String,
        /// The company GSTIN the import was for.
        company: String,
    },
    /// The 2B file is for another return period than the one chosen. Nothing was imported.
    #[error("this 2B file is for {file}, not {wanted}")]
    Gstr2bWrongPeriod {
        /// The period the file states, as month and year.
        file: String,
        /// The period the import was for, as month and year.
        wanted: String,
    },
    /// GSTR-3B for the period was marked filed, so its 2B file and IMS actions are final.
    #[error(
        "GSTR-3B for the period starting {period_start} was marked filed on {filed_on}; its 2B file and IMS actions are final"
    )]
    GstrPeriodFiled {
        /// First day of the return period.
        period_start: ledgerly_core::Date,
        /// The day it was marked filed.
        filed_on: ledgerly_core::Date,
    },
    /// No 2B file was imported for the period, so there is no document to act on.
    #[error("no 2B file was imported for the period starting {period_start}")]
    Gstr2bNotImported {
        /// First day of the return period.
        period_start: ledgerly_core::Date,
    },
    /// The imported 2B file has no such document.
    #[error("the 2B file has no document {doc_number} from {supplier_gstin}")]
    ImsDocumentNotInFile {
        /// The supplier's GSTIN.
        supplier_gstin: String,
        /// The document number.
        doc_number: String,
    },
    /// The 2B document is marked reverse charge, and reverse-charge records are not part of IMS
    /// (GSTN IMS FAQ 8 and 17), so no IMS action can be taken on it. Nothing was recorded.
    #[error(
        "2B document {doc_number} from {supplier_gstin} is under reverse charge, which is not part of IMS, so it takes no IMS action"
    )]
    ImsReverseChargeRecord {
        /// The supplier's GSTIN.
        supplier_gstin: String,
        /// The document number.
        doc_number: String,
    },
    /// The AI activity log could not be written to the chosen file.
    #[error("the AI activity log could not be written to {}: {source}", path.display())]
    AiLogWrite {
        /// The file the export was asked to write.
        path: std::path::PathBuf,
        /// Why the write failed.
        source: std::io::Error,
    },
    /// No open assistant draft has this id: it was never stored, or it was already accepted or
    /// rejected.
    #[error("no open assistant draft {id}; it was never stored, or it was already decided")]
    UnknownAiDraft {
        /// The draft id asked for (the sequence number of its stored event).
        id: u64,
    },
    /// The company could not be read to name the keychain account of its cloud key.
    #[error("the company cannot be read to name its cloud key: {reason}")]
    AiKeyAccount {
        /// The engine's reason the books cannot be read.
        reason: String,
    },
    /// The books are blocked (a stored voucher the engine cannot replay), so the assistant has no
    /// ledgers to resolve names against and nothing is read.
    #[error("the books cannot be read, so the assistant has no ledgers to name: {reason}")]
    AiBooksBlocked {
        /// The engine's reason the books cannot be read.
        reason: String,
    },
    /// A stored assistant proposal could not be written or read back as JSON.
    #[error("assistant draft {id} cannot be read by this build: {reason}")]
    AiDraftUnreadable {
        /// The draft id (0 when it was not stored yet).
        id: u64,
        /// Why.
        reason: String,
    },
    /// The voucher is not in the books, so there is nothing to print.
    #[error("voucher {id} is not in the books; nothing to print")]
    UnknownVoucher {
        /// The voucher id asked for.
        id: u64,
    },
    /// The print crate failed on a template or a voucher it should have been able to print.
    #[error(transparent)]
    Print(#[from] ledgerly_print::template::PrintError),
    /// A backup setting is not valid, or a stored one is not one this build reads. It is never
    /// guessed.
    #[error("the backup setting {key} cannot be '{value}': {reason}")]
    BackupSetting {
        /// The setting key.
        key: &'static str,
        /// The value given or stored.
        value: String,
        /// Why it is refused.
        reason: String,
    },
    /// A setting of rule D-02 (round s32) is not one the rule takes, given or stored; nothing is
    /// stored and a stored value is never guessed.
    #[error("the rule setting {key} cannot be '{value}': {reason}")]
    RuleSetting {
        /// The setting key.
        key: &'static str,
        /// The value given or stored.
        value: String,
        /// Why it is refused.
        reason: String,
    },
    /// The other program's figures for the migration check could not be fetched or read.
    /// Nothing was compared and nothing was changed.
    #[error(transparent)]
    Check(#[from] ledgerly_tally_bridge::migration_check::CheckError),
    /// A change was saved, but the books could not be reloaded afterwards, so figures are not
    /// computed until a command or [`crate::Api::open`] reloads them.
    #[error(
        "the books could not be reloaded after a saved change; run a command or reopen the company file"
    )]
    Stale,
    /// The company uses security control and nobody is signed in, so nothing is read or changed
    /// (S23).
    #[error("this company uses security control; sign in with your user name and password first")]
    SignInRequired,
    /// The user name or the password is wrong, or the user is inactive. Which one is not said
    /// for a wrong name or password; the password is never part of the message.
    #[error("{0}")]
    SignInRefused(String),
    /// The signed-in user's security level does not allow this. Nothing was written.
    #[error("{0}")]
    AccessDenied(String),
    /// A security control change was refused (a bad name, a missing level, a predefined level
    /// that cannot be altered). Nothing was written.
    #[error("{0}")]
    Security(String),
}

/// `files` in one line.
fn shown(files: &[std::path::PathBuf]) -> String {
    let all: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    all.join(", ")
}
