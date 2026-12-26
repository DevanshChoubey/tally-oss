//! Window, theme switching, screen stack, breadcrumbs, tabs, top bar, sidebar and key bar. **Card
//! U1** implements the stack and the tabs; **U3** (shell chrome) the top bar, the sidebar and the
//! key bar.
//!
//! Frozen interface (plan card U1):
//!
//! ```text
//! pub struct Shell { .. }
//! impl eframe::App for Shell { .. }
//! pub fn run() -> eframe::Result<()>;   // called from main.rs (U1 also owns main.rs)
//! ```
//!
//! Layout (`design/mock-v2/index.html`, the `.app` grid at lines 80-82):
//!
//! * a 48 px top bar ([`TOP_BAR_HEIGHT`]): brand, company, date, lock, search, AI tier, theme and
//!   keyboard map ([`topbar`]);
//! * a 32 px key bar at the bottom ([`KEY_BAR_HEIGHT`]): the active screen's keys
//!   ([`crate::Screen::keys`]) and the shell's own keys ([`chrome::key_hints`]);
//! * a sidebar on the left, 208 px, or a 60 px rail after Ctrl+\ ([`sidebar`]);
//! * above the page: the tab strip and the breadcrumbs ([`chrome`]). The tab strip is under the
//!   top bar, not in it, so the top bar keeps the mock's chips.
//!
//! What the shell does (spec 7):
//!
//! * Every tab is a screen stack. A screen asks for [`crate::ScreenAction::Push`] ("open on top",
//!   resumable) or [`crate::ScreenAction::Replace`]; Esc, or a click on an earlier breadcrumb, goes back.
//! * Esc is handled after the screen has drawn, and only when the screen did not consume it, so a
//!   screen can keep Esc for its own pop-ups and fields.
//! * Ctrl+T opens a tab, Ctrl+W closes the active one, Ctrl+\ shows or hides the sidebar's labels.
//!   The key map of card U2 is not wired in here: the shell reads these keys directly until Wave 2
//!   wiring.
//! * The shell sums nothing and shows no figures (rule C4). Its chips show only what is known.
//! * The command palette (Wave 3): the keymap's open-palette chords (Ctrl+K, Alt+G) open it on
//!   top of the current screen, and switch-palette (Ctrl+G) opens it so the choice replaces the
//!   screen. While it is open it takes every key, so the screen under it reacts to none. A pick
//!   opens its screen through [`sidebar::screen_for`]; a pick that opens nothing leaves a
//!   notice in the key bar ([`Shell::notice`]), never silence. The palette lists only the commands
//!   that have a route ([`palette_rows`], rule B3).
//! * The sidebar's entry for the screen on top of the stack is selected ([`Shell::selected_sidebar`]).
//! * Opening a company replaces the welcome screen with the company's home screen
//!   ([`GatewayScreen`]), and Ctrl+T then opens a new tab on that home screen.
//!
//! Not built here: split view (report beside voucher), remembering the theme or the rail between
//! runs, and scalable fonts. They need storage or screens that other cards own.

mod burst;
pub mod chrome;
pub mod credit_question;
pub mod gateway;
mod keeper;
pub mod navigate;
mod region;
pub mod sidebar;
mod stack;
pub mod stand;
pub mod submit;
pub mod topbar;
mod voucher_list_keys;
mod voucher_note;
mod voucher_question;
mod welcome;
pub use welcome::{KeyVaultMaker, use_key_vault, use_system_keychain, use_system_transport};

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Key, Modifiers};

use crate::i18n::{Catalog, FALLBACK, Tr};
use crate::keymap::{self, Action, Keymap};
use crate::palette::{
    Palette, PaletteChoice, PaletteEntry, PaletteMode, PaletteSearch, PaletteTarget, RunCommand,
};
use crate::screens::setup::SetupScreen;
use crate::theme::{self, ThemeKind, Tokens};
use crate::theme_pref::ThemeChoice;
use crate::worker::{ApiWorker, Poll, Ticket};
use crate::{AppCtx, Screen, ScreenAction};
use chrome::ChromeCmd;
use region::{Region, Regions};
use sidebar::CommandRoute;
use submit::{AiTierReply, BooksReply};

pub use crate::screen::{AiTier, KeyHint};

/// What identifies one copy of the books, so a screen that shows engine figures asks again when
/// the books change: the shell's change count (a company opened, or a command saved), the number
/// of vouchers and the newest voucher id.
pub(crate) type BooksPrint = (u64, usize, Option<ledgerly_core::VoucherId>);

/// The [`BooksPrint`] of `books` now.
pub(crate) fn books_print(books: &ledgerly_api::Books) -> BooksPrint {
    (
        submit::change_count(),
        books.vouchers.len(),
        books.vouchers.keys().next_back().copied(),
    )
}
pub use chrome::unique_tab_labels;
pub use gateway::GatewayScreen;
pub use stack::{ScreenStack, StackChange, Tabs};
pub use welcome::{FileJobsHold, hold_file_jobs};
pub use welcome::{WelcomeScreen, company_from_form};
pub(crate) use welcome::{hand_over, spawn_file_job, spawn_worded_job};

/// Height of the top bar, in points (`design/mock-v2/index.html:80`, `grid-template-rows: 48px`).
pub const TOP_BAR_HEIGHT: f32 = 48.0;
/// Height of the key bar, in points (`design/mock-v2/index.html:80`, `grid-template-rows: 32px`).
pub const KEY_BAR_HEIGHT: f32 = 32.0;
/// How far into the page's right margin a screen's scroll bar sits, in points.
const SCROLL_GUTTER: f32 = 16.0;

/// Set by a screen that wants the palette opened (the home screen's Ctrl+K link); the shell
/// takes it on its next frame.
static PALETTE_WANTED: AtomicBool = AtomicBool::new(false);

/// Asks the shell to open the palette on top of the current screen on its next frame.
pub(crate) fn ask_for_palette() {
    PALETTE_WANTED.store(true, Ordering::SeqCst);
}

/// The built-in translation files, then the community files next to the executable. A broken
/// built-in file is logged and leaves the catalog empty, so the screens show keys, not blanks.
fn load_catalog() -> Catalog {
    let mut catalog = match Catalog::builtin() {
        Ok(catalog) => catalog,
        Err(e) => {
            tracing::error!("built-in translation files are broken: {e}");
            Catalog::default()
        }
    };
    if let Some(dir) = crate::i18n::external_dir() {
        for problem in catalog.load_dir(&dir) {
            tracing::warn!("translation file skipped: {problem}");
        }
    }
    catalog
}

/// The palette rows the shell offers: every keymap command that has a route (see
/// [`sidebar::command_route`]), then the report menu. A command with no route is left out, so no
/// row is a dead command (rule B3).
#[must_use]
pub fn palette_rows(keymap: &Keymap) -> Vec<PaletteEntry> {
    navigate::host_entries(keymap)
        .into_iter()
        .filter(|entry| sidebar::target_is_shown(&entry.target))
        .collect()
}

/// The palette target a language row uses. It is not a setting yet: choosing it cycles the
/// language, and the settings screen will take it over.
pub const LANGUAGE_SETTING: &str = "language";

/// The window width below which the sidebar shows as the rail (UX review F-18).
const NARROW_WINDOW_W: f32 = 1024.0;

