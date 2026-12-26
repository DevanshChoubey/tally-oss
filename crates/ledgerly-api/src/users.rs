//! Users and security control of a company (S23, gap report blocker 7). The levels and their
//! rules are in [`crate::security`], with the help pages they follow.
//!
//! # What is stored where
//!
//! The user directory is in the event log, as audited setting changes, so the edit log shows who
//! created a user, changed a level or switched security on:
//!
//! - `security.control`: `Yes` or `No` ("Control User Access to Company Data");
//! - `user.<id>.name`, `user.<id>.level`, `user.<id>.active` (`Yes` or `No`);
//! - `user.<id>.password`: the text `changed` each time a password is set. The hash is not here;
//! - `security.level.<name>`: a security level as JSON (an empty value removes it).
//!
//! Each password hash (argon2id, [`crate::password`]) is kept in the company file outside the
//! log, so no hash is ever shown by a report or kept for ever by the append-only chain.
//!
//! # Who user 1 is
//!
//! A company without security control has one local user, user 1, and every change before
//! security was switched on is attributed to that user. Switching security on makes user 1 the
//! administrator, with the name and password given then: the person who owned the unsecured file
//! is the one who secures it. Later users get the next free number.
//!
//! # Signed in
//!
//! When security control is on, opening the company signs nobody in: every read and every
//! change is refused with [`ApiError::SignInRequired`] until [`Api::sign_in`] succeeds, and each
//! change is then attributed to the signed-in user. A change attributed to anybody else (an
//! import or assistant acting for another user) is refused.

use std::collections::BTreeMap;

use ledgerly_core::{Date, Outcome, UserId, VoucherId};
use ledgerly_model::{Books, MasterSnapshot};
use ledgerly_reports::ReportKind;
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_store::{Actor, AuditRecord, Event};

use crate::ApiError;
use crate::facade::Api;
use crate::password::{Password, hash_password, verify_password};
use crate::security::{
    Action, Facility, ReportFacility, SecurityLevel, back_dated_refusal, permits,
};

/// The level shown for the administrator. It is not a security level: the administrator may do
/// everything, and only the administrator manages users and levels.
pub const ADMINISTRATOR: &str = "Administrator";

const CONTROL_KEY: &str = "security.control";
const LEVEL_PREFIX: &str = "security.level.";
const PASSWORD_CHANGED: &str = "changed";

/// One user of a company with security control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserAccount {
    /// The user's number, recorded on every change they make.
    pub id: UserId,
    /// User name, used to sign in.
    pub name: String,
    /// Security level name, or [`ADMINISTRATOR`].
    pub level: String,
    /// Only active users may sign in.
    pub active: bool,
}

impl UserAccount {
    /// Whether this is the administrator.
    #[must_use]
    pub fn is_administrator(&self) -> bool {
        self.level == ADMINISTRATOR
    }
}

/// The security settings read from the log.
#[derive(Debug, Clone, Default)]
struct Config {
    enabled: bool,
    users: BTreeMap<u64, UserAccount>,
    /// Levels defined or redefined in the log, by name.
    levels: BTreeMap<String, SecurityLevel>,
    /// The highest user number any `user.<id>.` key names.
    max_id: u64,
}

impl Config {
    fn from_records(records: &[AuditRecord]) -> Self {
        let mut cfg = Self::default();
        let mut names: BTreeMap<u64, String> = BTreeMap::new();
        let mut levels: BTreeMap<u64, String> = BTreeMap::new();
        let mut active: BTreeMap<u64, bool> = BTreeMap::new();
        for rec in records {
            let Event::SettingChanged { key, after, .. } = &rec.event else {
                continue;
            };
            if key == CONTROL_KEY {
                cfg.enabled = after == "Yes";
            } else if let Some(name) = key.strip_prefix(LEVEL_PREFIX) {
                if after.is_empty() {
                    cfg.levels.remove(name);
                } else if let Ok(level) = serde_json::from_str::<SecurityLevel>(after) {
                    cfg.levels.insert(name.to_owned(), level);
                } else {
                    tracing::warn!(level = name, "a stored security level could not be read");
                }
            } else if let Some((id, field)) = key
                .strip_prefix("user.")
                .and_then(|rest| rest.split_once('.'))
                && let Ok(id) = id.parse::<u64>()
            {
                cfg.max_id = cfg.max_id.max(id);
                match field {
                    "name" => {
                        names.insert(id, after.clone());
                    }
                    "level" => {
                        levels.insert(id, after.clone());
                    }
                    "active" => {
                        active.insert(id, after == "Yes");
                    }
                    _ => {}
                }
            }
        }
        for (id, level) in levels {
            if level.is_empty() {
                continue;
            }
            cfg.users.insert(
                id,
                UserAccount {
                    id: UserId(id),
                    name: names.get(&id).cloned().unwrap_or_default(),
                    level,
                    active: active.get(&id).copied().unwrap_or(true),
                },
            );
        }
        cfg
    }

