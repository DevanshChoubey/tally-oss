//! Users and security (S23, mock `SCREENS.security`): who may open the company and what each
//! level may do; switching security control on and off; creating, altering and resetting users;
//! a user's own password; security levels; encrypting the company file and changing its vault
//! password.
//!
//! The rules are the security control's (`ledgerly_api::security`, read from the product's help
//! pages on security levels and user management, 2026-11-27 and 2026-11-28); this screen only
//! lays them out and calls the API.
//!
//! - Users: a user name, a level and a password; Active or Inactive; a new password set by the
//!   administrator; the signed-in user's own password changed with the old one
//!   (<https://help.tallysolutions.com/tally-prime/access-control-data-security/manage-users-in-tallyprime/>).
//! - Levels: name, "Basic facilities of", the Disallow and Allow lists of access types on
//!   facilities, back-dated days and the cut-off date (<https://help.tallysolutions.com/security-levels/>).
//! - Switching security control off is not described by those pages; it asks first, says what
//!   it exposes and keeps the users and levels (our own choice, PARITY-GAPS).
//!
//! Every call runs on the API worker. Passwords stay in the screen's fields until submitted, are
//! cleared once used and are never logged; the recovery key is shown once and dropped when the
//! user leaves the view. Every word goes through the translations.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Key, Modifiers, RichText};
use ledgerly_api::security::{
    AUDITOR, Access, DATA_ENTRY, Facility, OWNER, ReportFacility, Rule, SecurityLevel,
};
use ledgerly_api::{Password, RecoveryKey, UserAccount};
use ledgerly_core::{Date, Outcome, UserId, VoucherTypeId};

use crate::i18n::{self, Tr};
use crate::screen::SignedIn;
use crate::shell::KeyHint;
use crate::shell::submit::save_opened_as;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::card::{card, card_flush};
use crate::ui::icon::Icon;
use crate::ui::mock_table::{self, Width, panel_title};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::{a11y, bold_font, para, tokens};
use crate::worker::{Poll, Ticket};
use crate::{AppCtx, Screen, ScreenAction};

/// A form of the screen, opened from the users list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecurityForm {
    /// A new user (Alt+C).
    CreateUser,
    /// The level and status of the named user, and a new password for them (Enter on a user).
    AlterUser(String),
    /// The signed-in user's own password (Alt+W).
    ChangePassword,
    /// A security level: the named one, or a new one (Alt+L).
    Level(Option<String>),
    /// A new vault password for the encrypted company file (Alt+V).
    VaultPassword,
}

/// What the screen shows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum View {
    /// The users and levels, or "security control is off".
    Users,
    /// The vault password, twice.
    Encrypt,
    /// The recovery key, shown once.
    RecoveryKey,
    /// One of the forms.
    Form(SecurityForm),
}

/// What the company's security looks like, read on the worker.
#[derive(Debug, Clone)]
struct Snapshot {
    enabled: bool,
    encrypted: bool,
    users: Vec<UserAccount>,
    levels: Vec<SecurityLevel>,
    me: Option<UserAccount>,
    voucher_types: Vec<(VoucherTypeId, String)>,
}

impl Snapshot {
    /// Whether the signed-in user is the administrator (or security control is off).
    fn admin(&self) -> bool {
        !self.enabled || self.me.as_ref().is_some_and(UserAccount::is_administrator)
    }
}

/// The answer of a change.
enum Done {
    /// Security control is on; the administrator is signed in.
    Enabled(Result<UserAccount, String>),
    /// The file is encrypted; the key to show, and what to say of copies left unencrypted.
    Encrypted(Result<(RecoveryKey, Option<String>), String>),
    /// A user, password, level or vault change that closes its form: the words to show, or why
    /// not.
    Changed(Result<String, String>),
    /// A user's new password, set from the alter form, which stays open.
    PasswordSet(Result<String, String>),
    /// Security control is off.
    Off(Result<(), String>),
}

/// What to say when books of the company still lie unencrypted beside or behind the encrypted file.
fn plain_copies_note(api: &ledgerly_api::Api, tr: &i18n::Tr) -> Option<String> {
    let copies = match api.plain_copies() {
        Ok(copies) if copies.is_empty() => return None,
        Ok(copies) => copies,
        Err(e) => return Some(tr.tf("security.plain_unknown", &[("reason", &e.to_string())])),
    };
    let first = copies
        .first()
        .map_or_default(|path| crate::ui::shown_path::shown_path(path));
    Some(tr.tf(
        "security.plain_copies",
        &[("n", &copies.len().to_string()), ("first", &first)],
    ))
}

/// The recovery key on screen.
enum Shown {
    /// The key the API returned.
    Real(RecoveryKey),
    /// A fixed key for the capture tool's photograph; never produced by encrypting.
    Sample(&'static str),
}

impl Shown {
    fn text(&self) -> &str {
        match self {
            Self::Real(key) => key.expose(),
            Self::Sample(text) => text,
        }
    }
}

/// The fields of the user forms.
#[derive(Default)]
struct UserFields {
    /// The level and status of the user being altered, as they were when the form opened.
    opened: Option<(String, bool)>,
    name: String,
    level: String,
    active: bool,
    password: String,
    again: String,
    old: String,
}

impl UserFields {
    /// Forgets every password typed.
    fn clear_secrets(&mut self) {
        self.password.clear();
        self.again.clear();
        self.old.clear();
    }
}

/// The fields of the security level form.
#[derive(Clone)]
struct LevelFields {
    /// The level as it was when the form opened on it.
    opened: Option<SecurityLevel>,
    /// The level being altered, or `None` for a new one.
    editing: Option<String>,
    name: String,
    base: String,
    days: String,
    cut_off: String,
    disallow: Vec<Rule>,
    allow: Vec<Rule>,
    /// The selected line: the disallow lines, then the allow lines.
    line: usize,
    access: Access,
    facility: Facility,
    to_allow: bool,
}

impl Default for LevelFields {
    fn default() -> Self {
        Self {
            opened: None,
            editing: None,
            name: String::new(),
            base: OWNER.to_owned(),
            days: "0".to_owned(),
            cut_off: String::new(),
            disallow: Vec::new(),
            allow: Vec::new(),
            line: 0,
            access: Access::FullAccess,
            facility: Facility::Vouchers,
            to_allow: false,
        }
    }
}

impl LevelFields {
    /// The form holding `level`.
    fn of(level: &SecurityLevel) -> Self {
        Self {
            opened: Some(level.clone()),
            editing: Some(level.name.clone()),
            name: level.name.clone(),
            base: level.base.clone().unwrap_or_default(),
            days: level.back_dated_days.to_string(),
            cut_off: level.cut_off.map_or_else(String::new, |d| {
                format!("{:02}-{:02}-{}", d.day(), u8::from(d.month()), d.year())
            }),
            disallow: level.disallow.clone(),
            allow: level.allow.clone(),
            ..Self::default()
        }
    }

    /// Adds `access` on `facility` to the Disallow or the Allow list, once.
    fn add(&mut self, access: Access, facility: Facility, allow: bool) {
        let rule = Rule { access, facility };
        let list = if allow {
            &mut self.allow
        } else {
            &mut self.disallow
        };
        if !list.contains(&rule) {
            list.push(rule);
        }
    }

    /// Removes the selected line.
    fn remove_selected(&mut self) {
        let at = self.line;
        if at < self.disallow.len() {
            self.disallow.remove(at);
        } else if let Some(i) = at.checked_sub(self.disallow.len())
            && i < self.allow.len()
        {
            self.allow.remove(i);
        }
        let lines = self.disallow.len() + self.allow.len();
        self.line = self.line.min(lines.saturating_sub(1));
    }

    /// Moves the selected line by `by`.
    fn move_line(&mut self, by: isize) {
        let last = (self.disallow.len() + self.allow.len()).saturating_sub(1);
        self.line = self.line.saturating_add_signed(by).min(last);
    }

