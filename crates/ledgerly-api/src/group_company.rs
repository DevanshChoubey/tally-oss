//! Group companies (round s108): a name, two or more member companies and the date it starts from,
//! kept in a file of its own, outside the members' books.
//!
//! Sources, read 2026-12-21: the group company page
//! (<https://help.tallysolutions.com/tally-prime/tally-company/group-company-tally/>): a group
//! needs "at least two member companies", which "have the same Base Currency symbol and Formal
//! name"; a member is added by choosing it and removed by pressing Spacebar on it, and with two
//! members none can be removed; "The changes will be effective only after you reload the Group
//! Company"; a group is deleted from its alteration screen and "Deleting the group company does
//! not delete the member companies"; its reports consolidate the members "without affecting their
//! individual transactions". The older product's page
//! (<https://help.tallysolutions.com/docs/te9rel53/Maintaining_Company_Data/Maintaining_Group_Company/Creating_and_Altering_Group_Company.htm>):
//! "Entering a transaction is possible only in the member companies, and not group company".
//!
//! Ours, because the pages are silent:
//! - a group holds no books: it is the list of its members and a start date, so no voucher, master
//!   or return is entered in it, and creating, altering and deleting it never opens or changes a
//!   member's file;
//! - a company here has no base currency of its own (every company keeps its books in rupees), so
//!   members cannot differ in it;
//! - every report of the group opens each member again, so a change made in a member since the
//!   last report is in the next one. The member is opened for reading only: its file is not
//!   migrated, not put in another journal mode and not written;
//! - a member that is missing, protected with a password, made by a newer version, damaged, in
//!   use by another program, in need of the upgrade on open, using security control (a group cannot sign in to it), or whose
//!   books begin after the dates asked, refuses the report and is named. A report is never shown
//!   with a member left out;
//! - the dates asked must not be before the group's start date, nor before any member's books
//!   begin;
//! - balances between the members are not removed.

use std::path::{Path, PathBuf};

use ledgerly_core::{Date, Outcome, Unsupported};
use ledgerly_engine::upgrade::predefined_ledgers_upgrade;
use ledgerly_model::Scenario;
use ledgerly_reports::members::{MemberReport, Merged, consolidate_typed};
use ledgerly_reports::{ColumnSpec, Report, ReportFilter, ReportKind, ReportParams};
use ledgerly_store::{SqliteStore, StoreError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use ledgerly_reports::members::{BETWEEN_NOTE, MemberLayout, MemberRefusal, TOTAL_LABEL};

use crate::error::ApiError;
use crate::facade::Api;
use crate::report::ExportFormat;

/// The file extension of a group company's file, without the dot.
pub const GROUP_FILE_EXTENSION: &str = "ledgerly-group";

/// Why a member company's files cannot be read for a group company.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberFault {
    /// The company file cannot be found.
    Missing,
    /// The company file cannot be read.
    Unreadable,
    /// Another program holds the company file.
    InUse,
    /// The company is protected with a password.
    Protected,
    /// The company was made by a newer version.
    Newer,
    /// The company file is damaged or is not a company file.
    Damaged,
    /// The company file holds text that cannot be read; the program's words say what.
    BadEncoding(String),
    /// The company uses security control, and a group cannot sign in to it.
    SecurityControl,
    /// Any other reason, in the program's own English words.
    Other(String),
}

impl MemberFault {
    /// The reason in English, as a clause that follows the member's name.
    #[must_use]
    pub fn english(&self) -> String {
        match self {
            MemberFault::Missing => "its company file cannot be found".to_owned(),
            MemberFault::Unreadable => "its company file cannot be read".to_owned(),
            MemberFault::InUse => {
                "its company file is in use by another program; close it there and try again"
                    .to_owned()
            }
            MemberFault::Protected => {
                "it is protected with a password, and a group company cannot open it".to_owned()
            }
            MemberFault::Newer => {
                "it was made by a newer version of Ledgerly. Update Ledgerly.".to_owned()
            }
            MemberFault::Damaged => {
                "its company file is damaged or is not a company file".to_owned()
            }
            MemberFault::BadEncoding(text) => format!("its company file cannot be read: {text}"),
            MemberFault::SecurityControl => {
                "it uses security control, and a group company cannot sign in to it".to_owned()
            }
            MemberFault::Other(text) => text.clone(),
        }
    }
}