    /// Every level: the predefined ones, with Data Entry as the log redefines it, then the
    /// user-defined ones in name order.
    fn all_levels(&self) -> Vec<SecurityLevel> {
        let mut out: Vec<SecurityLevel> = SecurityLevel::predefined()
            .into_iter()
            .map(|l| self.levels.get(&l.name).cloned().unwrap_or(l))
            .collect();
        for (name, level) in &self.levels {
            if !SecurityLevel::is_predefined(name) {
                out.push(level.clone());
            }
        }
        out
    }

    fn user_named(&self, name: &str) -> Option<&UserAccount> {
        let wanted = name.trim();
        self.users
            .values()
            .find(|u| u.name.eq_ignore_ascii_case(wanted))
    }
}

/// Security state of an open company: the settings, and who is signed in.
#[derive(Debug, Clone, Default)]
pub(crate) struct Session {
    config: Config,
    pub(crate) signed_in: Option<UserId>,
    /// The wrong passwords sent by the computers this company is shared with.
    pub(crate) guesses: crate::sign_in_guesses::Guesses,
}

impl Session {
    /// Re-reads the settings after the log changed. The signed-in user stays signed in; a user
    /// made inactive is refused at the next call.
    pub(crate) fn refresh(&mut self, records: &[AuditRecord]) {
        self.config = Config::from_records(records);
        if !self.config.enabled {
            self.signed_in = None;
        }
    }

    /// The signed-in user, active and still in the directory.
    fn user(&self) -> Option<&UserAccount> {
        let id = self.signed_in?;
        self.config.users.get(&id.0).filter(|u| u.active)
    }
}

fn setting(key: String, before: Option<&str>, after: &str) -> Option<Event> {
    let before = before.unwrap_or_default();
    (before != after).then(|| Event::SettingChanged {
        key,
        before: before.to_owned(),
        after: after.to_owned(),
    })
}

fn yes_no(on: bool) -> &'static str {
    if on { "Yes" } else { "No" }
}

fn user_of(actor: &Actor) -> UserId {
    match actor {
        Actor::User(user) => *user,
        Actor::Import { on_behalf_of, .. } | Actor::Assistant { on_behalf_of, .. } => *on_behalf_of,
    }
}

/// The report facility a report belongs to.
fn report_facility(kind: &ReportKind) -> ReportFacility {
    match kind {
        ReportKind::TrialBalance => ReportFacility::TrialBalance,
        ReportKind::BalanceSheet => ReportFacility::BalanceSheet,
        ReportKind::ProfitAndLoss => ReportFacility::ProfitAndLoss,
        ReportKind::GroupSummary(_) | ReportKind::GroupLedgers(_) => ReportFacility::GroupSummary,
        // The interest reports show the balances of any ledger, a bank account's too.
        ReportKind::LedgerVouchers(_)
        | ReportKind::Forex(_)
        | ReportKind::Analysis(
            AnalysisKind::Interest | AnalysisKind::CashBankBook | AnalysisKind::LedgerInterest(_),
        ) => ReportFacility::Ledger,
        ReportKind::DayBook => ReportFacility::DayBook,
        ReportKind::Register(_) | ReportKind::ChequeRegister => ReportFacility::Registers,
        ReportKind::Outstanding { .. } | ReportKind::Analysis(AnalysisKind::CreditLimits) => {
            ReportFacility::Outstandings
        }
        // A statement in another currency is that statement.
        ReportKind::Analysis(AnalysisKind::InCurrency(statement, ..)) => {
            report_facility(&statement.kind())
        }
        ReportKind::StockSummary | ReportKind::GodownSummary | ReportKind::BatchSummary => {
            ReportFacility::StockSummary
        }
        ReportKind::CostCategorySummary
        | ReportKind::CostCentreBreakup(_)
        | ReportKind::CostLedgerBreakup(_) => ReportFacility::CostCentres,
        ReportKind::Analysis(_) => ReportFacility::Analysis,
        ReportKind::Audit(_) => ReportFacility::EditLog,
    }
}