    /// The level the form describes, or what is wrong with it.
    fn level(&self) -> Result<SecurityLevel, String> {
        let days = self
            .days
            .trim()
            .parse::<u32>()
            .map_err(|_| i18n::lit("Days allowed must be a whole number, 0 for no limit."))?;
        let cut_off = match self.cut_off.trim() {
            "" => None,
            text => Some(dmy(text).ok_or_else(|| {
                i18n::lit("The cut-off date must be written DD-MM-YYYY, or left blank.")
            })?),
        };
        Ok(SecurityLevel {
            name: self.name.trim().to_owned(),
            base: Some(self.base.clone()),
            disallow: self.disallow.clone(),
            allow: self.allow.clone(),
            back_dated_days: days,
            cut_off,
        })
    }
}

/// A date written DD-MM-YYYY (or with `/` or `.`).
fn dmy(text: &str) -> Option<Date> {
    let parts: Vec<&str> = text.split(['-', '/', '.']).collect();
    let [day, month, year] = parts.as_slice() else {
        return None;
    };
    if year.len() != 4 {
        return None;
    }
    let month = time::Month::try_from(month.parse::<u8>().ok()?).ok()?;
    Date::from_calendar_date(year.parse().ok()?, month, day.parse().ok()?).ok()
}

/// The Users and security screen.
pub struct SecurityScreen {
    view: View,
    snapshot: Option<Snapshot>,
    load: Option<Ticket<Result<Snapshot, String>>>,
    job: Option<Ticket<Done>>,
    admin_name: String,
    admin_password: String,
    vault_password: String,
    vault_again: String,
    user: UserFields,
    level: LevelFields,
    asking_off: bool,
    /// What to say of copies of the books left unencrypted when the file was encrypted.
    plain_copies: Option<String>,
    key: Option<Shown>,
    notice: Option<String>,
    error: Option<String>,
    selected: usize,
}

impl std::fmt::Debug for SecurityScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecurityScreen")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl Default for SecurityScreen {
    fn default() -> Self {
        Self {
            view: View::Users,
            snapshot: None,
            load: None,
            job: None,
            admin_name: String::new(),
            admin_password: String::new(),
            vault_password: String::new(),
            vault_again: String::new(),
            user: UserFields::default(),
            level: LevelFields::default(),
            asking_off: false,
            key: None,
            plain_copies: None,
            notice: None,
            error: None,
            selected: 0,
        }
    }
}

impl SecurityScreen {
    /// The screen at the vault password form (mock `security.encrypt`).
    #[must_use]
    pub fn at_encrypt() -> Self {
        Self {
            view: View::Encrypt,
            ..Self::default()
        }
    }

    /// The screen at `form`, as its key opens it (the palette's Change password, the capture
    /// tool).
    #[must_use]
    pub fn at(form: SecurityForm) -> Self {
        let mut screen = Self::default();
        screen.open_form(form);
        screen
    }

    /// The screen asking whether to switch security control off (mock `security.off-confirm`).
    #[must_use]
    pub fn asking_off() -> Self {
        Self {
            asking_off: true,
            ..Self::default()
        }
    }

    /// The screen showing `key` as the recovery key, for the capture tool's photograph of mock
    /// `security.recovery-key` only. The app shows the key the API returns.
    #[must_use]
    pub fn showing_sample_key(key: &'static str) -> Self {
        Self {
            view: View::RecoveryKey,
            key: Some(Shown::Sample(key)),
            ..Self::default()
        }
    }

    /// Opens `form` as its key does. A form that needs the users or levels fills itself once
    /// they are read.
    pub fn open_form(&mut self, form: SecurityForm) {
        self.error = None;
        self.notice = None;
        self.asking_off = false;
        self.user = UserFields::default();
        self.level = LevelFields::default();
        self.vault_password.clear();
        self.vault_again.clear();
        self.view = View::Form(form);
        self.fill_form();
    }

    /// Fills the open form from what was read: the altered user's level and status, the
    /// level's lists, the usual level for a new user.
    fn fill_form(&mut self) {
        let View::Form(form) = &self.view else {
            return;
        };
        let Some(snapshot) = self.snapshot.as_ref() else {
            return;
        };
        match form {
            SecurityForm::CreateUser => {
                if self.user.level.is_empty() {
                    DATA_ENTRY.clone_into(&mut self.user.level);
                }
            }
            SecurityForm::AlterUser(name) => {
                if self.user.name.is_empty()
                    && let Some(u) = snapshot.users.iter().find(|u| &u.name == name)
                {
                    self.user.name.clone_from(&u.name);
                    self.user.level.clone_from(&u.level);
                    self.user.active = u.active;
                    self.user.opened = Some((u.level.clone(), u.active));
                }
            }
            SecurityForm::Level(Some(name)) => {
                if self.level.editing.as_ref() != Some(name)
                    && let Some(l) = snapshot.levels.iter().find(|l| &l.name == name)
                {
                    self.level = LevelFields::of(l);
                }
            }
            SecurityForm::ChangePassword
            | SecurityForm::VaultPassword
            | SecurityForm::Level(None) => {}
        }
    }

    /// The open form, if any.
    #[must_use]
    pub fn form(&self) -> Option<SecurityForm> {
        match &self.view {
            View::Form(form) => Some(form.clone()),
            View::Users | View::Encrypt | View::RecoveryKey => None,
        }
    }

    /// Fills the vault password fields as typing does (tests and the capture tool).
    pub fn type_vault_password(&mut self, password: &str, again: &str) {
        password.clone_into(&mut self.vault_password);
        again.clone_into(&mut self.vault_again);
    }

    /// Fills the administrator fields as typing does.
    pub fn type_admin(&mut self, name: &str, password: &str) {
        name.clone_into(&mut self.admin_name);
        password.clone_into(&mut self.admin_password);
    }

    /// Fills the new user form as typing does.
    pub fn type_user(&mut self, name: &str, level: &str, password: &str, again: &str) {
        name.clone_into(&mut self.user.name);
        level.clone_into(&mut self.user.level);
        password.clone_into(&mut self.user.password);
        again.clone_into(&mut self.user.again);
    }

    /// Chooses the altered user's level and status.
    pub fn type_alter(&mut self, level: &str, active: bool) {
        level.clone_into(&mut self.user.level);
        self.user.active = active;
    }

    /// Fills a new password, twice: the altered user's, or the vault's.
    pub fn type_new_password(&mut self, password: &str, again: &str) {
        password.clone_into(&mut self.user.password);
        again.clone_into(&mut self.user.again);
        self.type_vault_password(password, again);
    }

    /// Fills the own password form: the current password, then the new one twice.
    pub fn type_own_password(&mut self, old: &str, new: &str, again: &str) {
        old.clone_into(&mut self.user.old);
        new.clone_into(&mut self.user.password);
        again.clone_into(&mut self.user.again);
    }

    /// Fills the level form's name, base, back-dated days and cut-off date.
    pub fn type_level(&mut self, name: &str, base: &str, days: &str, cut_off: &str) {
        name.clone_into(&mut self.level.name);
        base.clone_into(&mut self.level.base);
        days.clone_into(&mut self.level.days);
        cut_off.clone_into(&mut self.level.cut_off);
    }

    /// Adds a line to the level form's Disallow or Allow list (Alt+A with these choices).
    pub fn add_level_line(&mut self, access: Access, facility: Facility, allow: bool) {
        self.level.add(access, facility, allow);
    }

    /// The level form's Disallow and Allow lines.
    #[must_use]
    pub fn level_lines(&self) -> (&[Rule], &[Rule]) {
        (&self.level.disallow, &self.level.allow)
    }

    /// Whether the screen is asking before switching security control off.
    #[must_use]
    pub fn asking_security_off(&self) -> bool {
        self.asking_off
    }

    /// Presses Enter on the current view (tests and the capture tool). Needs the company on
    /// `ctx`'s worker; the next frames collect the answer.
    pub fn submit_with(&mut self, ctx: &AppCtx) {
        let _ = self.act(Want::Submit, ctx);
    }

    /// The refusal shown, if any.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// What the last change did, if it went through.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// The recovery key on screen, if any.
    #[must_use]
    pub fn recovery_key(&self) -> Option<&str> {
        self.key.as_ref().map(Shown::text)
    }