/// Why a group company cannot be made: what to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupFault {
    /// The name is empty.
    NoName,
    /// Fewer than two member companies.
    TooFewMembers,
    /// A company is chosen twice.
    ChosenTwice,
    /// A file cannot be a member.
    CannotBeMember {
        /// The file.
        path: PathBuf,
        /// Why.
        fault: MemberFault,
    },
    /// Two members are named alike.
    SameName {
        /// The name.
        name: String,
    },
    /// The start date is before a member's books begin.
    StartsBeforeBooks {
        /// The member.
        name: String,
        /// The day its books begin.
        begins: Date,
    },
}

impl GroupFault {
    /// The fault in English words.
    #[must_use]
    pub fn english(&self) -> String {
        match self {
            GroupFault::NoName => "Enter a name for the group company.".to_owned(),
            GroupFault::TooFewMembers => "Choose at least two member companies.".to_owned(),
            GroupFault::ChosenTwice => "A company is chosen twice.".to_owned(),
            GroupFault::CannotBeMember { path, fault } => {
                format!("{} cannot be a member: {}", path.display(), fault.english())
            }
            GroupFault::SameName { name } => {
                format!("Two member companies are named {name}. Rename one of them first.")
            }
            GroupFault::StartsBeforeBooks { name, begins } => format!(
                "The books of {name} begin on {begins}. Start the group on or after that day."
            ),
        }
    }
}

impl std::fmt::Display for GroupFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.english())
    }
}

/// Why a group company's report or export cannot be had. It names the group or the member, so a
/// screen can say it in any language; [`GroupRefusal::to_unsupported`] has the English words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupRefusal {
    /// The report is not one a group has.
    NotThisReport {
        /// The group.
        group: String,
    },
    /// The columns asked are not one column or one for each member.
    ManyColumns {
        /// The group.
        group: String,
    },
    /// The dates start before the group does.
    BeforeStart {
        /// The group.
        group: String,
        /// The day it starts.
        from: Date,
    },
    /// A member cannot be opened or read.
    Member {
        /// The member.
        member: String,
        /// Why.
        fault: MemberFault,
    },
    /// A member's books begin after the day asked.
    BooksBegin {
        /// The member.
        member: String,
        /// The day its books begin.
        begins: Date,
        /// The day asked.
        day: Date,
    },
    /// A member was made by an older version and has to be opened on its own once.
    NeedsUpgrade {
        /// The member.
        member: String,
    },
    /// A member's own report is refused.
    MemberRefused {
        /// The member.
        member: String,
        /// What the member could not give.
        what: String,
        /// Why not, in the words of the report that refused.
        reason: String,
    },
    /// The members' reports cannot be added up.
    Add(MemberRefusal),
    /// A group's reports are not printed.
    NotPrinted,
}

