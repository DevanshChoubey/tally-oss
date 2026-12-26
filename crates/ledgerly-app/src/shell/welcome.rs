//! The welcome screen: create a company file or open one (spec 7).
//!
//! Opening and creating touch the disk, so they run on a background thread. The screen polls the
//! thread each frame and, when it returns an [`Api`], moves it onto a new [`ApiWorker`] in
//! [`AppCtx::api`]. The previous worker, if any, is dropped on another thread, because dropping a
//! worker waits for its queued jobs.

use crate::i18n::Tr;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Mutex, RwLock, RwLockWriteGuard};

use ledgerly_api::{Api, KeyVault, KeyringStore};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::{Date, Month};

use crate::screens::item_invoice::parse_place;
use crate::worker::ApiWorker;
use crate::{AppCtx, Screen, ScreenAction};

/// The answer of a background open or create: the opened company, or the reason it failed.
pub(crate) type JobResult = Result<Api, String>;

/// Starts `job` on a new thread. Returns where its answer will arrive, or the reason the thread
/// could not start. The company setup wizard (`screens::setup`) creates its company this way too.
///
/// # Errors
/// A message when the operating system refuses the thread.
pub(crate) fn spawn_file_job<F, T>(job: F) -> Result<Receiver<Result<T, String>>, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = mpsc::channel::<Result<T, String>>();
    std::thread::Builder::new()
        .name("ledgerly-file".to_owned())
        .spawn(move || {
            let answer = job();
            // Waits while the capture tool holds file jobs ([`hold_file_jobs`]); never otherwise.
            let _gate = FILE_JOBS
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // The screen may have gone; then the answer is not wanted.
            let _unwanted = tx.send(answer);
        })
        .map(|_handle| rx)
        .map_err(|e| format!("Could not start the file work: {e}"))
}

/// [`spawn_file_job`] for a job whose answer holds words: the language of the frame being drawn is
/// the job's too. Without it a job's words are English, since the language is kept per thread.
///
/// # Errors
/// The errors of [`spawn_file_job`].
pub(crate) fn spawn_worded_job<F, T>(job: F) -> Result<Receiver<Result<T, String>>, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    let tr = crate::i18n::current();
    spawn_file_job(move || {
        crate::i18n::set_current(&tr);
        job()
    })
}

/// Held for writing by the capture tool while a company file is shown opening; every file job
/// reads it before it answers.
static FILE_JOBS: RwLock<()> = RwLock::new(());

/// While held, file jobs (opening or creating a company file) do their work but keep their
/// answer, so the screen stays on its opening state. For the capture tool (mock `start.opening`);
/// the app itself never holds them.
#[must_use = "file jobs answer again once the hold is dropped"]
pub struct FileJobsHold {
    /// Released when dropped.
    _gate: RwLockWriteGuard<'static, ()>,
}

/// Holds every file job's answer until the returned hold is dropped. See [`FileJobsHold`].
pub fn hold_file_jobs() -> FileJobsHold {
    FileJobsHold {
        _gate: FILE_JOBS
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    }
}

/// Makes the key vault each opened company gets while the release carries AI.
pub type KeyVaultMaker = fn() -> Box<dyn KeyVault>;

/// The vault maker [`hand_over`] uses: none until the real window (the OS keychain) or the
/// capture tool (an in-memory vault) registers one, so tests never reach the OS keychain.
static KEY_VAULT_MAKER: Mutex<Option<KeyVaultMaker>> = Mutex::new(None);

/// Registers the vault every company opened from now on gets, while the release carries AI.
pub fn use_key_vault(maker: KeyVaultMaker) {
    if let Ok(mut slot) = KEY_VAULT_MAKER.lock() {
        *slot = Some(maker);
    }
}

/// The OS keychain, as the real window registers it.
fn system_keychain() -> Box<dyn KeyVault> {
    Box::new(KeyringStore)
}

/// Registers the OS keychain as the key vault. Only the real window calls this.
pub fn use_system_keychain() {
    use_key_vault(system_keychain);
}

/// Makes the transport each opened company reaches the user's cloud provider through, while the
/// release carries AI.
type CloudTransportMaker = fn() -> Box<dyn ledgerly_api::CloudTransport>;

/// The transport maker [`hand_over`] uses: none until the real window (HTTPS) registers one, so
/// no test or capture can reach a network.
static CLOUD_TRANSPORT_MAKER: Mutex<Option<CloudTransportMaker>> = Mutex::new(None);