    /// Whether a read or a change is running on the worker.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.load.is_some() || self.job.is_some()
    }

    /// The user names listed, top first; empty until read.
    #[must_use]
    pub fn user_names(&self) -> Vec<String> {
        self.snapshot.as_ref().map_or_else(Vec::new, |s| {
            s.users.iter().map(|u| u.name.clone()).collect()
        })
    }

    /// Whether security control is on, once read.
    #[must_use]
    pub fn security_on(&self) -> Option<bool> {
        self.snapshot.as_ref().map(|s| s.enabled)
    }

    fn reload(&mut self, ctx: &AppCtx) {
        let Some(worker) = ctx.api.as_ref() else {
            self.error = Some(i18n::lit("No company is open."));
            return;
        };
        self.load = Some(worker.run(|api| {
            let users = if api.security_enabled() {
                api.users()
            } else {
                Vec::new()
            };
            // The voucher types name the per-type facilities of a level; a user who may not read
            // the books sees none.
            let voucher_types = match api.books() {
                Ok(Outcome::Value(books)) => books
                    .masters
                    .voucher_types
                    .values()
                    .map(|t| (t.id, t.name.clone()))
                    .collect(),
                Ok(Outcome::Unsupported(_)) | Err(_) => Vec::new(),
            };
            Ok(Snapshot {
                enabled: api.security_enabled(),
                encrypted: api.is_encrypted(),
                users,
                levels: api.security_levels(),
                me: api.signed_in(),
                voucher_types,
            })
        }));
    }

    fn poll(&mut self, ctx: &mut AppCtx) {
        if let Some(ticket) = self.load.as_mut() {
            match ticket.poll() {
                Poll::Pending => {}
                Poll::Ready(Ok(snapshot)) => {
                    self.load = None;
                    self.snapshot = Some(snapshot);
                    self.fill_form();
                }
                Poll::Ready(Err(reason)) => {
                    self.load = None;
                    self.error = Some(reason);
                }
                Poll::Taken | Poll::Lost => {
                    self.load = None;
                    self.error = Some(i18n::lit("The company could not be read; open it again."));
                }
            }
        }
        let Some(ticket) = self.job.as_mut() else {
            return;
        };
        match ticket.poll() {
            Poll::Pending => {}
            Poll::Ready(done) => {
                self.job = None;
                self.finish(done, ctx);
            }
            Poll::Taken | Poll::Lost => {
                self.job = None;
                self.error = Some(i18n::lit("The change was not made; the worker stopped."));
            }
        }
    }

    fn finish(&mut self, done: Done, ctx: &mut AppCtx) {
        match done {
            Done::Enabled(Ok(admin)) => {
                self.admin_password.clear();
                ctx.signed_in = Some(SignedIn {
                    name: admin.name,
                    level: admin.level,
                });
                crate::shell::submit::note_changed();
                self.reload(ctx);
            }
            Done::Encrypted(Ok((key, plain_copies))) => {
                self.plain_copies = plain_copies;
                self.vault_password.clear();
                self.vault_again.clear();
                self.key = Some(Shown::Real(key));
                self.view = View::RecoveryKey;
                self.reload(ctx);
            }
            Done::Changed(Ok(words)) => {
                self.user.clear_secrets();
                self.vault_password.clear();
                self.vault_again.clear();
                self.notice = Some(words);
                self.view = View::Users;
                crate::shell::submit::note_changed();
                self.reload(ctx);
            }
            Done::PasswordSet(Ok(words)) => {
                self.notice = Some(words);
            }
            Done::Off(Ok(())) => {
                ctx.signed_in = None;
                self.notice = Some(i18n::lit("Security control is off."));
                crate::shell::submit::note_changed();
                self.reload(ctx);
            }
            Done::Enabled(Err(reason))
            | Done::Encrypted(Err(reason))
            | Done::Changed(Err(reason))
            | Done::PasswordSet(Err(reason))
            | Done::Off(Err(reason)) => {
                self.error = Some(reason);
            }
        }
    }

    fn enable(&mut self, ctx: &AppCtx) {
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let name = self.admin_name.trim().to_owned();
        let password = Password::new(&self.admin_password);
        self.error = None;
        self.job = Some(worker.run(move |api| {
            Done::Enabled(
                api.enable_security(&name, &password)
                    .map_err(|e| sentence(&e.to_string()))
                    .and_then(|_| {
                        api.signed_in()
                            .ok_or_else(|| i18n::lit("The administrator is not signed in."))
                    }),
            )
        }));
    }

    fn encrypt(&mut self, ctx: &AppCtx) {
        if self.vault_password != self.vault_again {
            self.error = Some(i18n::lit("The two passwords are not the same."));
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let password = self.vault_password.clone();
        let tr = i18n::current();
        self.error = None;
        self.job = Some(worker.run(move |api| {
            Done::Encrypted(
                api.encrypt_company(&password)
                    .map(|key| (key, plain_copies_note(api, &tr)))
                    .map_err(|e| sentence(&e.to_string())),
            )
        }));
    }

    /// Runs `job` on the worker; the next frames collect its answer.
    fn run(
        &mut self,
        ctx: &AppCtx,
        job: impl FnOnce(&mut ledgerly_api::Api) -> Done + Send + 'static,
    ) {
        let Some(worker) = ctx.api.as_ref() else {
            self.error = Some(i18n::lit("No company is open."));
            return;
        };
        self.error = None;
        self.notice = None;
        self.job = Some(worker.save(job));
    }

    /// The id of the user named `name`, from what was read.
    fn user_id(&self, name: &str) -> Option<UserId> {
        self.snapshot
            .as_ref()?
            .users
            .iter()
            .find(|u| u.name == name)
            .map(|u| u.id)
    }

    /// Whether the two new password fields agree; says so when they do not.
    fn passwords_agree(&mut self) -> bool {
        if self.user.password == self.user.again {
            true
        } else {
            self.error = Some(i18n::lit("The two passwords are not the same."));
            false
        }
    }

    fn submit_form(&mut self, form: &SecurityForm, ctx: &AppCtx) {
        match form {
            SecurityForm::CreateUser => {
                if !self.passwords_agree() {
                    return;
                }
                let name = self.user.name.trim().to_owned();
                let level = self.user.level.clone();
                let password = Password::new(&self.user.password);
                self.run(ctx, move |api| {
                    Done::Changed(
                        api.create_user(&name, &level, &password)
                            .map(|_| i18n::tf("s23.sec.created", &[("name", &name)]))
                            .map_err(|e| sentence(&e.to_string())),
                    )
                });
            }
            SecurityForm::AlterUser(name) => {
                let Some(id) = self.user_id(name) else {
                    self.error = Some(i18n::lit("That user is not in the list."));
                    return;
                };
                let (name, level, active) =
                    (name.clone(), self.user.level.clone(), self.user.active);
                let opened = self.user.opened.clone();
                self.run(ctx, move |api| {
                    let now = |api: &ledgerly_api::Api| {
                        let users = api.users();
                        Ok(users
                            .into_iter()
                            .find(|u| u.id == id)
                            .map(|u| (u.level, u.active)))
                    };
                    let saved = save_opened_as(api, &name, &opened, now, |api| {
                        api.alter_user(id, &level, active)
                    });
                    Done::Changed(
                        saved
                            .map(|()| i18n::tf("s23.sec.altered", &[("name", &name)]))
                            .map_err(|e| sentence(&e)),
                    )
                });
            }
            SecurityForm::ChangePassword => {
                if !self.passwords_agree() {
                    return;
                }
                let old = Password::new(&self.user.old);
                let new = Password::new(&self.user.password);
                self.run(ctx, move |api| {
                    Done::Changed(
                        api.change_own_password(&old, &new)
                            .map(|()| i18n::lit("Your password is changed."))
                            .map_err(|e| sentence(&e.to_string())),
                    )
                });
            }
            SecurityForm::Level(_) => self.save_level(ctx),
            SecurityForm::VaultPassword => {
                if self.vault_password != self.vault_again {
                    self.error = Some(i18n::lit("The two passwords are not the same."));
                    return;
                }
                let password = self.vault_password.clone();
                self.run(ctx, move |api| {
                    Done::Changed(
                        api.change_vault_password(&password)
                            .map(|()| i18n::lit("The vault password is changed."))
                            .map_err(|e| sentence(&e.to_string())),
                    )
                });
            }
        }
    }

    /// Sets the altered user's new password (Ctrl+S on the alter form). The form stays open:
    /// the level and status may still be changed.
    fn set_password(&mut self, ctx: &AppCtx) {
        let View::Form(SecurityForm::AlterUser(name)) = &self.view else {
            return;
        };
        let name = name.clone();
        let Some(id) = self.user_id(&name) else {
            self.error = Some(i18n::lit("That user is not in the list."));
            return;
        };
        if !self.passwords_agree() {
            return;
        }
        let password = Password::new(&self.user.password);
        self.user.password.clear();
        self.user.again.clear();
        self.run(ctx, move |api| {
            Done::PasswordSet(
                api.set_user_password(id, &password)
                    .map(|()| i18n::tf("s23.sec.password_set", &[("name", &name)]))
                    .map_err(|e| sentence(&e.to_string())),
            )
        });
    }

    fn save_level(&mut self, ctx: &AppCtx) {
        let level = match self.level.level() {
            Ok(level) => level,
            Err(reason) => {
                self.error = Some(reason);
                return;
            }
        };
        // A name typed over that of another level is saved over that one, as the list shows it.
        let opened = self
            .level
            .opened
            .clone()
            .filter(|l| l.name == level.name)
            .or_else(|| {
                let listed = &self.snapshot.as_ref()?.levels;
                listed.iter().find(|l| l.name == level.name).cloned()
            });
        self.run(ctx, move |api| {
            let name = level.name.clone();
            let now = |api: &ledgerly_api::Api| {
                Ok(api.security_levels().into_iter().find(|l| l.name == name))
            };
            let saved = save_opened_as(api, &name, &opened, now, |api| {
                api.save_security_level(&level)
            });
            Done::Changed(
                saved
                    .map(|()| i18n::tf("s23.sec.level_saved", &[("name", &name)]))
                    .map_err(|e| sentence(&e)),
            )
        });
    }

    fn switch_off(&mut self, ctx: &AppCtx) {
        self.asking_off = false;
        self.run(ctx, |api| {
            Done::Off(api.disable_security().map_err(|e| sentence(&e.to_string())))
        });
    }

    #[allow(clippy::too_many_lines, reason = "the keys of every view")]
    fn take_keys(&mut self, ui: &egui::Ui) -> Option<Want> {
        // Read before `input_mut`: asking the context inside its input lock deadlocks.
        let typing = ui.ctx().text_edit_focused();
        let encrypted = self.snapshot.as_ref().is_some_and(|s| s.encrypted);
        let enabled = self.snapshot.as_ref().is_some_and(|s| s.enabled);
        let admin = self.snapshot.as_ref().is_some_and(Snapshot::admin);
        let view = self.view.clone();
        let asking = self.asking_off;
        ui.input_mut(|i| {
            let plain = |i: &mut egui::InputState, key: Key| i.consume_key(Modifiers::NONE, key);
            let alt = |i: &mut egui::InputState, key: Key| i.consume_key(Modifiers::ALT, key);
            if asking {
                if plain(i, Key::Enter) {
                    return Some(Want::Answer(true));
                }
                if plain(i, Key::Escape) {
                    return Some(Want::Answer(false));
                }
                return None;
            }
            match &view {
                View::Users => {
                    if admin && !encrypted && alt(i, Key::E) {
                        return Some(Want::ToEncrypt);
                    }
                    if admin && encrypted && alt(i, Key::V) {
                        return Some(Want::Open(SecurityForm::VaultPassword));
                    }
                    if enabled && alt(i, Key::W) {
                        return Some(Want::Open(SecurityForm::ChangePassword));
                    }
                    if enabled && admin {
                        if alt(i, Key::C) {
                            return Some(Want::Open(SecurityForm::CreateUser));
                        }
                        if alt(i, Key::L) {
                            return Some(Want::Open(SecurityForm::Level(None)));
                        }
                        if alt(i, Key::X) {
                            return Some(Want::AskOff);
                        }
                    }
                    if !typing {
                        if plain(i, Key::J) || plain(i, Key::ArrowDown) {
                            return Some(Want::Move(1));
                        }
                        if plain(i, Key::K) || plain(i, Key::ArrowUp) {
                            return Some(Want::Move(-1));
                        }
                    }
                }
                View::Form(SecurityForm::AlterUser(_)) => {
                    if i.consume_key(Modifiers::COMMAND, Key::S) {
                        return Some(Want::SetPassword);
                    }
                }
                View::Form(SecurityForm::Level(_)) => {
                    if i.consume_key(Modifiers::COMMAND, Key::A) {
                        return Some(Want::Submit);
                    }
                    if alt(i, Key::A) {
                        return Some(Want::AddLine);
                    }
                    if alt(i, Key::D) {
                        return Some(Want::RemoveLine);
                    }
                    if !typing {
                        if plain(i, Key::J) || plain(i, Key::ArrowDown) {
                            return Some(Want::Move(1));
                        }
                        if plain(i, Key::K) || plain(i, Key::ArrowUp) {
                            return Some(Want::Move(-1));
                        }
                    }
                    // A level has many fields: Enter moves between them and Ctrl+A saves.
                    return plain(i, Key::Escape).then_some(Want::Back);
                }
                View::Encrypt
                | View::RecoveryKey
                | View::Form(
                    SecurityForm::CreateUser
                    | SecurityForm::ChangePassword
                    | SecurityForm::VaultPassword,
                ) => {}
            }
            if view != View::Users && plain(i, Key::Escape) {
                return Some(Want::Back);
            }
            plain(i, Key::Enter).then_some(Want::Submit)
        })
    }

    fn act(&mut self, want: Want, ctx: &AppCtx) -> ScreenAction {
        match want {
            Want::ToEncrypt => {
                self.error = None;
                self.view = View::Encrypt;
            }
            Want::Open(form) => self.open_form(form),
            Want::AskOff => {
                self.error = None;
                self.asking_off = true;
            }
            Want::Answer(yes) => {
                if yes {
                    self.switch_off(ctx);
                } else {
                    self.asking_off = false;
                }
            }
            Want::Move(by) => {
                if matches!(self.view, View::Form(SecurityForm::Level(_))) {
                    self.level.move_line(by);
                } else {
                    let last = self.user_names().len().saturating_sub(1);
                    self.selected = self.selected.saturating_add_signed(by).min(last);
                }
            }
            Want::AddLine => {
                let (access, facility, allow) =
                    (self.level.access, self.level.facility, self.level.to_allow);
                self.level.add(access, facility, allow);
            }
            Want::RemoveLine => self.level.remove_selected(),
            Want::SetPassword => self.set_password(ctx),
            Want::Back => {
                self.error = None;
                self.key = None;
                self.user.clear_secrets();
                self.vault_password.clear();
                self.vault_again.clear();
                self.view = View::Users;
            }
            Want::Submit => match self.view.clone() {
                View::Users => match self.snapshot.as_ref() {
                    Some(s) if !s.enabled => self.enable(ctx),
                    Some(s) if s.admin() => {
                        if let Some(user) = s.users.get(self.selected) {
                            let name = user.name.clone();
                            self.open_form(SecurityForm::AlterUser(name));
                        }
                    }
                    Some(_) | None => {}
                },
                View::Encrypt => self.encrypt(ctx),
                View::RecoveryKey => {
                    self.key = None;
                    self.view = View::Users;
                }
                View::Form(form) => self.submit_form(&form, ctx),
            },
        }
        ScreenAction::Stay
    }

    fn draw_off(&mut self, ui: &mut egui::Ui, encrypted: bool) -> Option<Want> {
        let t = tokens(ui);
        let mut want = None;
        ui.set_max_width(640.0);
        card(ui, |ui| {
            panel_title(ui, None, &i18n::lit("Security control is off"));
            para(
                ui,
                &i18n::lit(
                    "Anyone who opens this company file may read and change everything. Switch security control on to give each person a user name, a password and a level.",
                ),
                TEXT_META,
                t.text_2,
            );
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                if let [left, right] = cols {
                    field(
                        left,
                        &i18n::lit("Administrator name"),
                        &mut self.admin_name,
                        false,
                    );
                    field(
                        right,
                        &i18n::lit("Administrator password"),
                        &mut self.admin_password,
                        true,
                    );
                }
            });
            self.draw_messages(ui);
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                if button_icon(
                    ui,
                    Some(Icon::Users),
                    &i18n::lit("Switch security control on"),
                    Some("Enter"),
                    ButtonKind::Primary,
                )
                .clicked()
                {
                    want = Some(Want::Submit);
                }
                let (words, key, then) = if encrypted {
                    (
                        i18n::lit("Change the vault password"),
                        "Alt+V",
                        Want::Open(SecurityForm::VaultPassword),
                    )
                } else {
                    (
                        i18n::lit("Encrypt the company file"),
                        "Alt+E",
                        Want::ToEncrypt,
                    )
                };
                if button_icon(ui, None, &words, Some(key), ButtonKind::Secondary).clicked() {
                    want = Some(then);
                }
            });
        });
        want
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the list, the levels and the actions"
    )]
    fn draw_users(&mut self, ui: &mut egui::Ui, snapshot: &Snapshot) -> Option<Want> {
        if !snapshot.enabled {
            return self.draw_off(ui, snapshot.encrypted);
        }
        let t = tokens(ui);
        let mut want = None;
        ui.columns(2, |cols| {
            if let [left, right] = cols {
                card_flush(left, |ui| {
                    let mut rows: Vec<Vec<mock_table::Cell<'_>>> = snapshot
                        .users
                        .iter()
                        .map(|u| {
                            vec![
                                bold_cell_owned(u.name.clone()),
                                muted_owned(level_name(&u.level)),
                                muted_owned(if u.active {
                                    i18n::lit("Active")
                                } else {
                                    i18n::lit("Inactive: cannot sign in")
                                }),
                            ]
                        })
                        .collect();
                    let count = i18n::tf(
                        "s23.sec.user_count",
                        &[("n", &snapshot.users.len().to_string())],
                    );
                    rows.push(vec![
                        bold_cell_owned(count),
                        mock_table::text(""),
                        mock_table::text(""),
                    ]);
                    let selected = Some(self.selected.min(snapshot.users.len().saturating_sub(1)));
                    let head = [i18n::lit("User"), i18n::lit("Level"), i18n::lit("Status")];
                    mock_table::table_rows(
                        ui,
                        &[Width::Rest, Width::Rest, Width::Rest],
                        Some(&[head[0].as_str(), head[1].as_str(), head[2].as_str()]),
                        rows,
                        selected,
                    );
                });
                card_flush(right, |ui| {
                    let rows = snapshot
                        .levels
                        .iter()
                        .map(|level| {
                            let (allow, disallow) = lists(level);
                            vec![
                                level_cell(level_name(&level.name), describe(level)),
                                muted_owned(allow),
                                muted_owned(disallow),
                            ]
                        })
                        .collect();
                    let head = [
                        i18n::lit("Level"),
                        i18n::lit("Allow"),
                        i18n::lit("Disallow"),
                    ];
                    mock_table::table(
                        ui,
                        &[Width::Rest, Width::Fixed(150.0), Width::Fixed(120.0)],
                        Some(&[head[0].as_str(), head[1].as_str(), head[2].as_str()]),
                        rows,
                    );
                });
            }
        });
        ui.add_space(12.0);
        let admin = snapshot.admin();
        let mut buttons: Vec<(Option<Icon>, String, &str, ButtonKind, Want)> = Vec::new();
        if admin {
            buttons.push((
                Some(Icon::Plus),
                i18n::lit("Create user"),
                "Alt+C",
                ButtonKind::Primary,
                Want::Open(SecurityForm::CreateUser),
            ));
            buttons.push((
                None,
                i18n::lit("Alter user"),
                "Enter",
                ButtonKind::Secondary,
                Want::Submit,
            ));
            buttons.push((
                None,
                i18n::lit("Security levels"),
                "Alt+L",
                ButtonKind::Secondary,
                Want::Open(SecurityForm::Level(None)),
            ));
        }
        buttons.push((
            None,
            i18n::lit("Change my password"),
            "Alt+W",
            ButtonKind::Secondary,
            Want::Open(SecurityForm::ChangePassword),
        ));
        if admin {
            if snapshot.encrypted {
                buttons.push((
                    Some(Icon::Lock),
                    i18n::lit("Change the vault password"),
                    "Alt+V",
                    ButtonKind::Secondary,
                    Want::Open(SecurityForm::VaultPassword),
                ));
            } else {
                buttons.push((
                    Some(Icon::Lock),
                    i18n::lit("Encrypt"),
                    "Alt+E",
                    ButtonKind::Secondary,
                    Want::ToEncrypt,
                ));
            }
            buttons.push((
                None,
                i18n::lit("Switch security control off"),
                "Alt+X",
                ButtonKind::Secondary,
                Want::AskOff,
            ));
        }
        ui.horizontal_wrapped(|ui| {
            for (icon, words, key, kind, then) in buttons {
                if button_icon(ui, icon, &words, Some(key), kind).clicked() {
                    want = Some(then);
                }
            }
        });
        if self.asking_off {
            ui.add_space(12.0);
            note(
                ui,
                NoteKind::Warn,
                &i18n::lit(
                    "Switch security control off? Anyone who opens this company file may then read and change everything, with no sign-in. The users and levels are kept and come back when it is switched on again.",
                ),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if button_icon(
                    ui,
                    None,
                    &i18n::lit("Yes, switch off"),
                    Some("Enter"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    want = Some(Want::Answer(true));
                }
                if button_icon(
                    ui,
                    None,
                    &i18n::lit("No"),
                    Some("Esc"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    want = Some(Want::Answer(false));
                }
            });
        }
        ui.add_space(10.0);
        let me = snapshot.me.as_ref().map_or_else(
            || i18n::lit("Nobody is signed in."),
            |me| {
                i18n::tf(
                    "s23.sec.signed_in_as",
                    &[("name", &me.name), ("level", &level_name(&me.level))],
                )
            },
        );
        let vault = if snapshot.encrypted {
            i18n::lit("The company file is encrypted: Alt+V changes its vault password.")
        } else {
            i18n::lit("The company file is not encrypted: Alt+E encrypts it.")
        };
        para(ui, &format!("{me} {vault}"), TEXT_META, t.text_2);
        self.draw_messages(ui);
        want
    }

    fn draw_encrypt(&mut self, ui: &mut egui::Ui) -> Option<Want> {
        let t = tokens(ui);
        let mut want = None;
        ui.set_max_width(640.0);
        card(ui, |ui| {
            panel_title(ui, None, &i18n::lit("Vault password"));
            para(
                ui,
                &i18n::lit(
                    "The whole file is encrypted. Anyone opening it needs this password or the recovery key shown next. Without both, the books cannot be read by anyone.",
                ),
                TEXT_META,
                t.text_2,
            );
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                if let [left, right] = cols {
                    field(
                        left,
                        &i18n::lit("Vault password"),
                        &mut self.vault_password,
                        true,
                    );
                    field(
                        right,
                        &i18n::lit("Vault password again"),
                        &mut self.vault_again,
                        true,
                    );
                }
            });
            self.draw_messages(ui);
            ui.add_space(12.0);
            want = submit_back(ui, Some(Icon::Lock), &i18n::lit("Encrypt"));
            if self.job.is_some() {
                ui.add_space(8.0);
                para(
                    ui,
                    &i18n::lit("Encrypting the company file..."),
                    TEXT_META,
                    t.text_3,
                );
            }
        });
        want
    }

    fn draw_key(&self, ui: &mut egui::Ui) -> Option<Want> {
        let t = tokens(ui);
        let mut want = None;
        ui.set_max_width(640.0);
        card(ui, |ui| {
            panel_title(ui, None, &i18n::lit("Write down the recovery key"));
            note(
                ui,
                NoteKind::Ok,
                &i18n::lit(
                    "The company file is encrypted. It now opens only with the vault password or this key.",
                ),
            );
            ui.add_space(14.0);
            let text = self.recovery_key().unwrap_or_default();
            egui::Frame::new()
                .stroke(egui::Stroke::new(1.0, t.border))
                .corner_radius(crate::theme::RADIUS_S)
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let response = ui.add(
                        egui::Label::new(
                            RichText::new(text)
                                .font(egui::FontId::monospace(15.0))
                                .color(t.text),
                        )
                        .wrap(),
                    );
                    a11y::name(ui, &response, egui::Role::Label, "recovery key");
                });
            ui.add_space(14.0);
            para(
                ui,
                &i18n::lit(
                    "This is shown once and is not saved anywhere. Keep it away from the computer. If the password is lost, this key opens the file and sets a new password.",
                ),
                TEXT_META,
                t.text_2,
            );
            if let Some(copies) = &self.plain_copies {
                ui.add_space(12.0);
                note(ui, NoteKind::Warn, copies);
            }
            ui.add_space(12.0);
            if button_icon(
                ui,
                None,
                &i18n::lit("I have written it down"),
                Some("Enter"),
                ButtonKind::Primary,
            )
            .clicked()
            {
                want = Some(Want::Submit);
            }
        });
        want
    }

    #[allow(clippy::too_many_lines, reason = "the user, password and vault forms")]
    fn draw_form(&mut self, ui: &mut egui::Ui, form: &SecurityForm) -> Option<Want> {
        let t = tokens(ui);
        let mut want = None;
        let levels: Vec<String> = self.snapshot.as_ref().map_or_else(Vec::new, |s| {
            s.levels.iter().map(|l| l.name.clone()).collect()
        });
        if let SecurityForm::Level(_) = form {
            ui.set_max_width(820.0);
            card(ui, |ui| want = self.draw_level(ui));
            return want;
        }
        ui.set_max_width(640.0);
        card(ui, |ui| match form {
            SecurityForm::CreateUser => {
                panel_title(ui, None, &i18n::lit("New user"));
                para(
                    ui,
                    &i18n::lit(
                        "The user signs in with this name and password. The level decides what they may do; every change they make records their name.",
                    ),
                    TEXT_META,
                    t.text_2,
                );
                ui.add_space(12.0);
                ui.columns(2, |cols| {
                    if let [left, right] = cols {
                        field(left, &i18n::lit("User name"), &mut self.user.name, false);
                        choose(
                            right,
                            "user-level",
                            &i18n::lit("Security level"),
                            &mut self.user.level,
                            &levels,
                        );
                        field(left, &i18n::lit("Password"), &mut self.user.password, true);
                        field(
                            right,
                            &i18n::lit("Password again"),
                            &mut self.user.again,
                            true,
                        );
                    }
                });
                self.draw_messages(ui);
                ui.add_space(12.0);
                want = submit_back(ui, Some(Icon::Users), &i18n::lit("Create"));
            }
            SecurityForm::AlterUser(name) => {
                panel_title(ui, None, name);
                para(
                    ui,
                    &i18n::lit(
                        "The name stays. An inactive user cannot sign in; their past changes keep their name.",
                    ),
                    TEXT_META,
                    t.text_2,
                );
                ui.add_space(12.0);
                ui.columns(2, |cols| {
                    if let [left, right] = cols {
                        choose(
                            left,
                            "alter-level",
                            &i18n::lit("Security level"),
                            &mut self.user.level,
                            &levels,
                        );
                        status(right, &mut self.user.active);
                    }
                });
                ui.add_space(12.0);
                want = submit_back(ui, Some(Icon::Save), &i18n::lit("Save"));
                ui.add_space(18.0);
                panel_title(ui, None, &i18n::lit("Set a new password"));
                para(
                    ui,
                    &i18n::lit("For a user who has forgotten theirs. The old one stops working."),
                    TEXT_META,
                    t.text_2,
                );
                ui.add_space(8.0);
                ui.columns(2, |cols| {
                    if let [left, right] = cols {
                        field(
                            left,
                            &i18n::lit("New password"),
                            &mut self.user.password,
                            true,
                        );
                        field(
                            right,
                            &i18n::lit("New password again"),
                            &mut self.user.again,
                            true,
                        );
                    }
                });
                ui.add_space(12.0);
                if button_icon(
                    ui,
                    Some(Icon::Lock),
                    &i18n::lit("Set password"),
                    Some("Ctrl+S"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    want = Some(Want::SetPassword);
                }
                self.draw_messages(ui);
            }
            SecurityForm::ChangePassword => {
                panel_title(ui, None, &i18n::lit("Your password"));
                let me = self
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.me.as_ref())
                    .map_or_else(String::new, |me| me.name.clone());
                para(
                    ui,
                    &i18n::tf("s23.sec.own_password", &[("name", &me)]),
                    TEXT_META,
                    t.text_2,
                );
                ui.add_space(12.0);
                ui.columns(2, |cols| {
                    if let [left, _] = cols {
                        field(
                            left,
                            &i18n::lit("Current password"),
                            &mut self.user.old,
                            true,
                        );
                    }
                });
                ui.columns(2, |cols| {
                    if let [left, right] = cols {
                        field(
                            left,
                            &i18n::lit("New password"),
                            &mut self.user.password,
                            true,
                        );
                        field(
                            right,
                            &i18n::lit("New password again"),
                            &mut self.user.again,
                            true,
                        );
                    }
                });
                self.draw_messages(ui);
                ui.add_space(12.0);
                want = submit_back(ui, Some(Icon::Lock), &i18n::lit("Change password"));
            }
            SecurityForm::VaultPassword => {
                panel_title(ui, None, &i18n::lit("New vault password"));
                para(
                    ui,
                    &i18n::lit(
                        "The company file stays encrypted. From now on it opens with the new password or the recovery key you wrote down; the old password stops working.",
                    ),
                    TEXT_META,
                    t.text_2,
                );
                ui.add_space(12.0);
                ui.columns(2, |cols| {
                    if let [left, right] = cols {
                        field(
                            left,
                            &i18n::lit("New vault password"),
                            &mut self.vault_password,
                            true,
                        );
                        field(
                            right,
                            &i18n::lit("New vault password again"),
                            &mut self.vault_again,
                            true,
                        );
                    }
                });
                self.draw_messages(ui);
                ui.add_space(12.0);
                want = submit_back(ui, Some(Icon::Lock), &i18n::lit("Change"));
            }
            SecurityForm::Level(_) => {}
        });
        want
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the level's fields, lists and line picker"
    )]
    fn draw_level(&mut self, ui: &mut egui::Ui) -> Option<Want> {
        let t = tokens(ui);
        let mut want = None;
        let Some(snapshot) = self.snapshot.clone() else {
            // The levels are on their way: a form skeleton (s28).
            let name = crate::ui::skeleton::loading(&i18n::lit("Users and security"));
            crate::ui::skeleton::form(ui, &name, 4, 2);
            return None;
        };
        // Owner and Auditor are fixed; every other level can be opened here.
        let mut choices: Vec<(Option<String>, String)> = vec![(None, i18n::lit("New level"))];
        choices.extend(
            snapshot
                .levels
                .iter()
                .filter(|l| l.name != OWNER && l.name != AUDITOR)
                .map(|l| (Some(l.name.clone()), level_name(&l.name))),
        );
        let mut chosen = self.level.editing.clone();
        let bases: Vec<String> = snapshot
            .levels
            .iter()
            .map(|l| l.name.clone())
            .filter(|n| Some(n) != self.level.editing.as_ref())
            .collect();
        ui.columns(2, |cols| {
            if let [left, right] = cols {
                choose_from(
                    left,
                    "level-pick",
                    &i18n::lit("Level"),
                    &mut chosen,
                    &choices,
                );
                field(right, &i18n::lit("Name"), &mut self.level.name, false);
                choose(
                    left,
                    "level-base",
                    &i18n::lit("Basic facilities of"),
                    &mut self.level.base,
                    &bases,
                );
                field(
                    right,
                    &i18n::lit("Days allowed for back-dated vouchers"),
                    &mut self.level.days,
                    false,
                );
                field(
                    left,
                    &i18n::lit("Cut-off date for back-dated vouchers"),
                    &mut self.level.cut_off,
                    false,
                );
            }
        });
        if chosen != self.level.editing {
            self.level = chosen
                .as_ref()
                .and_then(|n| snapshot.levels.iter().find(|l| &l.name == n))
                .map_or_else(LevelFields::default, LevelFields::of);
            self.view = View::Form(SecurityForm::Level(chosen));
        }
        let types = &snapshot.voucher_types;
        let head = [i18n::lit("Access"), i18n::lit("Facility")];
        let head = [head[0].as_str(), head[1].as_str()];
        let disallow_n = self.level.disallow.len();
        let lists = [
            (
                i18n::lit("Disallow the following facilities"),
                self.level.disallow.clone(),
                0_usize,
            ),
            (
                i18n::lit("Allow the following facilities"),
                self.level.allow.clone(),
                disallow_n,
            ),
        ];
        for (title, rules, first) in lists {
            ui.add_space(14.0);
            panel_title(ui, None, &title);
            if rules.is_empty() {
                para(ui, &i18n::lit("No lines."), TEXT_META, t.text_3);
                continue;
            }
            let selected = self
                .level
                .line
                .checked_sub(first)
                .filter(|i| *i < rules.len());
            let rows = rules
                .iter()
                .map(|r| {
                    vec![
                        muted_owned(i18n::lit(r.access.label())),
                        muted_owned(facility_name(r.facility, types)),
                    ]
                })
                .collect();
            mock_table::table_rows(
                ui,
                &[Width::Fixed(200.0), Width::Rest],
                Some(&head),
                rows,
                selected,
            );
        }
        ui.add_space(14.0);
        panel_title(ui, None, &i18n::lit("Add a line"));
        let accesses: Vec<(Access, String)> = ACCESSES
            .iter()
            .map(|a| (*a, i18n::lit(a.label())))
            .collect();
        let facilities = facility_options(types);
        let which = [(false, i18n::lit("Disallow")), (true, i18n::lit("Allow"))];
        ui.columns(3, |cols| {
            if let [a, f, l] = cols {
                choose_from(
                    a,
                    "line-access",
                    &i18n::lit("Access"),
                    &mut self.level.access,
                    &accesses,
                );
                choose_from(
                    f,
                    "line-facility",
                    &i18n::lit("Facility"),
                    &mut self.level.facility,
                    &facilities,
                );
                choose_from(
                    l,
                    "line-list",
                    &i18n::lit("List"),
                    &mut self.level.to_allow,
                    &which,
                );
            }
        });
        self.draw_messages(ui);
        ui.add_space(12.0);
        let buttons = [
            (
                Some(Icon::Save),
                i18n::lit("Save level"),
                "Ctrl+A",
                ButtonKind::Primary,
                Want::Submit,
            ),
            (
                None,
                i18n::lit("Add line"),
                "Alt+A",
                ButtonKind::Secondary,
                Want::AddLine,
            ),
            (
                None,
                i18n::lit("Remove line"),
                "Alt+D",
                ButtonKind::Secondary,
                Want::RemoveLine,
            ),
            (
                None,
                i18n::lit("Back"),
                "Esc",
                ButtonKind::Secondary,
                Want::Back,
            ),
        ];
        ui.horizontal_wrapped(|ui| {
            for (icon, words, key, kind, then) in buttons {
                if button_icon(ui, icon, &words, Some(key), kind).clicked() {
                    want = Some(then);
                }
            }
        });
        ui.add_space(8.0);
        para(
            ui,
            &i18n::lit(
                "A line in Allow wins over the same facility in Disallow; what neither list names comes from the level in \"Basic facilities of\". Owner and Auditor are fixed.",
            ),
            TEXT_META,
            t.text_3,
        );
        want
    }

    fn draw_messages(&self, ui: &mut egui::Ui) {
        if let Some(error) = &self.error {
            ui.add_space(8.0);
            note(ui, NoteKind::Bad, error);
        }
        if let Some(text) = &self.notice {
            ui.add_space(8.0);
            note(ui, NoteKind::Ok, text);
        }
    }
}

