//! The side bar: the groups of [`navigate::sidebar`] (208 px, or a 60 px rail with Ctrl+\ that
//! shows each entry's first letter, with the full name as hover text).
//!
//! Three things live here:
//!
//! * [`command_route`] says what a keymap command does in the shell: the shell runs it, a screen
//!   opens for it, or nothing does and it is hidden. The palette and the sidebar both use it, so a
//!   row that does nothing is never shown (rule B3).
//! * [`screen_for`] turns a target into the screen it opens. A sidebar click and a palette pick both
//!   go through it.
//! * [`selected_label`] names the entry for the screen on top of the stack, which is the one drawn
//!   as selected.

use egui::{Color32, Pos2, Rect, Role, Ui, Vec2};
use ledgerly_core::{FinancialYear, Outcome};
use ledgerly_model::{BaseVoucherKind, Books, Features, Flag};

use super::chrome::ChromeCmd;
use super::navigate::{self, NavError, SidebarEntry, SidebarGroup};
use crate::i18n::Tr;
use crate::keymap::Action;
use crate::palette::{PaletteTarget, RunCommand};
use crate::screens::stock_note::NoteKind;
use crate::screens::voucher_entry::VoucherEntryScreen;
use crate::theme::{RADIUS_S, TEXT_BODY, TEXT_CAP, Tokens};
use crate::ui::icon::{self, ICON_SIZE, Icon};
use crate::ui::{a11y, bold_font, keycap};
use crate::{AppCtx, Screen};

/// Width of the sidebar, in points (`--navw` in the mock, 208 px).
pub const WIDTH: f32 = 208.0;
/// Width of the rail, in points (`.app.rail` in the mock, 60 px).
pub const RAIL_WIDTH: f32 = 60.0;
/// Height of one sidebar row, in points.
const ROW_HEIGHT: f32 = 32.0;
/// The least height a row takes to show every row in a short window (the mock's rows shrink to
/// their text before the list scrolls).
const LEAST_ROW: f32 = 22.0;
/// Width of the active row's accent bar (`box-shadow:inset 3px 0 0 var(--accent)`).
const ACTIVE_BAR: f32 = 3.0;
/// Side padding inside a row (`padding:0 10px`).
const ROW_PAD_X: f32 = 10.0;
/// Gap between a row's icon, label and keys (`gap:10px`).
const ROW_GAP: f32 = 10.0;

/// What a keymap command does in the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandRoute {
    /// The shell itself runs the command (tabs, Esc, the palette).
    Shell,
    /// A screen opens for the command (a new voucher, the keyboard map).
    Screen,
    /// Nothing opens for the command yet, so the palette and the sidebar do not show it. The keys
    /// that belong to a screen (Save, Print, Alter) stay on that screen.
    Hidden,
}

/// What each keymap command does (rule B3: a command with no route is hidden, not listed).
///
/// `Screen`: a new payment, receipt, contra or journal voucher opens the voucher entry screen; a
/// new sales, purchase, credit note or debit note opens the invoice screen (item mode when the
/// company keeps inventory, accounting mode otherwise); Help opens the keyboard map. `Hidden`:
/// the period and company changes (no screens), and every key that belongs to a screen.
#[must_use]
pub fn command_route(action: Action) -> CommandRoute {
    match action {
        Action::NewTab
        | Action::CloseTab
        | Action::Back
        | Action::OpenPalette
        | Action::SwitchPalette => CommandRoute::Shell,
        Action::NewContra
        | Action::NewPayment
        | Action::NewReceipt
        | Action::NewJournal
        | Action::NewSales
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
        | Action::Help => CommandRoute::Screen,
        Action::ChangePeriod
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
        // The palette's "Import masters or vouchers from a file" row is a screen target
        // (`navigate::IMPORT_FILE_KEY`), so the action itself is not listed twice.
        | Action::ImportFile
        | Action::NextRegion
        | Action::ScrollLeft
        | Action::ScrollRight => CommandRoute::Hidden,
    }
}

