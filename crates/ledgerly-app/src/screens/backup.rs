//! Backups and updates (mock `backup.*`, round s23): the backup settings stored with the company,
//! Back up now, the backups in the folder (newest first), a restore that writes a new file and
//! checks its audit chain, what an upgrade on open did, and the opt-in update check.
//!
//! Behaviour follows TallyPrime's help pages (read 2026-11-27): "Local Backup"
//! (<https://help.tallysolutions.com/local-backup/>: a backup data path, a backup frequency that
//! defaults to Daily, "No. of Restorable Versions" 7 by default, 1 to 366, and backups that never
//! overwrite one another) and "Restore Backup Data"
//! (<https://help.tallysolutions.com/restore-backup-data/>: versions listed by date and time of
//! backup, newest first). Ledgerly also checks the audit chain of every backup and restore, and a
//! restore never replaces a file (the product offers Replace; see `design/PARITY-GAPS.md`).
//!
//! Every company call runs on the API worker; the update check runs on its own thread, only when
//! the user turned it on and pressed Check now. No figure is drawn here.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{Key, Modifiers, Ui};
use ledgerly_api::StoreError;
use ledgerly_api::update_check::{FileCheck, UpdateCheck, UpdateChecker};
use ledgerly_api::{
    ApiError, BackupDays, BackupFile, BackupFrequency, BackupKind, BackupMethod, BackupSettings,
    MAX_KEEP, PredefinedStep, Restored, parse_backup_dates,
};
use ledgerly_model::ReservedLedger;

use crate::i18n::Tr;
use crate::open_company::OpenNote;
use crate::screen::KeyHint;
use crate::shell::submit::save_opened;
use crate::theme::TEXT_META;
use crate::ui::badge::{BadgeKind, badge};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::card;
use crate::ui::icon::Icon;
use crate::ui::mock_table::{self, Width, panel_title};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::tabs::{tab_strip_with_keys, tab_strip_with_keys_width};
use crate::ui::{para, tokens};
use crate::worker::{Poll, Ticket};
use crate::{AppCtx, Screen, ScreenAction};

/// Which tab is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Backup and restore.
    Backup,
    /// The update check.
    Updates,
}

/// What the worker read for the screen.
#[derive(Debug, Clone)]
struct Loaded {
    /// The stored settings.
    settings: BackupSettings,
    /// The stored days of a weekly schedule and dates of a monthly one (round s32).
    days: BackupDays,
    /// The Backups folder beside the company file.
    default_folder: PathBuf,
    /// The company file.
    company_file: PathBuf,
    /// The backups in the backup folder, newest first.
    backups: Vec<BackupFile>,
    /// Whether each backup is encrypted, in the order of `backups` (round s32).
    encrypted: Vec<bool>,
    /// The stored method of a scheduled backup (round s49).
    method: BackupMethod,
    /// For each backup of changes only, the full backup restoring it reads, or why it cannot be
    /// restored; `None` for any other backup. In the order of `backups` (round s49).
    builds_on: Vec<Option<Result<PathBuf, String>>>,
}

/// What opens an encrypted backup: "Open it with" (round s32, mock `backup.restore-encrypted`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenWith {
    /// The vault password the company had when the backup was taken.
    Password,
    /// The recovery key.
    RecoveryKey,
}

/// The backup settings a save replaces: where, how often and how many; the days; the method.
type Schedule = (BackupSettings, BackupDays, BackupMethod);

/// The backup settings as they are stored.
fn stored(api: &ledgerly_api::Api) -> Result<Schedule, ApiError> {
    Ok((
        api.backup_settings()?,
        api.backup_days()?,
        api.backup_method()?,
    ))
}

/// A finished job of the screen.
#[derive(Debug)]
enum Done {
    /// Settings saved, or why not; and what is stored now, unless another user's change is why.
    Saved(Result<(), String>, Option<Schedule>),
    /// A backup taken, or why not.
    Taken(Result<PathBuf, String>),
    /// A restore, or why not.
    Restored(Result<Restored, String>),
}

/// The Backups and updates screen.
#[derive(Debug)]
pub struct BackupScreen {
    tab: Tab,
    open_note: Option<OpenNote>,
    loaded: Option<Loaded>,
    /// The stored settings the fields were filled from.
    opened: Option<Schedule>,
    load: Option<Ticket<Result<Loaded, String>>>,
    folder: String,
    frequency: BackupFrequency,
    /// The method of a scheduled backup (round s49).
    method: BackupMethod,
    /// The days chosen for a weekly schedule, in the week's order (round s32).
    weekdays: Vec<time::Weekday>,
    /// The dates typed for a monthly schedule, as typed (round s32).
    dates: String,
    versions: String,
    selected: usize,
    restoring: bool,
    restore_to: String,
    /// The vault password or recovery key typed for an encrypted backup (round s32); cleared
    /// when the restore ends or is cancelled.
    vault_secret: String,
    /// Whether `vault_secret` is the vault password or the recovery key.
    open_with: OpenWith,
    job: Option<Ticket<Done>>,
    notice: Option<(NoteKind, String)>,
    /// The notice is a restore's outcome, whose first sentence is bold (index.html:3720-3721).
    notice_lead: bool,
    pref_dir: Option<PathBuf>,
    update_on: bool,
    pref_error: Option<String>,
    checker: UpdateChecker,
    update_job: Option<Receiver<UpdateCheck>>,
    update_result: Option<UpdateCheck>,
    /// What the last downloaded file picked with C was, against the release found (round s32),
    /// or why it could not be read.
    file_check: Option<Result<FileCheck, String>>,
    /// Why the Reduce motion choice could not be kept, when it could not (s28).
    motion_error: Option<String>,
    /// A backup to take once the screen has read its settings: the palette's Back up now (s32).
    /// `Some` until it is started.
    back_up_when_loaded: Option<()>,
}

impl Default for BackupScreen {
    fn default() -> Self {
        Self::new(Tab::Backup)
    }
}

impl BackupScreen {
    /// The screen on `tab`, with the update choice read from the user's config folder.
    #[must_use]
    pub fn new(tab: Tab) -> Self {
        Self::with_update_check(tab, crate::recent::default_dir(), UpdateChecker::github())
    }

    /// The screen showing what happened when the company was opened (mock `backup.upgraded`).
    #[must_use]
    pub fn after_open(note: OpenNote) -> Self {
        let mut screen = Self::new(Tab::Backup);
        screen.open_note = Some(note);
        screen
    }