/// The application: tabs of screen stacks, the active theme and the shared screen context.
pub struct Shell {
    tabs: Tabs,
    app_ctx: AppCtx,
    theme: ThemeKind,
    /// What the theme menu has chosen; `theme` is what it draws as.
    theme_choice: ThemeChoice,
    /// Every loaded translation file (`i18n`), and the language the screens draw in.
    catalog: Catalog,
    tr: Tr,
    applied_theme: Option<ThemeKind>,
    /// Where the top screen was drawn last frame (below the tab strip and breadcrumbs): Tab and
    /// Shift+Tab never move the keyboard out of it into the chrome (UX review F-02).
    screen_area: Option<egui::Rect>,
    /// The regions of the window and the region key's state (UX review F-13).
    regions: Regions,
    /// Whether the sidebar is the 60 px rail (Ctrl+\) rather than the full 208 px.
    rail: bool,
    /// The change count the books on screen were requested for.
    books_seen: u64,
    /// Asks the computer that keeps the open company, when that is another one.
    keeper: keeper::Watch,
    /// Looks for what another program saved in the open company's file.
    look: stand::Look,
    /// The books fetch in progress, if any.
    books_ticket: Option<Ticket<BooksReply>>,
    /// Why the books could not be read, when the last fetch failed.
    books_problem: Option<String>,
    /// The kept Reduce motion choice, applied to the context on the next frame (s28).
    pending_motion: Option<bool>,
    /// The palette asked to turn Reduce motion over; done on the next frame, with the context.
    motion_toggle: bool,
    /// The stored AI tier fetch in progress, if any. It runs with each books fetch, so the top
    /// bar's AI chip follows the company file (card W4).
    ai_ticket: Option<Ticket<AiTierReply>>,
    /// The AI tier of a company just opened is being read: the AI chip is a skeleton chip until
    /// its answer, so the previous company's tier is never shown for the new one.
    ai_reading: bool,
    /// The lock date fetch in progress, if any. It runs with each books fetch, so a period lock
    /// shows as soon as it is saved.
    lock_ticket: Option<Ticket<Option<ledgerly_core::Date>>>,
    /// The fetch of the voucher kinds the signed-in user's level may not enter, if any. It runs
    /// with each books fetch, so a sign-in or a level change shows in the menus.
    permits_ticket: Option<Ticket<crate::permits::Refused>>,
    /// The key map the palette chords come from.
    keymap: Keymap,
    /// The command palette.
    palette: Palette,
    /// Keys that arrived with others and wait for their turn.
    burst: burst::Burst,
    /// The palette's search through the API worker.
    search: PaletteSearch,
    /// Why the last pick or chip opened nothing, or why the key map could not be read.
    notice: Option<String>,
    /// The toast's action button: its label and what it does.
    notice_action: Option<(String, ChromeCmd)>,
    /// The open question about cancelling or deleting a voucher.
    voucher_question: Option<voucher_question::VoucherQuestion>,
    /// The open question about a party's credit limit or overdue bills.
    credit_question: Option<credit_question::CreditAsked>,
    /// The voucher saved last, with the company it was saved in ([`AppCtx::company_epoch`]).
    last_voucher: Option<(u64, ledgerly_core::VoucherId)>,
    /// The notice on screen and the time it first showed, for the toast's timeout.
    notice_born: Option<(String, f64)>,
}

/// The read-only banner above every screen while an Auditor is signed in (mock
/// `home.auditor`, `#auditor-banner`). The Auditor level's rights come from the security
/// control (`ledgerly_api::security`); the banner only says so.
fn auditor_banner(ui: &mut egui::Ui, name: &str) {
    use crate::ui::note::{NoteKind, note_with_icon};
    let bold = crate::i18n::tf("s23.auditor.banner", &[("name", name)]);
    let response = note_with_icon(ui, NoteKind::Warn, crate::ui::icon::Icon::Eye, |ui, ink| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                egui::RichText::new(bold)
                    .font(crate::ui::bold_font(ui, crate::theme::TEXT_META))
                    .color(ink),
            );
            ui.label(crate::ui::para_text(
                &crate::i18n::lit(
                    "Reports, display, print and export only. Voucher entry is not shown at this level.",
                ),
                crate::theme::TEXT_META,
                ink,
            ));
        });
    });
    crate::ui::a11y::name(
        ui,
        &response,
        egui::Role::Status,
        "auditor read-only banner",
    );
    ui.add_space(12.0);
}

/// The banner above every screen of a company open for reading only, because its file or folder
/// cannot be written (round s111).
fn read_only_banner(ui: &mut egui::Ui) {
    use crate::ui::note::{NoteKind, note_with_icon};
    let response = note_with_icon(ui, NoteKind::Warn, crate::ui::icon::Icon::Eye, |ui, ink| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                egui::RichText::new(crate::i18n::t("readonly.title"))
                    .font(crate::ui::bold_font(ui, crate::theme::TEXT_META))
                    .color(ink),
            );
            ui.label(crate::ui::para_text(
                &crate::i18n::t("readonly.text"),
                crate::theme::TEXT_META,
                ink,
            ));
        });
    });
    crate::ui::a11y::name(
        ui,
        &response,
        egui::Role::Status,
        "company read-only banner",
    );
    ui.add_space(12.0);
}

/// How long a toast stays, in seconds (the mock's is 2.6; ours reads a little longer).
const TOAST_SECONDS: f64 = 6.0;

/// The keys that open a company's screens, with what each opens: with no company open they
/// answer with a toast instead of doing nothing.
const COMPANY_KEYS: [(Key, &str, &str); 10] = [
    (Key::F4, "F4", "Contra"),
    (Key::F5, "F5", "Payment"),
    (Key::F6, "F6", "Receipt"),
    (Key::F7, "F7", "Journal"),
    (Key::F8, "F8", "Sales"),
    (Key::F9, "F9", "Purchase"),
    (Key::D, "D", "Day book"),
    (Key::B, "B", "Balance sheet"),
    (Key::M, "M", "Masters"),
    (Key::G, "G", "GST returns"),
];

impl Shell {
    /// Takes the open company's own keyboard preset (round s35). A name no preset has is said,
    /// not guessed, and the keys stay as they are.
    fn follow_company_keys(&mut self) {
        keymap::follow_company(&mut self.keymap, self.app_ctx.books.as_ref());
        if let Some(b) = self.app_ctx.books.as_ref()
            && let Err(e) = keymap::preset(keymap::company_preset(&b.company))
        {
            self.notice = Some(e.to_string());
        }
    }

    /// A shell with one tab showing `root`, in the light theme, with the full sidebar.
    #[must_use]
    pub fn new(root: Box<dyn Screen>) -> Self {
        let (keymap, notice) = match keymap::try_classic() {
            Ok(keymap) => (keymap, None),
            Err(e) => (
                Keymap::unbound("none"),
                Some(format!(
                    "The key map could not be read, so the palette keys do not work: {e}"
                )),
            ),
        };
        let catalog = load_catalog();
        let tr = catalog.tr(FALLBACK);
        let app_ctx = AppCtx {
            tr: tr.clone(),
            ..AppCtx::default()
        };
        Self {
            tabs: Tabs::new(root),
            app_ctx,
            theme: ThemeKind::default(),
            theme_choice: ThemeChoice::default(),
            catalog,
            tr,
            applied_theme: None,
            screen_area: None,
            regions: Regions::default(),
            rail: false,
            books_seen: submit::change_count(),
            keeper: keeper::Watch::default(),
            look: stand::Look::default(),
            books_ticket: None,
            books_problem: None,
            pending_motion: None,
            motion_toggle: false,
            ai_ticket: None,
            ai_reading: false,
            lock_ticket: None,
            permits_ticket: None,
            keymap,
            palette: Palette::new(),
            burst: burst::Burst::default(),
            search: PaletteSearch::new(),
            notice,
            notice_action: None,
            last_voucher: None,
            voucher_question: None,
            credit_question: None,
            notice_born: None,
        }
    }

    /// The command palette.
    #[must_use]
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// The command palette, mutably (to type into it from outside a frame).
    pub fn palette_mut(&mut self) -> &mut Palette {
        &mut self.palette
    }

    /// Why the last pick or chip opened nothing, when it did not.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// The label of the toast's action button, when the notice offers one.
    #[must_use]
    pub fn notice_action(&self) -> Option<&str> {
        self.notice_action.as_ref().map(|(label, _)| label.as_str())
    }

    /// Whether the sidebar is the 60 px rail.
    #[must_use]
    pub fn rail(&self) -> bool {
        self.rail
    }