/// Whether a palette row or sidebar entry for `target` is shown: a command with no route is not,
/// nor one entering a voucher the signed-in user's level may not create ([`crate::permits`]).
#[must_use]
pub fn target_is_shown(target: &PaletteTarget) -> bool {
    match target {
        PaletteTarget::Command(action) => {
            command_route(*action) != CommandRoute::Hidden
                && !crate::permits::action_hidden(*action)
        }
        PaletteTarget::Run(_)
        | PaletteTarget::Report(_)
        | PaletteTarget::Master(_)
        | PaletteTarget::Voucher(_)
        | PaletteTarget::Setting(_)
        | PaletteTarget::AiIntent(_)
        | PaletteTarget::Fill(_) => true,
    }
}

/// The sidebar's groups in order, with the entries that have no route left out and any group
/// that becomes empty dropped.
#[must_use]
pub fn visible_groups() -> Vec<SidebarGroup> {
    navigate::sidebar()
        .into_iter()
        .map(|mut group| {
            group.entries.retain(|entry| target_is_shown(&entry.target));
            group
        })
        .filter(|group| !group.entries.is_empty())
        .collect()
}

/// The screen a target opens, as a sidebar click and a palette pick both open it.
///
/// # Errors
/// As [`navigate::open_target`] for a report, master, voucher, setting or assistant request. A
/// command: [`NavError::NoCompany`] when a voucher needs books and none are loaded;
/// [`NavError::Unsupported`] with the reason when the company cannot enter that voucher;
/// [`NavError::NotNavigation`] for a command the shell runs itself or that has no screen.
pub fn screen_for(target: &PaletteTarget, ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    match target {
        PaletteTarget::Command(action) => command_screen(*action, ctx),
        PaletteTarget::Run(command) => run_screen(*command, ctx),
        PaletteTarget::Report(_)
        | PaletteTarget::Master(_)
        | PaletteTarget::Voucher(_)
        | PaletteTarget::Setting(_)
        | PaletteTarget::AiIntent(_)
        | PaletteTarget::Fill(_) => navigate::open_target(target, ctx),
    }
}

/// The screen a [`RunCommand`] opens; [`NavError::NotNavigation`] for the shell's own commands
/// (the theme and the side bar), which the shell runs itself.
fn run_screen(command: RunCommand, ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    let key = match command {
        RunCommand::ReadBillPhoto => navigate::PURCHASE_BILL_KEY,
        RunCommand::ImportBankStatement => navigate::BANK_RECON_KEY,
        RunCommand::ImportGstr2b => navigate::GST_KEY,
        RunCommand::BackUpNow => navigate::BACKUP_NOW_KEY,
        RunCommand::CheckForUpdates => navigate::UPDATES_KEY,
        RunCommand::SwitchTheme | RunCommand::ReduceMotion | RunCommand::CollapseSideBar => {
            return Err(NavError::NotNavigation);
        }
    };
    navigate::open_target(&PaletteTarget::Report(key.to_owned()), ctx)
}

/// The screen a command opens; [`NavError::NotNavigation`] for a command with no screen. A key
/// that enters a kind with more than one active voucher type opens the list of them
/// ([`navigate::kind_screen`], round s37).
fn command_screen(action: Action, ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    match crate::permits::action_kind(action) {
        Some(kind) => navigate::kind_screen(loaded(ctx)?, kind, || single_screen(action, ctx)),
        None => single_screen(action, ctx),
    }
}

/// The screen a command opens when its kind has one active type, as before round s37.
fn single_screen(action: Action, ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    match action {
        Action::NewSales => navigate::sales_screen(loaded(ctx)?, navigate::today()),
        Action::NewPurchase => invoice(ctx, BaseVoucherKind::Purchase),
        Action::NewCreditNote => invoice(ctx, BaseVoucherKind::CreditNote),
        Action::NewDebitNote => invoice(ctx, BaseVoucherKind::DebitNote),
        Action::NewContra => entry_screen(ctx, BaseVoucherKind::Contra),
        Action::NewPayment => entry_screen(ctx, BaseVoucherKind::Payment),
        Action::NewReceipt => entry_screen(ctx, BaseVoucherKind::Receipt),
        Action::NewJournal => entry_screen(ctx, BaseVoucherKind::Journal),
        Action::NewStockJournal => stock_journal_screen(ctx),
        Action::NewDeliveryNote => stock_note_screen(ctx, NoteKind::DeliveryNote),
        Action::NewReceiptNote => stock_note_screen(ctx, NoteKind::ReceiptNote),
        Action::NewRejectionIn => stock_note_screen(ctx, NoteKind::RejectionIn),
        Action::NewRejectionOut => stock_note_screen(ctx, NoteKind::RejectionOut),
        Action::NewPhysicalStock => physical_stock_screen(ctx),
        Action::NewSalesOrder => stock_note_screen(ctx, NoteKind::SalesOrder),
        Action::NewPurchaseOrder => stock_note_screen(ctx, NoteKind::PurchaseOrder),
        Action::OtherVouchers => Ok(navigate::other_vouchers_screen(loaded(ctx)?)),
        Action::Help => {
            navigate::open_target(&PaletteTarget::Report(navigate::KEYS_KEY.to_owned()), ctx)
        }
        Action::NewTab
        | Action::CloseTab
        | Action::Back
        | Action::OpenPalette
        | Action::SwitchPalette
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
        | Action::ScrollRight => Err(NavError::NotNavigation),
    }
}