/// Registers the transport every company opened from now on gets, while the release carries AI.
fn use_cloud_transport(maker: CloudTransportMaker) {
    if let Ok(mut slot) = CLOUD_TRANSPORT_MAKER.lock() {
        *slot = Some(maker);
    }
}

/// HTTPS to the user's cloud provider, as the real window registers it.
fn system_transport() -> Box<dyn ledgerly_api::CloudTransport> {
    Box::new(ledgerly_api::UreqTransport::new())
}

/// Registers HTTPS as the cloud transport. Only the real window calls this.
pub fn use_system_transport() {
    use_cloud_transport(system_transport);
}

/// The registered transport maker, if any.
fn cloud_transport_maker() -> Option<CloudTransportMaker> {
    CLOUD_TRANSPORT_MAKER.lock().ok().and_then(|slot| *slot)
}

/// The registered vault maker, if any.
fn key_vault_maker() -> Option<KeyVaultMaker> {
    KEY_VAULT_MAKER.lock().ok().and_then(|slot| *slot)
}

/// Puts `api` on a new worker in `ctx`, as the open company. The previous worker stops on a
/// separate thread, because dropping a worker waits for its queued jobs.
///
/// # Errors
/// A message when the worker thread could not start; `ctx` is then unchanged.
pub(crate) fn hand_over(ctx: &mut AppCtx, mut api: Api) -> Result<(), String> {
    if crate::release::ai_enabled()
        && let Some(make) = key_vault_maker()
    {
        // Attaching reads nothing: the vault is first asked about a key when the AI settings
        // are read, so opening a company touches neither the keychain nor the network.
        api.attach_key_vault(make());
    }
    if crate::release::ai_enabled()
        && let Some(make) = cloud_transport_maker()
    {
        // Attaching sends nothing: the cloud provider is attached only on the cloud tier, and a
        // request goes out only when the person asks for one (a bill only after its own
        // confirmation).
        api.attach_cloud_transport(make())
            .map_err(|e| format!("Could not read the AI settings: {e}"))?;
    }
    if crate::release::has(ledgerly_api::AiFeature::BillReading)
        && let Some(setup) = crate::ocr_setup::ocr_setup()
    {
        // The reader loads its models on first use, never here: opening a company reads no
        // model file and opens no connection.
        api.attach_bill_ocr(setup.make_reader());
    }
    let joined = api
        .is_shared_copy()
        .then(|| crate::screens::lan::Joined::at(&api));
    let worker = ApiWorker::spawn(api).map_err(|e| format!("Could not start the worker: {e}"))?;
    // The books on screen belong to the previous company; the shell fetches the new ones from
    // the new worker.
    ctx.books = None;
    ctx.signed_in = None;
    ctx.company_file = None;
    // Sharing is of the company that was open: it stops with it.
    ctx.shared = None;
    ctx.joined = joined;
    // Nor are the lock date and the AI tier the new company's; they come with the new books.
    ctx.lock_date = None;
    ctx.ai_tier = None;
    // The chip shows no name until the opener says which one it read from the file.
    ctx.opening = Some(crate::Opening::Unnamed);
    super::submit::note_changed();
    if let Some(previous) = ctx.api.replace(worker) {
        // Closing the previous company takes its due scheduled backup (round s32).
        let _stopping = std::thread::spawn(move || crate::open_company::close_company(previous));
    }
    Ok(())
}

/// Root screen of a new tab: opens or creates a company file.
#[derive(Debug)]
pub struct WelcomeScreen {
    /// Clock that stamps the audit records of a new company file.
    clock: Clock,
    /// Path typed in the "open" row.
    open_path: String,
    /// Name typed in the "create" row.
    name: String,
    /// Path typed in the "create" row.
    new_path: String,
    /// State code or state name typed in the "create" row.
    state: String,
    /// The financial year starting on 1 April, as a year (for example `2026` for 2026-27).
    fy_year: String,
    /// What the last action said, shown under the forms.
    notice: Option<String>,
    /// The background job in progress, if any.
    job: Option<Receiver<JobResult>>,
    /// A company was opened or created: the next frame hands over to its home screen.
    opened: bool,
}

impl Default for WelcomeScreen {
    fn default() -> Self {
        Self::with_clock(Clock::System)
    }
}