    /// The screen with the update choice kept in `pref_dir` and checks made by `checker`. Tests
    /// point both at temporary places; the app uses [`BackupScreen::new`].
    #[must_use]
    pub fn with_update_check(tab: Tab, pref_dir: Option<PathBuf>, checker: UpdateChecker) -> Self {
        let (update_on, pref_error) = match pref_dir.as_deref().map(crate::update_pref::load) {
            Some(Ok(on)) => (on, None),
            Some(Err(e)) => (false, Some(e)),
            None => (false, None),
        };
        Self {
            tab,
            open_note: None,
            loaded: None,
            opened: None,
            load: None,
            folder: String::new(),
            frequency: BackupFrequency::Off,
            method: BackupMethod::Incremental,
            weekdays: Vec::new(),
            dates: String::new(),
            versions: String::new(),
            selected: 0,
            restoring: false,
            restore_to: String::new(),
            vault_secret: String::new(),
            open_with: OpenWith::Password,
            job: None,
            notice: None,
            notice_lead: false,
            pref_dir,
            update_on,
            pref_error,
            checker,
            update_job: None,
            file_check: None,
            update_result: None,
            motion_error: None,
            back_up_when_loaded: None,
        }
    }

    /// The same screen, taking a backup as soon as it has read the backup settings, as Alt+B
    /// would: the palette's Back up now (mock `backup.backed-up`, "Alt+B or the palette took a
    /// backup").
    #[must_use]
    pub fn backing_up_now(mut self) -> Self {
        self.back_up_when_loaded = Some(());
        self
    }