/// The books of the open company, or why there are none.
fn loaded(ctx: &AppCtx) -> Result<&Books, NavError> {
    ctx.books.as_ref().ok_or(NavError::NoCompany)
}

/// The financial year of the company.
fn year_of(books: &Books) -> FinancialYear {
    FinancialYear {
        start: books.company.fy_start,
    }
}

/// The first active voucher type of `kind`, by id.
fn type_of(books: &Books, kind: BaseVoucherKind) -> Result<ledgerly_core::VoucherTypeId, NavError> {
    books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == kind && t.active)
        .map(|t| t.id)
        .ok_or_else(|| NavError::Unsupported {
            what: format!("a new {kind:?} voucher"),
            reason: "the company has no active voucher type of this kind".to_owned(),
        })
}

/// Voucher entry for a new voucher of `kind`, dated today.
/// The invoice screen for a new voucher of `kind`.
fn invoice(ctx: &AppCtx, kind: BaseVoucherKind) -> Result<Box<dyn Screen>, NavError> {
    navigate::invoice_screen(loaded(ctx)?, kind, navigate::today())
}

fn stock_journal_screen(ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    let books = loaded(ctx)?;
    match crate::screens::stock_journal::StockJournalScreen::open(
        books,
        year_of(books),
        navigate::today(),
    ) {
        Ok(Outcome::Value(screen)) => Ok(Box::new(screen)),
        Ok(Outcome::Unsupported(u)) => Err(NavError::Unsupported {
            what: u.what,
            reason: u.reason,
        }),
        Err(e) => Err(NavError::Unsupported {
            what: "a new stock journal".to_owned(),
            reason: e.to_string(),
        }),
    }
}

fn stock_note_screen(ctx: &AppCtx, kind: NoteKind) -> Result<Box<dyn Screen>, NavError> {
    let books = loaded(ctx)?;
    match crate::screens::stock_note::StockNoteScreen::open(
        books,
        kind,
        year_of(books),
        navigate::today(),
    ) {
        Ok(Outcome::Value(screen)) => Ok(Box::new(screen)),
        Ok(Outcome::Unsupported(u)) => Err(NavError::Unsupported {
            what: u.what,
            reason: u.reason,
        }),
        Err(e) => Err(NavError::Unsupported {
            what: format!("a new {}", kind.title().to_lowercase()),
            reason: e.to_string(),
        }),
    }
}

fn physical_stock_screen(ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    let books = loaded(ctx)?;
    match crate::screens::physical_stock::PhysicalStockScreen::open(
        books,
        year_of(books),
        navigate::today(),
    ) {
        Ok(Outcome::Value(screen)) => Ok(Box::new(screen)),
        Ok(Outcome::Unsupported(u)) => Err(NavError::Unsupported {
            what: u.what,
            reason: u.reason,
        }),
        Err(e) => Err(NavError::Unsupported {
            what: "a new physical stock voucher".to_owned(),
            reason: e.to_string(),
        }),
    }
}

fn entry_screen(ctx: &AppCtx, kind: BaseVoucherKind) -> Result<Box<dyn Screen>, NavError> {
    let books = loaded(ctx)?;
    let id = type_of(books, kind)?;
    match VoucherEntryScreen::open(books, id, year_of(books), navigate::today()) {
        Ok(Outcome::Value(screen)) => Ok(Box::new(screen)),
        Ok(Outcome::Unsupported(u)) => Err(NavError::Unsupported {
            what: u.what,
            reason: u.reason,
        }),
        Err(e) => Err(NavError::Unsupported {
            what: format!("a new {kind:?} voucher"),
            reason: e.to_string(),
        }),
    }
}