/// Every report facility a user needs for a report: its own ([`report_facility`]) and, for a report
/// of round s111, that of each other report whose figures it shows, so that a level denied the
/// Balance Sheet does not read it in another form ("select the report you want to restrict",
/// <https://help.tallysolutions.com/security-levels/>, read 2026-12-21).
fn facilities(kind: &ReportKind) -> Vec<ReportFacility> {
    let mut all = vec![report_facility(kind)];
    let ReportKind::Analysis(analysis) = kind else {
        return all;
    };
    match analysis {
        AnalysisKind::Schedule3BalanceSheet => all.push(ReportFacility::BalanceSheet),
        AnalysisKind::Schedule3ProfitAndLoss => all.push(ReportFacility::ProfitAndLoss),
        // The bills falling due, and the balances of the bank and cash ledgers.
        AnalysisKind::CashFlowProjection { .. } => {
            all.extend([ReportFacility::Outstandings, ReportFacility::Ledger]);
        }
        // The bills of a party: a supplier's, or those interest runs on.
        AnalysisKind::MsmeInterest
        | AnalysisKind::MsmePaidLater
        | AnalysisKind::LedgerInterest(_) => all.push(ReportFacility::Outstandings),
        AnalysisKind::RatioAnalysis
        | AnalysisKind::CashFlow
        | AnalysisKind::CashFlowSummary
        | AnalysisKind::FundsFlow
        | AnalysisKind::FundsFlowSummary
        | AnalysisKind::BudgetVariance(_)
        | AnalysisKind::TrialBalanceBudget(_)
        | AnalysisKind::GroupSummaryBudget(..)
        | AnalysisKind::MsmeDues
        | AnalysisKind::MsmeYearEnd
        | AnalysisKind::CreditLimits
        | AnalysisKind::CashBankBook
        | AnalysisKind::Interest
        | AnalysisKind::InCurrency(..) => {}
    }
    all
}

/// The facility a master belongs to.
fn master_facility(snapshot: &MasterSnapshot) -> Facility {
    match snapshot {
        MasterSnapshot::Group(_)
        | MasterSnapshot::Ledger(_)
        | MasterSnapshot::VoucherType(_)
        | MasterSnapshot::CostCategory(_)
        | MasterSnapshot::CostCentre(_)
        | MasterSnapshot::Currency(_)
        | MasterSnapshot::LedgerCurrency(_)
        | MasterSnapshot::OpeningBills(_)
        | MasterSnapshot::VoucherClasses(_)
        | MasterSnapshot::CreditTerms(_) => Facility::AccountsMasters,
        MasterSnapshot::Unit(_)
        | MasterSnapshot::StockGroup(_)
        | MasterSnapshot::StockItem(_)
        | MasterSnapshot::Godown(_)
        | MasterSnapshot::Batch(_) => Facility::InventoryMasters,
    }
}

/// What one event needs: (facility, action, voucher dates touched).
fn needs(event: &Event) -> Vec<(Facility, Action, Option<Date>)> {
    let voucher = |v: &ledgerly_model::Voucher, a: Action| {
        (Facility::VoucherType(v.type_id), a, Some(v.date))
    };
    match event {
        Event::MasterCreated(m) => vec![(master_facility(m), Action::Create, None)],
        Event::MasterAltered { before, after } => vec![
            (master_facility(before), Action::Alter, None),
            (master_facility(after), Action::Alter, None),
        ],
        Event::MasterDeleted(m) => vec![(master_facility(m), Action::Delete, None)],
        Event::VoucherPosted(v) => vec![voucher(v, Action::Create)],
        Event::VoucherAltered { before, after } => {
            vec![
                voucher(before, Action::Alter),
                voucher(after, Action::Alter),
            ]
        }
        Event::VoucherCancelled { before } | Event::VoucherDeleted { before } => {
            vec![voucher(before, Action::Delete)]
        }
        Event::SettingChanged { .. } | Event::PeriodLocked { .. } => {
            vec![(Facility::CompanySettings, Action::Alter, None)]
        }
        Event::StatementImported(_)
        | Event::MatchConfirmed(_)
        | Event::BankStatementStored { .. } => vec![(Facility::Banking, Action::Create, None)],
        // Taking back a confirmed match changes banking work already done.
        Event::MatchRemoved(_) => vec![(Facility::Banking, Action::Alter, None)],
        // An IRN or e-way bill record is GST compliance work, as the IMS and filing records are.
        Event::Gstr2bImported { .. }
        | Event::ImsActionRecorded { .. }
        | Event::Gstr3bFiled { .. }
        | Event::EDocRecorded(_) => vec![(Facility::GstReturns, Action::Create, None)],
        // Saying two payments are not a duplicate is a decision about vouchers, taken by whoever
        // may alter them; the vouchers themselves are unchanged.
        Event::DuplicateDismissed { .. } => vec![(Facility::Vouchers, Action::Alter, None)],
        // The assistant's own records say what was asked and answered; they change no books.
        Event::AiProposalRecorded(_) | Event::AiActivityRecorded(_) => Vec::new(),
    }
}