/// The access types, in the security level screen's order.
const ACCESSES: [Access; 7] = [
    Access::FullAccess,
    Access::Create,
    Access::Alter,
    Access::CreateAlter,
    Access::Display,
    Access::Print,
    Access::DisplayPrint,
];

/// The reports a level can name one by one.
const REPORTS: [ReportFacility; 15] = [
    ReportFacility::BalanceSheet,
    ReportFacility::ProfitAndLoss,
    ReportFacility::TrialBalance,
    ReportFacility::DayBook,
    ReportFacility::Ledger,
    ReportFacility::GroupSummary,
    ReportFacility::Registers,
    ReportFacility::Outstandings,
    ReportFacility::StockSummary,
    ReportFacility::EditLog,
    ReportFacility::GstReports,
    ReportFacility::TdsReports,
    ReportFacility::Payroll,
    ReportFacility::CostCentres,
    ReportFacility::Analysis,
];

/// Every facility a line can name: the broad ones, each voucher type and each report.
fn facility_options(types: &[(VoucherTypeId, String)]) -> Vec<(Facility, String)> {
    let mut all = vec![Facility::Vouchers];
    all.extend(types.iter().map(|(id, _)| Facility::VoucherType(*id)));
    all.extend([
        Facility::BackDatedVouchers,
        Facility::AccountsMasters,
        Facility::InventoryMasters,
        Facility::Banking,
        Facility::GstReturns,
        Facility::CompanySettings,
        Facility::Reports,
    ]);
    all.extend(REPORTS.iter().map(|r| Facility::Report(*r)));
    all.into_iter()
        .map(|f| (f, facility_name(f, types)))
        .collect()
}