impl GroupRefusal {
    /// The refusal in English: what could not be had and why.
    #[must_use]
    pub fn to_unsupported(&self) -> Unsupported {
        match self {
            GroupRefusal::NotThisReport { group } => Unsupported {
                what: format!("{group}: this report"),
                reason: "A group company has the Trial Balance, the Balance Sheet and the Profit & Loss A/c. Open a member company for other reports."
                    .to_owned(),
            },
            GroupRefusal::ManyColumns { group } => Unsupported {
                what: format!("{group}: report columns"),
                reason: "A group company's report has one column, or one column for each member. Choose one of them."
                    .to_owned(),
            },
            GroupRefusal::BeforeStart { group, from } => Unsupported {
                what: format!("{group}: dates"),
                reason: format!("{group} starts on {from}. Choose dates from then."),
            },
            GroupRefusal::Member { member, fault } => refused(member, &fault.english()),
            GroupRefusal::BooksBegin {
                member,
                begins,
                day,
            } => refused(
                member,
                &format!("its books begin on {begins}, after {day}. Choose dates from then."),
            ),
            GroupRefusal::NeedsUpgrade { member } => refused(
                member,
                "it was made by an older version and needs to be opened on its own once to bring it up to date",
            ),
            GroupRefusal::MemberRefused {
                member,
                what,
                reason,
            } => Unsupported {
                what: format!("{what} ({member})"),
                reason: format!("{member}: {reason}"),
            },
            GroupRefusal::Add(refusal) => refusal.to_unsupported(),
            GroupRefusal::NotPrinted => Unsupported {
                what: "print of a group company report".to_owned(),
                reason: "A group company's reports are not printed yet. Export to CSV or Excel instead."
                    .to_owned(),
            },
        }
    }
}

/// What [`GroupCompany::report_typed`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupReport {
    /// The group's report.
    Report(Box<Report>),
    /// The report cannot be had; the group or the member is named.
    Refused(GroupRefusal),
}

/// What [`GroupCompany::export_typed`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupExport {
    /// The file was written.
    Written,
    /// The report cannot be had or is not exported; the group or the member is named.
    Refused(GroupRefusal),
}

/// Why a group company could not be made, changed, saved or read.
#[derive(Debug, Error)]
pub enum GroupError {
    /// What was chosen cannot be a group company; the text says what to change.
    #[error("{0}")]
    Invalid(GroupFault),
    /// The group's file could not be read or written; nothing was changed.
    #[error("the group company file {} cannot be used: {reason}", path.display())]
    File {
        /// The file.
        path: PathBuf,
        /// Why.
        reason: String,
    },
}

/// One member company of a group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupMember {
    /// The company's name when it was chosen: the heading of its column.
    pub name: String,
    /// Where its company file is.
    pub path: PathBuf,
}

/// A group company.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupCompany {
    /// The group's name.
    pub name: String,
    /// The member companies, in the order chosen.
    pub members: Vec<GroupMember>,
    /// The first date its reports can start from.
    pub from: Date,
}

fn invalid(fault: GroupFault) -> GroupError {
    GroupError::Invalid(fault)
}