    /// The sidebar entry selected for the screen on top of the active stack, if one names it.
    #[must_use]
    pub fn selected_sidebar(&self) -> Option<&'static str> {
        let title = self.tabs.active_stack()?.top_sidebar_title(&self.tr);
        sidebar::selected_label(&title, &self.tr)
    }

    /// Opens the palette for `action` (open-palette or switch-palette) with today's rows.
    fn open_palette(&mut self, action: Action) {
        let mut entries = palette_rows(&self.keymap);
        // The row is found by each language's own name and by the English names ("hindi").
        let languages = self.catalog.languages().into_iter().map(|l| l.name);
        let words = ["Language", "Hindi", "English"].map(str::to_owned);
        entries.push(
            PaletteEntry::new(
                PaletteTarget::Setting(LANGUAGE_SETTING.to_owned()),
                self.tr.t("palette.language"),
            )
            .with_aliases(words.into_iter().chain(languages)),
        );
        entries.extend(navigate::screen_entries(self.app_ctx.books.as_ref()));
        self.palette.set_entries(entries);
        if self.palette.open_for(action) {
            self.notice = None;
        }
    }

    /// Reads the palette chords; with the palette open, draws it, takes its keys and opens the
    /// pick. Runs before the screen so the screen never sees a key meant for the palette.
    fn palette_frame(&mut self, ui: &mut egui::Ui) {
        if !self.palette.is_open() {
            let wanted = ui.input_mut(|i| {
                if self.keymap.consume_action(i, Action::SwitchPalette) {
                    Some(Action::SwitchPalette)
                } else if self.keymap.consume_action(i, Action::OpenPalette) {
                    Some(Action::OpenPalette)
                } else {
                    None
                }
            });
            let asked = PALETTE_WANTED.swap(false, Ordering::SeqCst);
            match (wanted, asked) {
                (Some(action), _) => self.open_palette(action),
                (None, true) => self.open_palette(Action::OpenPalette),
                (None, false) => return,
            }
        }
        let ready = Palette::has_keyboard(ui.ctx());
        self.burst.wait_unless(ready, ui.ctx());
        self.search
            .tick(&mut self.palette, self.app_ctx.api.as_ref());
        if self.search.is_pending() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let choice = self.palette_panel(ui);
        // Nothing typed into the palette is passed to the screen under it, which may be holding
        // keys for its next field.
        ui.input_mut(|i| i.events.retain(|e| !crate::ui::form::is_typing(e)));
        if let Some(choice) = choice {
            self.pick(&choice);
        }
    }

    /// Draws the open palette as the mock does (`design/mock-v2/index.html:273-274`): a scrim over
    /// the window, which closes the palette when clicked, and the panel at
    /// [`crate::palette::palette_rect`] with the strong border, the large radius and the overlay
    /// shadow. Returns the palette's choice this frame.
    fn palette_panel(&mut self, ui: &egui::Ui) -> Option<crate::palette::PaletteChoice> {
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();
        let kind = crate::ui::kind(ui);
        let t = crate::ui::tokens(ui);
        let scrim_id = egui::Id::unique("ledgerly-palette-scrim");
        let panel_id = egui::Id::unique("ledgerly-palette");
        crate::ui::ask::over_everything(&ctx, scrim_id, panel_id);
        let scrim_clicked = egui::Area::new(scrim_id)
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(&ctx, |ui| {
                // A click catcher, not a control: it is not focusable, so Tab never stops on it.
                let (rect, response) = ui.allocate_exact_size(screen.size(), egui::Sense::CLICK);
                ui.painter().rect_filled(rect, 0.0, theme::scrim(kind));
                response.clicked()
            })
            .inner;
        let rect = crate::palette::palette_rect(screen);
        let choice = egui::Area::new(panel_id)
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(&ctx, |ui| {
                ui.set_max_height(rect.height());
                egui::Frame::new()
                    .fill(t.surface_3)
                    .stroke(egui::Stroke::new(
                        theme::border_width(kind),
                        t.border_strong,
                    ))
                    .corner_radius(theme::RADIUS_L)
                    .shadow(theme::shadow_2(kind))
                    .show(ui, |ui| {
                        ui.set_width(rect.width());
                        self.palette.set_tr(&self.tr);
                        self.palette.ui(ui)
                    })
                    .inner
            })
            .inner;
        if scrim_clicked && choice.is_none() {
            self.palette.close();
        }
        choice
    }

    /// Switches to the next loaded language (the palette's language row).
    fn next_language(&mut self) {
        let codes: Vec<String> = self
            .catalog
            .languages()
            .into_iter()
            .map(|l| l.code)
            .collect();
        let at = codes
            .iter()
            .position(|code| code == self.tr.code())
            .unwrap_or(0);
        if let Some(code) = codes.get((at + 1) % codes.len().max(1)).cloned() {
            self.set_language(&code);
            let name = self
                .catalog
                .languages()
                .into_iter()
                .find(|l| l.code == code)
                .map_or_else(String::new, |l| l.name);
            let kept = self
                .app_ctx
                .recent_dir
                .as_deref()
                .map_or(Ok(()), |dir| crate::language_pref::save(dir, &code));
            self.notice = Some(match kept {
                Ok(()) => self.tr.tf("chrome.language_switched", &[("name", &name)]),
                Err(why) => self.tr.tf("s110.ui.language_not_kept", &[("why", &why)]),
            });
        }
    }

    /// Runs a palette pick: a screen opens in the active tab, a shell command runs, and an
    /// assistant request says it is not connected yet.
    fn pick(&mut self, choice: &PaletteChoice) {
        match &choice.target {
            PaletteTarget::Command(action) => self.pick_command(*action, choice),
            PaletteTarget::Run(RunCommand::SwitchTheme) => self.run_shell_cmd(ChromeCmd::CycleTheme),
            PaletteTarget::Run(RunCommand::ReduceMotion) => self.toggle_reduce_motion(),
            PaletteTarget::Run(RunCommand::CollapseSideBar) => {
                self.run_shell_cmd(ChromeCmd::ToggleRail);
            }
            PaletteTarget::Setting(name) if name == LANGUAGE_SETTING => self.next_language(),
            PaletteTarget::AiIntent(name) => {
                self.notice = Some(format!(
                    "Not supported yet: the assistant request \"{name}\" (the assistant is not \
                     connected to the app yet)."
                ));
            }
            PaletteTarget::Run(
                RunCommand::ReadBillPhoto
                | RunCommand::ImportBankStatement
                | RunCommand::ImportGstr2b
                | RunCommand::BackUpNow
                | RunCommand::CheckForUpdates,
            )
            | PaletteTarget::Report(_)
            | PaletteTarget::Master(_)
            | PaletteTarget::Voucher(_)
            | PaletteTarget::Setting(_)
            // A fill never leaves the palette; were one to, opening it says why it cannot.
            | PaletteTarget::Fill(_) => self.open_in_tab(&choice.target, choice.mode),
        }
    }

    /// A command pick: the shell's own commands run here, a command with a screen opens it, and
    /// any other command says it is not available (the palette does not list those).
    fn pick_command(&mut self, action: Action, choice: &PaletteChoice) {
        match action {
            Action::NewTab => self.run_shell_cmd(ChromeCmd::NewTab),
            Action::CloseTab => self.run_shell_cmd(ChromeCmd::CloseActiveTab),
            Action::Back => self.run_shell_cmd(ChromeCmd::Back),
            Action::OpenPalette | Action::SwitchPalette => self.open_palette(action),
            other @ (Action::NewContra
            | Action::NewPayment
            | Action::NewReceipt
            | Action::NewJournal
            | Action::NewSales
            | Action::Help
            | Action::NewPurchase
            | Action::NewCreditNote
            | Action::NewDebitNote
            | Action::NewStockJournal
            | Action::NewDeliveryNote
            | Action::NewReceiptNote
            | Action::NewRejectionIn
            | Action::NewRejectionOut
            | Action::NewPhysicalStock
            | Action::NewSalesOrder
            | Action::NewPurchaseOrder
            | Action::OtherVouchers
            | Action::ChangePeriod
            | Action::SwitchCompany
            | Action::CompanyFeatures
            | Action::Configure
            | Action::Save
            | Action::CreateMaster
            | Action::AlterMaster
            | Action::MoreDetails
            | Action::DeleteLine
            | Action::SwitchSide
            | Action::DeleteVoucher
            | Action::CancelVoucher
            | Action::DuplicateVoucher
            | Action::InsertVoucher
            | Action::AddVoucher
            | Action::Undo
            | Action::ToggleDetail
            | Action::Print
            | Action::Export
            | Action::Email
            | Action::ImportFile
            | Action::NextRegion
            | Action::ScrollLeft
            | Action::ScrollRight) => match sidebar::command_route(other) {
                CommandRoute::Screen => self.open_in_tab(&choice.target, choice.mode),
                CommandRoute::Shell | CommandRoute::Hidden => {
                    self.notice = Some(format!(
                        "\"{}\" is not available from the palette.",
                        other.label()
                    ));
                }
            },
        }
    }

    /// Runs a shell command that the palette picked, clearing the notice first.
    /// Turns Reduce motion over on the next frame, where the context is (s28).
    fn toggle_reduce_motion(&mut self) {
        self.notice = None;
        self.motion_toggle = true;
    }

    fn run_shell_cmd(&mut self, cmd: ChromeCmd) {
        self.notice = None;
        self.run_cmd(cmd);
    }

    /// Opens `target` in the active tab: on top of the stack for [`PaletteMode::OnTop`], in place
    /// of the top screen for [`PaletteMode::Replace`]. Nothing changes when it cannot open; the
    /// reason goes to the notice.
    fn open_in_tab(&mut self, target: &PaletteTarget, mode: PaletteMode) {
        match sidebar::screen_for(target, &self.app_ctx) {
            Ok(screen) => {
                if let Some(stack) = self.tabs.active_stack_mut() {
                    stack.open_screen(screen, mode);
                }
                self.notice = None;
            }
            Err(e) => self.refuse(&e, asked_name(target)),
        }
    }

    /// Opens `target` at its place in the active tab: the screens above the root close, and the
    /// target opens on the root (or takes its place when it is Home, the root's own screen).
    /// Nothing changes when it cannot open; the reason goes to the notice.
    fn locate(&mut self, target: &PaletteTarget) {
        match sidebar::screen_for(target, &self.app_ctx) {
            Ok(screen) => {
                let home = *target == PaletteTarget::Report(navigate::HOME_KEY.to_owned());
                if let Some(stack) = self.tabs.active_stack_mut() {
                    stack.locate(screen, home);
                }
                self.notice = None;
            }
            Err(e) => self.refuse(&e, asked_name(target)),
        }
    }

    /// Shows why a screen did not open. With no company open, a screen that needs one says so in
    /// plain words and offers the setup wizard.
    fn refuse(&mut self, e: &navigate::NavError, asked: &str) {
        if self.app_ctx.api.is_some() {
            self.notice = Some(e.to_string());
            return;
        }
        match e {
            navigate::NavError::NoCompanyOpen(screen) => {
                self.say_need_company(format!(
                    "{screen} needs a company. Create or open one first."
                ));
            }
            navigate::NavError::NoCompany => {
                self.say_need_company(format!(
                    "{asked} needs a company. Create or open one first."
                ));
            }
            other @ (navigate::NavError::BadKey(_)
            | navigate::NavError::Unsupported { .. }
            | navigate::NavError::VoucherNotFound(_)
            | navigate::NavError::Period(_)
            | navigate::NavError::NotNavigation
            | navigate::NavError::Setup) => self.notice = Some(other.to_string()),
        }
    }

    /// Why the books could not be read after the last fetch, or `None` when they were read (or
    /// no company is open). Screens show no figure while this is set.
    #[must_use]
    pub fn books_problem(&self) -> Option<&str> {
        self.books_problem.as_deref()
    }

    /// Takes the voucher kinds the signed-in user's level may not enter once the worker has read
    /// them ([`crate::permits`]); with no company open nothing is hidden.
    fn poll_permits(&mut self) {
        if self.app_ctx.api.is_none() {
            crate::permits::set_refused(crate::permits::Refused::default());
        }
        if let Some(ticket) = self.permits_ticket.as_mut() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => {}
                Poll::Ready(refused) => {
                    self.permits_ticket = None;
                    crate::permits::set_refused(refused);
                }
                Poll::Lost => {
                    self.permits_ticket = None;
                    crate::permits::set_refused(crate::permits::Refused::default());
                }
            }
        }
    }

    /// Queues the reads of the open company's books, AI tier, lock date and permits. A company
    /// just handed over (`hand_over` marks it opening) has no known tier until this read
    /// answers; a save in an open company keeps the tier it shows.
    fn queue_reads(&mut self) {
        self.books_ticket = self.app_ctx.api.as_ref().map(submit::fetch_books);
        self.ai_ticket = self.app_ctx.api.as_ref().map(submit::fetch_ai_tier);
        self.lock_ticket = self.app_ctx.api.as_ref().map(submit::fetch_lock_date);
        self.permits_ticket = self.app_ctx.api.as_ref().map(crate::permits::fetch);
        if self.app_ctx.opening.is_some() {
            // The books of the company before say nothing about this one's file.
            self.app_ctx.books_at = None;
            self.ai_reading = self.ai_ticket.is_some();
        }
    }

    /// Keeps `AppCtx::books` current without blocking the UI thread: when a company was opened
    /// or a command saved a change, a read of the books is queued on the worker, and the copy is
    /// taken from its ticket once it arrives. A change that arrives while a read is running
    /// replaces that read, so the books never show an older state than the last change.
    pub fn sync_books(&mut self) {
        let count = submit::change_count();
        if count != self.books_seen {
            self.books_seen = count;
            self.books_problem = None;
            self.queue_reads();
            if self.books_ticket.is_none() {
                self.app_ctx.books = None;
                self.app_ctx.ai_tier = None;
                self.app_ctx.lock_date = None;
                self.app_ctx.opening = None;
            }
        }
        // A worker put into the context without a change note still gets its books.
        if self.books_ticket.is_none()
            && self.app_ctx.books.is_none()
            && self.books_problem.is_none()
        {
            self.queue_reads();
        }
        self.poll_permits();
        if let Some(ticket) = self.lock_ticket.as_mut() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => {}
                Poll::Ready(lock) => {
                    self.lock_ticket = None;
                    self.app_ctx.lock_date = lock;
                }
                Poll::Lost => {
                    self.lock_ticket = None;
                    self.app_ctx.lock_date = None;
                }
            }
        }
        if let Some(ticket) = self.ai_ticket.as_mut() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => {}
                Poll::Ready(Ok(tier)) => {
                    self.ai_ticket = None;
                    self.app_ctx.ai_tier = tier;
                }
                Poll::Ready(Err(reason)) => {
                    self.ai_ticket = None;
                    tracing::warn!("the AI tier could not be read: {reason}");
                    self.app_ctx.ai_tier = None;
                }
                Poll::Lost => {
                    self.ai_ticket = None;
                    self.app_ctx.ai_tier = None;
                }
            }
        }
        if self.ai_ticket.is_none() {
            self.ai_reading = false;
        }
        let Some(ticket) = self.books_ticket.as_mut() else {
            return;
        };
        let Some(reply) = submit::settle_books(ticket) else {
            return;
        };
        self.books_ticket = None;
        // From here the chip reads the books, or says no company is open when they could not be
        // read; the name the opener gave is not needed any more.
        self.app_ctx.opening = None;
        match reply {
            BooksReply::Loaded(books, at) => {
                self.app_ctx.books_at = Some(at);
                self.app_ctx.books = Some(*books);
                self.app_ctx.books_serial = self.app_ctx.books_serial.wrapping_add(1);
                self.books_problem = None;
                self.follow_company_keys();
            }
            BooksReply::Unsupported(u) => {
                self.app_ctx.books = None;
                self.books_problem = Some(format!("{}: {}", u.what, u.reason));
            }
            BooksReply::Failed(reason) => {
                self.app_ctx.books = None;
                self.books_problem = Some(reason);
            }
        }
    }

    /// A shell with the welcome screen as its only screen.
    #[must_use]
    pub fn with_welcome() -> Self {
        Self::new(Box::new(WelcomeScreen::default()))
    }

    /// The shell the app starts with: one tab, no company open.
    #[must_use]
    pub fn cold_start() -> Self {
        Self::new(Box::new(SetupScreen::default()))
    }

    /// The shell the real app starts with: the Start screen when the list in `recent_dir` has
    /// companies, otherwise company setup. Companies opened from setup are recorded in the list.
    /// A list that cannot be read is treated as no list.
    #[must_use]
    pub fn cold_start_with_recent(recent_dir: Option<std::path::PathBuf>) -> Self {
        let Some(dir) = recent_dir else {
            return Self::cold_start();
        };
        let mut shell = match crate::recent::load(&dir) {
            Ok(entries) if !entries.is_empty() => Self::new(Box::new(
                crate::screens::start::StartScreen::new(dir.clone(), entries)
                    .with_group_folder(crate::recent::data_folder()),
            )),
            Ok(_) | Err(_) => Self::new(Box::new(
                SetupScreen::default().with_recent_dir(dir.clone()),
            )),
        };
        // The kept Reduce motion choice; a file that cannot be read leaves it off and says so.
        match crate::motion_pref::load(&dir) {
            Ok(reduce) => shell.pending_motion = Some(reduce),
            Err(why) => shell.notice = Some(why),
        }
        match crate::theme_pref::load(&dir) {
            Ok(choice) => {
                shell.theme_choice = choice;
                shell.theme = choice.drawn(None);
            }
            Err(why) => shell.notice = Some(why),
        }
        match crate::language_pref::load(&dir) {
            Ok(Some(code)) => shell.set_language(&code),
            Ok(None) => {}
            Err(why) => shell.notice = Some(why),
        }
        shell.app_ctx.recent_dir = Some(dir);
        shell
    }

    /// The language the screens draw in: its code, such as `en` or `hi`.
    #[must_use]
    pub fn language(&self) -> &str {
        self.tr.code()
    }

    /// Chooses the language, from the loaded translation files. The screens draw in it from the
    /// next frame, with no restart. A code that is not loaded leaves the language as it was.
    pub fn set_language(&mut self, code: &str) {
        if self.catalog.has(code) {
            self.tr = self.catalog.tr(code);
            self.app_ctx.tr = self.tr.clone();
        }
    }

    /// The strings in the language in use.
    #[must_use]
    pub fn tr(&self) -> &Tr {
        &self.tr
    }

    /// Chooses the theme; it is applied on the next frame.
    pub fn set_theme(&mut self, theme: ThemeKind) {
        self.theme = theme;
        self.theme_choice = theme.into();
    }

    /// Chooses what the theme menu offers and keeps it for this person.
    pub fn choose_theme(&mut self, choice: ThemeChoice) {
        self.theme_choice = choice;
        if choice != ThemeChoice::System {
            self.theme = choice.drawn(None);
        }
        if let Some(dir) = self.app_ctx.recent_dir.as_deref()
            && let Err(why) = crate::theme_pref::save(dir, choice)
        {
            self.notice = Some(why);
        }
    }

    /// The theme in use.
    #[must_use]
    pub fn theme(&self) -> ThemeKind {
        self.theme
    }

    /// The tabs and their stacks.
    #[must_use]
    pub fn tabs(&self) -> &Tabs {
        &self.tabs
    }

    /// The tabs and their stacks, mutably (to open a screen from outside a frame).
    pub fn tabs_mut(&mut self) -> &mut Tabs {
        &mut self.tabs
    }

    /// The label of the row under the cursor of the active tab's top screen
    /// ([`crate::Screen::cursor_label`]); the screenshot harness reads it.
    #[must_use]
    pub fn top_cursor_label(&self) -> Option<String> {
        self.tabs
            .active_stack()
            .and_then(|stack| stack.top_cursor_label(&self.app_ctx))
    }

    /// The key bar name of the active tab's top screen.
    #[must_use]
    pub fn top_key_bar_name(&self) -> String {
        self.tabs
            .active_stack()
            .map_or_default(|stack| stack.top_key_bar_name(&self.tr))
    }

    /// The context handed to screens.
    pub fn app_ctx_mut(&mut self) -> &mut AppCtx {
        &mut self.app_ctx
    }

    /// Draws the stage (`#stage{padding:18px 24px 40px}` on the `--bg` paper): the tab strip
    /// once a second tab is open, breadcrumbs below the root, then the top screen, whose action
    /// is applied to its stack.
    fn stage(&mut self, ui: &mut egui::Ui, trail: &[String], t: &Tokens) -> Vec<ChromeCmd> {
        let mut cmds = Vec::new();
        let mut screen_action = ScreenAction::Stay;
        let stage = egui::Frame::NONE.fill(t.bg).inner_margin(egui::Margin {
            left: 24,
            right: 24,
            top: 18,
            bottom: 0,
        });
        egui::CentralPanel::default().frame(stage).show(ui, |ui| {
            // A screen's scroll bar runs in the page's right margin, never over its figures.
            ui.spacing_mut().scroll.bar_outer_margin = -SCROLL_GUTTER;
            // A wide window centres the content at its widest (UX review F-19).
            let full = ui.available_rect_before_wrap();
            if full.width() > theme::CONTENT_MAX_W {
                let side = (full.width() - theme::CONTENT_MAX_W) / 2.0;
                let rect = egui::Rect::from_min_max(
                    egui::pos2(full.left() + side, full.top()),
                    egui::pos2(full.right() - side, full.bottom()),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                screen_action = self.stage_content(&mut child, trail, t, &mut cmds);
                ui.allocate_rect(full, egui::Sense::hover());
            } else {
                screen_action = self.stage_content(ui, trail, t, &mut cmds);
            }
        });
        if let Some(stack) = self.tabs.active_stack_mut() {
            stack.apply(screen_action);
        }
        if std::mem::take(&mut self.app_ctx.reset_to_home) {
            self.tabs = Tabs::new_for(Box::new(GatewayScreen::new()), self.app_ctx.company_epoch());
        }
        // A company opened during this frame: close every screen of the old one now, before
        // anything else draws (F-01).
        self.scope_to_company();
        cmds
    }

    /// The stage's content in `ui`: the tab strip, breadcrumbs, the auditor banner and the top
    /// screen. Returns what the screen asked for.
    fn stage_content(
        &mut self,
        ui: &mut egui::Ui,
        trail: &[String],
        t: &Tokens,
        cmds: &mut Vec<ChromeCmd>,
    ) -> ScreenAction {
        let mut screen_action = ScreenAction::Stay;
        {
            // The mock has one page and no tab strip.
            if self.tabs.len() > 1 {
                cmds.extend(chrome::tab_strip(ui, &self.tabs, t, &self.tr));
            }
            // The root screen has no breadcrumbs (`phead(null, ..)` on Home in the mock).
            let top = self.tabs.active_stack_mut().and_then(ScreenStack::top_mut);
            if trail.len() > 1 && top.as_ref().is_none_or(|s| s.shows_breadcrumbs()) {
                cmds.extend(chrome::breadcrumbs(ui, trail, t));
            }
            if let Some(user) = self
                .app_ctx
                .signed_in
                .as_ref()
                .filter(|u| u.level == ledgerly_api::security::AUDITOR)
            {
                auditor_banner(ui, &user.name);
            }
            let api = self.app_ctx.api.as_ref();
            if api.is_some_and(crate::worker::ApiWorker::read_only) {
                read_only_banner(ui);
            }
            let lost = self.app_ctx.joined.as_ref().and_then(|j| j.lost.clone());
            if lost.as_deref().is_some_and(|time| keeper::banner(ui, time)) {
                self.keeper.now();
            }
            let sign_in = self
                .app_ctx
                .joined
                .as_ref()
                .and_then(|j| j.sign_in.as_deref());
            if let Some(time) = sign_in {
                keeper::sign_in_banner(ui, time);
            }
            if let Some(screen) = top {
                crate::i18n::set_current(&self.app_ctx.tr);
                self.screen_area = Some(ui.available_rect_before_wrap());
                self.regions.enter(ui.ctx(), Region::Content);
                screen_action = screen.ui(ui, &mut self.app_ctx);
            }
            if lost.is_some() && keeper::again_key(ui) {
                self.keeper.now();
            }
        }
        screen_action
    }

    /// What the top bar waits on this frame; `opening_file` says the top screen is opening a
    /// company file.
    fn waits(&self, opening_file: bool) -> topbar::Waits {
        // The mock's top bar on setup shows one "New company" chip (index.html:893-896). With a
        // company open or opening the chips are that company's, as they are everywhere else.
        let setting_up = self.app_ctx.api.is_none()
            && !opening_file
            && self
                .tabs
                .active_stack()
                .is_some_and(|stack| stack.top_title(&self.tr) == self.tr.t("setup.title"));
        topbar::Waits {
            setting_up,
            opening_file,
            // A company opening whose tier is not known yet has no tier to show.
            ai_reading: self.ai_reading
                || (self.app_ctx.opening.is_some() && self.app_ctx.ai_tier.is_none()),
            group: self.tabs.active_stack().and_then(ScreenStack::top_group),
        }
    }

    /// The company boundary (UX review F-01): every screen is stamped with the company it was
    /// opened under, and none stamped for another company stays open or is drawn. When the open
    /// company changed, every tab is cut to the new company's screens, with its Home at the root
    /// of the active tab ([`Tabs::rescope`]). Runs before each frame draws, and again right
    /// after the screen that opened a company has drawn.
    fn scope_to_company(&mut self) {
        let epoch = self.app_ctx.company_epoch();
        if self.tabs.epoch() == epoch
            && self
                .tabs
                .active_stack()
                .is_some_and(|stack| stack.stamps().iter().all(|s| *s == epoch))
        {
            return;
        }
        let has_company = self.app_ctx.api.is_some();
        let changed = self.tabs.rescope(epoch, || -> Box<dyn Screen> {
            if has_company {
                Box::new(GatewayScreen::new())
            } else {
                Box::new(SetupScreen::default())
            }
        });
        if changed {
            self.palette.close();
            self.forget_voucher_note();
            self.voucher_question = None;
            self.credit_question = None;
        }
    }

    /// Draws one frame into `ui`: the top bar, the key bar, the sidebar, the tab strip and
    /// breadcrumbs, the palette, the top screen of the active tab, then key handling.
    #[expect(
        clippy::too_many_lines,
        reason = "one frame in drawing order: the company boundary, the chrome, the screen and the keys"
    )]
    pub fn show(&mut self, ui: &mut egui::Ui) {
        crate::i18n::set_current(&self.tr);
        let saving = self.app_ctx.api.as_ref().is_some_and(ApiWorker::is_saving);
        self.burst.begin(ui.ctx(), saving);
        if self.theme_choice == ThemeChoice::System {
            let dark = ui.ctx().system_theme().map(|t| t == egui::Theme::Dark);
            self.theme = self.theme_choice.drawn(dark);
        }
        if self.applied_theme != Some(self.theme) {
            theme::apply(ui.ctx(), self.theme);
            self.applied_theme = Some(self.theme);
        }
        self.sync_books_and_motion(ui.ctx());
        // Never draw a screen of another company, whatever opened it (F-01).
        self.scope_to_company();
        self.region_keys(ui.ctx());
        let tab_from = self.tab_from_screen(ui.ctx());
        let t = theme::tokens(self.theme);
        let trail = self
            .tabs
            .active_stack()
            .map_or_default(|stack| stack.breadcrumbs(&self.tr));
        let tab = self.tabs.active_index();
        self.look.tick(ui.ctx(), &self.app_ctx, (tab, &trail));
        let can_go_back = trail.len() > 1;
        let top = self.tabs.active_stack_mut().and_then(ScreenStack::top_mut);
        // While the top screen opens a company file, its own keys do not work (UX review F-28).
        let opening_file = top.as_ref().is_some_and(|screen| screen.opening_company());
        let on_voucher = !opening_file
            && self.voucher_question.is_none()
            && self.app_ctx.api.is_some()
            && top
                .as_ref()
                .is_some_and(|screen| screen.voucher_under_cursor().is_some());
        let keys = if opening_file {
            Vec::new()
        } else if let Some(asked) = self
            .voucher_question
            .as_ref()
            .and_then(|question| question.keys(&self.tr))
        {
            asked
        } else if self.credit_question.is_some() {
            credit_question::keys(&self.tr)
        } else {
            top.map_or_default(|screen| screen.keys(&self.tr))
        };
        let held = chrome::Held::of(ui.input(|i| i.modifiers));
        let (context, hints) = if let (Some(held), false) = (held, self.palette.is_open()) {
            let listed = chrome::held_hints(&self.keymap, held, &keys, on_voucher, &self.tr);
            (String::new(), listed)
        } else if self.palette.is_open() {
            chrome::palette_key_bar(&self.palette.key_hints())
        } else {
            let name = if opening_file {
                self.tr.t("chrome.opening_company")
            } else {
                self.tabs
                    .active_stack()
                    .map_or_default(|stack| stack.top_key_bar_name(&self.tr))
            };
            (name, chrome::key_hints_in(&keys, can_go_back, &self.tr))
        };
        // Below 1024 points wide the sidebar is the icon rail, whatever Ctrl+\ chose, so the
        // screen keeps its width (UX review F-18).
        let rail = self.rail || ui.available_width() < NARROW_WINDOW_W;
        let selected = self.selected_sidebar();
        let waits = self.waits(opening_file);
        let mut cmds = Vec::new();
        self.regions.enter(ui.ctx(), Region::TopBar);
        let top_bar = egui::Panel::top("topbar")
            .exact_size(TOP_BAR_HEIGHT)
            .frame(panel_frame(&t, egui::Margin::symmetric(12, 0)))
            .show(ui, |ui| {
                cmds.extend(topbar::top_bar(
                    ui,
                    &self.app_ctx,
                    navigate::today(),
                    (self.theme, self.theme_choice),
                    &waits,
                    &t,
                ));
            });
        egui::Panel::bottom("keys")
            .exact_size(KEY_BAR_HEIGHT)
            .frame(panel_frame(&t, egui::Margin::symmetric(12, 0)))
            .show(ui, |ui| {
                chrome::key_bar(ui, &context, &hints, held, &t, &self.tr);
            });
        let width = if rail {
            sidebar::RAIL_WIDTH
        } else {
            sidebar::WIDTH
        };
        self.regions.top_bar = Some(top_bar.response.rect);
        self.regions.enter(ui.ctx(), Region::Sidebar);
        let side = egui::Panel::left("sidebar")
            .exact_size(width)
            .frame(panel_frame(&t, egui::Margin::same(8)))
            .show(ui, |ui| {
                cmds.extend(sidebar::sidebar(
                    ui,
                    rail,
                    selected,
                    sidebar::OpenCompany {
                        none: self.app_ctx.api.is_none(),
                        kept: match &self.app_ctx.joined {
                            None => sidebar::Kept::Here,
                            // The mock's footer has no check while the keeper is lost or asks
                            // for a sign-in (`home.host-lost`, `home.host-sign-in`).
                            Some(j) if j.lost.is_none() && j.sign_in.is_none() => {
                                sidebar::Kept::Elsewhere
                            }
                            Some(_) => sidebar::Kept::Lost,
                        },
                        features: self.app_ctx.books.as_ref().map(|b| b.company.features),
                    },
                    &t,
                    &self.tr,
                ));
            });
        self.regions.sidebar = Some(side.response.rect);
        self.palette_frame(ui);
        if !self.palette.is_open() {
            self.voucher_question_frame(ui);
            if self.voucher_question.is_none() {
                self.credit_question_frame(ui);
            }
            if self.voucher_question.is_none() && self.credit_question.is_none() {
                self.list_voucher_keys(ui);
            }
        }

        self.regions.keep_keys(ui.ctx());
        cmds.extend(self.stage(ui, &trail, &t));
        cmds.extend(Self::key_cmds(ui, can_go_back, self.app_ctx.api.is_none()));
        cmds.extend(self.voucher_key_cmds(ui));
        cmds.extend(self.last_voucher_cmd(ui));
        self.take_voucher_note();
        cmds.extend(self.toast_frame(ui.ctx()));
        self.keep_tab_in_screen(ui.ctx(), tab_from);
        for cmd in cmds {
            self.run_cmd(cmd);
        }
    }

    /// The field Tab or Shift+Tab is leaving this frame, when it is a field of the top screen.
    fn tab_from_screen(&self, ctx: &egui::Context) -> Option<egui::Id> {
        if self.palette.is_open() || !ctx.input(|i| i.key_pressed(egui::Key::Tab)) {
            return None;
        }
        let area = self.screen_area?;
        let id = ctx.memory(egui::Memory::focused)?;
        ctx.read_response(id)
            .filter(|r| in_area(area, r))
            .map(|_| id)
    }

    /// The shell's Tab rule (UX review F-02): Tab moves between the fields of the screen and never
    /// falls out of it into the top bar, the sidebar or the tab strip, which are reached with the
    /// mouse or their own keys. A Tab that left the screen gives the keyboard back to the field it
    /// left; a form wraps on its own first ([`crate::ui::form`]).
    fn keep_tab_in_screen(&self, ctx: &egui::Context, from: Option<egui::Id>) {
        let (Some(from), Some(area)) = (from, self.screen_area) else {
            return;
        };
        let left = ctx
            .memory(egui::Memory::focused)
            .and_then(|now| ctx.read_response(now))
            .is_some_and(|r| !in_area(area, &r));
        if left {
            ctx.memory_mut(|m| m.request_focus(from));
        }
    }

    /// Takes the books' answer, tells the skeletons whether reading them failed (so none waits
    /// for ever), then applies a kept Reduce motion choice once and a toggle asked for from the
    /// palette (s28). A kept "on" stills the skeletons; "off" leaves the context's motion as it
    /// is (the snapshots fix the band's phase).
    fn sync_books_and_motion(&mut self, ctx: &egui::Context) {
        self.keeper.tick(ctx, &mut self.app_ctx);
        self.sync_books();
        if self.books_ticket.is_some() {
            crate::ui::skeleton::poll_repaint(ctx);
        }
        crate::ui::skeleton::note_books_problem(ctx, self.books_problem.is_some());
        if self.pending_motion.take() == Some(true) {
            crate::motion_pref::apply(ctx, true);
        }
        if std::mem::take(&mut self.motion_toggle) {
            let reduce = !crate::ui::skeleton::reduced(ctx);
            let kept = crate::motion_pref::set(ctx, self.app_ctx.recent_dir.as_deref(), reduce);
            self.notice = Some(match kept {
                Ok(()) if reduce => crate::i18n::t("motion.toast_on"),
                Ok(()) => crate::i18n::t("motion.toast_off"),
                Err(why) => crate::i18n::tf("motion.not_kept", &[("why", &why)]),
            });
        }
    }

    /// Reads Esc, Ctrl+T, Ctrl+W and Ctrl+\. Esc counts only if no screen consumed it this frame.
    fn key_cmds(ui: &egui::Ui, can_go_back: bool, no_company: bool) -> Vec<ChromeCmd> {
        let text_focused = ui.ctx().text_edit_focused();
        let mut cmds = Vec::new();
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::T) {
                cmds.push(ChromeCmd::NewTab);
            }
            if i.consume_key(Modifiers::COMMAND, Key::W) {
                cmds.push(ChromeCmd::CloseActiveTab);
            }
            if i.consume_key(Modifiers::COMMAND, Key::Backslash) {
                cmds.push(ChromeCmd::ToggleRail);
            }
            if can_go_back && i.consume_key(Modifiers::NONE, Key::Escape) {
                cmds.push(ChromeCmd::Back);
            }
        });
        // With no company open, a key that opens a company's screen answers instead of waiting.
        if no_company && !text_focused {
            for (key, name, what) in COMPANY_KEYS {
                if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                    cmds.push(ChromeCmd::NeedCompany(format!(
                        "{what} ({name}) needs a company. Create or open one first."
                    )));
                    break;
                }
            }
        }
        // `?` opens the keyboard map (the mock's key bar: "? all keys"), but not while a text
        // field has focus, where it is a typed character.
        if !text_focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Questionmark)) {
            cmds.push(ChromeCmd::OpenOnTop(crate::palette::PaletteTarget::Report(
                navigate::KEYS_KEY.to_owned(),
            )));
        }
        cmds
    }

    /// The keys that open a new voucher form from any screen of an open company: contra, journal,
    /// purchase, credit note and debit note, and Alt+O ([`Self::import_key_cmd`], which also
    /// works with no company open). Payment, receipt, sales and Other vouchers open the same way
    /// (round s110), except that some screens have those keys for a command of their own: a
    /// chord the screen's key list names ([`Screen::keys`]) is the screen's, and none of the four
    /// opens over a text field outside a voucher. Runs after the screen, so a screen that owns a
    /// chord (Home's F9) has already consumed it.
    fn voucher_key_cmds(&self, ui: &egui::Ui) -> Vec<ChromeCmd> {
        const OPENERS: [Action; 13] = [
            Action::NewContra,
            Action::NewStockJournal,
            Action::NewDeliveryNote,
            Action::NewReceiptNote,
            Action::NewRejectionIn,
            Action::NewRejectionOut,
            Action::NewPhysicalStock,
            Action::NewSalesOrder,
            Action::NewPurchaseOrder,
            Action::NewJournal,
            Action::NewPurchase,
            Action::NewCreditNote,
            Action::NewDebitNote,
        ];
        const UNLESS_CLAIMED: [Action; 4] = [
            Action::NewPayment,
            Action::NewReceipt,
            Action::NewSales,
            Action::OtherVouchers,
        ];
        let import = self.import_key_cmd(ui);
        if self.app_ctx.api.is_none() || self.palette.is_open() {
            return import.into_iter().collect();
        }
        let text_focused = ui.ctx().text_edit_focused();
        let mut cmds: Vec<ChromeCmd> = import.into_iter().collect();
        let on_switch = self
            .tabs
            .active_stack()
            .is_some_and(|stack| stack.top_title(&self.tr) == self.tr.lit("Switch company"));
        if !on_switch
            && ui.input_mut(|i| {
                self.keymap
                    .consume_action_outside_text(i, Action::SwitchCompany, text_focused)
            })
        {
            cmds.push(ChromeCmd::SwitchCompany);
        }
        // F11 (Features) and Alt+K (Company) open the company's details.
        if ui.input_mut(|i| {
            self.keymap
                .consume_action_outside_text(i, Action::CompanyFeatures, text_focused)
        }) {
            cmds.push(ChromeCmd::OpenOnTop(PaletteTarget::Report(
                navigate::COMPANY_KEY.to_owned(),
            )));
        }
        let on_a_voucher = self
            .tabs
            .active_stack()
            .is_some_and(ScreenStack::top_enters_vouchers);
        let free = |action: &Action| {
            let claimed = |stack: &ScreenStack| {
                self.keymap
                    .chords(*action)
                    .iter()
                    .any(|chord| stack.top_claims(&chord.to_string(), &self.tr))
            };
            on_a_voucher || !(text_focused || self.tabs.active_stack().is_some_and(claimed))
        };
        let more = UNLESS_CLAIMED.into_iter().filter(free);
        ui.input_mut(|i| {
            for action in OPENERS.into_iter().chain(more) {
                if !crate::permits::action_hidden(action)
                    && self
                        .keymap
                        .consume_action_outside_text(i, action, text_focused)
                {
                    cmds.push(ChromeCmd::OpenOnTop(PaletteTarget::Command(action)));
                    break;
                }
            }
        });
        cmds
    }

    /// The import-file key (Alt+O in both presets, [`Action::ImportFile`]) opens the import screen
    /// at the import from a file ("Alt+O (Import)",
    /// <https://help.tallysolutions.com/import-data-from-xml-or-json/>, read 2026-11-27). Runs
    /// after the screen. Alt+O is Import on every screen: the purchase's bill photo is Ctrl+Alt+O
    /// (index.html:2182), which this does not match. On the
    /// import screen itself the screen goes back to the file form ([`Screen::reopen`]).
    fn import_key_cmd(&self, ui: &egui::Ui) -> Option<ChromeCmd> {
        if self.palette.is_open() {
            return None;
        }
        let on_import = self
            .tabs
            .active_stack()
            .is_some_and(|stack| stack.top_title(&self.tr) == self.tr.t("import.title"));
        let pressed = ui.input_mut(|i| self.keymap.consume_action(i, Action::ImportFile));
        pressed.then(|| {
            if on_import {
                ChromeCmd::Reopen(Action::ImportFile)
            } else {
                ChromeCmd::OpenOnTop(PaletteTarget::Report(navigate::IMPORT_FILE_KEY.to_owned()))
            }
        })
    }

    fn run_cmd(&mut self, cmd: ChromeCmd) {
        match cmd {
            ChromeCmd::SelectTab(i) => {
                self.tabs.select(i);
            }
            ChromeCmd::CloseActiveTab => {
                self.tabs.close(self.tabs.active_index());
            }
            ChromeCmd::NewTab => {
                if self.app_ctx.api.is_some() {
                    self.tabs.open(Box::new(GatewayScreen::new()));
                } else {
                    self.tabs.open(Box::new(SetupScreen::default()));
                }
            }
            ChromeCmd::PopTo(depth) => {
                if let Some(stack) = self.tabs.active_stack_mut() {
                    stack.truncate_to(depth);
                }
            }
            ChromeCmd::Back => {
                if let Some(stack) = self.tabs.active_stack_mut() {
                    stack.pop();
                }
            }
            ChromeCmd::CycleTheme => self.choose_theme(self.theme.next().into()),
            ChromeCmd::SetTheme(choice) => self.choose_theme(choice),
            ChromeCmd::Reopen(action) => {
                if let Some(top) = self.tabs.active_stack_mut().and_then(ScreenStack::top_mut) {
                    let _went = top.reopen(action);
                }
            }
            ChromeCmd::OpenPalette => self.open_palette(Action::OpenPalette),
            ChromeCmd::ToggleRail => self.rail = !self.rail,
            ChromeCmd::OpenOnTop(target) => self.open_in_tab(&target, PaletteMode::OnTop),
            ChromeCmd::Locate(target) => self.locate(&target),
            ChromeCmd::Say(text) => self.notice = Some(text),
            ChromeCmd::NeedCompany(text) => self.say_need_company(text),
            ChromeCmd::ToSetup => self.go_to_setup(),
            ChromeCmd::SwitchCompany => self.open_switch(),
            ChromeCmd::OpenVoucher(id) => self.open_voucher(id),
        }
    }

    /// Opens the company switch (mock `start.switch`) on top of the active stack: the recent
    /// companies with the open one marked, and a way to create one. With no list kept, the notice
    /// says so and nothing opens.
    fn open_switch(&mut self) {
        let Some(dir) = self.app_ctx.recent_dir.clone() else {
            self.notice = Some(crate::i18n::lit(
                "There is no list of companies to switch to; open a file from the start screen.",
            ));
            return;
        };
        // Every company in the data folder, and the ones opened lately from elsewhere, A to Z.
        let folder = crate::recent::data_folder();
        match crate::recent::load(&dir)
            .map(|recent| crate::recent::switch_list(folder.as_deref(), recent))
        {
            Ok(entries) => {
                let open = self.app_ctx.company_file.clone();
                // The group companies of the data folder are listed under the companies.
                let screen = crate::screens::start::StartScreen::new(dir, entries)
                    .for_switch(open.as_deref())
                    .with_group_folder(folder.clone())
                    .with_folder(folder);
                if let Some(stack) = self.tabs.active_stack_mut() {
                    stack.open_screen(Box::new(screen), PaletteMode::OnTop);
                }
                self.notice = None;
            }
            Err(e) => {
                self.notice = Some(crate::i18n::tf(
                    "s23.switch.unreadable",
                    &[("error", &e.to_string())],
                ));
            }
        }
    }

    /// Shows `text` as a toast with the action that fixes it: the setup wizard.
    fn say_need_company(&mut self, text: String) {
        self.notice = Some(text);
        self.notice_born = None;
        self.notice_action = Some(("Create a company".to_owned(), ChromeCmd::ToSetup));
    }

    /// Takes the active tab back to its root and makes sure that root is the setup wizard.
    fn go_to_setup(&mut self) {
        if let Some(stack) = self.tabs.active_stack_mut() {
            stack.truncate_to(1);
            if stack.top_title(&self.tr) != self.tr.t("setup.title") {
                stack.replace(Box::new(SetupScreen::default()));
            }
        }
        self.notice = None;
    }

    /// Draws the notice as a toast, times it out, and returns what its action asked for.
    fn toast_frame(&mut self, ctx: &egui::Context) -> Option<ChromeCmd> {
        // "Payment needs a company" is not true any more once one is open.
        let asks_for_one = matches!(self.notice_action, Some((_, ChromeCmd::ToSetup)));
        if asks_for_one && self.app_ctx.api.is_some() {
            self.notice = None;
        }
        let Some(text) = self.notice.clone() else {
            self.notice_born = None;
            self.notice_action = None;
            return None;
        };
        let now = ctx.input(|i| i.time);
        let born = match &self.notice_born {
            Some((seen, born)) if *seen == text => *born,
            _ => {
                self.notice_born = Some((text.clone(), now));
                now
            }
        };
        if now - born > TOAST_SECONDS {
            self.notice = None;
            self.notice_action = None;
            self.notice_born = None;
            return None;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let label = self.notice_action.as_ref().map(|(label, _)| label.clone());
        let outcome = crate::ui::toast::toast(ctx, &text, label.as_deref());
        if outcome.hovered {
            // Reading or reaching for the toast keeps it: its time starts again when the pointer
            // leaves (UX review F-08).
            self.notice_born = Some((text, now));
        }
        if outcome.action {
            self.notice_action.take().map(|(_, cmd)| cmd)
        } else {
            None
        }
    }
}