/// A facility as the level form names it.
fn facility_name(facility: Facility, types: &[(VoucherTypeId, String)]) -> String {
    match facility {
        Facility::Vouchers => i18n::lit("All vouchers"),
        Facility::VoucherType(id) => {
            let name = types
                .iter()
                .find(|(t, _)| *t == id)
                .map_or_else(|| id.0.to_string(), |(_, n)| n.clone());
            i18n::tf("s23.sec.type_vouchers", &[("type", &name)])
        }
        Facility::BackDatedVouchers => i18n::lit("Back-dated vouchers"),
        Facility::AccountsMasters => i18n::lit("Accounts masters"),
        Facility::InventoryMasters => i18n::lit("Inventory masters"),
        Facility::Banking => i18n::lit("Banking"),
        Facility::GstReturns => i18n::lit("GST returns"),
        Facility::CompanySettings => i18n::lit("Company settings"),
        Facility::Reports => i18n::lit("All reports"),
        Facility::Report(report) => i18n::lit(report.label()),
    }
}

/// What a key or a click asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Want {
    ToEncrypt,
    Open(SecurityForm),
    AskOff,
    Answer(bool),
    Move(isize),
    AddLine,
    RemoveLine,
    SetPassword,
    Back,
    Submit,
}

/// The form's main button (Enter) and Back (Esc).
fn submit_back(ui: &mut egui::Ui, icon: Option<Icon>, words: &str) -> Option<Want> {
    let mut want = None;
    ui.horizontal(|ui| {
        if button_icon(ui, icon, words, Some("Enter"), ButtonKind::Primary).clicked() {
            want = Some(Want::Submit);
        }
        if button_icon(
            ui,
            None,
            &i18n::lit("Back"),
            Some("Esc"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            want = Some(Want::Back);
        }
    });
    want
}

/// The reason as a sentence: a capital first letter and a full stop.
fn sentence(reason: &str) -> String {
    let mut chars = reason.chars();
    let first = chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().collect());
    let rest: String = chars.collect();
    let text = format!("{first}{rest}");
    if text.ends_with('.') {
        text
    } else {
        format!("{text}.")
    }
}