impl WelcomeScreen {
    /// A welcome screen whose new company files are stamped by `clock`.
    #[must_use]
    pub fn with_clock(clock: Clock) -> Self {
        Self {
            clock,
            open_path: String::new(),
            name: String::new(),
            new_path: String::new(),
            state: String::new(),
            fy_year: String::new(),
            notice: None,
            job: None,
            opened: false,
        }
    }

    /// `true` while a background open or create has not answered yet.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    /// Puts `path` in the "open" row, as typing it does.
    pub fn set_open_path(&mut self, path: impl Into<String>) {
        self.open_path = path.into();
    }

    /// Starts opening the company file at the path in the "open" row. Returns at once.
    pub fn start_open(&mut self) {
        let path = PathBuf::from(self.open_path.trim());
        if self.open_path.trim().is_empty() {
            self.notice = Some(crate::i18n::lit("Type the path of a company file to open."));
            return;
        }
        self.spawn_job(move || crate::open_company::open_company_noted(&path));
    }

    /// Starts creating the company described by the "create" row. Returns at once.
    ///
    /// Nothing is started when the form does not describe a company; the reason is shown.
    pub fn start_create(&mut self) {
        let company = match company_from_form(&self.name, &self.state, &self.fy_year) {
            Ok(company) => company,
            Err(reason) => {
                self.notice = Some(reason);
                return;
            }
        };
        if self.new_path.trim().is_empty() {
            self.notice = Some(crate::i18n::lit("Type the path of the new company file."));
            return;
        }
        let path = PathBuf::from(self.new_path.trim());
        let clock = self.clock;
        self.spawn_job(move || match Api::create_company(&path, &company, clock) {
            Ok(Outcome::Value(api)) => Ok(api),
            Ok(Outcome::Unsupported(refused)) => Err(refused.reason),
            Err(e) => Err(e.to_string()),
        });
    }

    /// Runs `job` on a new thread and remembers where its answer will arrive.
    fn spawn_job<F>(&mut self, job: F)
    where
        F: FnOnce() -> JobResult + Send + 'static,
    {
        match spawn_file_job(job) {
            Ok(rx) => {
                self.job = Some(rx);
                self.notice = Some(crate::i18n::lit("Working on the company file..."));
            }
            Err(reason) => self.notice = Some(reason),
        }
    }

    /// Checks the background job and, when it has answered, hands the company to the worker.
    fn collect(&mut self, ctx: &mut AppCtx) {
        let Some(rx) = self.job.as_ref() else {
            return;
        };
        let answer = match rx.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("the company file could not be read; try again or check the path".to_owned())
            }
        };
        self.job = None;
        match answer {
            Ok(api) => self.install(ctx, api),
            Err(reason) => self.notice = Some(reason),
        }
    }

    /// Puts `api` on a new worker in `ctx`. The previous worker stops on a separate thread.
    fn install(&mut self, ctx: &mut AppCtx, api: Api) {
        match hand_over(ctx, api) {
            Ok(()) => {
                self.notice = Some(crate::i18n::lit("The company file is open."));
                self.opened = true;
            }
            Err(reason) => self.notice = Some(reason),
        }
    }
}

/// Builds the company a "create" form describes. The company has no addresses or GST
/// registrations yet; the user adds them in the masters.
///
/// `state` is a state code (for example `27`) or a state name. `fy_year` is the year the financial
/// year starts, on 1 April (for example `2026` for 2026-27). Books begin on the first day of the
/// financial year.
///
/// # Errors
/// A message naming the field that is not acceptable.
pub fn company_from_form(name: &str, state: &str, fy_year: &str) -> Result<Company, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(crate::i18n::lit("Type a name for the company."));
    }
    let state: StateCode = parse_place(state).map_err(|e| e.to_string())?;
    let year: i32 = fy_year
        .trim()
        .parse()
        .map_err(|_| "The financial year must be a year, for example 2026.".to_owned())?;
    let fy_start = Date::from_calendar_date(year, Month::April, 1)
        .map_err(|_| crate::i18n::lit("That financial year is outside the supported range."))?;
    Ok(Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: name.to_owned(),
        mailing_name: None,
        address: Address::default(),
        state,
        pan: None,
        registrations: Vec::new(),
        fy_start,
        books_begin: fy_start,
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    })
}