fn is_security_key(event: &Event) -> bool {
    matches!(event, Event::SettingChanged { key, .. }
        if key.starts_with("security.") || key.starts_with("user."))
}

/// A change to the company's own record, which only the administrator makes ("Company Alteration
/// which are reserved for the Administrator", [`crate::security`]).
fn is_company_record(event: &Event) -> bool {
    matches!(event, Event::SettingChanged { key, .. }
        if key == ledgerly_store::commit::COMPANY_RECORD_KEY)
}

fn last_entry(books: Option<&Books>) -> Option<Date> {
    books?.vouchers.values().map(|v| v.date).max()
}

fn denied(user: &UserAccount, what: &str) -> ApiError {
    ApiError::AccessDenied(format!(
        "{} ({} level) may not {what}; ask the administrator to change the security level",
        user.name, user.level
    ))
}

fn action_words(action: Action) -> &'static str {
    match action {
        Action::Create => "create",
        Action::Alter => "alter",
        Action::Delete => "delete or cancel",
        Action::Display => "display",
        Action::Print => "print or export",
    }
}

fn facility_words(facility: Facility, books: Option<&Books>) -> String {
    match facility {
        Facility::Vouchers => "vouchers".to_owned(),
        Facility::VoucherType(id) => books
            .and_then(|b| b.masters.voucher_types.get(&id))
            .map_or_else(
                || format!("vouchers of type {}", id.0),
                |t| format!("{} vouchers", t.name),
            ),
        Facility::BackDatedVouchers => "back-dated vouchers".to_owned(),
        Facility::AccountsMasters => "accounts masters".to_owned(),
        Facility::InventoryMasters => "inventory masters".to_owned(),
        Facility::Banking => "bank statements and reconciliation".to_owned(),
        Facility::GstReturns => "GST return records".to_owned(),
        Facility::CompanySettings => "company settings or the period lock".to_owned(),
        Facility::Reports => "reports".to_owned(),
        Facility::Report(r) => format!("the {}", r.label()),
    }
}

impl Api {
    /// Whether the company uses security control.
    #[must_use]
    pub fn security_enabled(&self) -> bool {
        self.session.config.enabled
    }

    /// The signed-in user, or `None` when nobody is (or security control is off).
    #[must_use]
    pub fn signed_in(&self) -> Option<UserAccount> {
        self.session.user().cloned()
    }

    /// The users of the company, by number; none while a company with security control waits for
    /// a sign-in.
    #[must_use]
    pub fn users(&self) -> Vec<UserAccount> {
        if self.guard_signed_in().is_err() {
            return Vec::new();
        }
        self.session.config.users.values().cloned().collect()
    }

    /// The security levels: Owner, Data Entry, Auditor, then the ones the administrator defined.
    #[must_use]
    pub fn security_levels(&self) -> Vec<SecurityLevel> {
        self.session.config.all_levels()
    }

