//! Backup and restore of a company (round s23): the stored backup folder and schedule, backing
//! up now, the scheduled backup with rotation, the list of backups, and restore with the
//! audit-chain check.
//!
//! The model is TallyPrime's (Data > Backup & Restore), as its help describes it:
//! - "Local Backup" (<https://help.tallysolutions.com/local-backup/>, read 2026-11-27): a backup
//!   goes to the "Backup Data Path"; a schedule has a "Backup Frequency" of Once, Daily (the
//!   default), Weekly or Monthly, and "No. of Restorable Versions" (default 7, from 1 to 366)
//!   says how many of its backups are kept for restoring; a second backup of a company is saved
//!   as `_1`, `_2` and so on rather than overwritten.
//! - "Restore Backup Data" (<https://help.tallysolutions.com/restore-backup-data/>, read
//!   2026-11-27): restore picks a backup, newest first by the date and time it was taken, and
//!   restores it to the "Restore Data Path".
//!
//! Differences, kept on purpose and listed in `design/PARITY-GAPS.md`:
//! - The schedule runs when the app opens or closes a company and the backup is due (one day,
//!   seven days or one calendar month after the last scheduled backup). TallyPrime's schedules
//!   run at a set time "even when TallyPrime is closed"; Ledgerly runs no background service.
//! - There is no "Once" frequency (it needs a set time).
//! - Round s49: the method of a scheduled backup is Incremental (the default) or Full ("Incremental
//!   (default, recommended): Takes a full backup once, and only backs up changes made since the
//!   last backup.", the local-backup page, read 2026-12-07). How the changes are kept is Ledgerly's
//!   own: a `-changes-` file building on the scheduled backup before it, restored back to the
//!   full one it builds on and checked; a new full is taken when the chain reaches the number of
//!   versions kept, and a full goes only with its changes. An encrypted company's backups are
//!   always full. Manual backups are always full.
//! - Round s32: a Weekly schedule may name days of the week and a Monthly one dates of the month
//!   ("For Weekly or Monthly schedules, you can select multiple days of the week or multiple dates
//!   of the month as needed", the local-backup page, read 2026-12-06). The backup is then due once
//!   a chosen day or date has come since the day of the last scheduled backup; a chosen date the
//!   month does not have is its last day. With none chosen the rule above stands.
//! - Restore never replaces an existing company file (TallyPrime offers Skip or Replace): it
//!   writes a new file, and the audit chain of the restored file is verified first.
//!
//! The folder and the schedule are audited settings in the company file (`SettingChanged` under
//! `backup.*`), so the command line reads the same settings as the app. When no folder was
//! stored, backups go to the `Backups` folder beside the company file.

use std::path::{Path, PathBuf};

use ledgerly_core::Clock;
use ledgerly_store::backup::{
    BackupFile, BackupKind, BackupMethod, list_backups, prune_scheduled, restore_verified,
    write_backup, write_scheduled_backup,
};
use ledgerly_store::verify::VerifyReport;

use crate::error::ApiError;
use crate::facade::Api;
use crate::tally_file_import::BACKUP_FOLDER;

/// The setting key of the backup folder (a path; empty for the default beside the file).
pub const BACKUP_FOLDER_KEY: &str = "backup.folder";
/// The setting key of the backup frequency (`off`, `daily`, `weekly` or `monthly`).
pub const BACKUP_FREQUENCY_KEY: &str = "backup.frequency";
/// The setting key of the number of scheduled backups kept.
pub const BACKUP_KEEP_KEY: &str = "backup.keep";

/// The setting key of the days of the week a weekly backup runs on (`monday,thursday`; empty for
/// seven days after the last).
pub const BACKUP_WEEKDAYS_KEY: &str = "backup.weekdays";
/// The setting key of the dates of the month a monthly backup runs on (`1,15`; empty for one month
/// after the last).
pub const BACKUP_DATES_KEY: &str = "backup.dates";