/// The sidebar entry that names the screen on top of a stack, by its title: the title equals the
/// entry's label, starts with it and a colon (`Masters: Ledgers`, `Bank reconciliation: HDFC`),
/// or is the label and " invoice" (`Sales invoice`: the invoice screen of the Sales row),
/// ignoring case. `None` when no entry names it (the screen is not in the sidebar).
#[must_use]
pub fn selected_label(top_title: &str, tr: &Tr) -> Option<&'static str> {
    let top = top_title.to_lowercase();
    let groups = visible_groups();
    groups
        .iter()
        .flat_map(|group| group.entries.iter())
        .find(|entry| {
            let label = shown_label(entry.label, tr).to_lowercase();
            top == label
                || top.starts_with(&format!("{label}:"))
                || top == format!("{label} {}", tr.t("sidebar.invoice_suffix"))
        })
        .map(|entry| entry.label)
}

/// The words a sidebar entry shows: its label's text in the language `tr`. The label itself (the
/// English name, such as `Day book`) is the entry's identity, so icons and the drill selection do
/// not depend on the language. A label with no translation shows its English name.
#[must_use]
pub fn shown_label(label: &str, tr: &Tr) -> String {
    let key = match label {
        "Home" => "sidebar.home",
        "Review queue" => "sidebar.review_queue",
        "Sales" => "sidebar.sales",
        "Purchase" => "sidebar.purchase",
        "Payment" => "sidebar.payment",
        "Receipt" => "sidebar.receipt",
        "Plain-words entry" => "sidebar.plain_words",
        "Day book" => "sidebar.day_book",
        "Balance sheet" => "sidebar.balance_sheet",
        "Trial balance" => "sidebar.trial_balance",
        "Profit and loss" => "sidebar.profit_loss",
        "Stock summary" => "sidebar.stock_summary",
        "Outstanding" => "sidebar.outstanding",
        "Masters" => "sidebar.masters",
        "GST returns" => "sidebar.gst_returns",
        "TDS" => "sidebar.tds",
        "Payroll" => "sidebar.payroll",
        "Bank reconciliation" => "sidebar.bank_recon",
        "AI and privacy" => "sidebar.ai_privacy",
        "Keyboard map" => "sidebar.keymap",
        "Backups and updates" => "sidebar.backup",
        "Company details" => "sidebar.company_details",
        "Company setup" => "sidebar.company_setup",
        other => return other.to_owned(),
    };
    tr.t(key)
}

/// The heading a sidebar group shows, in the language `tr`. Unknown titles show as they are.
#[must_use]
pub fn shown_group_title(title: &str, tr: &Tr) -> String {
    let key = match title {
        "Overview" => "sidebar.group.overview",
        "Enter" => "sidebar.group.enter",
        "Books" => "sidebar.group.books",
        "Compliance" => "sidebar.group.compliance",
        "Settings" => "sidebar.group.settings",
        other => return other.to_owned(),
    };
    tr.t(key)
}

/// The icon of a sidebar entry, by its label (`NAV` in the mock). `None` for a label the mock has
/// no icon for.
#[must_use]
pub fn entry_icon(label: &str) -> Option<Icon> {
    let icon = match label {
        "Home" => Icon::Home,
        "Review queue" => Icon::Inbox,
        "Sales" => Icon::Sale,
        "Purchase" | "Stock summary" => Icon::Purchase,
        "Payment" => Icon::Pay,
        "Receipt" => Icon::Recv,
        "Plain-words entry" => Icon::Chat,
        "Day book" => Icon::Book,
        "Balance sheet" => Icon::Scale,
        "Trial balance" | "Profit and loss" | "Outstanding" | "TDS" => Icon::File,
        "Masters" | "Payroll" => Icon::Users,
        "GST returns" => Icon::Gst,
        "Bank reconciliation" => Icon::Bank,
        "AI and privacy" => Icon::Shield,
        "Keyboard map" => Icon::Kbd,
        "Backups and updates" => Icon::Db,
        "Company details" | "Company setup" => Icon::Building,
        _ => return None,
    };
    Some(icon)
}

