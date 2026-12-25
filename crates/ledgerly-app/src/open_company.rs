//! Opening a company file from the app (round s23): the upgrade of a file made by an older build,
//! with a backup first, and the scheduled backup when one is due.
//!
//! Every open path of the app (Start, Company setup's Open, the welcome form) goes through
//! [`open_company`]; the gate, which opens an encrypted company or signs a user in, calls
//! [`upgrade_noted`] once the books can be read. What happened on open that the user must know about is an [`OpenNote`]; it
//! waits in [`take_pending`] until the home screen of the opened company shows it on the Backups
//! and updates screen (mock `backup.upgraded`).

use std::path::Path;
use std::sync::Mutex;

use ledgerly_api::{Api, UpgradeReport};

/// What the user must be told about an open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenNote {
    /// The upgrade written on open, with the backup taken first.
    pub upgrade: Option<UpgradeReport>,
    /// Why the file was not upgraded, when an upgrade was due and its backup or commit failed.
    /// The file then opens as it was.
    pub not_upgraded: Option<String>,
    /// Why a due scheduled backup could not be taken.
    pub scheduled_failed: Option<String>,
}

impl OpenNote {
    /// `true` when there is nothing to say.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.upgrade.is_none() && self.not_upgraded.is_none() && self.scheduled_failed.is_none()
    }
}

/// The note of the last open, until the home screen takes it.
static PENDING: Mutex<Option<OpenNote>> = Mutex::new(None);

/// Opens the company file at `path`: upgrades it when an older build made it (after a verified
/// backup), then takes the scheduled backup when one is due. A failed upgrade or scheduled backup
/// does not stop the company opening; the note says why. A file that cannot be written is opened
/// for reading only, as the command line opens it, with neither (round s111); the shell says so
/// above every screen.
///
/// # Errors
/// The text to show when the file cannot be opened at all.
pub fn open_company(path: &Path) -> Result<(Api, Option<OpenNote>), String> {
    let tr = crate::i18n::current();
    let open = || {
        Api::open_for_reading(path)
            .map_err(|e| tr.tf("open.notice.failed", &[("error", &e.to_string())]))
    };
    let mut api = open()?;
    // A company with security control is upgraded when a user signs in ([`upgrade_noted`]).
    let (upgrade, not_upgraded) = if api.security_enabled() {
        (None, None)
    } else {
        upgrade(&mut api)
    };
    if not_upgraded.is_some() {
        // The upgrade or its backup failed, and nothing was written: the file as it is.
        api = open()?;
    }
    // A company open for reading only has nothing new to back up, and its Backups folder, beside
    // it, takes no file.
    let scheduled_failed = if api.is_read_only() {
        None
    } else {
        api.run_scheduled_backup().err().map(|e| e.to_string())
    };
    let note = OpenNote {
        upgrade,
        not_upgraded,
        scheduled_failed,
    };
    Ok((api, (!note.is_empty()).then_some(note)))
}

/// [`open_company`], keeping the note for the home screen ([`take_pending`]).
///
/// # Errors
/// As [`open_company`].
pub fn open_company_noted(path: &Path) -> Result<Api, String> {
    let (api, note) = open_company(path)?;
    if let Ok(mut slot) = PENDING.lock() {
        *slot = note;
    }
    Ok(api)
}

/// Upgrades `api`, and says what it did or why it did not.
fn upgrade(api: &mut Api) -> (Option<UpgradeReport>, Option<String>) {
    match api.upgrade() {
        Ok(done) => (done, None),
        Err(why) => (None, Some(why.to_string())),
    }
}

/// Upgrades a company that could not be before: one whose books a sign-in or the vault password
/// has just opened. What it did is added to the note for the home screen ([`take_pending`]).
pub fn upgrade_noted(api: &mut Api) {
    let (upgrade, not_upgraded) = upgrade(api);
    if upgrade.is_none() && not_upgraded.is_none() {
        return;
    }
    if let Ok(mut slot) = PENDING.lock() {
        let note = slot.get_or_insert(OpenNote {
            upgrade: None,
            not_upgraded: None,
            scheduled_failed: None,
        });
        note.upgrade = upgrade;
        note.not_upgraded = not_upgraded;
    }
}

/// Takes the note of the last open, if any.
pub fn take_pending() -> Option<OpenNote> {
    PENDING.lock().ok().and_then(|mut slot| slot.take())
}

/// Closes a company (round s32): takes its scheduled backup when one is due, then lets the file
/// go. The backup runs on the company's own thread after any job already queued, and this returns
/// once the thread has ended. A backup that fails here has no screen left to show it; the next
/// open tries again (the schedule is still due) and says why if it fails then.
pub fn close_company(worker: crate::worker::ApiWorker) {
    // The answer is not waited for: dropping the worker below waits for the thread, which runs
    // every queued job first.
    let _backup = worker.run(|api| api.is_read_only() || api.run_scheduled_backup().is_ok());
    drop(worker);
}