impl Screen for WelcomeScreen {
    fn title(&self, _tr: &Tr) -> String {
        "Home".to_owned()
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.collect(ctx);
        if std::mem::take(&mut self.opened) {
            // The open company's home screen takes this screen's place (see `gateway`).
            return ScreenAction::Replace(Box::new(super::GatewayScreen::new()));
        }
        ui.heading("Ledgerly");
        if ctx.api.is_some() {
            ui.label("A company is open.");
        } else {
            ui.label("No company is open.");
        }
        if self.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
            // The file is worked on another thread: the status, then Home's shape (s28).
            crate::screens::home::draw::opening(ui, "Working on the company file...");
            return ScreenAction::Stay;
        }
        let busy = self.is_busy();
        ui.separator();
        ui.label("Open a company file");
        ui.horizontal(|ui| {
            crate::ui::a11y::text_edit(
                ui,
                "Open a company file",
                crate::ui::form::line(&mut self.open_path)
                    .hint_text("path to a .ledgerly file")
                    .desired_width(360.0),
            );
            if ui.add_enabled(!busy, egui::Button::new("Open")).clicked() {
                self.start_open();
            }
        });
        ui.separator();
        ui.label("Create a company file");
        egui::Grid::new("welcome-create").show(ui, |ui| {
            ui.label("Name");
            crate::ui::a11y::text_edit(
                ui,
                "Name",
                crate::ui::form::line(&mut self.name).desired_width(280.0),
            );
            ui.end_row();
            ui.label("File");
            crate::ui::a11y::text_edit(
                ui,
                "File",
                crate::ui::form::line(&mut self.new_path)
                    .hint_text("path for the new .ledgerly file")
                    .desired_width(280.0),
            );
            ui.end_row();
            ui.label("State");
            crate::ui::a11y::text_edit(
                ui,
                "State",
                crate::ui::form::line(&mut self.state)
                    .hint_text("state code, for example 27")
                    .desired_width(280.0),
            );
            ui.end_row();
            ui.label("Financial year from 1 April");
            crate::ui::a11y::text_edit(
                ui,
                "Financial year from 1 April",
                crate::ui::form::line(&mut self.fy_year)
                    .hint_text("for example 2026")
                    .desired_width(280.0),
            );
            ui.end_row();
        });
        if ui.add_enabled(!busy, egui::Button::new("Create")).clicked() {
            self.start_create();
        }
        if let Some(notice) = &self.notice {
            ui.label(notice.as_str());
        }
        ScreenAction::Stay
    }
}

#[cfg(test)]
mod key_vault_tests {
    //! Round s21 B: the vault a company gets when it is opened. Provenance (derived): the key and
    //! the account name are written here; the account is `company-<id>-<name>`, as
    //! `ledgerly_api::Api::ai_settings` documents it.
    #![allow(clippy::unwrap_used, clippy::panic, reason = "test code: rule B2")]

    use std::time::Duration;

    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use ledgerly_api::{
        AiFeature, AiGate, AiTier, AssistError, BillRead, CloudRequest, CloudResponse,
        CloudTransport, KEY_SERVICE, KeyState, KeyVault, MemoryVault, ModelFetch, OcrsReader,
    };
    use ledgerly_core::{CancelToken, Clock, CompanyId, StateCode};
    use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
    use time::OffsetDateTime;
    use time::macros::date;

    use super::{hand_over, use_cloud_transport, use_key_vault};
    use crate::AppCtx;
    use crate::worker::Poll;

    fn vault_with_key() -> Box<dyn KeyVault> {
        Box::new(MemoryVault::with_key(
            KEY_SERVICE,
            "company-1-Fictional Traders",
            "fictional-key-s21",
        ))
    }