    /// Switches security control on ("Control User Access to Company Data": Yes), with user 1 as
    /// the administrator under `admin_name` and `password`, and signs the administrator in.
    ///
    /// # Errors
    /// - [`ApiError::Security`] when security is already on, or the name or password is empty.
    /// - [`ApiError::Store`] when the change cannot be saved.
    pub fn enable_security(
        &mut self,
        admin_name: &str,
        password: &Password,
    ) -> Result<UserId, ApiError> {
        self.guard_kept_here("switch security control on")?;
        self.may_save()?;
        // Another program on this file may have switched it on, with a password of its own.
        self.catch_up()?;
        if self.security_enabled() {
            return Err(ApiError::Security(
                "security control is already on for this company".to_owned(),
            ));
        }
        let name = admin_name.trim();
        if name.is_empty() || password.is_empty() {
            return Err(ApiError::Security(
                "the administrator needs a user name and a password".to_owned(),
            ));
        }
        let admin = UserId(1);
        let records = self.journal()?;
        let old = |field: &str| {
            let key = format!("user.1.{field}");
            records.iter().rev().find_map(|r| {
                if let Event::SettingChanged { key: k, after, .. } = &r.event
                    && *k == key
                {
                    Some(after.clone())
                } else {
                    None
                }
            })
        };
        let hash =
            hash_password(password.expose()).map_err(|e| ApiError::Security(e.to_string()))?;
        let earlier = self.store().credential(admin)?;
        self.store().set_credential(admin, &hash)?;
        let events: Vec<Event> = [
            setting("user.1.name".to_owned(), old("name").as_deref(), name),
            setting(
                "user.1.level".to_owned(),
                old("level").as_deref(),
                ADMINISTRATOR,
            ),
            setting("user.1.active".to_owned(), old("active").as_deref(), "Yes"),
            Some(Event::SettingChanged {
                key: "user.1.password".to_owned(),
                before: String::new(),
                after: PASSWORD_CHANGED.to_owned(),
            }),
            setting(CONTROL_KEY.to_owned(), Some("No"), "Yes"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let actor = Actor::User(admin);
        if let Err(e) = self.commit_as(&events, &actor) {
            // Nothing was switched on here, so the password that was there stays.
            if let Some(earlier) = earlier {
                self.store().set_credential(admin, &earlier)?;
            }
            return Err(e);
        }
        self.session.signed_in = Some(admin);
        self.set_actor(actor);
        Ok(admin)
    }

    /// Switches security control off. Administrator only. The users and levels stay in the log
    /// and come back if security is switched on again.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] for anyone but the administrator, [`ApiError::Store`] when the
    /// change cannot be saved.
    pub fn disable_security(&mut self) -> Result<(), ApiError> {
        self.require_admin("switch security control off")?;
        let actor = self.actor().clone();
        self.commit_as(
            &[Event::SettingChanged {
                key: CONTROL_KEY.to_owned(),
                before: "Yes".to_owned(),
                after: "No".to_owned(),
            }],
            &actor,
        )?;
        self.set_actor(Actor::User(UserId(1)));
        Ok(())
    }

    /// Signs `name` in with `password`. Later changes are attributed to that user.
    ///
    /// # Errors
    /// - [`ApiError::Security`] when security control is off (there is nobody to sign in as).
    /// - [`ApiError::SignInRefused`] for a wrong name or password (not said which), or an
    ///   inactive user.
    /// - [`ApiError::Store`] when the stored hash cannot be read.
    pub fn sign_in(&mut self, name: &str, password: &Password) -> Result<UserAccount, ApiError> {
        // Another program on this file may have changed the users since it was read here.
        if !self.is_shared_copy() {
            self.catch_up()?;
        }
        // A copy asks the computer that keeps the company, whose books may have security control
        // switched on since the copy last heard from it (it gives nothing more until a user signs
        // in); that computer refuses when there is nobody to sign in as.
        if !self.security_enabled() && !self.is_shared_copy() {
            return Err(ApiError::Security(
                "this company does not use security control; there is nobody to sign in as"
                    .to_owned(),
            ));
        }
        let user = match self.ask_keeper_to_sign_in(name, password) {
            Some(answer) => {
                let id = answer?;
                // The directory may have changed since this copy was last brought up to date.
                self.catch_up()?;
                self.known_user(id)?
            }
            None => self.check_password(name, password)?,
        };
        self.session.signed_in = Some(user.id);
        self.set_actor(Actor::User(user.id));
        Ok(user)
    }

    /// The active user `name`, when `password` is theirs.
    pub(crate) fn check_password(
        &self,
        name: &str,
        password: &Password,
    ) -> Result<UserAccount, ApiError> {
        let wrong = || {
            ApiError::SignInRefused(
                "the user name or the password is wrong; check both and try again".to_owned(),
            )
        };
        let Some(user) = self.session.config.user_named(name).cloned() else {
            return Err(wrong());
        };
        let Some(stored) = self.store().credential(user.id)? else {
            return Err(wrong());
        };
        let ok = verify_password(password.expose(), &stored)
            .map_err(|e| ApiError::SignInRefused(e.to_string()))?;
        if !ok {
            return Err(wrong());
        }
        if !user.active {
            return Err(ApiError::SignInRefused(format!(
                "{} is inactive; only active users can open the company (ask the administrator)",
                user.name
            )));
        }
        Ok(user)
    }

    /// Signs the current user out. Nothing can be read or changed until someone signs in.
    pub fn sign_out(&mut self) {
        self.tell_keeper_signed_out();
        self.session.signed_in = None;
    }

    /// Creates a user under `level` with `password`. Administrator only.
    ///
    /// # Errors
    /// - [`ApiError::AccessDenied`] for anyone but the administrator.
    /// - [`ApiError::Security`] for an empty or taken name, an empty password, or an unknown
    ///   level.
    /// - [`ApiError::Store`] when the change cannot be saved.
    pub fn create_user(
        &mut self,
        name: &str,
        level: &str,
        password: &Password,
    ) -> Result<UserId, ApiError> {
        self.guard_kept_here("create users")?;
        self.require_admin("create users")?;
        let name = name.trim();
        if name.is_empty() || password.is_empty() {
            return Err(ApiError::Security(
                "a user needs a user name and a password".to_owned(),
            ));
        }
        if self.session.config.user_named(name).is_some() {
            return Err(ApiError::Security(format!(
                "there is already a user named {name}; user names must differ"
            )));
        }
        self.require_level(level)?;
        let id = UserId(self.session.config.max_id.max(1).saturating_add(1));
        let hash =
            hash_password(password.expose()).map_err(|e| ApiError::Security(e.to_string()))?;
        let events = vec![
            Event::SettingChanged {
                key: format!("user.{}.name", id.0),
                before: String::new(),
                after: name.to_owned(),
            },
            Event::SettingChanged {
                key: format!("user.{}.level", id.0),
                before: String::new(),
                after: level.to_owned(),
            },
            Event::SettingChanged {
                key: format!("user.{}.active", id.0),
                before: String::new(),
                after: "Yes".to_owned(),
            },
            Event::SettingChanged {
                key: format!("user.{}.password", id.0),
                before: String::new(),
                after: PASSWORD_CHANGED.to_owned(),
            },
        ];
        let actor = self.actor().clone();
        // The record first: when another program made a user meanwhile, `id` is theirs, the save
        // is refused, and their password must not be replaced.
        self.commit_as(&events, &actor)?;
        self.store().set_credential(id, &hash)?;
        Ok(id)
    }

    /// Changes a user's level and whether they are active. Administrator only; the
    /// administrator's own level and status cannot be changed.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`], [`ApiError::Security`] for an unknown user or level or the
    /// administrator, [`ApiError::Store`].
    pub fn alter_user(&mut self, id: UserId, level: &str, active: bool) -> Result<(), ApiError> {
        self.require_admin("alter users")?;
        let user = self.known_user(id)?;
        if user.is_administrator() {
            return Err(ApiError::Security(
                "the administrator's level and status cannot be changed".to_owned(),
            ));
        }
        self.require_level(level)?;
        let events: Vec<Event> = [
            setting(format!("user.{}.level", id.0), Some(&user.level), level),
            setting(
                format!("user.{}.active", id.0),
                Some(yes_no(user.active)),
                yes_no(active),
            ),
        ]
        .into_iter()
        .flatten()
        .collect();
        let actor = self.actor().clone();
        self.commit_as(&events, &actor)?;
        Ok(())
    }

    /// Sets the password of user `id`. The administrator may set anyone's; others use
    /// [`Api::change_own_password`].
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`], [`ApiError::Security`] for an unknown user or an empty
    /// password, [`ApiError::Store`].
    pub fn set_user_password(&mut self, id: UserId, password: &Password) -> Result<(), ApiError> {
        self.require_admin("set other users' passwords")?;
        self.known_user(id)?;
        self.write_password(id, password)
    }

    /// Changes the signed-in user's own password, after checking the old one.
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`], [`ApiError::SignInRefused`] for a wrong old password,
    /// [`ApiError::Security`] for an empty new one, [`ApiError::Store`].
    pub fn change_own_password(&mut self, old: &Password, new: &Password) -> Result<(), ApiError> {
        let user = self
            .session
            .user()
            .cloned()
            .ok_or(ApiError::SignInRequired)?;
        self.guard_kept_here("change passwords")?;
        let stored = self
            .store()
            .credential(user.id)?
            .ok_or_else(|| ApiError::SignInRefused("no password is stored".to_owned()))?;
        if !verify_password(old.expose(), &stored)
            .map_err(|e| ApiError::SignInRefused(e.to_string()))?
        {
            return Err(ApiError::SignInRefused(
                "the old password is wrong; the password was not changed".to_owned(),
            ));
        }
        self.write_password(user.id, new)
    }

    /// Saves a security level (new, or a redefinition of Data Entry or of a level the
    /// administrator made). Administrator only. Owner and Auditor are fixed.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`], [`ApiError::Security`] for an empty or reserved name or a
    /// base that is missing or the level itself, [`ApiError::Store`].
    pub fn save_security_level(&mut self, level: &SecurityLevel) -> Result<(), ApiError> {
        self.require_admin("define security levels")?;
        let name = level.name.trim();
        if name.is_empty() {
            return Err(ApiError::Security(
                "a security level needs a name".to_owned(),
            ));
        }
        if [
            crate::security::OWNER,
            crate::security::AUDITOR,
            ADMINISTRATOR,
        ]
        .contains(&name)
        {
            return Err(ApiError::Security(format!(
                "the {name} level is predefined and cannot be altered"
            )));
        }
        match level.base.as_deref() {
            Some(base) if base != name && self.level_exists(base) => {}
            Some(_) | None => {
                return Err(ApiError::Security(
                    "\"Basic facilities of\" must name another existing level".to_owned(),
                ));
            }
        }
        let json = serde_json::to_string(level).map_err(|e| ApiError::Security(e.to_string()))?;
        let key = format!("{LEVEL_PREFIX}{name}");
        let before = self
            .session
            .config
            .levels
            .get(name)
            .and_then(|l| serde_json::to_string(l).ok());
        let Some(event) = setting(key, before.as_deref(), &json) else {
            return Ok(());
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(())
    }

    fn write_password(&mut self, id: UserId, password: &Password) -> Result<(), ApiError> {
        if password.is_empty() {
            return Err(ApiError::Security("the new password is empty".to_owned()));
        }
        let hash =
            hash_password(password.expose()).map_err(|e| ApiError::Security(e.to_string()))?;
        self.guard_kept_here("change passwords")?;
        let event = Event::SettingChanged {
            key: format!("user.{}.password", id.0),
            before: PASSWORD_CHANGED.to_owned(),
            after: PASSWORD_CHANGED.to_owned(),
        };
        let actor = self.actor().clone();
        // The record first, so a refused or failed change leaves the old password, and no password
        // is ever replaced with nothing in the log to say so.
        self.commit_as(&[event], &actor)?;
        Ok(self.store().set_credential(id, &hash)?)
    }

    pub(crate) fn known_user(&self, id: UserId) -> Result<UserAccount, ApiError> {
        self.session
            .config
            .users
            .get(&id.0)
            .cloned()
            .ok_or_else(|| ApiError::Security(format!("there is no user {}", id.0)))
    }

    fn level_exists(&self, name: &str) -> bool {
        self.security_levels().iter().any(|l| l.name == name)
    }

    fn require_level(&self, level: &str) -> Result<(), ApiError> {
        if level == ADMINISTRATOR || !self.level_exists(level) {
            return Err(ApiError::Security(format!(
                "there is no security level named {level}"
            )));
        }
        Ok(())
    }

    /// Refuses `what` unless the signed-in user is the administrator; with security control off
    /// there are no users, and whoever opened the company may do it.
    pub(crate) fn guard_admin_when_secured(&self, what: &str) -> Result<(), ApiError> {
        if self.security_enabled() {
            self.require_admin(what)
        } else {
            Ok(())
        }
    }

    fn require_admin(&self, what: &str) -> Result<(), ApiError> {
        if !self.security_enabled() {
            return Err(ApiError::Security(format!(
                "switch security control on first, to {what}"
            )));
        }
        let user = self.session.user().ok_or(ApiError::SignInRequired)?;
        if user.is_administrator() {
            Ok(())
        } else {
            Err(ApiError::AccessDenied(format!(
                "only the administrator may {what}"
            )))
        }
    }

    /// Refuses `events` unless the signed-in user may make them (no check when security control
    /// is off). Called before every commit.
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`] or [`ApiError::AccessDenied`]; nothing is written then.
    pub(crate) fn guard_change(&self, events: &[Event], actor: &Actor) -> Result<(), ApiError> {
        if !self.security_enabled() {
            return Ok(());
        }
        let user = self.session.user().ok_or(ApiError::SignInRequired)?;
        if user_of(actor) != user.id {
            return Err(ApiError::AccessDenied(format!(
                "this change would be recorded as made by user {} but {} is signed in; nothing was saved",
                user_of(actor).0,
                user.name
            )));
        }
        self.guard_events(events, user)
    }

    /// The active users whose level allows `events`, by name; the administrator is always one.
    pub(crate) fn who_may(&self, events: &[Event]) -> Vec<String> {
        self.users()
            .into_iter()
            .filter(|user| user.active && self.guard_events(events, user).is_ok())
            .map(|user| user.name)
            .collect()
    }

    /// Refuses `events` unless the level of `user` allows every one of them.
    fn guard_events(&self, events: &[Event], user: &UserAccount) -> Result<(), ApiError> {
        if user.is_administrator() {
            return Ok(());
        }
        let own_password = format!("user.{}.password", user.id.0);
        if events.iter().any(|e| {
            is_security_key(e)
                && !matches!(e, Event::SettingChanged { key, .. } if *key == own_password)
        }) {
            return Err(denied(user, "manage users, passwords or security levels"));
        }
        if events.iter().any(is_company_record) {
            return Err(denied(user, "change the company's details"));
        }
        let levels = self.security_levels();
        let Some(level) = levels.iter().find(|l| l.name == user.level) else {
            return Err(ApiError::AccessDenied(format!(
                "{}'s security level {} no longer exists; ask the administrator",
                user.name, user.level
            )));
        };
        let books = match self.cached_books() {
            Ok(ledgerly_core::Outcome::Value(books)) => Some(books),
            Ok(ledgerly_core::Outcome::Unsupported(_)) | Err(_) => None,
        };
        let last = last_entry(books);
        for event in events {
            for (facility, action, date) in needs(event) {
                if !permits(&levels, level, facility, action) {
                    let what = format!(
                        "{} {}",
                        action_words(action),
                        facility_words(facility, books)
                    );
                    return Err(denied(user, &what));
                }
                let Some(date) = date else { continue };
                if last.is_some_and(|last| date < last)
                    && !permits(&levels, level, Facility::BackDatedVouchers, action)
                {
                    let what = format!("{} back-dated vouchers", action_words(action));
                    return Err(denied(user, &what));
                }
                if let Some(reason) = back_dated_refusal(level, date, last) {
                    return Err(ApiError::AccessDenied(reason));
                }
            }
        }
        Ok(())
    }

    /// Refuses a read unless somebody is signed in (no check when security control is off).
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`].
    pub(crate) fn guard_signed_in(&self) -> Result<(), ApiError> {
        if self.security_enabled() && self.session.user().is_none() {
            return Err(ApiError::SignInRequired);
        }
        Ok(())
    }

    /// Refuses showing (`Display`) or printing and exporting (`Print`) a report unless the
    /// signed-in user's level allows it.
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`] or [`ApiError::AccessDenied`].
    pub(crate) fn guard_report(
        &self,
        facility: ReportFacility,
        action: Action,
    ) -> Result<(), ApiError> {
        self.guard_facility(Facility::Report(facility), action)
    }

    /// [`Api::guard_report`] for a report of `kind`, whose every figure the level must allow.
    ///
    /// # Errors
    /// As [`Api::guard_report`], naming the first report that is not allowed.
    pub(crate) fn guard_report_kind(
        &self,
        kind: &ReportKind,
        action: Action,
    ) -> Result<(), ApiError> {
        facilities(kind)
            .into_iter()
            .try_for_each(|facility| self.guard_report(facility, action))
    }

    /// Refuses unless the signed-in user's level allows `action` on the report `facility`. The
    /// calls that work a report out ask this themselves (to show it). A caller that writes one out
    /// from its figures asks it with [`Action::Print`], and one that shows a call shared with
    /// voucher entry as a report asks it with [`Action::Display`].
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`] or [`ApiError::AccessDenied`].
    pub fn allow_report(&self, facility: ReportFacility, action: Action) -> Result<(), ApiError> {
        self.guard_report(facility, action)
    }

