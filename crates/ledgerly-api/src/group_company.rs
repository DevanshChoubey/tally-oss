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
//!   need of the upgrade on open, using security control (a group cannot sign in to it), or whose
//!   books begin after the dates asked, refuses the report and is named. A report is never shown
//!   with a member left out;
//! - the dates asked must not be before the group's start date, nor before any member's books
//!   begin;
//! - balances between the members are not removed.

use std::path::{Path, PathBuf};

use ledgerly_core::{Date, Outcome, Unsupported};
use ledgerly_engine::upgrade::predefined_ledgers_upgrade;
use ledgerly_reports::members::{MemberReport, consolidate};
use ledgerly_reports::{ColumnSpec, Report, ReportKind, ReportParams};
use ledgerly_store::{SqliteStore, StoreError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use ledgerly_reports::members::{BETWEEN_NOTE, MemberLayout, TOTAL_LABEL};

use crate::error::ApiError;
use crate::facade::Api;
use crate::report::ExportFormat;

/// The file extension of a group company's file, without the dot.
pub const GROUP_FILE_EXTENSION: &str = "ledgerly-group";

/// Why a group company could not be made, changed, saved or read.
#[derive(Debug, Error)]
pub enum GroupError {
    /// What was chosen cannot be a group company; the text says what to change.
    #[error("{0}")]
    Invalid(String),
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

fn invalid(text: impl Into<String>) -> GroupError {
    GroupError::Invalid(text.into())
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
            return Err(invalid("Enter a name for the group company."));
        }
        if paths.len() < 2 {
            return Err(invalid("Choose at least two member companies."));
        }
        let mut members: Vec<GroupMember> = Vec::with_capacity(paths.len());
        for path in paths {
            if members.iter().any(|m| m.path == *path) {
                return Err(invalid("A company is chosen twice."));
            }
            let company = SqliteStore::peek_company(path).map_err(|error| {
                invalid(format!(
                    "{} cannot be a member: {}",
                    path.display(),
                    why_store(&error)
                ))
            })?;
            if members.iter().any(|m| m.name == company.name) {
                return Err(invalid(format!(
                    "Two member companies are named {}. Rename one of them first.",
                    company.name
                )));
            }
            if from < company.books_begin {
                return Err(invalid(format!(
                    "The books of {} begin on {}. Start the group on or after that day.",
                    company.name, company.books_begin
                )));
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
        if let Some(refused) = self.refuse_request(params) {
            return Ok(Outcome::Unsupported(refused));
        }
        let mut reports = Vec::with_capacity(self.members.len());
        for member in &self.members {
            match member_report(member, params) {
                Ok(report) => reports.push(MemberReport {
                    name: member.name.clone(),
                    report,
                }),
                Err(refused) => return Ok(Outcome::Unsupported(refused)),
            }
        }
        Ok(consolidate(params, &reports, layout)?)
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
        let write: fn(&Report, &Path) -> Result<(), ledgerly_reports::ReportError> = match format {
            ExportFormat::Csv => ledgerly_reports::export::to_csv_file,
            ExportFormat::Xlsx => ledgerly_reports::export::to_xlsx,
            ExportFormat::Pdf => {
                return Ok(Outcome::unsupported(
                    "print of a group company report",
                    "A group company's reports are not printed yet. Export to CSV or Excel instead.",
                ));
            }
        };
        match self.report(params, layout)? {
            Outcome::Value(report) => {
                write(&report, path)?;
                Ok(Outcome::Value(()))
            }
            Outcome::Unsupported(refused) => Ok(Outcome::Unsupported(refused)),
        }
    }

    /// Why the request cannot be had from a group at all, before any member is opened.
    fn refuse_request(&self, params: &ReportParams) -> Option<Unsupported> {
        let reports = matches!(
            params.kind,
            ReportKind::TrialBalance | ReportKind::BalanceSheet | ReportKind::ProfitAndLoss
        );
        if !reports {
            return Some(Unsupported {
                what: format!("{}: this report", self.name),
                reason: "A group company has the Trial Balance, the Balance Sheet and the Profit & Loss A/c. Open a member company for other reports."
                    .to_owned(),
            });
        }
        if params.columns != ColumnSpec::Single {
            return Some(Unsupported {
                what: format!("{}: report columns", self.name),
                reason: "A group company's report has one column, or one column for each member. Choose one of them."
                    .to_owned(),
            });
        }
        if params.period.from() < self.from {
            return Some(Unsupported {
                what: format!("{}: dates", self.name),
                reason: format!(
                    "{} starts on {}. Choose dates from then.",
                    self.name, self.from
                ),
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

/// Why a company file cannot be opened, in words for the user.
fn why_store(error: &StoreError) -> String {
    match error {
        StoreError::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound => {
            "its company file cannot be found".to_owned()
        }
        StoreError::Io { .. } => "its company file cannot be read".to_owned(),
        StoreError::Encrypted(_) | StoreError::VaultRefused(_) => {
            "it is protected with a password, and a group company cannot open it".to_owned()
        }
        StoreError::SchemaTooNew { .. } => {
            "it was made by a newer version of Ledgerly. Update Ledgerly.".to_owned()
        }
        StoreError::NotACompanyFile(_)
        | StoreError::Sqlite(_)
        | StoreError::Unsupported { .. }
        | StoreError::ChainBroken(_) => {
            "its company file is damaged or is not a company file".to_owned()
        }
        StoreError::Encoding(text) => format!("its company file cannot be read: {text}"),
        StoreError::Moved | StoreError::NotBuilt(_) | StoreError::BackupChain(_) => {
            "its company file cannot be read".to_owned()
        }
    }
}

/// Why an open or a read of a member failed, in words for the user.
fn why_api(error: &ApiError) -> String {
    if let ApiError::Store(store) = error {
        why_store(store)
    } else if matches!(error, ApiError::SignInRequired) {
        "it uses security control, and a group company cannot sign in to it".to_owned()
    } else if let ApiError::AccessDenied(text) = error {
        text.clone()
    } else {
        error.to_string()
    }
}

/// One member's own report for `params`, from its books opened for reading only, or the refusal
/// naming it.
fn member_report(member: &GroupMember, params: &ReportParams) -> Result<Report, Unsupported> {
    let api = Api::open_read_only(&member.path)
        .map_err(|error| refused(&member.name, &why_api(&error)))?;
    check_books(&api, member, params)?;
    match api.report(params) {
        Ok(Outcome::Value(report)) => Ok(report),
        Ok(Outcome::Unsupported(u)) => Err(Unsupported {
            what: format!("{} ({})", u.what, member.name),
            reason: format!("{}: {}", member.name, u.reason),
        }),
        Err(error) => Err(refused(&member.name, &why_api(&error))),
    }
}

/// The checks that the member's books can give the report asked.
fn check_books(api: &Api, member: &GroupMember, params: &ReportParams) -> Result<(), Unsupported> {
    let books = match api.cached_books() {
        Ok(Outcome::Value(books)) => books,
        Ok(Outcome::Unsupported(u)) => {
            return Err(Unsupported {
                what: format!("{} ({})", u.what, member.name),
                reason: format!("{}: {}", member.name, u.reason),
            });
        }
        Err(error) => return Err(refused(&member.name, &why_api(&error))),
    };
    let day = if matches!(params.kind, ReportKind::ProfitAndLoss) {
        params.period.from()
    } else {
        params.as_of
    };
    if day < books.company.books_begin {
        return Err(refused(
            &member.name,
            &format!(
                "its books begin on {}, after {day}. Choose dates from then.",
                books.company.books_begin
            ),
        ));
    }
    match predefined_ledgers_upgrade(books) {
        Ok(Outcome::Value(plan)) if !plan.events.is_empty() => Err(refused(
            &member.name,
            "it was made by an older version and needs to be opened on its own once to bring it up to date",
        )),
        Ok(Outcome::Value(_) | Outcome::Unsupported(_)) => Ok(()),
        Err(error) => Err(refused(&member.name, &error.to_string())),
    }
}