    fn new_company(name: &str) -> ledgerly_api::Api {
        // Lib tests have no CARGO_TARGET_TMPDIR; the file goes beside the test binary, in the
        // target directory, never the system temp directory.
        let path = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(name);
        let _removed = std::fs::remove_file(&path);
        let company = Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Fictional Traders".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(29).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Company,
            features: Features::default(),
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        };
        ledgerly_api::Api::create(&path, &company, Clock::Fixed(OffsetDateTime::UNIX_EPOCH))
            .unwrap()
    }

    fn key_state_after_open(name: &str) -> KeyState {
        let api = new_company(name);
        let mut ctx = AppCtx::default();
        hand_over(&mut ctx, api).unwrap();
        let mut ticket = ctx
            .api
            .as_ref()
            .unwrap()
            .run(|api| api.ai_settings().map(|s| s.key));
        for _ in 0..2000 {
            match ticket.poll() {
                Poll::Ready(state) => return state.unwrap(),
                Poll::Pending => std::thread::sleep(Duration::from_millis(2)),
                Poll::Taken | Poll::Lost => panic!("the worker stopped"),
            }
        }
        panic!("the worker never answered");
    }

    #[test]
    fn an_opened_company_gets_the_registered_vault_only_with_ai_on() {
        use_key_vault(vault_with_key);
        crate::release::set_ai_enabled(false);
        assert_eq!(
            key_state_after_open("s21-vault-off.ledgerly"),
            KeyState::NoVault
        );
        crate::release::set_ai_enabled(true);
        assert_eq!(key_state_after_open("s21-vault-on.ledgerly"), KeyState::Set);
    }

    /// What the transport and the model fetcher below were asked for.
    static ASKED: AtomicUsize = AtomicUsize::new(0);

    struct Counted;

    impl CloudTransport for Counted {
        fn post(&self, _: &CloudRequest) -> Result<CloudResponse, AssistError> {
            ASKED.fetch_add(1, Ordering::SeqCst);
            Err(AssistError::Cancelled)
        }
    }

    impl ModelFetch for Counted {
        fn get(&self, _: &str) -> Result<Vec<u8>, AssistError> {
            ASKED.fetch_add(1, Ordering::SeqCst);
            Err(AssistError::Cancelled)
        }
    }

    /// Round s112: in a release with bill reading alone, a company is opened, given the tier on
    /// this computer, its settings read and a photo tried with no model there. Nothing is asked
    /// of a network: the models come only when the person presses Download.
    #[test]
    fn with_bill_reading_alone_an_opened_company_sends_and_downloads_nothing() {
        crate::release::set_features(&[AiFeature::BillReading]);
        use_cloud_transport(|| Box::new(Counted));
        let models = std::env::current_exe().unwrap();
        crate::ocr_setup::use_ocr_setup(crate::ocr_setup::OcrSetup {
            dir: models.parent().unwrap().join("s112-no-models"),
            reader: Arc::new(|dir| Arc::new(OcrsReader::new(dir))),
            fetch: Arc::new(Counted),
        });
        let mut ctx = AppCtx::default();
        hand_over(&mut ctx, new_company("s112-only-bills.ledgerly")).unwrap();
        let mut ticket = ctx.api.as_ref().unwrap().run(|api| {
            let before = api.ai_tier().unwrap();
            api.set_ai_tier(AiTier::Local).unwrap();
            let reader = api.ai_settings().unwrap().bill_reader.is_some();
            let read = api.read_bill_photo(b"a bill", "bill.png", &CancelToken::new());
            (before, reader, read.unwrap())
        });
        for _ in 0..2000 {
            match ticket.poll() {
                Poll::Ready((before, reader, read)) => {
                    assert_eq!(before, None, "a company starts with no tier");
                    assert!(reader, "the reader is attached");
                    assert!(
                        matches!(read, BillRead::Refused(AiGate::NotInstalled(_))),
                        "{read:?}"
                    );
                    assert_eq!(ASKED.load(Ordering::SeqCst), 0);
                    return;
                }
                Poll::Pending => std::thread::sleep(Duration::from_millis(2)),
                Poll::Taken | Poll::Lost => panic!("the worker stopped"),
            }
        }
        panic!("the worker never answered");
    }
}

#[cfg(test)]
mod file_hold_tests {
    //! Round s31: the capture tool holds a company file open on its way (mock `start.opening`):
    //! while held, a file job's answer does not arrive; released, it does, unchanged.
    //! Provenance (derived): the answer is the value the job returns, written here.
    #![allow(clippy::unwrap_used, clippy::panic, reason = "test code: rule B2")]

    use std::sync::mpsc::TryRecvError;
    use std::time::Duration;

    use super::{hold_file_jobs, spawn_file_job};

    #[test]
    fn a_held_file_job_keeps_its_answer_until_the_hold_ends() {
        let hold = hold_file_jobs();
        let answer = spawn_file_job(|| Ok::<u32, String>(7)).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(answer.try_recv(), Err(TryRecvError::Empty));
        drop(hold);
        assert_eq!(answer.recv_timeout(Duration::from_secs(10)).unwrap(), Ok(7));
    }
}