/// A level's name as shown: the predefined levels are translated, the others are as typed.
fn level_name(name: &str) -> String {
    match name {
        OWNER => i18n::lit("Owner"),
        DATA_ENTRY => i18n::lit("Data Entry"),
        AUDITOR => i18n::lit("Auditor"),
        ledgerly_api::ADMINISTRATOR => i18n::lit("Administrator"),
        other => other.to_owned(),
    }
}

/// What the level is for, in the mock's words for the predefined levels.
fn describe(level: &SecurityLevel) -> String {
    match level.name.as_str() {
        OWNER => i18n::lit("Everything except managing users"),
        DATA_ENTRY => i18n::lit("Starts as Owner; the administrator adds a Disallow list"),
        AUDITOR => i18n::lit("Read-only: display, print and export"),
        other => level.base.as_ref().map_or_else(
            || other.to_owned(),
            |base| i18n::tf("s23.sec.based_on", &[("base", &level_name(base))]),
        ),
    }
}

/// The access types of the Allow and the Disallow lists. A level with no lists has its base's
/// facilities; Owner, the base of every level, has Full Access.
fn lists(level: &SecurityLevel) -> (String, String) {
    let names = |rules: &[Rule]| {
        let mut seen: Vec<String> = Vec::new();
        for rule in rules {
            let name = access_name(rule.access);
            if !seen.contains(&name) {
                seen.push(name);
            }
        }
        seen.join(", ")
    };
    let allow = if level.allow.is_empty() {
        match &level.base {
            None => i18n::lit("Full Access"),
            Some(base) if base == OWNER => i18n::lit("Full Access"),
            Some(base) => i18n::tf("s23.sec.as_level", &[("base", &level_name(base))]),
        }
    } else {
        names(&level.allow)
    };
    let disallow = if level.disallow.is_empty() {
        "—".to_owned()
    } else {
        names(&level.disallow)
    };
    (allow, disallow)
}