/// The setting key of the method of a scheduled backup (`incremental` or `full`; none stored is
/// incremental, the product's default).
pub const BACKUP_METHOD_KEY: &str = "backup.method";

/// The stored word of a method of backup.
#[must_use]
pub fn backup_method_word(method: BackupMethod) -> &'static str {
    match method {
        BackupMethod::Incremental => "incremental",
        BackupMethod::Full => "full",
    }
}

/// The method a stored word names, or `None` for a word this build does not know.
#[must_use]
pub fn backup_method_from_word(word: &str) -> Option<BackupMethod> {
    [BackupMethod::Incremental, BackupMethod::Full]
        .into_iter()
        .find(|m| backup_method_word(*m) == word)
}

/// TallyPrime's default "No. of Restorable Versions".
pub const DEFAULT_KEEP: u16 = 7;
/// The most scheduled backups that can be kept (TallyPrime allows 1 to 366).
pub const MAX_KEEP: u16 = 366;

/// How often the scheduled backup runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupFrequency {
    /// No schedule: backups are taken only when asked.
    Off,
    /// One day after the last scheduled backup.
    Daily,
    /// Seven days after the last scheduled backup.
    Weekly,
    /// One calendar month after the last scheduled backup.
    Monthly,
}

impl BackupFrequency {
    /// Every frequency, in the order a screen lists them.
    pub const ALL: [Self; 4] = [Self::Off, Self::Daily, Self::Weekly, Self::Monthly];

    /// The stored word.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
        }
    }

    /// The frequency a stored word names, or `None` for a word this build does not know.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.word() == word)
    }
}

/// The backup settings of a company.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupSettings {
    /// The folder backups go to. `None`: the `Backups` folder beside the company file.
    pub folder: Option<PathBuf>,
    /// How often the scheduled backup runs.
    pub frequency: BackupFrequency,
    /// How many scheduled backups are kept (1 to [`MAX_KEEP`]).
    pub keep: u16,
}

impl Default for BackupSettings {
    /// A company with no stored settings: the default folder, no schedule, and TallyPrime's
    /// default of 7 restorable versions for when a schedule is set.
    fn default() -> Self {
        Self {
            folder: None,
            frequency: BackupFrequency::Off,
            keep: DEFAULT_KEEP,
        }
    }
}

/// The days a weekly schedule and the dates a monthly schedule run on (round s32).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackupDays {
    /// Days of the week for [`BackupFrequency::Weekly`], in the order chosen; empty: seven days
    /// after the last scheduled backup.
    pub weekdays: Vec<time::Weekday>,
    /// Dates of the month (1 to 31) for [`BackupFrequency::Monthly`]; empty: one calendar month
    /// after the last scheduled backup.
    pub dates: Vec<u8>,
}

/// Reads typed dates of the month: numbers from 1 to 31 separated by commas, sorted and without
/// repeats; empty text is no dates. `None` when any part is not such a number.
#[must_use]
pub fn parse_backup_dates(text: &str) -> Option<Vec<u8>> {
    let mut dates = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let date = part.parse::<u8>().ok().filter(|d| (1..=31).contains(d))?;
        dates.push(date);
    }
    dates.sort_unstable();
    dates.dedup();
    Some(dates)
}

/// The stored word of a day of the week.
fn weekday_word(day: time::Weekday) -> &'static str {
    match day {
        time::Weekday::Monday => "monday",
        time::Weekday::Tuesday => "tuesday",
        time::Weekday::Wednesday => "wednesday",
        time::Weekday::Thursday => "thursday",
        time::Weekday::Friday => "friday",
        time::Weekday::Saturday => "saturday",
        time::Weekday::Sunday => "sunday",
    }
}

/// The day of the week a stored word names.
fn weekday_from_word(word: &str) -> Option<time::Weekday> {
    let mut day = time::Weekday::Monday;
    for _ in 0..7 {
        if weekday_word(day) == word {
            return Some(day);
        }
        day = day.next();
    }
    None
}