    /// `true` once the settings and the backup list are read.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded.is_some() && self.load.is_none()
    }

    /// `true` while a save, backup or restore runs.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.load.is_some() || self.update_job.is_some()
    }

    /// The backups listed, newest first.
    #[must_use]
    pub fn backups(&self) -> &[BackupFile] {
        self.loaded.as_ref().map_or(&[], |l| l.backups.as_slice())
    }

    /// What the last action said, if anything.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(_, text)| text.as_str())
    }

    /// The last update check's result.
    #[must_use]
    pub fn update_result(&self) -> Option<&UpdateCheck> {
        self.update_result.as_ref()
    }

    /// Whether the backup picked for restoring is encrypted, so the pane asks for its vault
    /// password or recovery key (mock `backup.restore-encrypted`).
    #[must_use]
    pub fn restore_encrypted(&self) -> bool {
        self.loaded
            .as_ref()
            .and_then(|l| l.encrypted.get(self.selected))
            .copied()
            .unwrap_or(false)
    }

    /// Puts `text` in the vault password or recovery key field, as typing it does.
    pub fn set_vault_secret(&mut self, text: &str) {
        text.clone_into(&mut self.vault_secret);
    }

    /// Picks "Recovery key" (`true`) or "Vault password" under "Open it with", as a click does.
    pub fn set_use_recovery_key(&mut self, on: bool) {
        self.open_with = if on {
            OpenWith::RecoveryKey
        } else {
            OpenWith::Password
        };
    }

    /// Puts `path` in the "Restore to" field, as typing it does.
    pub fn set_restore_to(&mut self, path: impl Into<String>) {
        self.restore_to = path.into();
    }

    /// Puts `text` in the backup folder field, as typing it does.
    pub fn set_folder(&mut self, text: impl Into<String>) {
        self.folder = text.into();
    }

    /// Chooses the method of a scheduled backup, as clicking it does (round s49).
    pub fn set_method(&mut self, method: BackupMethod) {
        self.method = method;
    }

    /// The method of a scheduled backup shown.
    #[must_use]
    pub fn method(&self) -> BackupMethod {
        self.method
    }

    /// Chooses the scheduled backup frequency, as clicking it does.
    pub fn set_frequency(&mut self, frequency: BackupFrequency) {
        self.frequency = frequency;
    }

    /// Chooses or unchooses a day of the week for a weekly schedule, as clicking it does.
    pub fn toggle_weekday(&mut self, day: time::Weekday) {
        if let Some(at) = self.weekdays.iter().position(|d| *d == day) {
            self.weekdays.remove(at);
        } else {
            self.weekdays.push(day);
            self.weekdays.sort_by_key(|d| d.number_days_from_monday());
        }
    }

    /// The days chosen for a weekly schedule, in the week's order.
    #[must_use]
    pub fn weekdays(&self) -> &[time::Weekday] {
        &self.weekdays
    }

    /// Puts `text` in the dates field of a monthly schedule, as typing it does.
    pub fn set_dates(&mut self, text: impl Into<String>) {
        self.dates = text.into();
    }

    /// The dates field of a monthly schedule, as shown.
    #[must_use]
    pub fn dates_text(&self) -> &str {
        &self.dates
    }

    /// Puts `text` in the restorable versions field, as typing it does.
    pub fn set_versions(&mut self, text: impl Into<String>) {
        self.versions = text.into();
    }

    /// Selects the backup at `index` of the list (clamped), as clicking its row does.
    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.backups().len().saturating_sub(1));
    }

    fn start_load(&mut self, ctx: &AppCtx) {
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        self.load = Some(worker.run(|api| {
            let settings = api.backup_settings().map_err(|e| e.to_string())?;
            let days = api.backup_days().map_err(|e| e.to_string())?;
            let method = api.backup_method().map_err(|e| e.to_string())?;
            let backups = api.backups().map_err(|e| e.to_string())?;
            let builds_on = backups
                .iter()
                .map(|b| {
                    (b.kind == BackupKind::Changes).then(|| {
                        ledgerly_api::backup_chain(&b.path)
                            .map_err(|e| e.to_string())
                            .and_then(|chain| {
                                chain
                                    .into_iter()
                                    .next()
                                    .ok_or_else(|| "no full backup".to_owned())
                            })
                    })
                })
                .collect();
            let encrypted = backups
                .iter()
                .map(|b| ledgerly_api::is_encrypted_backup(&b.path))
                .collect::<Result<Vec<bool>, _>>()
                .map_err(|e| e.to_string())?;
            Ok(Loaded {
                settings,
                days,
                default_folder: api.default_backup_folder(),
                company_file: api.company_file().to_path_buf(),
                backups,
                encrypted,
                method,
                builds_on,
            })
        }));
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one arm per job and reply, read top to bottom"
    )]
    fn collect(&mut self, ctx: &AppCtx) {
        if let Some(ticket) = self.load.as_mut() {
            match ticket.poll() {
                Poll::Pending => {}
                Poll::Ready(Ok(loaded)) => {
                    let first = self.loaded.is_none();
                    if first {
                        self.opened =
                            Some((loaded.settings.clone(), loaded.days.clone(), loaded.method));
                        self.folder = loaded
                            .settings
                            .folder
                            .as_ref()
                            .map_or_else(String::new, |f| crate::ui::shown_path::shown_path(f));
                        self.frequency = loaded.settings.frequency;
                        self.method = loaded.method;
                        self.weekdays.clone_from(&loaded.days.weekdays);
                        self.weekdays.sort_by_key(|d| d.number_days_from_monday());
                        self.dates = loaded
                            .days
                            .dates
                            .iter()
                            .map(u8::to_string)
                            .collect::<Vec<_>>()
                            .join(", ");
                        self.versions = loaded.settings.keep.to_string();
                    }
                    self.selected = self.selected.min(loaded.backups.len().saturating_sub(1));
                    self.loaded = Some(loaded);
                    self.load = None;
                }
                Poll::Ready(Err(reason)) => {
                    self.notice = Some((NoteKind::Bad, reason));
                    self.load = None;
                }
                Poll::Taken | Poll::Lost => self.load = None,
            }
        }
        if let Some(ticket) = self.job.as_mut() {
            let done = match ticket.poll() {
                Poll::Pending => return,
                Poll::Ready(done) => Some(done),
                Poll::Taken | Poll::Lost => None,
            };
            self.job = None;
            if let Some(Done::Saved(_, Some(stored))) = &done {
                self.opened = Some(stored.clone());
            }
            let tr = crate::i18n::current();
            self.notice_lead = matches!(done, Some(Done::Restored(_)));
            self.notice = match done {
                Some(Done::Saved(Ok(()), _)) => Some((NoteKind::Ok, tr.t("backup.notice.saved"))),
                Some(Done::Taken(Ok(path))) => Some((
                    NoteKind::Ok,
                    tr.tf(
                        "backup.notice.taken",
                        &[("path", &crate::ui::shown_path::shown_path(&path))],
                    ),
                )),
                Some(Done::Restored(Ok(restored))) => {
                    self.restoring = false;
                    self.vault_secret.clear();
                    Some((
                        NoteKind::Ok,
                        tr.tf(
                            "backup.notice.restored",
                            &[
                                ("path", &crate::ui::shown_path::shown_path(&restored.path)),
                                ("count", &restored.verify.events_checked.to_string()),
                            ],
                        ),
                    ))
                }
                Some(Done::Saved(Err(e), _) | Done::Taken(Err(e)) | Done::Restored(Err(e))) => {
                    Some((NoteKind::Bad, e))
                }
                None => Some((
                    NoteKind::Bad,
                    tr.tf("backup.notice.failed", &[("error", "the worker stopped")]),
                )),
            };
            self.start_load(ctx);
        }
        if let Some(rx) = self.update_job.as_ref() {
            match rx.try_recv() {
                Ok(found) => {
                    self.update_result = Some(found);
                    self.update_job = None;
                    self.file_check = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.update_result = Some(UpdateCheck::CouldNotCheck {
                        reason: "the check stopped".to_owned(),
                    });
                    self.update_job = None;
                }
            }
        }
    }

    /// Saves the settings typed. A versions field that is not 1 to 366 is refused here, with the
    /// reason, before anything is sent.
    pub fn save(&mut self, ctx: &AppCtx) {
        if self.busy() {
            return;
        }
        let tr = crate::i18n::current();
        let keep = match self.versions.trim().parse::<u16>() {
            Ok(n) if (1..=MAX_KEEP).contains(&n) => n,
            Ok(_) | Err(_) => {
                self.notice = Some((NoteKind::Bad, tr.t("backup.notice.versions_bad")));
                return;
            }
        };
        let Some(dates) = parse_backup_dates(&self.dates) else {
            self.notice = Some((NoteKind::Bad, tr.t("backup.notice.dates_bad")));
            return;
        };
        let days = BackupDays {
            weekdays: self.weekdays.clone(),
            dates,
        };
        let folder = self.folder.trim();
        let settings = BackupSettings {
            folder: (!folder.is_empty()).then(|| crate::ui::shown_path::typed_path(folder)),
            frequency: self.frequency,
            keep,
        };
        let method = self.method;
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let Some(opened) = self.opened.clone() else {
            return;
        };
        self.job = Some(worker.save(move |api| {
            // The three are stored one after another: after a refusal part way, the form is on what
            // is stored by then.
            let saved = save_opened(api, "backup.title", &opened, stored, |api| {
                let saved = api
                    .set_backup_settings(&settings)
                    .and_then(|()| api.set_backup_days(&days))
                    .and_then(|()| api.set_backup_method(method))
                    .map_err(|e| e.to_string());
                Ok((saved, stored(api).ok()))
            });
            match saved {
                Ok((saved, now)) => Done::Saved(saved, now),
                Err(why) => Done::Saved(Err(why), None),
            }
        }));
    }

    /// Takes a backup now, into the stored folder.
    pub fn back_up_now(&mut self, ctx: &AppCtx) {
        if self.busy() {
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        self.job =
            Some(worker.run(|api| Done::Taken(api.back_up_now().map_err(|e| e.to_string()))));
    }

    /// Opens the restore pane for the selected backup, with a new file name beside the company.
    pub fn start_restore(&mut self) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        if loaded.backups.get(self.selected).is_none() {
            return;
        }
        if self.restore_to.trim().is_empty() {
            self.restore_to =
                crate::ui::shown_path::shown_path(&restore_target(&loaded.company_file));
        }
        self.restoring = true;
    }

    /// Restores the selected backup to the path in "Restore to".
    pub fn restore(&mut self, ctx: &AppCtx) {
        if self.busy() || !self.restoring {
            return;
        }
        let tr = crate::i18n::current();
        let Some(backup) = self
            .loaded
            .as_ref()
            .and_then(|l| l.backups.get(self.selected))
            .map(|b| b.path.clone())
        else {
            return;
        };
        let target = crate::ui::shown_path::typed_path(self.restore_to.trim());
        if self.restore_to.trim().is_empty() {
            self.notice = Some((NoteKind::Bad, tr.t("backup.notice.no_target")));
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        if self.restore_encrypted() {
            if self.vault_secret.is_empty() {
                self.notice = Some((NoteKind::Bad, tr.t("backup.notice.no_secret")));
                self.notice_lead = false;
                return;
            }
            let secret = self.vault_secret.clone();
            let by_key = self.open_with == OpenWith::RecoveryKey;
            self.job = Some(worker.run(move |_api| {
                let secret_of = if by_key {
                    ledgerly_api::VaultSecret::RecoveryKey(&secret)
                } else {
                    ledgerly_api::VaultSecret::Password(&secret)
                };
                Done::Restored(
                    ledgerly_api::restore_encrypted_backup(&backup, &target, secret_of)
                        .map_err(|e| restore_error(&e, &tr)),
                )
            }));
            return;
        }
        self.job = Some(worker.run(move |_api| {
            Done::Restored(
                ledgerly_api::restore_backup(&backup, &target).map_err(|e| restore_error(&e, &tr)),
            )
        }));
    }

    /// Turns the update check on or off and stores the choice.
    pub fn set_update_on(&mut self, on: bool) {
        let tr = crate::i18n::current();
        self.pref_error = match self.pref_dir.as_deref() {
            Some(dir) => crate::update_pref::save(dir, on)
                .err()
                .map(|e| tr.tf("updates.pref_failed", &[("error", &e)])),
            None => None,
        };
        // Off is always honoured, even when it could not be stored.
        self.update_on = on && self.pref_error.is_none();
        if !self.update_on {
            self.update_result = None;
        }
    }

    /// Turns Reduce motion to `reduce` in `ctx` and keeps the choice in the config folder.
    pub fn set_reduce_motion(&mut self, ctx: &egui::Context, reduce: bool) {
        let tr = crate::i18n::current();
        self.motion_error = crate::motion_pref::set(ctx, self.pref_dir.as_deref(), reduce)
            .err()
            .map(|why| tr.tf("motion.not_kept", &[("why", &why)]));
    }

    /// Picks a downloaded file and compares it with the release the check found (C, mock
    /// `backup.updates-file-matches`); nothing before a check has found one.
    pub fn check_file(&mut self) {
        let Some(UpdateCheck::Available(release)) = &self.update_result else {
            return;
        };
        let tr = crate::i18n::current();
        let Some(path) = crate::ui::dialogs::open_file(&tr.t("updates.pick_title"), &[]) else {
            return;
        };
        self.file_check = Some(
            ledgerly_api::update_check::check_download(release, &path)
                .map_err(|e| tr.tf("updates.file.unread", &[("error", &e.to_string())])),
        );
    }

    /// Whether the last check found a newer release, so a downloaded file can be compared.
    fn release_found(&self) -> bool {
        matches!(self.update_result, Some(UpdateCheck::Available(_)))
    }

    /// Runs the update check, when it is on.
    pub fn check_now(&mut self) {
        if !self.update_on || self.update_job.is_some() {
            return;
        }
        let checker = self.checker.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("ledgerly-update-check".to_owned())
            .spawn(move || {
                let _unwanted = tx.send(checker.check(env!("CARGO_PKG_VERSION")));
            });
        match spawned {
            Ok(_thread) => {
                self.update_result = None;
                self.update_job = Some(rx);
            }
            Err(e) => {
                self.update_result = Some(UpdateCheck::CouldNotCheck {
                    reason: e.to_string(),
                });
            }
        }
    }

    fn keys_pressed(&mut self, ui: &mut Ui, ctx: &AppCtx) {
        let typing = ui.ctx().egui_wants_keyboard_input();
        let release_found = self.release_found();
        let (one, two, alt_b, enter, ctrl_a, u, m, up, down, esc, c) = ui.input_mut(|i| {
            (
                !typing && i.consume_key(Modifiers::NONE, Key::Num1),
                !typing && i.consume_key(Modifiers::NONE, Key::Num2),
                i.consume_key(Modifiers::ALT, Key::B),
                !typing && i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::COMMAND, Key::A),
                !typing && i.consume_key(Modifiers::NONE, Key::U),
                !typing && self.tab == Tab::Updates && i.consume_key(Modifiers::NONE, Key::M),
                !typing && i.consume_key(Modifiers::NONE, Key::ArrowUp),
                !typing && i.consume_key(Modifiers::NONE, Key::ArrowDown),
                self.restoring && i.consume_key(Modifiers::NONE, Key::Escape),
                !typing
                    && self.tab == Tab::Updates
                    && release_found
                    && i.consume_key(Modifiers::NONE, Key::C),
            )
        });
        if one {
            self.tab = Tab::Backup;
        }
        if two {
            self.tab = Tab::Updates;
        }
        match self.tab {
            Tab::Backup => {
                if alt_b {
                    self.back_up_now(ctx);
                }
                if up {
                    self.selected = self.selected.saturating_sub(1);
                }
                if down {
                    self.select(self.selected.saturating_add(1));
                }
                if enter && !self.restoring {
                    self.start_restore();
                }
                if ctrl_a {
                    if self.restoring {
                        self.restore(ctx);
                    } else {
                        self.save(ctx);
                    }
                }
                if esc {
                    self.restoring = false;
                    self.vault_secret.clear();
                }
            }
            Tab::Updates => {
                if u {
                    self.check_now();
                }
                if c {
                    self.check_file();
                }
                if m {
                    let reduce = !crate::ui::skeleton::reduced(ui.ctx());
                    self.set_reduce_motion(ui.ctx(), reduce);
                }
            }
        }
    }

    fn draw_open_note(ui: &mut Ui, note_of: &OpenNote, tr: &Tr) {
        if let Some(up) = &note_of.upgrade {
            let mut lines = vec![
                tr.tf("backup.upgraded.title", &[("from", &up.from_version)]),
                tr.tf(
                    "backup.upgraded.backup",
                    &[("path", &crate::ui::shown_path::shown_path(&up.backup))],
                ),
            ];
            for step in &up.ledgers {
                match step {
                    PredefinedStep::AlreadyThere { .. } => {}
                    PredefinedStep::Created { name, .. } => {
                        lines.push(tr.tf("backup.upgraded.created", &[("name", name)]));
                    }
                    PredefinedStep::Adopted { name, .. } => {
                        lines.push(tr.tf("backup.upgraded.adopted", &[("name", name)]));
                    }
                    PredefinedStep::NotDone { role, reason } => lines.push(tr.tf(
                        "backup.upgraded.not_done",
                        &[("name", role_name(*role)), ("reason", reason)],
                    )),
                }
            }
            lines.push(tr.t("backup.upgraded.audit"));
            note(ui, NoteKind::Warn, &lines.join("\n"));
            ui.add_space(12.0);
        }
        if let Some(reason) = &note_of.not_upgraded {
            note(
                ui,
                NoteKind::Bad,
                &tr.tf("backup.not_upgraded", &[("reason", reason)]),
            );
            ui.add_space(12.0);
        }
        if let Some(reason) = &note_of.scheduled_failed {
            note(
                ui,
                NoteKind::Bad,
                &tr.tf("backup.scheduled_failed", &[("reason", reason)]),
            );
            ui.add_space(12.0);
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one tab's layout, read top to bottom"
    )]
    fn draw_backup(&mut self, ui: &mut Ui, ctx: &AppCtx) {
        let tr = &ctx.tr;
        let t = tokens(ui);
        let Some(loaded) = self.loaded.clone() else {
            if self.load.is_some() {
                // The settings and the list are on their way: their shapes as skeletons (s28;
                // mock `backup.loading`).
                // The same two cards and headings as the loaded tab.
                use crate::ui::skeleton::{Col, form, loading, table};
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    ui.columns(2, |cols| {
                        let [left, right] = cols else { return };
                        card(left, |ui| {
                            ui.set_min_width(ui.available_width());
                            let title = tr.t("backup.settings");
                            panel_title(ui, Some(Icon::Save), &title);
                            ui.add_space(8.0);
                            form(ui, &loading(&title), 3, 1);
                        });
                        card(right, |ui| {
                            ui.set_min_width(ui.available_width());
                            let title = tr.t("backup.list");
                            panel_title(ui, Some(Icon::Clock), &title);
                            ui.add_space(8.0);
                            let cols = [
                                Col::text(1.4, 0.55),
                                Col::text(1.0, 0.4),
                                Col::text(2.4, 0.6),
                            ];
                            table(ui, &loading(&title), &cols, 4);
                        });
                    });
                });
            } else {
                para(ui, &tr.t("backup.loading"), TEXT_META, t.text_2);
            }
            return;
        };
        // The status line first: when the newest backup in the folder was taken, or "never" in
        // the colour of things that need action (UX review F-31). The time is the file's own.
        let (status, status_color) = last_backup_line(&loaded.backups, tr);
        let status_color = if status_color { t.warn } else { t.text_2 };
        para(ui, &status, crate::theme::TEXT_BODY, status_color);
        ui.add_space(10.0);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.columns(2, |cols| {
                let [left, right] = cols else { return };
                card(left, |ui| {
                    ui.set_min_width(ui.available_width());
                    panel_title(ui, Some(Icon::Save), &tr.t("backup.settings"));
                    ui.add_space(8.0);
                    para(ui, &tr.t("backup.field.folder"), TEXT_META, t.text_2);
                    crate::ui::a11y::text_edit(
                        ui,
                        &tr.t("backup.field.folder"),
                        crate::ui::form::line(&mut self.folder).desired_width(ui.available_width()),
                    );
                    para(
                        ui,
                        &tr.tf(
                            "backup.folder_hint",
                            &[(
                                "folder",
                                &crate::ui::shown_path::shown_path(&loaded.default_folder),
                            )],
                        ),
                        TEXT_META,
                        t.text_2,
                    );
                    ui.add_space(8.0);
                    para(ui, &tr.t("backup.field.schedule"), TEXT_META, t.text_2);
                    ui.horizontal(|ui| {
                        for frequency in BackupFrequency::ALL {
                            let kind = if frequency == self.frequency {
                                ButtonKind::Primary
                            } else {
                                ButtonKind::Secondary
                            };
                            if button(ui, &tr.t(frequency_key(frequency)), None, kind).clicked() {
                                self.frequency = frequency;
                            }
                        }
                    });
                    self.draw_days(ui, tr);
                    // Round s49: the method of backup (mock `backup.default`).
                    ui.add_space(8.0);
                    para(ui, &tr.t("backup.field.method"), TEXT_META, t.text_2);
                    ui.horizontal(|ui| {
                        for method in [BackupMethod::Incremental, BackupMethod::Full] {
                            let kind = if method == self.method {
                                ButtonKind::Primary
                            } else {
                                ButtonKind::Secondary
                            };
                            if button(ui, &tr.t(method_key(method)), None, kind).clicked() {
                                self.method = method;
                            }
                        }
                    });
                    para(ui, &tr.t("backup.method_hint"), TEXT_META, t.text_2);
                    ui.add_space(8.0);
                    para(ui, &tr.t("backup.field.versions"), TEXT_META, t.text_2);
                    crate::ui::a11y::text_edit(
                        ui,
                        &tr.t("backup.field.versions"),
                        crate::ui::form::line(&mut self.versions).desired_width(80.0),
                    );
                    para(ui, &tr.t("backup.versions_hint"), TEXT_META, t.text_2);
                    ui.add_space(8.0);
                    para(ui, &tr.t("backup.schedule_note"), TEXT_META, t.text_2);
                    // The command for a system scheduler is for the few who want it: behind
                    // Advanced, closed by default (UX review F-31).
                    egui::CollapsingHeader::new(
                        egui::RichText::new(tr.t("backup.advanced"))
                            .size(TEXT_META)
                            .color(t.text_2),
                    )
                    .id_salt("backup-advanced")
                    .default_open(false)
                    .show(ui, |ui| {
                        para(ui, &tr.t("backup.advanced_note"), TEXT_META, t.text_2);
                    });
                    ui.add_space(10.0);
                    // Back up now is the page's main action; saving the settings is secondary.
                    ui.horizontal(|ui| {
                        if button(ui, &tr.t("backup.now"), Some("Alt+B"), ButtonKind::Primary)
                            .clicked()
                        {
                            self.back_up_now(ctx);
                        }
                        if button(
                            ui,
                            &tr.t("backup.save"),
                            Some("Ctrl+A"),
                            ButtonKind::Secondary,
                        )
                        .clicked()
                        {
                            self.save(ctx);
                        }
                    });
                });
                card(right, |ui| {
                    ui.set_min_width(ui.available_width());
                    panel_title(ui, Some(Icon::Clock), &tr.t("backup.list"));
                    para(ui, &tr.t("backup.list_lead"), TEXT_META, t.text_2);
                    ui.add_space(8.0);
                    if loaded.backups.is_empty() {
                        para(ui, &tr.t("backup.none"), TEXT_META, t.text_2);
                        return;
                    }
                    let rows: Vec<(String, (BadgeKind, String), String)> = loaded
                        .backups
                        .iter()
                        .map(|b| {
                            (
                                taken_text(b),
                                (kind_badge(b.kind), tr.t(kind_key(b.kind))),
                                b.path
                                    .file_name()
                                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                            )
                        })
                        .collect();
                    let head = [
                        tr.t("backup.col.taken"),
                        tr.t("backup.col.kind"),
                        tr.t("backup.col.file"),
                    ];
                    let head: Vec<&str> = head.iter().map(String::as_str).collect();
                    let cells = rows
                        .iter()
                        .map(|(taken, kind, file)| {
                            vec![
                                mock_table::text(taken),
                                Box::new(move |ui: &mut egui::Ui| {
                                    // The mock's `badge(kind, Manual ? 'b-n' : 'b-ok')`.
                                    let _shown = badge(ui, kind.0, &kind.1);
                                }) as mock_table::Cell<'_>,
                                mock_table::muted(file),
                            ]
                        })
                        .collect();
                    let (_, rects) = mock_table::table_rows(
                        ui,
                        &[Width::Fixed(150.0), Width::Fixed(124.0), Width::Rest],
                        Some(&head),
                        cells,
                        Some(self.selected),
                    );
                    for (index, rect) in rects.iter().enumerate() {
                        if ui
                            .interact(
                                *rect,
                                ui.scope_id().with(("backup-row", index)),
                                egui::Sense::click(),
                            )
                            .clicked()
                        {
                            self.selected = index;
                        }
                    }
                    ui.add_space(10.0);
                    if button(
                        ui,
                        &tr.t("backup.restore_selected"),
                        Some("Enter"),
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        self.start_restore();
                    }
                });
            });
        });
        if self.restoring {
            let encrypted = loaded
                .encrypted
                .get(self.selected)
                .copied()
                .unwrap_or(false);
            let taken = loaded
                .backups
                .get(self.selected)
                .map_or_else(String::new, taken_text);
            ui.add_space(14.0);
            card(ui, |ui| {
                panel_title(
                    ui,
                    Some(Icon::Upload),
                    &tr.tf("backup.restore_title", &[("taken", &taken)]),
                );
                para(ui, &tr.t("backup.restore_lead"), TEXT_META, t.text_2);
                // Round s49: a backup of changes names the full backup restoring it reads.
                match loaded.builds_on.get(self.selected) {
                    Some(Some(Ok(full))) => {
                        let taken = loaded
                            .backups
                            .iter()
                            .find(|b| &b.path == full)
                            .map_or_else(|| crate::ui::shown_path::shown_path(full), taken_text);
                        ui.add_space(4.0);
                        para(
                            ui,
                            &tr.tf("backup.restore_changes", &[("taken", &taken)]),
                            TEXT_META,
                            t.text_2,
                        );
                    }
                    Some(Some(Err(reason))) => {
                        ui.add_space(4.0);
                        para(
                            ui,
                            &tr.tf("backup.restore_changes_broken", &[("reason", reason)]),
                            TEXT_META,
                            t.bad,
                        );
                    }
                    Some(None) | None => {}
                }
                ui.add_space(8.0);
                para(ui, &tr.t("backup.field.restore_to"), TEXT_META, t.text_2);
                crate::ui::a11y::text_edit(
                    ui,
                    &tr.t("backup.field.restore_to"),
                    crate::ui::form::line(&mut self.restore_to)
                        .desired_width(ui.available_width().min(640.0)),
                );
                if encrypted {
                    self.draw_vault_secret(ui, tr);
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if button(
                        ui,
                        &tr.t("backup.restore"),
                        Some("Ctrl+A"),
                        ButtonKind::Primary,
                    )
                    .clicked()
                    {
                        self.restore(ctx);
                    }
                    if button(
                        ui,
                        &tr.t("backup.cancel"),
                        Some("Esc"),
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        self.restoring = false;
                        self.vault_secret.clear();
                    }
                });
            });
        }
    }

    /// The vault password or recovery key of an encrypted backup (mock
    /// `backup.restore-encrypted`): what it is, "Open it with" and the field.
    fn draw_vault_secret(&mut self, ui: &mut Ui, tr: &Tr) {
        let t = tokens(ui);
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            crate::ui::icon::icon(ui, Icon::Lock, t.text_2);
            para(ui, &tr.t("backup.encrypted_lead"), TEXT_META, t.text_2);
        });
        ui.add_space(6.0);
        para(ui, &tr.t("backup.field.open_with"), TEXT_META, t.text_2);
        ui.horizontal(|ui| {
            for (with, key) in [
                (OpenWith::Password, "backup.vault_password"),
                (OpenWith::RecoveryKey, "backup.recovery_key"),
            ] {
                let kind = if self.open_with == with {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                if button(ui, &tr.t(key), None, kind).clicked() {
                    self.open_with = with;
                }
            }
        });
        ui.add_space(6.0);
        let label = tr.t(match self.open_with {
            OpenWith::Password => "backup.vault_password",
            OpenWith::RecoveryKey => "backup.recovery_key",
        });
        para(ui, &label, TEXT_META, t.text_2);
        crate::ui::a11y::text_edit(
            ui,
            &label,
            crate::ui::form::line(&mut self.vault_secret)
                .password(true)
                .desired_width(ui.available_width().min(420.0)),
        );
    }

    /// The Reduce motion card on the Updates tab (s28).
    /// The days of a weekly schedule or the dates of a monthly one (mock `backup.weekly-days`,
    /// `backup.monthly-dates`); nothing for Off and Daily.
    fn draw_days(&mut self, ui: &mut Ui, tr: &Tr) {
        let t = tokens(ui);
        match self.frequency {
            BackupFrequency::Off | BackupFrequency::Daily => {}
            BackupFrequency::Weekly => {
                ui.add_space(8.0);
                para(ui, &tr.t("backup.field.days"), TEXT_META, t.text_2);
                ui.horizontal(|ui| {
                    let mut day = time::Weekday::Monday;
                    for _ in 0..7 {
                        let kind = if self.weekdays.contains(&day) {
                            ButtonKind::Primary
                        } else {
                            ButtonKind::Secondary
                        };
                        if button(ui, &tr.t(weekday_key(day)), None, kind).clicked() {
                            self.toggle_weekday(day);
                        }
                        day = day.next();
                    }
                });
                para(ui, &tr.t("backup.days_hint"), TEXT_META, t.text_2);
            }
            BackupFrequency::Monthly => {
                ui.add_space(8.0);
                para(ui, &tr.t("backup.field.dates"), TEXT_META, t.text_2);
                crate::ui::a11y::text_edit(
                    ui,
                    &tr.t("backup.field.dates"),
                    crate::ui::form::line(&mut self.dates).desired_width(160.0),
                );
                para(ui, &tr.t("backup.dates_hint"), TEXT_META, t.text_2);
            }
        }
    }

    fn draw_motion(&mut self, ui: &mut Ui, tr: &Tr) {
        let t = tokens(ui);
        let reduce = crate::ui::skeleton::reduced(ui.ctx());
        card(ui, |ui| {
            ui.horizontal(|ui| {
                let label = tr.t("motion.switch");
                let response = crate::ui::switch::switch(ui, reduce, egui::Sense::click(), &label);
                if response.clicked() {
                    self.set_reduce_motion(ui.ctx(), !reduce);
                }
                ui.label(
                    egui::RichText::new(label)
                        .font(crate::ui::bold_font(ui, crate::theme::TEXT_BODY))
                        .color(t.text),
                );
                crate::ui::keycap::keycap(ui, "M");
            });
            let state = tr.t(if reduce { "motion.on" } else { "motion.off" });
            let line = format!("{state} {}", tr.t("motion.kept"));
            para(ui, &line, TEXT_META, t.text_2);
            if let Some(e) = &self.motion_error {
                ui.add_space(8.0);
                note(ui, NoteKind::Bad, e);
            }
        });
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one tab's layout, read top to bottom"
    )]
    fn draw_updates(&mut self, ui: &mut Ui, tr: &Tr) {
        let t = tokens(ui);
        let mut pick = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                let response = crate::ui::switch::switch(
                    ui,
                    self.update_on,
                    egui::Sense::click(),
                    &tr.t("updates.switch"),
                );
                if response.clicked() {
                    self.set_update_on(!self.update_on);
                }
                ui.label(
                    egui::RichText::new(tr.t("updates.switch"))
                        .font(crate::ui::bold_font(ui, crate::theme::TEXT_BODY))
                        .color(t.text),
                );
            });
            para(ui, &tr.t("updates.privacy"), TEXT_META, t.text_2);
            if let Some(e) = &self.pref_error {
                ui.add_space(8.0);
                note(ui, NoteKind::Bad, e);
            }
            ui.add_space(12.0);
            let label = if self.update_job.is_some() {
                tr.t("updates.checking")
            } else {
                tr.t("updates.check")
            };
            let enabled = self.update_on && self.update_job.is_none();
            let clicked = ui
                .add_enabled_ui(enabled, |ui| {
                    button(ui, &label, Some("U"), ButtonKind::Primary)
                })
                .inner
                .clicked();
            if clicked {
                self.check_now();
            }
            ui.add_space(12.0);
            if !self.update_on {
                para(ui, &tr.t("updates.off"), crate::theme::TEXT_BODY, t.text_2);
                return;
            }
            let this = env!("CARGO_PKG_VERSION");
            match &self.update_result {
                None => {}
                Some(UpdateCheck::UpToDate { latest }) => {
                    note(
                        ui,
                        NoteKind::Ok,
                        &tr.tf("updates.none", &[("this", this), ("latest", latest)]),
                    );
                }
                Some(UpdateCheck::CouldNotCheck { reason }) => {
                    note(
                        ui,
                        NoteKind::Warn,
                        &tr.tf("updates.failed", &[("reason", reason)]),
                    );
                }
                Some(UpdateCheck::ChecksumsDisagree { reason }) => {
                    note(
                        ui,
                        NoteKind::Bad,
                        &tr.tf("updates.disagree", &[("reason", reason)]),
                    );
                }
                Some(UpdateCheck::Available(release)) => {
                    note(
                        ui,
                        NoteKind::Ok,
                        &tr.tf(
                            "updates.available",
                            &[("version", &release.version), ("this", this)],
                        ),
                    );
                    ui.add_space(10.0);
                    let head = [tr.t("updates.col.file"), tr.t("updates.col.sha")];
                    let head: Vec<&str> = head.iter().map(String::as_str).collect();
                    let cells = release
                        .assets
                        .iter()
                        .map(|a| vec![mock_table::text(&a.name), mock_table::muted(&a.sha256)])
                        .collect();
                    mock_table::table(ui, &[Width::Fixed(320.0), Width::Rest], Some(&head), cells);
                    ui.add_space(8.0);
                    para(
                        ui,
                        &tr.tf("updates.page", &[("url", &release.page_url)]),
                        crate::theme::TEXT_BODY,
                        t.text,
                    );
                    para(ui, &tr.t("updates.how"), TEXT_META, t.text_2);
                    ui.add_space(8.0);
                    if crate::ui::button::button_icon(
                        ui,
                        Some(Icon::File),
                        &tr.t("updates.check_file"),
                        Some("C"),
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        pick = true;
                    }
                    if let Some(checked) = &self.file_check {
                        ui.add_space(10.0);
                        let (kind, text) = file_check_note(checked, tr);
                        note(ui, kind, &text);
                    }
                }
            }
        });
        if pick {
            self.check_file();
        }
    }
}

