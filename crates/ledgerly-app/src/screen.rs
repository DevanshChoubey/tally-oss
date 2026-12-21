use ledgerly_core::Date;
use ledgerly_model::Books;

use crate::i18n::Tr;

/// One key hint a screen shows in the key bar: the key label (such as `Ctrl+A`) and what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyHint {
    /// The key or chord, as the key bar draws it in a keycap.
    pub keys: String,
    /// What the key does on this screen, in the app's own words.
    pub label: String,
}

impl KeyHint {
    /// A hint for `keys` that does `label`.
    #[must_use]
    pub fn new(keys: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            keys: keys.into(),
            label: label.into(),
        }
    }
}

/// The AI tier the open company is set to (`ledgerly_api::AiTier`). The top bar's AI chip shows
/// it; `None` on [`AppCtx::ai_tier`] means no tier has been stored yet, and the chip says so.
pub use ledgerly_api::AiTier;

/// One screen on the screen stack (spec 7).
pub trait Screen {
    /// Title shown in the breadcrumb and tab.
    fn title(&self, tr: &Tr) -> String;

    /// The page-head title. Defaults to [`Screen::title`]. A screen that shows a page head (see
    /// `ui::page_head`) draws this; the shell does not draw page heads itself.
    fn page_title(&self, tr: &Tr) -> String {
        self.title(tr)
    }

    /// The screen's name at the left of the key bar (`.keys .ctx` in the mock). Defaults to
    /// [`Screen::page_title`]; Home, whose page title is a greeting, says "Home".
    fn key_bar_name(&self, tr: &Tr) -> String {
        self.page_title(tr)
    }

    /// The one-line purpose under the page title, when the screen has one. Defaults to none.
    fn subtitle(&self, _tr: &Tr) -> Option<String> {
        None
    }

    /// The title the sidebar selects its entry by. Defaults to [`Screen::title`]. A screen a
    /// drill opened returns the title of the screen the drill started from, so that screen's
    /// entry stays selected (index.html:1568, 1594, 1600: the group, ledger and voucher states
    /// belong to the balance sheet).
    fn sidebar_title(&self, tr: &Tr) -> String {
        self.title(tr)
    }

    /// The screen's entry in the breadcrumb trail. Defaults to [`Screen::title`]; a report the
    /// mock names more shortly in the trail says so (round s56: a ledger's Ledger Monthly Summary
    /// reads "Monthly summary" and its Daily Breakup "Daily breakup", as the mock's
    /// `balance-sheet.ledger-monthly` and `.ledger-daily` crumbs do).
    fn crumb(&self, tr: &Tr) -> String {
        self.title(tr)
    }

    /// Whether the shell draws the breadcrumbs above this screen when it is not the root.
    /// Defaults to `true`; the setup wizard, drawn as one card with no crumbs in the mock
    /// (index.html `SCREENS.setup`), says `false`.
    fn shows_breadcrumbs(&self) -> bool {
        true
    }

    /// The keys this screen handles, shown in the key bar before the shell's own keys. Defaults
    /// to none, so a screen that has not opted in shows only the shell's keys.
    fn keys(&self, _tr: &Tr) -> Vec<KeyHint> {
        Vec::new()
    }

    /// The label of the row the cursor is on, for the screens that list rows (a report line, a
    /// master, a GST table, a bank account). The screenshot harness reads it to move to a row by
    /// name and to check it reached the screen it meant to; no screen draws from it. Defaults to
    /// none, which also means "no row yet" while a list is still loading.
    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        None
    }

    /// A shell key that would open this same screen was pressed while it is on top (Alt+O on
    /// the import screen). The screen goes to the part that key opens; returns whether it did.
    /// Defaults to `false`: nothing happens.
    fn reopen(&mut self, _action: crate::keymap::Action) -> bool {
        false
    }

    /// Whether this screen is opening a company file on another thread (the Start list and the
    /// setup wizard). While it is, the top bar names no company, shows no lock date or AI tier,
    /// and the key bar shows only the keys that work while opening. Defaults to `false`.
    fn opening_company(&self) -> bool {
        false
    }

    /// Whether this screen enters vouchers. On one that does, Page Up opens the voucher saved last,
    /// as the product does ("Page Up: To open the previously saved master or voucher",
    /// <https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-05).
    /// Defaults to `false`.
    fn enters_vouchers(&self) -> bool {
        false
    }

    /// The saved voucher under the cursor: Alt+X cancels it and Alt+D deletes it, after a question
    /// the shell asks. Defaults to none; a screen says `None` while a form of its own is open.
    fn voucher_under_cursor(&self) -> Option<ledgerly_core::VoucherId> {
        None
    }

    /// Whether this screen shows voucher `id` and nothing else, so it closes when the voucher is
    /// deleted. Defaults to no.
    fn shows_only(&self, _id: ledgerly_core::VoucherId) -> bool {
        false
    }

    /// Whether this screen stays open when the company it was opened under is replaced by
    /// another one while it is on top. Defaults to `false`: on a company change the shell closes
    /// every screen of the old company and shows the new company's Home (UX review F-01). The
    /// setup wizard's Done step, which belongs to the company it just created, says `true`.
    fn keeps_across_company_change(&self) -> bool {
        false
    }

    /// The name of the group company this screen shows, which the top bar then names in place of the
    /// company opened before it. Defaults to none.
    fn group_on_show(&self) -> Option<String> {
        None
    }

    /// Whether this is a company's Home, which is only ever the bottom of the stack: opening it
    /// closes the screens above. Defaults to no.
    fn is_home(&self) -> bool {
        false
    }

    /// Draws the screen and returns what the stack should do next.
    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction;
}