/// The access type as the users list names it.
fn access_name(access: Access) -> String {
    match access {
        Access::FullAccess => i18n::lit("Full Access"),
        Access::Create => i18n::lit("Create"),
        Access::Alter => i18n::lit("Alter"),
        Access::CreateAlter => i18n::lit("Create, Alter"),
        Access::Display => i18n::lit("Display"),
        Access::Print => i18n::lit("Print"),
        Access::DisplayPrint => i18n::lit("Display, Print"),
    }
}

fn muted_owned(text: String) -> mock_table::Cell<'static> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.add(egui::Label::new(crate::ui::para_text(&text, TEXT_BODY, t.text_2)).wrap());
    })
}

fn bold_cell_owned(text: String) -> mock_table::Cell<'static> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.label(
            RichText::new(text)
                .font(bold_font(ui, TEXT_BODY))
                .color(t.text),
        );
    })
}

fn level_cell(name: String, detail: String) -> mock_table::Cell<'static> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.label(
            RichText::new(name)
                .font(bold_font(ui, TEXT_BODY))
                .color(t.text),
        );
        ui.add(egui::Label::new(RichText::new(detail).size(TEXT_META).color(t.text_3)).wrap());
    })
}

/// A labelled field drawn by `body`.
fn fld(ui: &mut egui::Ui, label: &str, body: impl FnOnce(&mut egui::Ui)) {
    let t = tokens(ui);
    ui.label(RichText::new(label).size(TEXT_META).color(t.text_2));
    body(ui);
    ui.add_space(6.0);
}