impl GroupCompany {
    /// A group company of the company files in `paths`. Each file is read for its name and the day
    /// its books begin, without being changed.
    ///
    /// # Errors
    /// [`GroupError::Invalid`] for an empty name, fewer than two members, a company chosen twice, two
    /// members of one name, a file that is not a company file that can be read (an encrypted one
    /// cannot be), or a start date before a member's books begin.
    pub fn new(name: &str, paths: &[PathBuf], from: Date) -> Result<Self, GroupError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid(GroupFault::NoName));
        }
        if paths.len() < 2 {
            return Err(invalid(GroupFault::TooFewMembers));
        }
        let mut members: Vec<GroupMember> = Vec::with_capacity(paths.len());
        for path in paths {
            if members.iter().any(|m| m.path == *path) {
                return Err(invalid(GroupFault::ChosenTwice));
            }
            let company = SqliteStore::peek_company(path).map_err(|error| {
                invalid(GroupFault::CannotBeMember {
                    path: path.clone(),
                    fault: why_store(&error),
                })
            })?;
            if members.iter().any(|m| m.name == company.name) {
                return Err(invalid(GroupFault::SameName { name: company.name }));
            }
            if from < company.books_begin {
                return Err(invalid(GroupFault::StartsBeforeBooks {
                    name: company.name,
                    begins: company.books_begin,
                }));
            }
            members.push(GroupMember {
                name: company.name,
                path: path.clone(),
            });
        }
        Ok(GroupCompany {
            name: name.to_owned(),
            members,
            from,
        })
    }

    /// Saves the group to its own file at `path`, whole or not at all. No member is opened.
    ///
    /// # Errors
    /// [`GroupError::File`] when the file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), GroupError> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|error| GroupError::File {
            path: path.to_path_buf(),
            reason: error.to_string(),
        })?;
        ledgerly_reports::export::write_file(path, &bytes).map_err(|error| GroupError::File {
            path: path.to_path_buf(),
            reason: error.to_string(),
        })
    }

    /// Reads the group saved at `path`. No member is opened.
    ///
    /// # Errors
    /// [`GroupError::File`] when the file cannot be read or is not a group company, or holds fewer
    /// than two members.
    pub fn load(path: &Path) -> Result<Self, GroupError> {
        let fail = |reason: String| GroupError::File {
            path: path.to_path_buf(),
            reason,
        };
        let bytes = std::fs::read(path).map_err(|error| fail(error.to_string()))?;
        let group: GroupCompany =
            serde_json::from_slice(&bytes).map_err(|error| fail(error.to_string()))?;
        if group.members.len() < 2 {
            return Err(fail("it holds fewer than two member companies".to_owned()));
        }
        Ok(group)
    }

    /// Deletes the group saved at `path`. The member companies' files are not opened or changed.
    ///
    /// # Errors
    /// [`GroupError::File`] when the file cannot be removed.
    pub fn delete(path: &Path) -> Result<(), GroupError> {
        std::fs::remove_file(path).map_err(|error| GroupError::File {
            path: path.to_path_buf(),
            reason: error.to_string(),
        })
    }

    /// The group's report for `params`: the Trial Balance, the Balance Sheet or the Profit & Loss
    /// A/c, each member's own report for the same dates added up; with
    /// [`MemberLayout::ByMember`] a column for each member, then the total.
    ///
    /// `Outcome::Unsupported` names the member (or the group) and why when the report cannot be
    /// had; no report is shown with a member left out.
    ///
    /// # Errors
    /// [`ApiError::Report`] when the members' reports cannot be added up (see
    /// [`ledgerly_reports::members::consolidate`]).
    pub fn report(
        &self,
        params: &ReportParams,
        layout: MemberLayout,
    ) -> Result<Outcome<Report>, ApiError> {
        Ok(match self.report_typed(params, layout)? {
            GroupReport::Report(report) => Outcome::Value(*report),
            GroupReport::Refused(refused) => Outcome::Unsupported(refused.to_unsupported()),
        })
    }

    /// The same as [`GroupCompany::report`], with the refusal as a [`GroupRefusal`] that a screen
    /// can word in any language, instead of English text.
    ///
    /// # Errors
    /// The errors of [`GroupCompany::report`].
    pub fn report_typed(
        &self,
        params: &ReportParams,
        layout: MemberLayout,
    ) -> Result<GroupReport, ApiError> {
        if let Some(refused) = self.refuse_request(params) {
            return Ok(GroupReport::Refused(refused));
        }
        let mut reports = Vec::with_capacity(self.members.len());
        for member in &self.members {
            match member_report(member, params) {
                Ok(report) => reports.push(MemberReport {
                    name: member.name.clone(),
                    report,
                }),
                Err(refused) => return Ok(GroupReport::Refused(refused)),
            }
        }
        Ok(match consolidate_typed(params, &reports, layout)? {
            Merged::Report(report) => GroupReport::Report(report),
            Merged::Refused(refused) => GroupReport::Refused(GroupRefusal::Add(refused)),
        })
    }

    /// Writes the group's report to `path` as CSV or XLSX, with the columns of `layout`. The PDF is
    /// refused in words: the group's reports are not printed.
    ///
    /// # Errors
    /// The errors of [`GroupCompany::report`], and [`ApiError::Report`] when the file cannot be
    /// written.
    pub fn export(
        &self,
        params: &ReportParams,
        layout: MemberLayout,
        format: ExportFormat,
        path: &Path,
    ) -> Result<Outcome<()>, ApiError> {
        Ok(match self.export_typed(params, layout, format, path)? {
            GroupExport::Written => Outcome::Value(()),
            GroupExport::Refused(refused) => Outcome::Unsupported(refused.to_unsupported()),
        })
    }

    /// The same as [`GroupCompany::export`], with the refusal as a [`GroupRefusal`].
    ///
    /// # Errors
    /// The errors of [`GroupCompany::export`].
    pub fn export_typed(
        &self,
        params: &ReportParams,
        layout: MemberLayout,
        format: ExportFormat,
        path: &Path,
    ) -> Result<GroupExport, ApiError> {
        let write: fn(&Report, &Path) -> Result<(), ledgerly_reports::ReportError> = match format {
            ExportFormat::Csv => ledgerly_reports::export::to_csv_file,
            ExportFormat::Xlsx => ledgerly_reports::export::to_xlsx,
            ExportFormat::Pdf => return Ok(GroupExport::Refused(GroupRefusal::NotPrinted)),
        };
        match self.report_typed(params, layout)? {
            GroupReport::Report(report) => {
                write(&report, path)?;
                Ok(GroupExport::Written)
            }
            GroupReport::Refused(refused) => Ok(GroupExport::Refused(refused)),
        }
    }

    /// Why the request cannot be had from a group at all, before any member is opened.
    fn refuse_request(&self, params: &ReportParams) -> Option<GroupRefusal> {
        let reports = matches!(
            params.kind,
            ReportKind::TrialBalance | ReportKind::BalanceSheet | ReportKind::ProfitAndLoss
        );
        if !reports {
            return Some(GroupRefusal::NotThisReport {
                group: self.name.clone(),
            });
        }
        if params.columns != ColumnSpec::Single {
            return Some(GroupRefusal::ManyColumns {
                group: self.name.clone(),
            });
        }
        if params.period.from() < self.from {
            return Some(GroupRefusal::BeforeStart {
                group: self.name.clone(),
                from: self.from,
            });
        }
        None
    }
}