/// A backup that was taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupTaken {
    /// The new backup file.
    pub path: PathBuf,
    /// Older scheduled backups removed to keep the number set, oldest first.
    pub removed: Vec<PathBuf>,
}

/// What a restore did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    /// The new company file.
    pub path: PathBuf,
    /// The audit-chain check of the restored file (it passed, or the restore was refused).
    pub verify: VerifyReport,
}

/// What a copy of a company kept on another computer is told.
const BACKUP: &str = "take the backup";

impl Api {
    /// The stored backup settings, or the defaults for what was never stored.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read; [`ApiError::BackupSetting`] when a
    /// stored value is not one this build reads (it is never guessed).
    pub fn backup_settings(&self) -> Result<BackupSettings, ApiError> {
        let mut settings = BackupSettings::default();
        if let Some(folder) = self.setting(BACKUP_FOLDER_KEY)? {
            settings.folder = (!folder.is_empty()).then(|| PathBuf::from(folder));
        }
        if let Some(word) = self.setting(BACKUP_FREQUENCY_KEY)? {
            settings.frequency =
                BackupFrequency::from_word(&word).ok_or_else(|| ApiError::BackupSetting {
                    key: BACKUP_FREQUENCY_KEY,
                    value: word.clone(),
                    reason: "this build does not know that frequency".to_owned(),
                })?;
        }
        if let Some(text) = self.setting(BACKUP_KEEP_KEY)? {
            settings.keep = parse_keep(&text).ok_or_else(|| ApiError::BackupSetting {
                key: BACKUP_KEEP_KEY,
                value: text.clone(),
                reason: format!("the number kept must be from 1 to {MAX_KEEP}"),
            })?;
        }
        Ok(settings)
    }

    /// Stores the backup settings, each changed value as one audited setting change.
    ///
    /// # Errors
    /// [`ApiError::BackupSetting`] when `keep` is not from 1 to [`MAX_KEEP`] or the folder is not
    /// a path the file can hold (nothing is stored); [`ApiError::Store`] when the change cannot
    /// be written.
    pub fn set_backup_settings(&mut self, settings: &BackupSettings) -> Result<(), ApiError> {
        if settings.keep == 0 || settings.keep > MAX_KEEP {
            return Err(ApiError::BackupSetting {
                key: BACKUP_KEEP_KEY,
                value: settings.keep.to_string(),
                reason: format!("the number kept must be from 1 to {MAX_KEEP}"),
            });
        }
        let folder = match &settings.folder {
            None => String::new(),
            Some(path) => path
                .to_str()
                .ok_or_else(|| ApiError::BackupSetting {
                    key: BACKUP_FOLDER_KEY,
                    value: path.display().to_string(),
                    reason: "the folder's name is not valid text".to_owned(),
                })?
                .to_owned(),
        };
        self.change_setting(BACKUP_FOLDER_KEY, &folder)?;
        self.change_setting(BACKUP_FREQUENCY_KEY, settings.frequency.word())?;
        self.change_setting(BACKUP_KEEP_KEY, &settings.keep.to_string())?;
        Ok(())
    }

    /// The stored method of a scheduled backup (round s49): [`BackupMethod::Incremental`] when
    /// none was stored, the product's default ("Incremental (default, recommended)",
    /// <https://help.tallysolutions.com/local-backup/>, read 2026-12-07).
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read; [`ApiError::BackupSetting`] when the
    /// stored word is not one this build reads (it is never guessed).
    pub fn backup_method(&self) -> Result<BackupMethod, ApiError> {
        match self.setting(BACKUP_METHOD_KEY)? {
            None => Ok(BackupMethod::Incremental),
            Some(word) => backup_method_from_word(&word).ok_or_else(|| ApiError::BackupSetting {
                key: BACKUP_METHOD_KEY,
                value: word.clone(),
                reason: "this build does not know that method of backup".to_owned(),
            }),
        }
    }

    /// Stores the method of a scheduled backup, as one audited setting change.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be written.
    pub fn set_backup_method(&mut self, method: BackupMethod) -> Result<(), ApiError> {
        self.change_setting(BACKUP_METHOD_KEY, backup_method_word(method))
    }