/// What the screen stack does after a frame.
pub enum ScreenAction {
    /// Stay on this screen.
    Stay,
    /// Open a screen on top (Esc returns here).
    Push(Box<dyn Screen>),
    /// Replace this screen.
    Replace(Box<dyn Screen>),
    /// Close this screen.
    Pop,
}

/// Shared state screens read. Until Wave 2 wiring (W6, W7) screens read a `Books` fixture; after
/// wiring, every figure comes from `ledgerly-api` (rule C4: the UI never sums anything).
///
/// Every field the top bar shows is either filled from data the shell already has or is `None`
/// (the chip then says it is not known). The default is always the "not known" state, never a
/// made-up value.
#[derive(Debug, Default)]
pub struct AppCtx {
    /// The open company's books, when one is open. The company name and financial year come from
    /// here.
    pub books: Option<Books>,
    /// How many times the shell has handed in books (round s54): it goes up with every load, so a
    /// screen that keeps an engine answer about the books as they were can tell that they changed
    /// (a save here or on another computer) and ask again.
    pub books_serial: u64,
    /// Where the file stood when `books` were read (round s110): what a voucher screen's figures
    /// are worked out on, for the look at what changed before it saves (`shell::stand`).
    pub books_at: Option<ledgerly_api::BooksHead>,
    /// The worker that runs every `ledgerly-api` call off the UI thread, when a company file is
    /// open. Wave 2 wiring (W6, W7) moves screens from `books` to this.
    pub api: Option<crate::worker::ApiWorker>,
    /// The period lock date of the open company (`Api::lock_date`, the last `PeriodLocked`
    /// event), which the shell reads with each books fetch. `None` when the books were never
    /// locked or no company is open; the lock chip is hidden then.
    pub lock_date: Option<Date>,
    /// The AI tier stored for the open company. `None` until a tier store exists, so the AI chip
    /// reads "AI: not set up" and never claims a tier nothing enforces.
    pub ai_tier: Option<AiTier>,
    /// The strings in the language the user chose (`i18n`). Screens draw their text with it.
    pub tr: crate::i18n::Tr,
    /// The user signed in to the open company (S23); `None` with security control off or no
    /// company open. The shell draws the read-only banner for the Auditor level from it.
    pub signed_in: Option<SignedIn>,
    /// The file of the open company, when it was opened from a file the user picked or listed
    /// (the F3 switch marks it "open now").
    pub company_file: Option<std::path::PathBuf>,
    /// Where the list of recent companies lives, when the app keeps one (the F3 switch reads it).
    pub recent_dir: Option<std::path::PathBuf>,
    /// A company was just handed to a worker and its books are not read yet: the company chip
    /// names it from what the opener read from the file, or is a skeleton chip when no name is
    /// known. `None` once the books are in (or could not be read) and while no company opens.
    pub opening: Option<Opening>,
    /// A company was just opened from the Start screen, the switch or the gate: the shell closes
    /// every tab and shows the new company's home, so no screen of the old company stays open.
    pub reset_to_home: bool,
    /// How this computer shares the open company with others (round s30); `None` when it does not.
    pub shared: Option<crate::screens::lan::Shared>,
    /// Where the open company is kept, when another computer keeps it.
    pub joined: Option<crate::screens::lan::Joined>,
}

impl AppCtx {
    /// Which open company this context belongs to: the number of the worker that holds it
    /// ([`crate::worker::ApiWorker::serial`]), `0` when no company is open. Every company opened gets a
    /// new worker, so the number changes on every open, create or switch. The shell stamps every
    /// screen with it when the screen opens and never draws a screen stamped for another company
    /// (UX review F-01). Not the company id: two company files can carry the same id.
    #[must_use]
    pub fn company_epoch(&self) -> u64 {
        self.api
            .as_ref()
            .map_or(0, crate::worker::ApiWorker::serial)
    }
}

/// The company being opened, as the company chip names it before its books are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opening {
    /// The opener read the name and the financial year from the company file.
    Named {
        /// The company's name.
        name: String,
        /// The financial year as its label, for example `2026-27`.
        year: String,
    },
    /// No name is known: the chip is a skeleton until the books arrive.
    Unnamed,
}

/// Who is signed in to the open company, as `ledgerly_api::UserAccount` names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn {
    /// User name.
    pub name: String,
    /// Security level name (or the administrator's).
    pub level: String,
}