/// A panel frame filled with the surface colour, with `margin` inside it.
fn panel_frame(t: &Tokens, margin: egui::Margin) -> egui::Frame {
    egui::Frame::NONE.fill(t.surface).inner_margin(margin)
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    /// The window is closing: the open company is closed, which takes its due scheduled backup
    /// (round s32).
    fn on_exit(&mut self) {
        if let Some(worker) = self.app_ctx.api.take() {
            crate::open_company::close_company(worker);
        }
    }
}

/// Opens the main window and runs the app until it is closed.
///
/// # Errors
/// Returns the windowing or graphics error eframe reports when the window cannot be created.
pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Ledgerly")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 520.0]),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "Ledgerly",
        options,
        Box::new(|_cc| {
            // The real window is the one place a native file dialog may open.
            crate::screens::setup::enable_system_dialogs();
            // And the one place the OS keychain is the key vault (used only with AI on).
            welcome::use_system_keychain();
            // And the one place the cloud transport is HTTPS (used only with AI on, on the cloud
            // tier).
            welcome::use_system_transport();
            // And the one place the OCR models folder is the user's own and the fetcher is real
            // (used only with AI on, and only when the person presses Download).
            if let Some(dir) = crate::recent::default_dir() {
                crate::ocr_setup::use_ocr_setup(crate::ocr_setup::OcrSetup::system(
                    dir.join("ocr-models"),
                ));
            }
            Ok(Box::new(Shell::cold_start_with_recent(
                crate::recent::default_dir(),
            )))
        }),
    )
}