/// A labelled one-line field; `secret` hides what is typed.
fn field(ui: &mut egui::Ui, label: &str, text: &mut String, secret: bool) {
    fld(ui, label, |ui| {
        a11y::text_edit(
            ui,
            label,
            crate::ui::form::line(text)
                .password(secret)
                .desired_width(ui.available_width()),
        );
    });
}

/// A drop-down over level names.
fn choose(ui: &mut egui::Ui, salt: &str, label: &str, current: &mut String, names: &[String]) {
    let options: Vec<(String, String)> = names.iter().map(|n| (n.clone(), level_name(n))).collect();
    choose_from(ui, salt, label, current, &options);
}

/// A drop-down over fixed `options`, each a value and its words.
fn choose_from<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    current: &mut T,
    options: &[(T, String)],
) {
    let shown = options
        .iter()
        .find(|(v, _)| v == current)
        .map_or_else(String::new, |(_, n)| n.clone());
    fld(ui, label, |ui| {
        let combo = egui::ComboBox::from_id_salt(salt)
            .selected_text(shown)
            .width(ui.available_width())
            .height(320.0)
            .show_ui(ui, |ui| {
                for (value, name) in options {
                    ui.selectable_value(current, value.clone(), name.as_str());
                }
            });
        a11y::name(ui, &combo.response, egui::Role::ComboBox, label);
    });
}

/// Active or Inactive.
fn status(ui: &mut egui::Ui, active: &mut bool) {
    let options = [(true, i18n::lit("Active")), (false, i18n::lit("Inactive"))];
    choose_from(ui, "user-status", &i18n::lit("Status"), active, &options);
}

impl Screen for SecurityScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.lit("Users and security")
    }

    /// The open form's name, as the mock's key bar names it: the first hint with no key.
    fn key_bar_name(&self, tr: &Tr) -> String {
        self.keys(tr)
            .into_iter()
            .find(|hint| hint.keys.is_empty())
            .map_or_else(|| self.title(tr), |hint| hint.label)
    }

    /// The selected user on the users list (the capture flows move to a user by name).
    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        match self.view {
            View::Users => self
                .snapshot
                .as_ref()
                .filter(|s| s.enabled)
                .and_then(|s| s.users.get(self.selected))
                .map(|user| user.name.clone()),
            View::Encrypt | View::RecoveryKey | View::Form(_) => None,
        }
    }

    #[allow(clippy::too_many_lines, reason = "one hint list per view")]
    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        let hint = |k: &str, words: &str| KeyHint::new(k, tr.lit(words));
        if self.asking_off {
            return vec![
                hint("", "Switch security control off"),
                hint("Enter", "Yes"),
                hint("Esc", "No"),
            ];
        }
        match &self.view {
            View::Users => {
                let Some(s) = self.snapshot.as_ref() else {
                    return vec![hint("", "Users and security"), hint("Esc", "Back")];
                };
                let vault = if s.encrypted {
                    hint("Alt+V", "Vault password")
                } else {
                    hint("Alt+E", "Encrypt")
                };
                if !s.enabled {
                    return vec![
                        hint("", "Users and security"),
                        hint("Enter", "Switch on"),
                        vault,
                        hint("Esc", "Back"),
                    ];
                }
                if !s.admin() {
                    return vec![
                        hint("", "Users and security"),
                        hint("Alt+W", "Change my password"),
                        hint("Esc", "Back"),
                    ];
                }
                vec![
                    hint("", "Users and security"),
                    hint("J / K", "Move"),
                    hint("Enter", "Alter"),
                    hint("Alt+C", "Create"),
                    hint("Alt+L", "Levels"),
                    hint("Alt+W", "Change my password"),
                    vault,
                    hint("Alt+X", "Security off"),
                    hint("Esc", "Back"),
                ]
            }
            View::Encrypt => vec![
                hint("", "Encrypt"),
                hint("Enter", "Encrypt"),
                hint("Esc", "Back"),
            ],
            View::RecoveryKey => vec![hint("", "Encrypt"), hint("Enter", "Done")],
            View::Form(SecurityForm::CreateUser) => vec![
                hint("", "Create user"),
                hint("Enter", "Create"),
                hint("Esc", "Back"),
            ],
            View::Form(SecurityForm::AlterUser(_)) => vec![
                hint("", "Alter user"),
                hint("Enter", "Save"),
                hint("Ctrl+S", "Set password"),
                hint("Esc", "Back"),
            ],
            View::Form(SecurityForm::ChangePassword) => vec![
                hint("", "Change password"),
                hint("Enter", "Change"),
                hint("Esc", "Back"),
            ],
            View::Form(SecurityForm::Level(_)) => vec![
                hint("", "Security level"),
                hint("J / K", "Move"),
                hint("Alt+A", "Add line"),
                hint("Alt+D", "Remove line"),
                hint("Ctrl+A", "Save"),
                hint("Esc", "Back"),
            ],
            View::Form(SecurityForm::VaultPassword) => vec![
                hint("", "Vault password"),
                hint("Enter", "Change"),
                hint("Esc", "Back"),
            ],
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        if self.snapshot.is_none() && self.load.is_none() && self.error.is_none() {
            self.reload(ctx);
        }
        self.poll(ctx);
        if self.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let keyed = if self.job.is_some() {
            None
        } else {
            self.take_keys(ui)
        };
        let title = match &self.view {
            View::Users => "Users and security",
            View::Encrypt | View::RecoveryKey => "Encrypt the company file",
            View::Form(SecurityForm::CreateUser) => "Create user",
            View::Form(SecurityForm::AlterUser(_)) => "Alter user",
            View::Form(SecurityForm::ChangePassword) => "Change password",
            View::Form(SecurityForm::Level(_)) => "Security level",
            View::Form(SecurityForm::VaultPassword) => "Change the vault password",
        };
        page_head(
            ui,
            &i18n::lit(title),
            Some(&i18n::lit(
                "Who may open this company and what each level may do. Only the administrator changes these.",
            )),
            |_| {},
        );
        let drawn = match self.view.clone() {
            View::Users => {
                if let Some(snapshot) = self.snapshot.clone() {
                    self.draw_users(ui, &snapshot)
                } else {
                    if let Some(error) = &self.error {
                        note(ui, NoteKind::Bad, error);
                    } else {
                        // The users are on their way: a table skeleton (s28).
                        crate::ui::skeleton::table(
                            ui,
                            &crate::ui::skeleton::loading(&i18n::lit("Users and security")),
                            &[
                                crate::ui::skeleton::Col::text(2.0, 0.6),
                                crate::ui::skeleton::Col::text(1.0, 0.6),
                                crate::ui::skeleton::Col::text(1.0, 0.5),
                            ],
                            5,
                        );
                    }
                    None
                }
            }
            View::Encrypt => self.draw_encrypt(ui),
            View::RecoveryKey => self.draw_key(ui),
            View::Form(form) => self.draw_form(ui, &form),
        };
        match keyed.or(drawn) {
            Some(want) if self.job.is_none() => self.act(want, ctx),
            Some(_) | None => ScreenAction::Stay,
        }
    }
}