    /// The stored days of a weekly schedule and dates of a monthly one; none when never stored.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read; [`ApiError::BackupSetting`] when a
    /// stored day or date is not one this build reads.
    pub fn backup_days(&self) -> Result<BackupDays, ApiError> {
        let mut days = BackupDays::default();
        if let Some(text) = self.setting(BACKUP_WEEKDAYS_KEY)? {
            for word in text.split(',').filter(|w| !w.is_empty()) {
                let day = weekday_from_word(word).ok_or_else(|| ApiError::BackupSetting {
                    key: BACKUP_WEEKDAYS_KEY,
                    value: text.clone(),
                    reason: format!("this build does not know the day {word:?}"),
                })?;
                days.weekdays.push(day);
            }
        }
        if let Some(text) = self.setting(BACKUP_DATES_KEY)? {
            days.dates = parse_backup_dates(&text).ok_or_else(|| ApiError::BackupSetting {
                key: BACKUP_DATES_KEY,
                value: text.clone(),
                reason: "dates of the month must be from 1 to 31".to_owned(),
            })?;
        }
        Ok(days)
    }

    /// Stores the days of a weekly schedule and the dates of a monthly one, each as one audited
    /// setting change.
    ///
    /// # Errors
    /// [`ApiError::BackupSetting`] when a date is not from 1 to 31 (nothing is stored);
    /// [`ApiError::Store`] when the change cannot be written.
    pub fn set_backup_days(&mut self, days: &BackupDays) -> Result<(), ApiError> {
        if let Some(bad) = days.dates.iter().find(|d| !(1..=31).contains(*d)) {
            return Err(ApiError::BackupSetting {
                key: BACKUP_DATES_KEY,
                value: bad.to_string(),
                reason: "dates of the month must be from 1 to 31".to_owned(),
            });
        }
        let weekdays = days
            .weekdays
            .iter()
            .map(|d| weekday_word(*d))
            .collect::<Vec<_>>()
            .join(",");
        let dates = days
            .dates
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",");
        self.change_setting(BACKUP_WEEKDAYS_KEY, &weekdays)?;
        self.change_setting(BACKUP_DATES_KEY, &dates)?;
        Ok(())
    }

    /// The folder backups go to: the stored one, or `Backups` beside the company file.
    ///
    /// # Errors
    /// As [`Api::backup_settings`].
    pub fn backup_folder(&self) -> Result<PathBuf, ApiError> {
        Ok(match self.backup_settings()?.folder {
            Some(folder) => folder,
            None => self.default_backup_folder(),
        })
    }

    /// The company file this API has open.
    #[must_use]
    pub fn company_file(&self) -> &Path {
        self.store().path()
    }

    /// The `Backups` folder beside the company file.
    #[must_use]
    pub fn default_backup_folder(&self) -> PathBuf {
        self.store()
            .path()
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(BACKUP_FOLDER)
    }

    /// Takes a verified backup now, into the backup folder. A manual backup is never removed by
    /// rotation.
    ///
    /// # Errors
    /// As [`Api::backup_settings`]; [`ApiError::Store`] when the backup cannot be written or
    /// does not verify (nothing but a removed `.partial` file is left).
    pub fn back_up_now(&self) -> Result<PathBuf, ApiError> {
        self.guard_kept_here(BACKUP)?;
        let folder = self.backup_folder()?;
        Ok(write_backup(
            self.store(),
            &folder,
            self.clock(),
            BackupKind::Manual,
        )?)
    }

    /// Takes a verified backup now into `folder` instead of the backup folder (the command line's
    /// `--to`). Like [`Api::back_up_now`], the name never collides with an existing backup.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the backup cannot be written or does not verify.
    pub fn back_up_into(&self, folder: &Path) -> Result<PathBuf, ApiError> {
        self.guard_kept_here(BACKUP)?;
        Ok(write_backup(
            self.store(),
            folder,
            self.clock(),
            BackupKind::Manual,
        )?)
    }

    /// The backups of this company in the backup folder, newest first.
    ///
    /// # Errors
    /// As [`Api::backup_settings`]; [`ApiError::Store`] when the folder cannot be read.
    pub fn backups(&self) -> Result<Vec<BackupFile>, ApiError> {
        let folder = self.backup_folder()?;
        Ok(list_backups(&folder, self.store().path())?)
    }

    /// Whether the scheduled backup is due now: a schedule is set and no scheduled backup was
    /// taken within its period (see the module documentation).
    ///
    /// # Errors
    /// As [`Api::backups`].
    pub fn scheduled_backup_due(&self) -> Result<bool, ApiError> {
        let settings = self.backup_settings()?;
        let folder = settings
            .folder
            .clone()
            .unwrap_or_else(|| self.default_backup_folder());
        let last = list_backups(&folder, self.store().path())?
            .into_iter()
            .find(|b| b.kind != BackupKind::Manual);
        let days = self.backup_days()?;
        Ok(is_due(
            settings.frequency,
            &days,
            last.as_ref(),
            self.clock(),
        ))
    }

    /// Takes the scheduled backup when it is due, then removes the oldest scheduled backups so
    /// that the number set remain. Returns `None` when no backup was due.
    ///
    /// # Errors
    /// As [`Api::back_up_now`]. Nothing is removed unless the new backup was written and
    /// verified.
    pub fn run_scheduled_backup(&self) -> Result<Option<BackupTaken>, ApiError> {
        if self.is_shared_copy() || !self.scheduled_backup_due()? {
            return Ok(None);
        }
        let settings = self.backup_settings()?;
        let folder = settings
            .folder
            .unwrap_or_else(|| self.default_backup_folder());
        let method = self.backup_method()?;
        let path =
            write_scheduled_backup(self.store(), &folder, self.clock(), method, settings.keep)?;
        let removed = prune_scheduled(&folder, self.store().path(), settings.keep)?;
        Ok(Some(BackupTaken { path, removed }))
    }
}