/// Where the open company is kept, as the footer says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kept {
    /// In a file on this computer.
    Here,
    /// On another computer, which answers.
    Elsewhere,
    /// On another computer, which does not answer.
    Lost,
}

/// What the sidebar knows of the open company.
#[derive(Debug, Clone, Copy)]
pub(super) struct OpenCompany {
    /// No company is open.
    pub(super) none: bool,
    /// Where it is kept.
    pub(super) kept: Kept,
    /// Its features, once the books are read.
    pub(super) features: Option<Features>,
}

/// Scrolls the sidebar to the active row when another row becomes active, so the list never hides
/// where you are. Once: after that the list stays where it is scrolled to.
fn show_once(ui: &Ui, response: &egui::Response, label: &'static str) {
    let id = egui::Id::unique("sidebar-shown-row");
    let last: Option<&'static str> = ui.data_mut(|d| d.get_temp(id));
    if last != Some(label) {
        ui.data_mut(|d| d.insert_temp(id, label));
        // With room for its group's heading, or for the row under it.
        ui.scroll_to_rect(
            response.rect.expand2(Vec2::new(0.0, 2.0 * ROW_HEIGHT)),
            None,
        );
    }
}

/// Draws the sidebar and returns the click, if any: the clicked entry replaces the top screen.
/// The footer (`nav.side .foot`) sits at the bottom.
/// Before a company is open (`company.none`), a row that needs one is drawn disabled with the
/// hover text "Open a company first", and the footer leaves out "Saved on this computer" (UX
/// review F-35).
pub(super) fn sidebar(
    ui: &mut Ui,
    rail: bool,
    selected: Option<&'static str>,
    company: OpenCompany,
    t: &Tokens,
    tr: &Tr,
) -> Vec<ChromeCmd> {
    let mut cmds = Vec::new();
    // The footer keeps the bottom; the rows above it scroll when the window is too short for
    // them (`nav.side{overflow:auto}`, UX review F-26 added rows).
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        if !rail {
            footer(ui, company, t, tr);
        }
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    sidebar_rows(ui, rail, selected, company, t, tr, &mut cmds);
                });
        });
    });
    cmds
}

/// Whether the row `label` is for a feature the open company has off (UX review F-26).
fn switched_off(label: &str, features: Features) -> bool {
    let flag = match label {
        "Stock summary" => Flag::Inventory,
        "Outstanding" => Flag::BillWise,
        "GST returns" => Flag::Gst,
        "Bank reconciliation" => Flag::BankReconciliation,
        _ => return false,
    };
    !features.is_enabled(flag)
}

/// Whether `company` has the row `entry`.
fn listed(entry: &SidebarEntry, company: OpenCompany) -> bool {
    // One row for the company: its details, or the setup while none is open (F-25).
    let other = if company.none {
        navigate::COMPANY_KEY
    } else {
        navigate::SETUP_KEY
    };
    !matches!(&entry.target, PaletteTarget::Report(key) if key == other)
        && !company
            .features
            .is_some_and(|f| switched_off(entry.label, f))
}

/// How high each row is, so that all of them show when the window allows it.
#[allow(
    clippy::float_arithmetic,
    clippy::cast_precision_loss,
    reason = "laying out a few dozen rows"
)]
fn row_height(ui: &Ui, groups: &[SidebarGroup], rail: bool) -> f32 {
    let rows: usize = groups.iter().map(|g| g.entries.len()).sum();
    let font = bold_font(ui, TEXT_CAP);
    let text = ui.ctx().fonts_mut(|f| f.row_height(&font));
    let heading = if rail { 0.0 } else { text + 17.0 };
    let left = ui.available_height() - heading * groups.len() as f32;
    (left / rows.max(1) as f32 - 1.0)
        .floor()
        .clamp(LEAST_ROW, ROW_HEIGHT)
}