/// The note for a downloaded file compared with the release.
fn file_check_note(checked: &Result<FileCheck, String>, tr: &Tr) -> (NoteKind, String) {
    match checked {
        Ok(FileCheck::Matches { name, sha256 }) => (
            NoteKind::Ok,
            tr.tf("updates.file.matches", &[("name", name), ("sha", sha256)]),
        ),
        Ok(FileCheck::Differs {
            name,
            actual,
            expected,
        }) => (
            NoteKind::Bad,
            tr.tf(
                "updates.file.differs",
                &[("name", name), ("actual", actual), ("expected", expected)],
            ),
        ),
        Ok(FileCheck::NotInRelease { name, tag }) => (
            NoteKind::Bad,
            tr.tf(
                "updates.file.not_in_release",
                &[("name", name), ("tag", tag)],
            ),
        ),
        Err(why) => (NoteKind::Bad, why.clone()),
    }
}

/// A file name for the restored company beside `company`: `<stem>-restored.ledgerly`, or
/// `<stem>-restored-2.ledgerly` and so on when that exists.
#[must_use]
pub fn restore_target(company: &Path) -> PathBuf {
    let stem = company.file_stem().map_or_else(
        || "company".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    );
    let dir = company.parent().unwrap_or_else(|| Path::new("."));
    let first = dir.join(format!("{stem}-restored.ledgerly"));
    if !first.exists() {
        return first;
    }
    (2_u32..10_000)
        .map(|n| dir.join(format!("{stem}-restored-{n}.ledgerly")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// The words for a failed restore: a broken chain names its record; anything else says what
/// the store said.
fn restore_error(e: &ApiError, tr: &Tr) -> String {
    if let ApiError::Store(StoreError::ChainBroken(seq)) = e {
        return tr.tf("backup.notice.refused", &[("seq", &seq.0.to_string())]);
    }
    if let ApiError::Store(StoreError::VaultRefused(_)) = e {
        return tr.t("backup.notice.vault_refused");
    }
    if let ApiError::Store(StoreError::Io { path, source }) = e
        && source.kind() == std::io::ErrorKind::AlreadyExists
    {
        let path = crate::ui::shown_path::shown_path(Path::new(path));
        return tr.tf("backup.notice.exists", &[("path", &path)]);
    }
    tr.tf("backup.notice.failed", &[("error", &e.to_string())])
}

/// The status line over the backup tab and whether it needs action: "Last backup: 21 Nov 2026,
/// 16:00" from the newest file in the folder (the list is newest first), or "Last backup: never".
#[must_use]
pub fn last_backup_line(backups: &[BackupFile], tr: &Tr) -> (String, bool) {
    match backups.first() {
        Some(newest) => (
            tr.tf("backup.status.last", &[("when", &taken_text(newest))]),
            false,
        ),
        None => (tr.t("backup.status.never"), true),
    }
}

/// "21 Nov 2026, 16:00", the backup's time in India.
fn taken_text(b: &BackupFile) -> String {
    let at = match time::UtcOffset::from_hms(5, 30, 0) {
        Ok(india) => b.taken_at.to_offset(india),
        Err(_) => b.taken_at,
    };
    format!(
        "{}, {:02}:{:02}",
        crate::ui::format::date(at.date()),
        at.hour(),
        at.minute()
    )
}

/// The i18n key of a day of the week's short name.
fn weekday_key(day: time::Weekday) -> &'static str {
    match day {
        time::Weekday::Monday => "backup.day.mon",
        time::Weekday::Tuesday => "backup.day.tue",
        time::Weekday::Wednesday => "backup.day.wed",
        time::Weekday::Thursday => "backup.day.thu",
        time::Weekday::Friday => "backup.day.fri",
        time::Weekday::Saturday => "backup.day.sat",
        time::Weekday::Sunday => "backup.day.sun",
    }
}

fn frequency_key(frequency: BackupFrequency) -> &'static str {
    match frequency {
        BackupFrequency::Off => "backup.freq.off",
        BackupFrequency::Daily => "backup.freq.daily",
        BackupFrequency::Weekly => "backup.freq.weekly",
        BackupFrequency::Monthly => "backup.freq.monthly",
    }
}

/// The badge a backup's kind wears in the list: grey for one taken by hand, green for a scheduled
/// one (mock `badge(r[1], r[1]==='Manual' ? 'b-n' : 'b-ok')`).
fn kind_badge(kind: BackupKind) -> BadgeKind {
    match kind {
        BackupKind::Manual => BadgeKind::Neutral,
        BackupKind::Scheduled | BackupKind::Changes => BadgeKind::Ok,
    }
}

fn kind_key(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Manual => "backup.kind.manual",
        BackupKind::Scheduled => "backup.kind.scheduled",
        BackupKind::Changes => "backup.kind.changes",
    }
}