/// What to call the screen a palette target asks for, in a refusal ("Contra needs a company").
fn asked_name(target: &PaletteTarget) -> &str {
    match target {
        PaletteTarget::Command(action) => match action {
            Action::NewContra => "Contra",
            Action::NewPayment => "Payment",
            Action::NewReceipt => "Receipt",
            Action::NewJournal => "Journal",
            Action::NewSales => "Sales",
            Action::NewPurchase => "Purchase",
            Action::NewCreditNote => "Credit note",
            Action::NewDebitNote => "Debit note",
            Action::NewStockJournal => "Stock journal",
            Action::NewDeliveryNote => "Delivery note",
            Action::NewReceiptNote => "Receipt note",
            Action::NewRejectionIn => "Rejection in",
            Action::NewRejectionOut => "Rejection out",
            Action::NewPhysicalStock => "Physical stock",
            Action::NewSalesOrder => "Sales order",
            Action::NewPurchaseOrder => "Purchase order",
            Action::OtherVouchers => "Other vouchers",
            other @ (Action::ChangePeriod
            | Action::SwitchCompany
            | Action::CompanyFeatures
            | Action::Configure
            | Action::Help
            | Action::Back
            | Action::OpenPalette
            | Action::SwitchPalette
            | Action::NewTab
            | Action::CloseTab
            | Action::Save
            | Action::CreateMaster
            | Action::AlterMaster
            | Action::MoreDetails
            | Action::DeleteLine
            | Action::SwitchSide
            | Action::DeleteVoucher
            | Action::CancelVoucher
            | Action::DuplicateVoucher
            | Action::InsertVoucher
            | Action::AddVoucher
            | Action::Undo
            | Action::ToggleDetail
            | Action::Print
            | Action::Export
            | Action::Email
            | Action::ImportFile
            | Action::NextRegion
            | Action::ScrollLeft
            | Action::ScrollRight) => other.label(),
        },
        PaletteTarget::Report(key) => {
            if key == navigate::BANK_RECON_KEY || key.starts_with("bank:") {
                "Bank reconciliation"
            } else {
                "That screen"
            }
        }
        PaletteTarget::Run(RunCommand::ImportBankStatement) => "Bank reconciliation",
        PaletteTarget::Run(RunCommand::ReadBillPhoto) => "Purchase bill",
        PaletteTarget::Run(RunCommand::ImportGstr2b) => "GST returns",
        PaletteTarget::Run(RunCommand::BackUpNow | RunCommand::CheckForUpdates) => {
            "Backups and updates"
        }
        PaletteTarget::Run(
            RunCommand::SwitchTheme | RunCommand::ReduceMotion | RunCommand::CollapseSideBar,
        )
        | PaletteTarget::Master(_)
        | PaletteTarget::Voucher(_)
        | PaletteTarget::Setting(_)
        | PaletteTarget::AiIntent(_)
        | PaletteTarget::Fill(_) => "That screen",
    }
}

/// Whether a widget lies in the screen's area. The clipped rect is used; a field scrolled out of
/// view has none (its clipped rect is inside out), and is the screen's when it stands over or under
/// the area: the chrome beside it never scrolls out there.
fn in_area(area: egui::Rect, r: &egui::Response) -> bool {
    let area = area.expand(1.0);
    if r.interact_rect.is_positive() {
        area.contains_rect(r.interact_rect)
    } else {
        area.x_range().contains(r.rect.center().x)
    }
}