/// A refusal naming `member`.
fn refused(member: &str, reason: &str) -> Unsupported {
    Unsupported {
        what: member.to_owned(),
        reason: format!("{member}: {reason}"),
    }
}

/// Why a company file cannot be opened.
fn why_store(error: &StoreError) -> MemberFault {
    match error {
        StoreError::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound => {
            MemberFault::Missing
        }
        StoreError::Io { .. }
        | StoreError::Moved
        | StoreError::NotBuilt(_)
        | StoreError::BackupChain(_)
        | StoreError::NoLock { .. }
        | StoreError::UnmergedChanges(_) => MemberFault::Unreadable,
        StoreError::Encrypted(_) | StoreError::VaultRefused(_) => MemberFault::Protected,
        StoreError::SchemaTooNew { .. } => MemberFault::Newer,
        StoreError::Sqlite(_) if error.is_in_use() => MemberFault::InUse,
        StoreError::Sqlite(_) if error.is_unreachable() => MemberFault::Unreadable,
        StoreError::FileBusy(_) => MemberFault::InUse,
        StoreError::NotACompanyFile(_)
        | StoreError::Damaged(_)
        | StoreError::Sqlite(_)
        | StoreError::Unsupported { .. }
        | StoreError::ChainBroken(_) => MemberFault::Damaged,
        StoreError::Encoding(text) => MemberFault::BadEncoding(text.clone()),
    }
}

/// Why an open or a read of a member failed.
fn why_api(error: &ApiError) -> MemberFault {
    if let ApiError::Store(store) = error {
        why_store(store)
    } else if matches!(error, ApiError::SignInRequired) {
        MemberFault::SecurityControl
    } else if let ApiError::AccessDenied(text) = error {
        MemberFault::Other(text.clone())
    } else {
        MemberFault::Other(error.to_string())
    }
}