fn method_key(method: BackupMethod) -> &'static str {
    match method {
        BackupMethod::Incremental => "backup.method.incremental",
        BackupMethod::Full => "backup.method.full",
    }
}

fn role_name(role: ReservedLedger) -> &'static str {
    match role {
        ReservedLedger::Cash => "Cash",
        ReservedLedger::ProfitAndLoss => "Profit & Loss A/c",
        ReservedLedger::InvoiceRounding => "Invoice Rounding",
    }
}

impl Screen for BackupScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("backup.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(match self.tab {
            Tab::Backup => tr.t("backup.subtitle"),
            Tab::Updates => tr.t("backup.updates_subtitle"),
        })
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        match self.tab {
            Tab::Backup => vec![
                KeyHint::new("Alt+B", tr.t("backup.now")),
                KeyHint::new("Enter", tr.t("backup.restore_selected")),
                KeyHint::new(
                    "Ctrl+A",
                    if self.restoring {
                        tr.t("backup.restore")
                    } else {
                        tr.t("backup.save")
                    },
                ),
                KeyHint::new("2", tr.t("backup.tab.updates")),
            ],
            Tab::Updates => {
                let mut keys = vec![KeyHint::new("U", tr.t("updates.check"))];
                if self.release_found() {
                    keys.push(KeyHint::new("C", tr.t("updates.check_file")));
                }
                keys.push(KeyHint::new("M", tr.t("motion.switch")));
                keys.push(KeyHint::new("1", tr.t("backup.tab.backup")));
                keys
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        if self.loaded.is_none() && self.load.is_none() {
            self.start_load(ctx);
        }
        self.collect(ctx);
        if self.back_up_when_loaded.is_some() && self.loaded() && !self.busy() {
            self.back_up_when_loaded = None;
            self.back_up_now(ctx);
        }
        if self.busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.keys_pressed(ui, ctx);
        let title = self.title(&ctx.tr);
        let subtitle = self.subtitle(&ctx.tr);
        let names = [
            ctx.tr.t("backup.tab.backup"),
            ctx.tr.t("backup.tab.updates"),
        ];
        let items = [(names[0].as_str(), "1"), (names[1].as_str(), "2")];
        let selected = match self.tab {
            Tab::Backup => 0,
            Tab::Updates => 1,
        };
        let mut clicked = None;
        page_head(ui, &title, subtitle.as_deref(), |ui| {
            let size = egui::vec2(tab_strip_with_keys_width(ui, &items), ui.available_height());
            clicked = ui
                .allocate_ui_with_layout(
                    size,
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| tab_strip_with_keys(ui, &items, Some(selected)).clicked,
                )
                .inner;
        });
        match clicked {
            Some(0) => self.tab = Tab::Backup,
            Some(_) => self.tab = Tab::Updates,
            None => {}
        }
        let tr = ctx.tr.clone();
        match self.tab {
            Tab::Backup => {
                if let Some(open_note) = self.open_note.clone() {
                    Self::draw_open_note(ui, &open_note, &tr);
                }
                if ctx.api.is_none() {
                    note(ui, NoteKind::Info, &tr.t("backup.no_company"));
                    return ScreenAction::Stay;
                }
                if let Some((kind, text)) = &self.notice {
                    if self.notice_lead {
                        crate::ui::note::note_lead(ui, *kind, text);
                    } else {
                        note(ui, *kind, text);
                    }
                    ui.add_space(12.0);
                }
                self.draw_backup(ui, ctx);
            }
            Tab::Updates => {
                self.draw_updates(ui, &tr);
                ui.add_space(12.0);
                self.draw_motion(ui, &tr);
            }
        }
        ScreenAction::Stay
    }
}