    /// Refuses showing what `facility` holds unless the signed-in user's level has some access to
    /// it. A level that may only create or alter there still has to see what it works on.
    pub(crate) fn guard_see(&self, facility: Facility) -> Result<(), ApiError> {
        let actions = [Action::Create, Action::Alter, Action::Delete, Action::Print];
        match self.guard_facility(facility, Action::Display) {
            Err(ApiError::AccessDenied(_)) if actions.iter().any(|a| self.may(facility, *a)) => {
                Ok(())
            }
            answer => answer,
        }
    }

    /// Refuses printing voucher `id` unless the signed-in user's level may print its type. The help
    /// gives a voucher type the accesses Create, Alter, Print and Full Access
    /// ([`crate::security`]). An id the books do not hold is left to the caller.
    pub(crate) fn guard_voucher_print(&self, id: VoucherId) -> Result<(), ApiError> {
        let Outcome::Value(books) = self.cached_books()? else {
            return Ok(());
        };
        books.vouchers.get(&id).map_or(Ok(()), |v| {
            self.guard_facility(Facility::VoucherType(v.type_id), Action::Print)
        })
    }

    /// Whether the signed-in user's level permits `action` on `facility`: the answer the guard
    /// gives a change, asked before trying it, so a screen can leave out what the level
    /// disallows. A company without security control permits everything; signed out, nothing.
    #[must_use]
    pub fn may(&self, facility: Facility, action: Action) -> bool {
        self.guard_facility(facility, action).is_ok()
    }

    /// Refuses `action` on `facility` unless the signed-in user's level permits it. A company
    /// without security control refuses nothing.
    pub(crate) fn guard_facility(
        &self,
        facility: Facility,
        action: Action,
    ) -> Result<(), ApiError> {
        if !self.security_enabled() {
            return Ok(());
        }
        let user = self.session.user().ok_or(ApiError::SignInRequired)?;
        if user.is_administrator() {
            return Ok(());
        }
        let levels = self.security_levels();
        let allowed = levels
            .iter()
            .find(|l| l.name == user.level)
            .is_some_and(|level| permits(&levels, level, facility, action));
        if allowed {
            Ok(())
        } else {
            let books = match self.cached_books() {
                Ok(Outcome::Value(books)) => Some(books),
                Ok(Outcome::Unsupported(_)) | Err(_) => None,
            };
            let what = format!(
                "{} {}",
                action_words(action),
                facility_words(facility, books)
            );
            Err(denied(user, &what))
        }
    }
}