/// A refusal that names `member` for a reason `fault`.
fn member_fault(member: &GroupMember, fault: MemberFault) -> GroupRefusal {
    GroupRefusal::Member {
        member: member.name.clone(),
        fault,
    }
}

/// One member's own report for `params`, from its books opened for reading only, or the refusal
/// naming it.
fn member_report(member: &GroupMember, params: &ReportParams) -> Result<Report, GroupRefusal> {
    if params.filter != ReportFilter::default() || matches!(params.scenario, Scenario::WithTypes(_))
    {
        return Err(GroupRefusal::MemberRefused {
            member: member.name.clone(),
            what: "group report: a selection of ledgers, groups or voucher types".to_owned(),
            reason: "each company numbers its own ledgers, groups and voucher types, so one \
                     selection cannot be applied to every member"
                .to_owned(),
        });
    }
    let api =
        Api::open_read_only(&member.path).map_err(|error| member_fault(member, why_api(&error)))?;
    check_books(&api, member, params)?;
    match api.report(params) {
        Ok(Outcome::Value(report)) => Ok(report),
        Ok(Outcome::Unsupported(u)) => Err(GroupRefusal::MemberRefused {
            member: member.name.clone(),
            what: u.what,
            reason: u.reason,
        }),
        Err(error) => Err(member_fault(member, why_api(&error))),
    }
}

/// The checks that the member's books can give the report asked.
fn check_books(api: &Api, member: &GroupMember, params: &ReportParams) -> Result<(), GroupRefusal> {
    let books = match api.cached_books() {
        Ok(Outcome::Value(books)) => books,
        Ok(Outcome::Unsupported(u)) => {
            return Err(GroupRefusal::MemberRefused {
                member: member.name.clone(),
                what: u.what,
                reason: u.reason,
            });
        }
        Err(error) => return Err(member_fault(member, why_api(&error))),
    };
    let day = if matches!(params.kind, ReportKind::ProfitAndLoss) {
        params.period.from()
    } else {
        params.as_of
    };
    if day < books.company.books_begin {
        return Err(GroupRefusal::BooksBegin {
            member: member.name.clone(),
            begins: books.company.books_begin,
            day,
        });
    }
    match predefined_ledgers_upgrade(books) {
        Ok(Outcome::Value(plan)) if !plan.events.is_empty() => Err(GroupRefusal::NeedsUpgrade {
            member: member.name.clone(),
        }),
        Ok(Outcome::Value(_) | Outcome::Unsupported(_)) => Ok(()),
        Err(error) => Err(member_fault(member, MemberFault::Other(error.to_string()))),
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::ffi;

    use super::*;

    #[test]
    fn only_a_corrupt_file_is_said_to_be_damaged() {
        // derived: SQLite's result codes (<https://www.sqlite.org/rescode.html>): BUSY and LOCKED
        // are conflicts with another connection, CANTOPEN and IOERR say the file could not be
        // opened or read, and CORRUPT and NOTADB that its content is wrong.
        for (code, fault) in [
            (ffi::SQLITE_BUSY, MemberFault::InUse),
            (ffi::SQLITE_LOCKED, MemberFault::InUse),
            (ffi::SQLITE_CANTOPEN, MemberFault::Unreadable),
            (ffi::SQLITE_IOERR, MemberFault::Unreadable),
            (ffi::SQLITE_PERM, MemberFault::Unreadable),
            (ffi::SQLITE_CORRUPT, MemberFault::Damaged),
            (ffi::SQLITE_NOTADB, MemberFault::Damaged),
        ] {
            let error =
                StoreError::Sqlite(rusqlite::Error::SqliteFailure(ffi::Error::new(code), None));
            assert_eq!(why_store(&error), fault, "SQLite code {code}");
        }
    }
}