/// Restores `backup` to a new company file at `target` and verifies its audit chain. The backup
/// is never changed, and `target` must not exist.
///
/// # Errors
/// [`ApiError::Store`] with `StoreError::Io` (kind `AlreadyExists`) when `target` exists,
/// `StoreError::NotACompanyFile` when `backup` is not a company file, and
/// `StoreError::ChainBroken` when the restored file's audit chain does not verify; nothing is
/// left at `target` on any error.
pub fn restore_backup(backup: &Path, target: &Path) -> Result<Restored, ApiError> {
    let (store, verify) = restore_verified(backup, target)?;
    drop(store);
    Ok(Restored {
        path: target.to_owned(),
        verify,
    })
}

/// Restores the encrypted backup `backup` to a new company file at `target` (round s32): a backup
/// of an encrypted company is encrypted too. `secret` is the vault password the company had when
/// the backup was taken, or the recovery key. The restored file stays encrypted with the same
/// password and recovery key, and its audit chain is verified. The backup is never changed, and
/// `target` must not exist.
///
/// # Errors
/// [`ApiError::Store`] with `StoreError::NotACompanyFile` when `backup` is not encrypted (see
/// [`restore_backup`]), `StoreError::VaultRefused` for a wrong password or key,
/// `StoreError::ChainBroken` when the audit chain does not verify, and `StoreError::Io` (kind
/// `AlreadyExists`) when `target` exists; nothing is left at `target` on any error.
pub fn restore_encrypted_backup(
    backup: &Path,
    target: &Path,
    secret: ledgerly_store::VaultSecret<'_>,
) -> Result<Restored, ApiError> {
    let (store, verify) = ledgerly_store::backup::restore_vault_verified(backup, target, secret)?;
    drop(store);
    Ok(Restored {
        path: target.to_owned(),
        verify,
    })
}