/// The groups and their rows of [`sidebar`], inside its scroll area.
fn sidebar_rows(
    ui: &mut Ui,
    rail: bool,
    selected: Option<&'static str>,
    company: OpenCompany,
    t: &Tokens,
    tr: &Tr,
    cmds: &mut Vec<ChromeCmd>,
) {
    ui.spacing_mut().item_spacing.y = 1.0;
    let groups: Vec<_> = visible_groups()
        .into_iter()
        .map(|mut group| {
            group.entries.retain(|entry| listed(entry, company));
            group
        })
        .collect();
    ui.spacing_mut().interact_size.y = row_height(ui, &groups, rail);
    for group in groups {
        if !rail {
            group_heading(ui, &shown_group_title(group.title, tr), t);
        }
        for entry in &group.entries {
            let is_selected = selected == Some(entry.label);
            // The row of the screen on top is live whatever opened it.
            let enabled = !company.none || is_selected || works_without_company(&entry.target);
            if let Some(cmd) = entry_row(ui, entry, rail, is_selected && enabled, enabled, t, tr) {
                cmds.push(cmd);
            }
        }
    }
}

/// The sidebar rows that open without a company: the keyboard map, AI and privacy, and the
/// company setup (the mock's welcome keeps these three).
fn works_without_company(target: &PaletteTarget) -> bool {
    matches!(
        target,
        PaletteTarget::Report(key)
            if key == navigate::KEYS_KEY
                || key == navigate::AI_SETTINGS_KEY
                || key == navigate::SETUP_KEY
    )
}

/// A group heading (`nav.side .grp`): caption size, weight 600, `text-3`, padded 12 10 4.
#[allow(clippy::float_arithmetic, reason = "padding")]
fn group_heading(ui: &mut Ui, title: &str, t: &Tokens) {
    let font = bold_font(ui, TEXT_CAP);
    let galley = ui
        .painter()
        .layout_no_wrap(title.to_owned(), font, t.text_3);
    let height = 12.0 + galley.size().y + 4.0;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::hover(),
    );
    ui.painter().galley(
        Pos2::new(rect.min.x + ROW_PAD_X, rect.min.y + 12.0),
        galley,
        t.text_3,
    );
}

/// The footer at the bottom of the sidebar (`nav.side .foot`): the app's version, and where the
/// company file is kept.
fn footer(ui: &mut Ui, company: OpenCompany, t: &Tokens, tr: &Tr) {
    let version = format!("Ledgerly {}", env!("CARGO_PKG_VERSION"));
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        ui.add_space(8.0);
        // The mock's `.foot` ends the second line with a check icon; with no company open
        // nothing is saved, so the line is left out.
        if !company.none {
            ui.horizontal(|ui| {
                ui.add_space(ROW_PAD_X);
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    egui::RichText::new(tr.t(match company.kept {
                        Kept::Here => "footer.saved",
                        Kept::Elsewhere | Kept::Lost => "footer.saved_elsewhere",
                    }))
                    .size(TEXT_CAP)
                    .color(t.text_3),
                );
                if company.kept != Kept::Lost {
                    icon::icon_sized(ui, Icon::Check, t.text_3, 12.0);
                }
            });
        }
        ui.horizontal(|ui| {
            ui.add_space(ROW_PAD_X);
            ui.label(egui::RichText::new(version).size(TEXT_CAP).color(t.text_3));
        });
    });
}

/// How much of its ink a row that needs a company keeps while none is open (`nav.side
/// button:disabled{opacity:.6}`), so it never reads like one that works (UX review F-35).
const DISABLED: f32 = 0.6;