/// The files restoring the backup at `path` reads, in order (round s49): for a scheduled backup of
/// changes only, the full backup it builds on first and then each backup of changes up to it; for
/// any other backup, the backup alone.
///
/// # Errors
/// [`ApiError::Store`] with `StoreError::BackupChain` naming the file when a backup it builds on
/// is missing, or when a file cannot be read.
pub fn backup_chain(path: &Path) -> Result<Vec<PathBuf>, ApiError> {
    Ok(ledgerly_store::backup::backup_chain(path)?)
}

/// Whether the backup at `path` is encrypted, so restoring it needs a vault password or the
/// recovery key ([`restore_encrypted_backup`]).
///
/// # Errors
/// [`ApiError::Store`] when the file cannot be read.
pub fn is_encrypted_backup(path: &Path) -> Result<bool, ApiError> {
    Ok(ledgerly_store::is_vault_file(path)?)
}

/// Reads a stored number kept.
fn parse_keep(text: &str) -> Option<u16> {
    text.parse::<u16>()
        .ok()
        .filter(|n| (1..=MAX_KEEP).contains(n))
}

/// Whether a scheduled backup is due at `clock`'s time, given the last one and the chosen days.
fn is_due(
    frequency: BackupFrequency,
    days: &BackupDays,
    last: Option<&BackupFile>,
    clock: Clock,
) -> bool {
    let now = clock.now();
    let Some(last) = last else {
        return !matches!(frequency, BackupFrequency::Off);
    };
    let next = match frequency {
        BackupFrequency::Off => return false,
        BackupFrequency::Daily => last.taken_at.checked_add(time::Duration::days(1)),
        BackupFrequency::Weekly if !days.weekdays.is_empty() => {
            return chosen_day_since(india_date(last.taken_at), india_date(now), |d| {
                days.weekdays.contains(&d.weekday())
            });
        }
        BackupFrequency::Weekly => last.taken_at.checked_add(time::Duration::days(7)),
        BackupFrequency::Monthly if !days.dates.is_empty() => {
            return chosen_day_since(india_date(last.taken_at), india_date(now), |d| {
                let last_day = d.month().length(d.year());
                days.dates
                    .iter()
                    .any(|&chosen| chosen.min(last_day) == d.day())
            });
        }
        BackupFrequency::Monthly => add_month(last.taken_at),
    };
    // A time that cannot be computed is far in the future: not due.
    next.is_some_and(|next| now >= next)
}

/// India Standard Time, UTC+05:30: the time the backups screen shows a backup's time in.
const INDIA: time::UtcOffset = match time::UtcOffset::from_hms(5, 30, 0) {
    Ok(offset) => offset,
    Err(_) => time::UtcOffset::UTC,
};

/// The calendar day of `at` in India, the day a chosen day of the week or date is counted on.
/// (Only an instant at the edge of the calendar has no Indian day; its own day is used.)
fn india_date(at: time::OffsetDateTime) -> time::Date {
    at.checked_to_offset(INDIA)
        .map_or(at.date(), time::OffsetDateTime::date)
}

/// Whether a day after `last` and up to `today` is a chosen one. Every chosen day or date comes
/// round within 62 days, so a longer gap is always due.
fn chosen_day_since(
    last: time::Date,
    today: time::Date,
    chosen: impl Fn(time::Date) -> bool,
) -> bool {
    let mut day = today;
    for _ in 0..62 {
        if day <= last {
            return false;
        }
        if chosen(day) {
            return true;
        }
        match day.previous_day() {
            Some(previous) => day = previous,
            None => return false,
        }
    }
    true
}

/// The same day and time one calendar month later; a day the next month does not have becomes
/// its last day (31 January to 28 or 29 February).
fn add_month(at: time::OffsetDateTime) -> Option<time::OffsetDateTime> {
    let month = at.month().next();
    let year = if month == time::Month::January {
        at.year().checked_add(1)?
    } else {
        at.year()
    };

    let day = at.day().min(month.length(year));
    let date = time::Date::from_calendar_date(year, month, day).ok()?;
    Some(at.replace_date(date))
}