/// One sidebar row (`nav.side button`): 32 points high, the icon, the label, then the count and
/// the keycap at the right. The selected row has the accent-soft fill, accent ink and weight
/// 600; a hovered row the hover fill and text ink.
#[allow(clippy::float_arithmetic, reason = "laying out the row")]
#[expect(
    clippy::too_many_lines,
    reason = "one row: its fill, active bar, icon, label, keycap, count, ring and hover text in paint order"
)]
fn entry_row(
    ui: &mut Ui,
    entry: &SidebarEntry,
    rail: bool,
    selected: bool,
    enabled: bool,
    t: &Tokens,
    tr: &Tr,
) -> Option<ChromeCmd> {
    let shown = shown_label(entry.label, tr);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), ui.spacing().interact_size.y),
        // A row that needs a company is not a button before one is open: it only explains.
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    a11y::name_selected(ui, &response, Role::Button, selected, entry.label);
    let hovered = response.hovered();
    let (ink, fill) = if !enabled {
        (t.text_3.gamma_multiply(DISABLED), Color32::TRANSPARENT)
    } else if selected {
        (t.accent_ink, t.accent_soft)
    } else if hovered {
        (t.text, t.hover)
    } else {
        (t.text_2, Color32::TRANSPARENT)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS_S, fill);
    if selected {
        show_once(ui, &response, entry.label);
        // The active row's 3-point accent bar (`aria-current` `box-shadow:inset 3px 0 0
        // var(--accent)`, UX review F-34), so it never reads like a focused or hovered row.
        let bar = Rect::from_min_size(rect.min, Vec2::new(ACTIVE_BAR, rect.height()));
        painter.rect_filled(
            bar,
            egui::CornerRadius {
                nw: RADIUS_S,
                sw: RADIUS_S,
                ne: 0,
                se: 0,
            },
            t.accent,
        );
    }
    let mid = rect.center().y;
    let icon_x = if rail {
        rect.center().x - ICON_SIZE / 2.0
    } else {
        rect.min.x + ROW_PAD_X
    };
    if let Some(which) = entry_icon(entry.label) {
        let r = Rect::from_min_size(
            Pos2::new(icon_x, mid - ICON_SIZE / 2.0),
            Vec2::splat(ICON_SIZE),
        );
        icon::paint(painter, r, which, ink);
    }
    if !rail {
        let font = if selected {
            bold_font(ui, TEXT_BODY)
        } else {
            egui::FontId::proportional(TEXT_BODY)
        };
        painter.text(
            Pos2::new(icon_x + ICON_SIZE + ROW_GAP, mid),
            egui::Align2::LEFT_CENTER,
            shown.as_str(),
            font,
            ink,
        );
        let mut right = rect.max.x - ROW_PAD_X;
        if let Some(hint) = entry.hint {
            // `nav.side button kbd{background:transparent}`.
            right = paint_at_right(
                ui,
                right,
                mid,
                hint,
                Color32::TRANSPARENT,
                if enabled {
                    t.border
                } else {
                    t.border.gamma_multiply(DISABLED)
                },
                if enabled { t.text_2 } else { ink },
            );
            right -= ROW_GAP;
        }
        if let Some(count) = entry.count {
            paint_count(ui, right, mid, count, t);
        }
    }
    a11y::focus_ring(ui, &response, rect);
    let response = if !enabled {
        response.on_hover_text(tr.t("sidebar.needs_company"))
    } else if rail {
        response.on_hover_text(shown.as_str())
    } else {
        response
    };
    if enabled && response.clicked() {
        Some(ChromeCmd::Locate(entry.target.clone()))
    } else {
        None
    }
}

/// Paints a keycap with `label` ending at `right`, centred on `mid`. Returns its left edge.
#[allow(clippy::float_arithmetic, reason = "placing the keycap")]
fn paint_at_right(
    ui: &Ui,
    right: f32,
    mid: f32,
    label: &str,
    fill: Color32,
    edge: Color32,
    ink: Color32,
) -> f32 {
    let width = keycap::width(ui, label);
    let half = keycap::KEYCAP_HEIGHT / 2.0;
    let rect = Rect::from_min_max(
        Pos2::new(right - width, mid - half),
        Pos2::new(right, mid + half),
    );
    keycap::paint(ui.painter(), rect, label, fill, edge, ink);
    rect.min.x
}

/// Paints the count pill (`nav.side .count`: caption size, weight 700, `ai-soft` fill, `ai-ink`
/// text, 18 points high, 6 points of side padding) ending at `right`.
#[allow(clippy::float_arithmetic, reason = "placing the pill")]
fn paint_count(ui: &Ui, right: f32, mid: f32, count: u64, t: &Tokens) {
    let galley = ui
        .painter()
        .layout_no_wrap(count.to_string(), bold_font(ui, TEXT_CAP), t.ai_ink);
    let width = galley.size().x + 12.0;
    let rect = Rect::from_min_max(
        Pos2::new(right - width, mid - 9.0),
        Pos2::new(right, mid + 9.0),
    );
    ui.painter().rect_filled(rect, 9.0, t.ai_soft);
    let size = galley.size();
    ui.painter()
        .galley(rect.center() - size / 2.0, galley, t.ai_ink);
}
