//! Report viewer with drill-down. **Card U7** implements this module.
//!
//! Frozen interface (plan card U7):
//!
//! ```text
//! pub struct <Name>Screen { .. }
//! impl Screen for <Name>Screen { .. }
//! ```
//!
//! Here `<Name>` is `ReportView`. What spec 6.2 and 7 ask of a report, and where it lives:
//!
//! * Enter drills into the selected row (group, then ledger, then voucher); Esc returns with the
//!   selection preserved ([`ReportViewScreen::drill`]). A drill pushes a new screen, so the shell
//!   keeps this one, with its selection and scroll position, underneath; Esc is left to the shell,
//!   which pops the stack.
//! * Alt+F1 toggles condensed and detailed ([`ReportViewScreen::toggle_detail`]). The report
//!   reshapes in place and the selection stays on the same row when that row still exists.
//! * F2 edits the period ([`ReportViewScreen::open_period_editor`], [`parse_period_text`]). In
//!   the day book F2 asks for one date and Alt+F2 for a period, as TallyPrime's Day Book does
//!   ([`ReportViewScreen::open_date_editor`]).
//!
//! # Where the figures come from (rule C4)
//!
//! This screen sums nothing and rounds nothing. Every figure arrives in a [`ViewReport`] that the
//! host built from a `ledgerly-reports` `Report`, and the screen only formats it
//! ([`cell_text`]). `ledgerly-app` does not depend on `ledgerly-reports` yet (the manifest is
//! frozen), so [`ViewReport`], [`ViewRow`], [`ViewCell`] and [`ViewKey`] mirror that crate's
//! model one to one, using the shared `ledgerly-core` types for money and ids. The host (Wave 2
//! wiring, cards W6 and W7) converts, and supplies a [`ReportSource`]: two functions, one that
//! re-runs the report with new parameters and one that opens what a row drills to.
//!
//! A cell that cannot be shown as a figure is shown as words ("Unsupported: ..."), never as a
//! number. A report whose rows do not each carry one cell per column is rejected
//! ([`ViewError::RowShape`]) rather than drawn, because a figure under the wrong heading is a
//! wrong number. When a refresh fails or is unsupported, the previous report stays on screen with
//! its own period and detail in the header, and the reason is shown above it.
//!
//! Dr and Cr are written as words next to each amount, so no meaning rests on colour alone.

mod analysis_words;
pub mod auto_column;
pub mod balance;
mod choices;
pub mod configure;
pub mod day_book;
mod edoc_card;
pub mod edoc_form;
mod flow_look;
pub mod generic;
mod ledger_side;
mod mock;
mod model;
mod note_words;
mod rcm_card;
mod register_look;
mod remote;
mod stock_words;
mod text;
mod type_filter;
mod voucher_view;

use std::path::PathBuf;

use egui::{Align, Context, Key, Layout, Modifiers, Rect, Ui};
use ledgerly_api::{Detail, ExportFormat, ReportKind, ReportParams};
use ledgerly_core::{GroupId, Outcome, Period};

use crate::screen::KeyHint;
use crate::screens::print_job::PrintJob;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::icon::Icon;
use crate::ui::keycap::keycap;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::{page_head, page_head_with};
use crate::ui::para_text;
use crate::ui::tabs::{tab_strip, tab_strip_width};
use crate::worker::ApiWorker;
use crate::{AppCtx, Screen, ScreenAction};

pub use choices::ColumnarForm;
pub use edoc_card::{
    EDocCardState, EDocCardView, ResponsePicker, edoc_card_view, edoc_debit_note_view,
    edoc_note_view, edoc_self_invoice_view,
};
pub use model::{
    DrillTarget, ReportSource, ReportToken, ViewCell, ViewDetail, ViewError, ViewKey, ViewParams,
    ViewReport, ViewRow, ViewRowKind,
};
pub use rcm_card::{RcmForm, Target as RcmTarget};
use remote::{drill_params, mock_lines, run_report, view_detail, with_view};
use text::numeric_date_text;
pub use text::{
    PeriodTextError, amount_text, cell_text, date_text, parse_period_date, parse_period_text,
    period_text,
};
pub use voucher_view::{
    ItemPreclose, PrecloseForm, VoucherView, VoucherViewError, VoucherViewItem, VoucherViewLine,
    VoucherViewScreen, audit_lines, item_label, item_texts, posting_columns, preclose_text,
    voucher_title, voucher_view,
};

/// Rows moved by Page Up and Page Down.
const PAGE_ROWS: usize = 10;

// ---- screen ----------------------------------------------------------------------------------

/// A message under the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// Information.
    Info(String),
    /// Something that did not happen, and why.
    Error(String),
}

impl Notice {
    /// The message.
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Notice::Info(s) | Notice::Error(s) => s,
        }
    }
}

struct PeriodEdit {
    kind: EditorKind,
    from: String,
    to: String,
    focus_pending: bool,
    /// The notice on screen says what is wrong with the dates typed here.
    refused: bool,
}

/// What the open editor asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorKind {
    /// One date: the day book's F2 (TallyPrime's Day Book, F2 Date).
    Date,
    /// A From and a To date: F2 elsewhere, Alt+F2 in the day book.
    Period,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyCmd {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    Open,
    ToggleDetail,
    EditDate,
    EditPeriod,
    /// F4 in the day book: one voucher type.
    ChooseType,
    /// Alt+N on the profit and loss: Auto Column.
    AutoColumn,
    ApplyPeriod,
    CancelPeriod,
    Export,
    Print,
    /// F10 on the trial balance: Budget Variance, the List of Budgets
    /// (`help.tallysolutions.com/budgets/`, read 2026-11-30).
    BudgetVariance,
    /// F6 on a ledger's vouchers: the Ledger Monthly Summary (round s44).
    Monthly,
    /// Ctrl+F6 on a ledger's vouchers or a month of its summary: the Daily Breakup of Ledger
    /// (round s56).
    Daily,
    /// F12 on a ledger's quarterly summary or daily breakup: its option (round s57).
    Configure,
}

#[derive(Default)]
struct TableEvents {
    clicked: Option<usize>,
    opened: Option<usize>,
    /// The provisional banner's "Open stock items" button was clicked.
    open_stock: bool,
}

/// The save dialog Export opens: given the suggested file name, the path chosen, or `None` when
/// the user cancelled. [`ReportViewScreen::set_export_picker`] replaces it (tests do).
pub type ExportPicker = Box<dyn FnMut(&str) -> Option<PathBuf>>;

/// The system save dialog, offering CSV, XLSX and PDF (index.html:1624, "PDF, XLSX or CSV").
fn save_dialog(suggested: &str) -> Option<PathBuf> {
    crate::ui::dialogs::save_file(
        "Export report",
        Some(suggested),
        &[
            ("CSV", &["csv"]),
            ("Excel workbook", &["xlsx"]),
            ("PDF", &["pdf"]),
        ],
    )
}

/// What an engine report cell shows on screen (see [`text::cell_text`]): the palette's Recent
/// rows show a ledger's closing balance with it.
#[must_use]
pub fn engine_cell_text(cell: &ledgerly_api::Cell) -> String {
    text::cell_text(&remote::view_cell(cell))
}

/// The file name the save dialog suggests for a report titled `title`: the title with path
/// separators and the characters Windows refuses (`/ \\ < > : " | ? *`) turned into `-`, edge
/// spaces and dots dropped, and `.csv` added. An empty result is "Report".
#[must_use]
pub fn export_file_name(title: &str) -> String {
    export_file_name_as(title, ExportFormat::Csv)
}

/// [`export_file_name`] with the extension of `format`. No part of the title can name a folder.
pub(crate) fn export_file_name_as(title: &str, format: ExportFormat) -> String {
    let safe: String = title
        .chars()
        .map(|c| match c {
            '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let trimmed = safe.trim_matches(|c: char| c == ' ' || c == '.');
    let stem = if trimmed.is_empty() {
        "Report"
    } else {
        trimmed
    };
    format!("{stem}.{}", format.extension())
}

/// What an export brings back: the file, and whether it was written.
type Exported = (PathBuf, Result<Outcome<()>, String>);

/// The answer a worker-mode request brings back: the parameters it ran with, and the report.
/// The engine's answer, and for the reports drawn to the mock the lines to draw.
/// Round s57: with a ledger's report, its highest and lowest day's balance from the same answer.
type Answer = (
    ReportParams,
    Result<Outcome<ViewReport>, ViewError>,
    Option<ViewReport>,
    Option<Outcome<ledgerly_api::BalanceExtremes>>,
);

/// What a worker-mode screen sends to the API worker and waits for.
struct WorkerRun {
    /// The engine parameters of the report on show. Its balance date is kept across period and
    /// detail changes.
    engine: ReportParams,
    /// A period or detail change the worker has not been asked for yet.
    want: Option<ViewParams>,
    /// The request in flight. A newer request drops the older one's ticket.
    latest: Latest<Answer>,
    /// The period and detail last asked for.
    asked: Option<ViewParams>,
}

/// The layout a report is drawn in. It is read from the engine's report kind, which a worker-mode
/// screen holds; a host-mode screen has no kind and draws the generic table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// The generic table: particulars, then one column per engine column.
    Generic,
    /// The balance sheet, drawn one section under the other (see [`balance`]).
    BalanceSheet,
    /// The day book: vouchers with a period tab (see [`day_book`]).
    DayBook,
    /// A generic table under the mock's own head: title, subtitle, keys and actions (see
    /// [`mock`]).
    Mock(mock::Mock),
}

/// The balance sheet's head buttons, right to left: the detail switch, then Auto Column (round
/// s41, mock `balance-sheet.default`). Returns whether each was clicked.
fn sheet_buttons(ui: &mut Ui, detail_switch: &str) -> (bool, bool) {
    let toggle = button(
        ui,
        &crate::i18n::lit(detail_switch),
        Some("Alt+F1"),
        ButtonKind::Secondary,
    )
    .clicked();
    let auto = button(
        ui,
        &crate::i18n::lit("Auto Column"),
        Some("Alt+N"),
        ButtonKind::Secondary,
    )
    .clicked();
    (toggle, auto)
}

/// The look for an engine report kind. Every kind is listed, so a new kind fails to compile until
/// it has a look.
fn look_of(kind: &ReportKind) -> Look {
    match kind {
        ReportKind::BalanceSheet => Look::BalanceSheet,
        ReportKind::DayBook => Look::DayBook,
        ReportKind::GroupSummary(_)
        | ReportKind::GroupLedgers(_)
        | ReportKind::LedgerVouchers(_)
        | ReportKind::Register(_)
        | ReportKind::TrialBalance
        | ReportKind::ProfitAndLoss
        | ReportKind::Outstanding { .. }
        | ReportKind::StockSummary
        | ReportKind::GodownSummary
        | ReportKind::BatchSummary
        | ReportKind::CostCategorySummary
        | ReportKind::CostCentreBreakup(_)
        | ReportKind::CostLedgerBreakup(_)
        | ReportKind::ChequeRegister
        | ReportKind::Analysis(_)
        | ReportKind::Forex(_)
        | ReportKind::Audit(_) => mock::Mock::of(kind).map_or(Look::Generic, Look::Mock),
    }
}

/// The title a drill level is shown under: the engine's title without its report-kind prefix, so
/// a group summary reads as the group's name and a ledger's vouchers as the ledger's (index.html:
/// 1570-1574). Every kind is listed, so a new kind fails to compile until it is placed.
#[must_use]
pub fn drill_title(title: &str, kind: &ReportKind) -> String {
    let prefix = match kind {
        ReportKind::GroupSummary(_) => "Group Summary: ",
        ReportKind::GroupLedgers(_) => "Group Ledgers: ",
        ReportKind::LedgerVouchers(_) => "Ledger Vouchers: ",
        ReportKind::CostCentreBreakup(_) => "Cost Centre Break-up: ",
        ReportKind::CostCategorySummary
        | ReportKind::CostLedgerBreakup(_)
        | ReportKind::ChequeRegister
        | ReportKind::Analysis(_) => {
            return title.to_owned();
        }
        ReportKind::BalanceSheet
        | ReportKind::DayBook
        | ReportKind::TrialBalance
        | ReportKind::ProfitAndLoss
        | ReportKind::Register(_)
        | ReportKind::Outstanding { .. }
        | ReportKind::StockSummary
        | ReportKind::GodownSummary
        | ReportKind::BatchSummary
        | ReportKind::Forex(_)
        | ReportKind::Audit(_) => return title.to_owned(),
    };
    title.strip_prefix(prefix).unwrap_or(title).to_owned()
}

/// The subtitle of a drill level (index.html:1577).
#[must_use]
pub fn drill_subtitle(as_of: ledgerly_core::Date) -> String {
    balance::drill_subtitle(as_of)
}

/// Shows one report, with row selection, drill-down, the detail toggle and the period editor.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate one-frame request (scroll, export, print, alter) raised by a key or button and cleared after the frame"
)]
pub struct ReportViewScreen {
    report: ViewReport,
    source: ReportSource,
    selected: usize,
    scroll_pending: bool,
    period_edit: Option<PeriodEdit>,
    /// The day book's voucher type (F4).
    types: type_filter::TypeFilter,
    /// Alt+N on the profit and loss: the columns (round s39).
    auto_column: auto_column::AutoColumn,
    /// The ageing method, the register's layout and the scenario (round s111).
    choices: choices::Choices,
    /// F12 on a ledger's summaries: Show Total Column, Show Highest Balance & Lowest Balance
    /// (round s57).
    configure: configure::Configure,
    /// The highest and lowest day's balance that came with the report shown, and the period of
    /// that report (round s57). Drawn only over a report of the same period.
    extremes: Option<(
        ledgerly_core::Period,
        Outcome<ledgerly_api::BalanceExtremes>,
    )>,
    notice: Option<Notice>,
    /// Present only for a worker-mode screen (see [`ReportSource::worker`]).
    worker: Option<WorkerRun>,
    /// The footnote area's rectangle in the last frame drawn (see [`ReportViewScreen::footer_rect`]).
    footer: Option<Rect>,
    /// The selected line's rectangle in the last frame, when the generic table laid it out.
    selected_line: Option<Rect>,
    /// Ctrl+E or the Export button was pressed; the save dialog opens after the frame is drawn.
    export_wanted: bool,
    /// The save dialog.
    export_picker: ExportPicker,
    /// For a screen a drill opened, the sidebar title of the screen the drill started from.
    origin: Option<String>,
    /// The export in flight.
    export: Latest<Exported>,
    /// Ctrl+P was pressed; the print starts after the frame is drawn.
    print_wanted: bool,
    /// F10 or the trial balance's "Budget Variance" button asked for the List of Budgets; it
    /// opens after the frame.
    budget_list_wanted: bool,
    /// The banner's "Open stock items" button was pressed; the stock items master opens after the
    /// frame.
    stock_items_wanted: bool,
    /// A head button asked for what Enter does on the selected row.
    drill_wanted: bool,
    /// A voucher button of the empty day book was pressed; the voucher opens after the frame.
    open_wanted: Option<crate::keymap::Action>,
    /// The print in flight, and its save dialog (see [`PrintJob`]).
    print: PrintJob,
    /// The side card of a ledger drill (group, GSTIN, credit days, open bills, Alter ledger).
    side: ledger_side::LedgerSide,
    /// The lines drawn to the mock for the trial balance, the outstanding bills and the stock
    /// summary, made from [`ReportViewScreen::report`] (see `mock.rs`). `None` draws the report.
    lines: Option<ViewReport>,
    /// What the table reads from every row of the lines drawn, kept until they change.
    read: std::cell::OnceCell<generic::Read>,
    /// Alter ledger was clicked; the masters screen opens after the frame.
    alter_wanted: bool,
    /// Alt+L or its button asked for letters to the parties shown (round s110).
    letters_wanted: bool,
    /// Ctrl+Enter on a voucher: the drill opens it for display, not alteration (round s32).
    display_wanted: bool,
}

/// The two actions every report's head ends with, in this order: Print preview, Export (UX review
/// F-22).
#[derive(Clone, Copy, Default)]
struct HeadClicks {
    export: bool,
    print: bool,
}

impl HeadClicks {
    /// Draws them; the head is laid out right to left, so Export goes first.
    fn draw(&mut self, ui: &mut Ui) {
        let mut action = |label: &str, key: &str| {
            let label = crate::i18n::lit(label);
            let kind = ButtonKind::Secondary;
            button_icon(ui, Some(Icon::Upload), &label, Some(key), kind).clicked()
        };
        self.export = action("Export", "Ctrl+E");
        self.print = action("Print preview", "Ctrl+P");
    }
}

impl ReportViewScreen {
    /// A screen for `report`, with the first row selected.
    ///
    /// # Errors
    /// [`ViewError::RowShape`] or [`ViewError::TotalsShape`] when the report is not rectangular.
    pub fn new(report: ViewReport, source: ReportSource) -> Result<Self, ViewError> {
        report.check_shape()?;
        Ok(Self {
            report,
            source,
            selected: 0,
            scroll_pending: false,
            period_edit: None,
            types: type_filter::TypeFilter::default(),
            auto_column: auto_column::AutoColumn::default(),
            configure: configure::Configure::default(),
            choices: choices::Choices::default(),
            extremes: None,
            notice: None,
            worker: None,
            footer: None,
            selected_line: None,
            export_wanted: false,
            export_picker: Box::new(save_dialog),
            origin: None,
            export: Latest::default(),
            print_wanted: false,
            budget_list_wanted: false,
            stock_items_wanted: false,
            drill_wanted: false,
            lines: None,
            read: std::cell::OnceCell::new(),
            open_wanted: None,
            print: PrintJob::default(),
            side: ledger_side::LedgerSide::default(),
            alter_wanted: false,
            letters_wanted: false,
            display_wanted: false,
        })
    }

    /// The rectangle of the footnote area (the report's notes, and the day book's and balance
    /// sheet's lines under the table) in the last frame drawn. The area is pinned to the bottom of
    /// the screen, so it stays above the key bar; `None` before the first frame.
    #[must_use]
    pub fn footer_rect(&self) -> Option<Rect> {
        self.footer
    }

    /// The selected line's rectangle in the last frame drawn, when the generic table (a report
    /// without a look of its own) laid it out; `None` for the other looks and while the line is
    /// out of view.
    #[must_use]
    pub fn selected_line_rect(&self) -> Option<Rect> {
        self.selected_line
    }

    /// A worker-mode screen for the report `source` describes. The report is requested from the
    /// API worker on the first frame; until it arrives the screen shows "Loading the report".
    ///
    /// Returns `None` when `source` is not a worker source.
    #[must_use]
    pub fn worker(source: ReportSource) -> Option<Self> {
        let engine = source.worker_base()?.clone();
        let want = ViewParams {
            period: engine.period,
            detail: view_detail(engine.detail),
        };
        Some(Self {
            report: pending_report(want),
            source,
            selected: 0,
            scroll_pending: false,
            period_edit: None,
            types: type_filter::TypeFilter::default(),
            auto_column: auto_column::AutoColumn::default(),
            configure: configure::Configure::default(),
            choices: choices::Choices::default(),
            extremes: None,
            notice: None,
            worker: Some(WorkerRun {
                engine,
                want: Some(want),
                latest: Latest::default(),
                asked: None,
            }),
            footer: None,
            selected_line: None,
            export_wanted: false,
            export_picker: Box::new(save_dialog),
            origin: None,
            export: Latest::default(),
            print_wanted: false,
            budget_list_wanted: false,
            stock_items_wanted: false,
            drill_wanted: false,
            lines: None,
            read: std::cell::OnceCell::new(),
            open_wanted: None,
            print: PrintJob::default(),
            side: ledger_side::LedgerSide::default(),
            alter_wanted: false,
            letters_wanted: false,
            display_wanted: false,
        })
    }

    /// Points the side card at the ledger a ledger drill shows (none for any other report), and
    /// moves its open bills along.
    fn follow_side(&mut self, ctx: &AppCtx) {
        let (info, period) = match self.worker.as_ref() {
            Some(run) => match (&run.engine.kind, ctx.books.as_ref()) {
                (ReportKind::LedgerVouchers(id), Some(books)) => {
                    (ledger_side::side_info(books, *id), run.engine.period)
                }
                _ => (None, run.engine.period),
            },
            None => return,
        };
        self.side.follow(info, period);
        self.side.tick(ctx.api.as_ref());
    }

    /// Advances a worker-mode screen by one step: applies a finished report and sends a waiting
    /// period or detail change to `worker`. Does nothing in host mode. A change with no worker
    /// shows an error and sends nothing.
    pub fn tick(&mut self, worker: Option<&ApiWorker>) {
        let finished = self.worker.as_mut().and_then(|run| run.latest.poll());
        match finished {
            Some(Done::Ready((params, answer, lines, extremes))) => {
                self.apply(params, answer, lines, extremes);
            }
            Some(Done::Lost) => self.fail(
                "the engine stopped before it answered; check the books and open the report again",
            ),
            None => {}
        }
        let shown = self.report.params;
        if let Some(run) = self.worker.as_mut()
            && run.latest.is_stale()
            && run.want.is_none()
        {
            run.want = Some(run.asked.unwrap_or(shown));
        }
        let Some(view) = self.worker.as_mut().and_then(|run| run.want.take()) else {
            return;
        };
        let Some(handle) = worker else {
            self.fail(crate::i18n::lit(
                "No company is open, so the report cannot run.",
            ));
            return;
        };
        let Some(run) = self.worker.as_mut() else {
            return;
        };
        let as_of = if view.period == run.engine.period {
            run.engine.as_of
        } else {
            view.period.to()
        };
        // A daily breakup's days follow the period too (round s56).
        if breakup_periods(&run.engine).is_some()
            && matches!(run.engine.columns, ledgerly_api::ColumnSpec::Comparative(_))
        {
            match ledgerly_api::day_periods(view.period) {
                Ok(days) => run.engine.columns = ledgerly_api::ColumnSpec::Comparative(days),
                Err(e) => {
                    self.fail(e.to_string());
                    return;
                }
            }
        }
        // Quarters and days follow the period: a new period has its own (rounds s39, s43).
        let chosen = self.auto_column.chosen;
        if matches!(
            chosen,
            auto_column::AutoColumns::Quarterly
                | auto_column::AutoColumns::HalfYearly
                | auto_column::AutoColumns::Yearly
                | auto_column::AutoColumns::Daily
        ) {
            match chosen.spec(view.period) {
                Ok(spec) => run.engine.columns = spec,
                Err(reason) => {
                    self.fail(reason);
                    return;
                }
            }
        }
        let params = with_view(&run.engine, view, as_of);
        run.asked = Some(view);
        let tr = crate::i18n::current();
        run.latest.start(handle, move |api| {
            let (answer, extremes) = run_report(api, &params);
            let lines = match &answer {
                Ok(Outcome::Value(view)) => mock_lines(api, &params, view)
                    .or_else(|| register_look::lines(&params.kind, view, &tr)),
                Ok(Outcome::Unsupported(_)) | Err(_) => None,
            };
            (params, answer, lines, extremes)
        });
    }

    /// Shows the answer to a worker request. A failed or unsupported answer keeps the previous
    /// report on screen, with the reason.
    fn apply(
        &mut self,
        params: ReportParams,
        answer: Result<Outcome<ViewReport>, ViewError>,
        lines: Option<ViewReport>,
        extremes: Option<Outcome<ledgerly_api::BalanceExtremes>>,
    ) {
        match answer {
            Err(e) => self.fail(e.to_string()),
            Ok(Outcome::Unsupported(u)) => self.fail(unsupported_text(&u)),
            Ok(Outcome::Value(mut report)) => match report.check_shape() {
                Ok(()) => {
                    // The report, its highest and lowest balance and the lines drawn from them
                    // are replaced together, from one answer (round s57).
                    self.extremes = extremes.map(|x| (params.period, x));
                    let by_method = params.columns == ledgerly_api::ColumnSpec::ValuationMethods;
                    if let Some(run) = self.worker.as_mut() {
                        run.engine = params;
                    }
                    let mut lines = lines.or_else(|| self.ledger_lines(&report));
                    // Round s101: the headings of the valuation columns come in English from
                    // the engine and are put in the screen's language here.
                    if by_method {
                        auto_column::translate_headings(&mut report);
                        if let Some(lines) = lines.as_mut() {
                            auto_column::translate_headings(lines);
                        }
                    }
                    self.replace_report(report, lines);
                }
                Err(e) => self.fail(e.to_string()),
            },
        }
    }

    /// Replaces the save dialog Export opens.
    pub fn set_export_picker(&mut self, picker: ExportPicker) {
        self.export_picker = picker;
    }

    /// Replaces the save dialog the print opens.
    pub fn set_print_picker(&mut self, picker: crate::screens::print_job::SavePicker) {
        self.print.set_picker(picker);
    }

    /// The pages the print preview shows, when it is open.
    #[must_use]
    pub fn print_preview(&self) -> Option<&ledgerly_api::PrintedDocument> {
        self.print.preview()
    }

    /// The settings typed in the print preview's card.
    pub fn print_form_mut(&mut self) -> &mut crate::screens::print_preview::PrintForm {
        self.print.form_mut()
    }

    /// Why the last Update preview was refused, when it was.
    #[must_use]
    pub fn print_setup_error(&self) -> Option<&str> {
        self.print.setup_error()
    }

    /// `true` while the PDF is being prepared (the busy note is on screen).
    #[must_use]
    pub fn is_print_rendering(&self) -> bool {
        self.print.is_rendering()
    }

    /// Starts a print of the report on the worker when Ctrl+P was pressed. Reports have no print
    /// layout yet, so the engine answers `Unsupported` and its reason is shown as the notice.
    fn run_print_request(&mut self, worker: Option<&ApiWorker>) {
        if !std::mem::take(&mut self.print_wanted) {
            return;
        }
        let Some(handle) = worker else {
            self.fail(crate::i18n::lit(
                "No company is open, so the report cannot be printed.",
            ));
            return;
        };
        let Some(run) = self.worker.as_ref() else {
            self.fail(crate::i18n::lit(
                "This report was not run by the engine, so it cannot be printed.",
            ));
            return;
        };
        let params = run.engine.clone();
        let title = self.report.title.clone();
        self.print.start(handle, &title, move |api, setup| {
            api.print_report_document_with(&params, setup)
        });
    }

    /// `true` while an export is being written.
    #[must_use]
    pub fn is_exporting(&self) -> bool {
        self.export.is_pending()
    }

    /// Writes the report on screen to `path` on `worker`, as CSV, XLSX or PDF by the file's
    /// extension (index.html:1624). The engine runs the same parameters again, so the file holds
    /// exactly the report shown; a PDF is the report as printing lays it out. The screen says where
    /// the file went, or why it was not written: a name that is none of `.csv`, `.xlsx` and
    /// `.pdf`, a report still loading, a host-mode screen or no company.
    pub fn export_to(&mut self, path: PathBuf, worker: Option<&ApiWorker>) {
        let Some(format) = ExportFormat::from_path(&path) else {
            self.fail(format!(
                "\"{}\" was not written: choose a file name ending in .csv, .xlsx or .pdf.",
                crate::ui::shown_path::shown_path(&path)
            ));
            return;
        };
        if self.is_loading() {
            self.notice = Some(Notice::Info(
                "The report is still computing; export it once it is shown.".to_owned(),
            ));
            return;
        }
        let Some(run) = self.worker.as_ref() else {
            self.fail(crate::i18n::lit(
                "This report was not run by the engine, so it cannot be exported.",
            ));
            return;
        };
        let Some(handle) = worker else {
            self.fail(crate::i18n::lit(
                "No company is open, so the report cannot be exported.",
            ));
            return;
        };
        let params = run.engine.clone();
        // The balance sheet's default view lists groups and sub-groups (`remote::run_report`);
        // its file holds the same rows, not the engine's primary-groups-only condensed report.
        let by_group =
            params.kind == ReportKind::BalanceSheet && params.detail == Detail::Condensed;
        self.export.start(handle, move |api| {
            let done = if by_group {
                api.export_report_by_group(&params, format, &path)
            } else {
                api.export_report(&params, format, &path)
            }
            .map_err(|e| e.to_string());
            (path, done)
        });
    }

    /// Shows how a finished export went.
    fn poll_export(&mut self) {
        match self.export.poll() {
            Some(Done::Ready((path, Ok(Outcome::Value(()))))) => {
                self.notice = Some(Notice::Info(format!(
                    "Exported to {}.",
                    crate::ui::shown_path::shown_path(&path)
                )));
            }
            Some(Done::Ready((_, Ok(Outcome::Unsupported(u))))) => self.fail(unsupported_text(&u)),
            Some(Done::Ready((path, Err(e)))) => {
                self.fail(format!(
                    "\"{}\" was not written: {e}",
                    crate::ui::shown_path::shown_path(&path)
                ));
            }
            Some(Done::Lost) => {
                self.fail(crate::i18n::lit(
                    "the engine stopped before the export finished; nothing was written",
                ));
            }
            None => {}
        }
    }

    /// Opens the save dialog for a pending Export and starts the export on the file chosen.
    fn run_export_request(&mut self, worker: Option<&ApiWorker>) {
        if !std::mem::take(&mut self.export_wanted) {
            return;
        }
        let suggested = export_file_name(&self.report.title);
        if let Some(path) = (self.export_picker)(&suggested) {
            self.export_to(path, worker);
        }
    }

    /// `true` while a worker-mode screen waits for a report.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|run| run.want.is_some() || run.latest.is_pending())
    }

    /// `true` while the worker is running a request and no report has arrived yet: the key bar
    /// then says "Computing" and offers Esc to cancel (index.html:1579). A request that is only
    /// waiting to be sent does not count.
    fn is_computing(&self) -> bool {
        self.report.rows.is_empty()
            && self
                .worker
                .as_ref()
                .is_some_and(|run| run.latest.is_pending())
    }

    /// The report on show.
    #[must_use]
    pub fn report(&self) -> &ViewReport {
        &self.report
    }

    /// What the table draws: the lines made from the report when there are some (the mock's
    /// lines, or a ledger's summary as its F12 options lay it out, round s57), otherwise the
    /// engine's report.
    #[must_use]
    pub fn shown_report(&self) -> &ViewReport {
        self.shown()
    }

    /// Index of the selected row (0 when the report has no rows).
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The selected row, if the report has rows.
    #[must_use]
    pub fn selected_row(&self) -> Option<&ViewRow> {
        self.shown().rows.get(self.selected)
    }

    /// The message under the header, if any.
    #[must_use]
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// `true` while the period editor is open.
    #[must_use]
    pub fn period_editor_open(&self) -> bool {
        self.period_edit.is_some()
    }

    fn last_row(&self) -> usize {
        self.shown().rows.len().saturating_sub(1)
    }

    /// Selects row `index`, or the last row when `index` is past the end.
    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.last_row());
        self.scroll_pending = true;
    }

    /// Moves the selection down by `rows`, stopping at the last row.
    pub fn select_next(&mut self, rows: usize) {
        self.select(self.selected.saturating_add(rows));
    }

    /// Moves the selection up by `rows`, stopping at the first row.
    pub fn select_prev(&mut self, rows: usize) {
        self.select(self.selected.saturating_sub(rows));
    }

    fn info(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice::Info(text.into()));
    }

    fn fail(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice::Error(text.into()));
    }

    /// Opens what the selected row drills to: a report screen, or another screen such as a
    /// voucher. Returns [`ScreenAction::Push`], so this screen stays below with its selection.
    /// A row that opens nothing, an unsupported drill and a host failure leave the screen as it is
    /// and say why in [`ReportViewScreen::notice`].
    pub fn drill(&mut self) -> ScreenAction {
        self.notice = None;
        let (key, label) = if let Some(row) = self.shown().rows.get(self.selected) {
            (row.key.clone(), row.label.clone())
        } else {
            self.info(crate::i18n::lit("This report has no rows to open."));
            return ScreenAction::Stay;
        };
        if let Some(params) = self.register_month() {
            return self.push_report(params);
        }
        let Some(key) = key else {
            self.info(format!("\"{label}\" has nothing to open."));
            return ScreenAction::Stay;
        };
        let Some(drill) = self.source.host_drill() else {
            return self.drill_worker(&key);
        };
        match drill(&self.report.token, &key, self.report.params) {
            Err(e) => {
                self.fail(e.to_string());
                ScreenAction::Stay
            }
            Ok(Outcome::Unsupported(u)) => {
                self.fail(unsupported_text(&u));
                ScreenAction::Stay
            }
            Ok(Outcome::Value(DrillTarget::Screen(screen))) => ScreenAction::Push(screen),
            Ok(Outcome::Value(DrillTarget::Report(report))) => {
                match ReportViewScreen::new(report, self.source.clone()) {
                    Ok(screen) => ScreenAction::Push(Box::new(self.drilled(screen))),
                    Err(e) => {
                        self.fail(e.to_string());
                        ScreenAction::Stay
                    }
                }
            }
        }
    }

    /// `screen`, opened by a drill from this one: it keeps this screen's sidebar entry.
    fn drilled(&self, mut screen: ReportViewScreen) -> ReportViewScreen {
        screen.origin = Some(self.sidebar_title(&crate::i18n::current()));
        screen
    }

    /// Drill in worker mode: a group or ledger opens a new worker-mode report with the same
    /// period and detail; a voucher opens the read-only voucher screen. The new screen asks the worker itself on its first frame.
    fn drill_worker(&mut self, key: &ViewKey) -> ScreenAction {
        // A voucher is a screen, not a report: open it read-only (see `voucher_view.rs`).
        // Enter opens it for alteration, Ctrl+Enter for display (round s32; `voucher_view.rs`).
        if let ViewKey::Voucher(id) = key {
            let view = VoucherViewScreen::new(*id)
                .with_origin(self.sidebar_title(&crate::i18n::current()));
            let view = if std::mem::take(&mut self.display_wanted) {
                view
            } else {
                view.for_alteration()
            };
            return ScreenAction::Push(Box::new(view));
        }
        let base = self
            .worker
            .as_ref()
            .map(|run| with_view(&run.engine, self.report.params, run.engine.as_of));
        let Some(base) = base else {
            self.fail(crate::i18n::lit(
                "This report has no worker to run a drill with.",
            ));
            return ScreenAction::Stay;
        };
        self.push_report(drill_params(&base, key).and_then(|params| self.month_of(&base, params)))
    }

    /// The month under the cursor of a register laid out by month (round s110): its vouchers.
    fn register_month(&self) -> Option<Result<ReportParams, Notice>> {
        let run = self.worker.as_ref()?;
        let base = with_view(&run.engine, self.report.params, run.engine.as_of);
        register_look::month_params(&base, self.selected)
    }

    /// Opens the report of `params` on top of this one, or says why there is none.
    fn push_report(&mut self, params: Result<ReportParams, Notice>) -> ScreenAction {
        match params {
            Err(notice) => {
                self.notice = Some(notice);
                ScreenAction::Stay
            }
            Ok(params) => {
                if let Some(screen) = ReportViewScreen::worker(ReportSource::worker(params)) {
                    ScreenAction::Push(Box::new(self.drilled(screen)))
                } else {
                    self.fail(crate::i18n::lit("The drilled report could not be set up."));
                    ScreenAction::Stay
                }
            }
        }
    }

    /// The ledger of a ledger's vouchers in one column, which F6 opens the monthly summary of.
    fn ledger_of_vouchers(&self) -> Option<ledgerly_core::LedgerId> {
        let engine = &self.worker.as_ref()?.engine;
        if let ReportKind::LedgerVouchers(ledger) = engine.kind
            && engine.columns == ledgerly_api::ColumnSpec::Single
        {
            Some(ledger)
        } else {
            None
        }
    }

    /// F6 (Monthly) on a ledger's vouchers: its Ledger Monthly Summary over the same period, each
    /// month with its Debit, Credit and Closing Balance from the engine (round s44, mock
    /// `balance-sheet.ledger-monthly`; the Accounting FAQ,
    /// <https://help.tallysolutions.com/accounting-faq/>, read 2026-12-07: "Press F6 (Monthly) to
    /// view the monthly summary"). `None` on any other report.
    #[must_use]
    pub fn monthly_summary(&self) -> Option<ReportViewScreen> {
        self.ledger_of_vouchers()?;
        let run = self.worker.as_ref()?;
        let params = ReportParams {
            columns: ledgerly_api::ColumnSpec::Monthly,
            ..with_view(&run.engine, self.report.params, run.engine.as_of)
        };
        ReportViewScreen::worker(ReportSource::worker(params)).map(|s| self.drilled(s))
    }

    /// The parameters Ctrl+F6 (Daily) opens: the Daily Breakup of Ledger of a ledger's vouchers
    /// over their period, or of the cursor's month on its Ledger Monthly Summary (round s56, mock
    /// `balance-sheet.ledger-daily`). The Cash/Bank Book page
    /// (<https://help.tallysolutions.com/cash-bank-book-tally/>, read 2026-12-08), "Daily Breakup
    /// of Ledgers": "drill down to the required month", then "Press Ctrl+F6 (Daily) to view the
    /// Daily Breakup of the Ledger". `None` on any other report.
    fn daily_params(&self) -> Option<Result<ReportParams, Notice>> {
        let run = self.worker.as_ref()?;
        let base = with_view(&run.engine, self.report.params, run.engine.as_of);
        let month = if self.ledger_of_vouchers().is_some() {
            Ok(base)
        } else if matches!(base.kind, ReportKind::LedgerVouchers(_))
            && base.columns == ledgerly_api::ColumnSpec::Monthly
        {
            self.month_of(&base, base.clone())
        } else {
            return None;
        };
        Some(month.and_then(|month| {
            let days = ledgerly_api::day_periods(month.period)
                .map_err(|e| Notice::Error(e.to_string()))?;
            Ok(ReportParams {
                columns: ledgerly_api::ColumnSpec::Comparative(days),
                as_of: month.period.to(),
                ..month
            })
        }))
    }

    /// Ctrl+F6 (Daily): the Daily Breakup of Ledger of the cursor's month or the shown period, each day
    /// with its Debit, Credit and Closing Balance from the engine. `None` on any other report or
    /// on a row that is not a month.
    #[must_use]
    pub fn daily_breakup(&self) -> Option<ReportViewScreen> {
        let params = self.daily_params()?.ok()?;
        ReportViewScreen::worker(ReportSource::worker(params)).map(|s| self.drilled(s))
    }

    /// The report Enter on the cursor row opens in worker mode: `None` when the row opens nothing
    /// or the screen has no worker. On a Ledger Monthly Summary a month opens the ledger's
    /// vouchers for that month alone, as at its end (round s44).
    #[must_use]
    pub fn selected_drill_params(&self) -> Option<Result<ReportParams, Notice>> {
        if let Some(params) = self.register_month() {
            return Some(params);
        }
        let key = self.shown().rows.get(self.selected)?.key.clone()?;
        let run = self.worker.as_ref()?;
        let base = with_view(&run.engine, self.report.params, run.engine.as_of);
        Some(drill_params(&base, &key).and_then(|params| self.month_of(&base, params)))
    }

    /// `params` narrowed to the cursor's month when `base` is a Ledger Monthly Summary, or to the
    /// cursor's day when it is a Daily Breakup of Ledger (round s56): their rows are the opening
    /// balance, then one per month or day of the period, in order.
    fn month_of(&self, base: &ReportParams, params: ReportParams) -> Result<ReportParams, Notice> {
        let Some(months) = breakup_periods(base) else {
            return Ok(params);
        };
        let months = months.map_err(Notice::Error)?;
        let month = self
            .selected
            .checked_sub(1)
            .and_then(|i| months.get(i))
            .ok_or_else(|| {
                Notice::Error(crate::i18n::lit("This row is not a month of the summary."))
            })?;
        Ok(ReportParams {
            period: *month,
            as_of: month.to(),
            ..params
        })
    }

    /// Whether the report takes Ctrl+F6 (Daily): a ledger's vouchers in one column, or its Ledger
    /// Monthly Summary (round s56).
    pub(super) fn has_daily(&self) -> bool {
        self.ledger_of_vouchers().is_some()
            || self.worker.as_ref().is_some_and(|run| {
                matches!(run.engine.kind, ReportKind::LedgerVouchers(_))
                    && run.engine.columns == ledgerly_api::ColumnSpec::Monthly
            })
    }

    /// Whether the report is a ledger's summary that takes Alt+N: the Ledger Monthly Summary, by
    /// months or by quarters (round s57).
    pub(super) fn ledger_summary(&self) -> bool {
        self.worker.as_ref().is_some_and(|run| {
            matches!(
                ledger_layout(&run.engine),
                Some(LedgerLayout::Monthly | LedgerLayout::Quarterly)
            )
        })
    }

    /// The option F12 sets on the report shown (round s57): Show Total Column on the quarterly
    /// summary, Show Highest Balance & Lowest Balance on the daily breakup.
    pub(super) fn config_option(&self) -> Option<configure::ConfigOption> {
        match ledger_layout(&self.worker.as_ref()?.engine)? {
            LedgerLayout::Quarterly => Some(configure::ConfigOption::ShowTotalColumn),
            LedgerLayout::Daily => Some(configure::ConfigOption::ShowHighestLowest),
            LedgerLayout::Monthly => None,
        }
    }

    /// The lines a ledger's report draws instead of `report` (round s57): the quarterly summary
    /// without the engine's Total column while Show Total Column is No; the daily breakup with its
    /// highest and lowest balance under the days while Show Highest Balance & Lowest Balance is
    /// Yes, and only when they came with a report of the same period. `None` draws `report`.
    fn ledger_lines(&self, report: &ViewReport) -> Option<ViewReport> {
        if report.rows.is_empty() {
            return None;
        }
        match ledger_layout(&self.worker.as_ref()?.engine)? {
            LedgerLayout::Quarterly if !self.configure.values.show_total => {
                let mut lines = report.clone();
                lines.columns.pop()?;
                for row in &mut lines.rows {
                    row.cells.pop()?;
                }
                if !lines.totals.is_empty() {
                    lines.totals.pop();
                }
                Some(lines)
            }
            LedgerLayout::Daily if self.configure.values.show_high_low => {
                let (period, Outcome::Value(extremes)) = self.extremes.as_ref()? else {
                    return None;
                };
                if *period != report.params.period {
                    return None;
                }
                let mut lines = report.clone();
                lines
                    .rows
                    .push(extreme_row("Highest Balance", &extremes.highest, report)?);
                lines
                    .rows
                    .push(extreme_row("Lowest Balance", &extremes.lowest, report)?);
                Some(lines)
            }
            LedgerLayout::Quarterly | LedgerLayout::Daily | LedgerLayout::Monthly => None,
        }
    }

    /// Draws the ledger's report again after an F12 option changed.
    fn relayout_ledger_lines(&mut self) {
        if ledger_layout_of(self.worker.as_ref()).is_some() {
            self.lines = self.ledger_lines(&self.report);
            self.read.take();
        }
    }

    /// Whether the report takes Alt+N (Auto Column). help.tallysolutions.com/profit-and-loss-statement-tally/
    /// and help.tallysolutions.com/balance-sheet-tally/: "Alt+N (Auto Column)" (round s39 on the
    /// profit and loss, s41 on the trial balance and balance sheet, s42 on a group's drill).
    pub(super) fn has_auto_column(&self) -> bool {
        matches!(
            self.look(),
            Look::Mock(mock::Mock::ProfitLoss | mock::Mock::Trial | mock::Mock::Stock)
                | Look::BalanceSheet
        ) || self.group_of_drill().is_some()
            || self.ledger_summary()
    }

    /// Whether Alt+N offers Stock Valuation Methods (round s101): on the Profit & Loss A/c and the
    /// Balance Sheet themselves, not on a drill from them, of a company with stock items to value
    /// (`ledgerly_api::valuation_columns_offered`: not one that enters its stock by hand); round
    /// s106: and on the Stock Summary, of a company with stock items
    /// (`ledgerly_api::stock_valuation_columns_offered`).
    pub(super) fn valuation_columns_offered(&self, books: Option<&ledgerly_model::Books>) -> bool {
        let kind = self.worker.as_ref().map(|run| &run.engine.kind);
        if self.stock_summary_open() {
            books.is_some_and(ledgerly_api::stock_valuation_columns_offered)
        } else if matches!(
            kind,
            Some(ReportKind::ProfitAndLoss | ReportKind::BalanceSheet)
        ) {
            books.is_some_and(ledgerly_api::valuation_columns_offered)
        } else {
            false
        }
    }

    /// Whether the report open is the Stock Summary itself (round s106), whose Alt+N list offers
    /// None and Stock Valuation Methods alone: it has no columns by day, month or quarter.
    pub(super) fn stock_summary_open(&self) -> bool {
        matches!(self.look(), Look::Mock(mock::Mock::Stock))
    }

    /// The group of a group summary or group ledgers report (a group's drill), whose Auto Column
    /// shows the group summary's columns (round s42, mock `balance-sheet.group-monthly`).
    pub(super) fn group_of_drill(&self) -> Option<GroupId> {
        let kind = &self.worker.as_ref()?.engine.kind;
        if let ReportKind::GroupSummary(g) | ReportKind::GroupLedgers(g) = kind {
            Some(*g)
        } else {
            None
        }
    }

    /// Whether the cursor row is a voucher.
    fn on_voucher(&self) -> bool {
        matches!(
            self.shown()
                .rows
                .get(self.selected)
                .and_then(|r| r.key.as_ref()),
            Some(ViewKey::Voucher(_))
        )
    }

    /// Ctrl+Enter on a voucher row opens the voucher for display, not alteration ("To drill-down
    /// and open a voucher for display", <https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>,
    /// read 2026-11-21; round s32). Round s42: also beside a ledger, read 2026-12-07 on the same
    /// page, whose row "To alter a master ... from drill-down of a report" is for a master; beside
    /// a ledger, Ctrl+Enter off a voucher row alters the ledger.
    fn read_display_key(&mut self, ui: &Ui) {
        if self.on_voucher()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))
        {
            self.display_wanted = true;
            self.drill_wanted = true;
        }
    }

    /// Switches between condensed and detailed (Alt+F1) and re-runs the report in place.
    pub fn toggle_detail(&mut self) {
        let params = ViewParams {
            detail: self.report.params.detail.toggled(),
            ..self.report.params
        };
        self.refresh(params);
    }

    /// Re-runs the report for `period` and keeps the detail level.
    pub fn set_period(&mut self, period: Period) {
        let params = ViewParams {
            period,
            ..self.report.params
        };
        self.refresh(params);
    }

    /// Opens the period editor (F2), filled with the current period.
    pub fn open_period_editor(&mut self) {
        let p = self.report.params.period;
        self.period_edit = Some(PeriodEdit {
            kind: EditorKind::Period,
            from: numeric_date_text(p.from()),
            to: numeric_date_text(p.to()),
            focus_pending: true,
            refused: false,
        });
    }

    /// Opens the date editor (the day book's F2), filled with the day the period ends on.
    /// Applying it shows that one day.
    pub fn open_date_editor(&mut self) {
        let day = numeric_date_text(self.report.params.period.to());
        self.period_edit = Some(PeriodEdit {
            kind: EditorKind::Date,
            from: day.clone(),
            to: day,
            focus_pending: true,
            refused: false,
        });
    }

    /// What the open editor asks for, or `None` when no editor is open.
    #[must_use]
    pub fn editor_kind(&self) -> Option<EditorKind> {
        self.period_edit.as_ref().map(|edit| edit.kind)
    }

    /// Sets the text of the two period fields. Does nothing unless the editor is open.
    pub fn set_period_text(&mut self, from: &str, to: &str) {
        if let Some(edit) = self.period_edit.as_mut() {
            from.clone_into(&mut edit.from);
            to.clone_into(&mut edit.to);
        }
    }

    /// Applies the typed period and closes the editor. When the text is not a period, the editor
    /// stays open and the notice says what is wrong.
    pub fn apply_period_edit(&mut self) {
        let parsed = match self.period_edit.as_ref() {
            Some(edit) => match edit.kind {
                EditorKind::Date => parse_period_text(&edit.from, &edit.from),
                EditorKind::Period => parse_period_text(&edit.from, &edit.to),
            },
            None => return,
        };
        match parsed {
            Ok(period) => {
                self.period_edit = None;
                self.set_period(period);
            }
            Err(e) => {
                if let Some(edit) = self.period_edit.as_mut() {
                    edit.refused = true;
                }
                self.fail(format!("Period: {e}"));
            }
        }
    }

    /// Closes the period editor without changing anything; what was wrong with the dates typed goes
    /// with it.
    pub fn cancel_period_edit(&mut self) {
        if self.period_edit.take().is_some_and(|edit| edit.refused) {
            self.notice = None;
        }
    }

    fn refresh(&mut self, params: ViewParams) {
        self.notice = None;
        if let Some(run) = self.worker.as_mut() {
            run.want = Some(params);
            // An answer still on its way is for what was asked before: read later, it would come
            // on screen and set the columns, type or tab just chosen back to the older ones.
            run.latest = Latest::default();
            return;
        }
        let Some(refresh) = self.source.host_refresh() else {
            self.fail(crate::i18n::lit(
                "This report has no source to run it with.",
            ));
            return;
        };
        match refresh(&self.report.token, params) {
            Err(e) => self.fail(e.to_string()),
            Ok(Outcome::Unsupported(u)) => self.fail(unsupported_text(&u)),
            Ok(Outcome::Value(report)) => match report.check_shape() {
                Ok(()) => self.replace_report(report, None),
                Err(e) => self.fail(e.to_string()),
            },
        }
    }

    /// Swaps in a reshaped report and keeps the selection on the same row: the row with the same
    /// drill key, or for a keyless row the same kind and label; otherwise the same position, or
    /// the last row.
    fn replace_report(&mut self, report: ViewReport, lines: Option<ViewReport>) {
        let old_index = self.selected;
        let old = self
            .shown()
            .rows
            .get(old_index)
            .map(|r| (r.key.clone(), r.label.clone(), r.kind));
        self.report = report;
        self.lines = lines;
        self.read.take();
        let found = old.and_then(|(key, label, kind)| {
            self.shown().rows.iter().position(|r| match &key {
                Some(k) => r.key.as_ref() == Some(k),
                None => r.key.is_none() && r.label == label && r.kind == kind,
            })
        });
        self.selected = found.unwrap_or_else(|| old_index.min(self.last_row()));
        self.scroll_pending = true;
    }

    /// What the table draws and the cursor moves over: the lines made for the mock when there
    /// are some, otherwise the engine's report.
    fn shown(&self) -> &ViewReport {
        self.lines.as_ref().unwrap_or(&self.report)
    }

    /// What the table reads from every row of [`Self::shown`], read once for each report.
    fn read(&self) -> &generic::Read {
        let read = self.read.get_or_init(|| generic::Read::of(self.shown()));
        debug_assert_eq!(
            read,
            &generic::Read::of(self.shown()),
            "kept past its report"
        );
        read
    }

    fn run(&mut self, cmd: KeyCmd) -> ScreenAction {
        match cmd {
            KeyCmd::Up => self.select_prev(1),
            KeyCmd::Down => self.select_next(1),
            KeyCmd::PageUp => self.select_prev(PAGE_ROWS),
            KeyCmd::PageDown => self.select_next(PAGE_ROWS),
            KeyCmd::First => self.select(0),
            KeyCmd::Last => self.select(self.last_row()),
            KeyCmd::Open => return self.drill(),
            KeyCmd::ToggleDetail => self.toggle_detail(),
            KeyCmd::EditDate => self.open_date_editor(),
            KeyCmd::EditPeriod => self.open_period_editor(),
            KeyCmd::ChooseType => self.types.wanted = true,
            KeyCmd::AutoColumn => self.auto_column.wanted = true,
            KeyCmd::Configure => self.configure.wanted = true,
            KeyCmd::ApplyPeriod => self.apply_period_edit(),
            KeyCmd::CancelPeriod => self.cancel_period_edit(),
            KeyCmd::Export => self.export_wanted = true,
            KeyCmd::Print => self.print_wanted = true,
            KeyCmd::BudgetVariance => self.budget_list_wanted = true,
            KeyCmd::Monthly => {
                if let Some(screen) = self.monthly_summary() {
                    return ScreenAction::Push(Box::new(screen));
                }
            }
            KeyCmd::Daily => match self.daily_params() {
                Some(Err(notice)) => self.notice = Some(notice),
                Some(Ok(_)) | None => {
                    if let Some(screen) = self.daily_breakup() {
                        return ScreenAction::Push(Box::new(screen));
                    }
                }
            },
        }
        ScreenAction::Stay
    }

    /// What Alt+F1 and the button switch to: the other detail level.
    fn detail_switch(&self) -> &'static str {
        match self.report.params.detail {
            ViewDetail::Condensed => "Detailed",
            ViewDetail::Detailed => "Condensed",
        }
    }

    /// `true` for a report that a drill opens (a group summary, a ledger's vouchers). Every kind
    /// is listed, so a new kind fails to compile until it is placed.
    fn is_drill_level(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|run| match run.engine.kind {
                ReportKind::GroupSummary(_)
                | ReportKind::GroupLedgers(_)
                | ReportKind::LedgerVouchers(_)
                | ReportKind::CostCentreBreakup(_) => true,
                ReportKind::CostCategorySummary
                | ReportKind::CostLedgerBreakup(_)
                | ReportKind::ChequeRegister
                | ReportKind::Analysis(_)
                | ReportKind::BalanceSheet
                | ReportKind::DayBook
                | ReportKind::TrialBalance
                | ReportKind::ProfitAndLoss
                | ReportKind::Register(_)
                | ReportKind::Outstanding { .. }
                | ReportKind::StockSummary
                | ReportKind::GodownSummary
                | ReportKind::BatchSummary
                | ReportKind::Forex(_)
                | ReportKind::Audit(_) => false,
            })
    }

    /// The title of a report drawn as a generic table: a drill level reads as the name drilled,
    /// which is the company's own, and any other title is the report's and is translated.
    fn generic_title(&self, tr: &crate::i18n::Tr) -> String {
        let title = &self.report.title;
        match self.worker.as_ref() {
            Some(run) => {
                let drilled = drill_title(title, &run.engine.kind);
                if drilled == *title {
                    tr.lit(title)
                } else {
                    drilled
                }
            }
            None => tr.lit(title),
        }
    }

    /// The layout this screen draws in.
    fn look(&self) -> Look {
        match self.worker.as_ref() {
            Some(run) => look_of(&run.engine.kind),
            None => Look::Generic,
        }
    }

    /// The page header, the day book's tabs, the loading line, the notice and the period editor.
    fn draw_head(&mut self, ui: &mut Ui, look: Look) {
        let title = self.page_title(&crate::i18n::current());
        let subtitle = self.subtitle(&crate::i18n::current());
        let detail_switch = self.detail_switch();
        let mut toggle = false;
        let mut auto = false;
        let mut tab_clicked = None;
        let mut ends = HeadClicks::default();
        if look == Look::DayBook {
            // index.html:1643-1645: the subtitle carries keycaps and the tabs sit at the right of
            // the head.
            let period = self.report.params.period;
            let labels = day_book::tab_labels(period);
            let labels = [labels[0].as_str(), labels[1].as_str()];
            page_head_with(
                ui,
                &title,
                |ui| draw_sub_parts(ui, &day_book::subtitle_of_type(period, self.types.name())),
                |ui| {
                    ends.draw(ui);
                    let size = egui::vec2(tab_strip_width(ui, &labels), ui.available_height());
                    tab_clicked = ui
                        .allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                            tab_strip(ui, &labels, day_book::tab_of(period)).clicked
                        })
                        .inner;
                },
            );
        } else if let Look::Mock(m) = look {
            self.draw_mock_head(ui, m, &title, subtitle.as_deref());
        } else {
            // index.html:1577: a drill level (a group, a ledger) has no action buttons; its keys
            // still offer Ctrl+E (index.html:1634).
            let drill_level = self.is_drill_level();
            let group_drill = self.group_of_drill().is_some();
            page_head(ui, &title, subtitle.as_deref(), |ui| {
                // index.html:1576: the detail switch, then the actions every report ends with.
                if !drill_level {
                    ends.draw(ui);
                }
                if look == Look::BalanceSheet {
                    (toggle, auto) = sheet_buttons(ui, detail_switch);
                } else if group_drill {
                    // Mock `balance-sheet.group`: Auto Column in the head (round s42).
                    auto = button(
                        ui,
                        &crate::i18n::lit("Auto Column"),
                        Some("Alt+N"),
                        ButtonKind::Secondary,
                    )
                    .clicked();
                }
            });
        }
        self.take_head_clicks(ends);
        if toggle {
            self.toggle_detail();
        }
        if auto {
            self.auto_column.wanted = true;
        }
        if let Some(tab) = tab_clicked
            && let Some(period) = day_book::period_of_tab(self.report.params.period, tab)
        {
            self.set_period(period);
        }
        if self.is_loading() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        match &self.notice {
            Some(Notice::Error(s)) => draw_error(ui, s),
            Some(Notice::Info(s)) => {
                let text = s.clone();
                let saved = self.print.saved_path().is_some();
                if draw_info(ui, &text, saved)
                    && let Some(note) = self.print.open_saved()
                {
                    self.notice = Some(note);
                }
            }
            None => {}
        }
        self.draw_period_editor(ui);
        self.draw_type_list(ui);
        self.draw_auto_column(ui);
        self.draw_configure(ui);
        self.draw_choices(ui);
    }

    fn take_head_clicks(&mut self, clicks: HeadClicks) {
        if clicks.export {
            self.export_wanted = true;
        }
        if clicks.print {
            // The button is "Print preview": while the preview is open it closes it.
            if self.print.preview().is_some() {
                self.print.close_preview();
            } else {
                self.print_wanted = true;
            }
        }
    }

    /// The head of a report drawn to the mock: tabs for the audit screen and the outstanding
    /// bills, and the buttons the mock puts at the right.
    #[allow(
        clippy::too_many_lines,
        reason = "one head: tabs, the buttons of each report and their clicks"
    )]
    fn draw_mock_head(&mut self, ui: &mut Ui, m: mock::Mock, title: &str, subtitle: Option<&str>) {
        let tabs: Vec<(String, bool)> = match m {
            mock::Mock::Audit(current) => mock::AuditTab::ALL
                .iter()
                .map(|t| (crate::i18n::lit(t.label()), *t == current))
                .collect(),
            mock::Mock::Outstanding { receivable } => {
                vec![
                    (crate::i18n::lit("Receivables"), receivable),
                    (crate::i18n::lit("Payables"), !receivable),
                ]
            }
            mock::Mock::Trial
            | mock::Mock::Stock
            | mock::Mock::Godowns
            | mock::Mock::Batches
            | mock::Mock::ProfitLoss
            | mock::Mock::CostSummary
            | mock::Mock::Cheques
            | mock::Mock::Forex
            | mock::Mock::ForexOutstanding { .. }
            | mock::Mock::Ratios
            | mock::Mock::Flow(_)
            | mock::Mock::Register(_) => Vec::new(),
        };
        let (mut goto, mut drill, mut letters) = (false, false, false);
        let drill_level = self.is_drill_level();
        let mut ends = HeadClicks::default();
        let mut detail = false;
        let mut auto = false;
        let detail_switch = self.detail_switch();
        let mut clicked = None;
        let sub = subtitle.unwrap_or_default().to_owned();
        let t = crate::ui::tokens(ui);
        let drawing_tabs = !tabs.is_empty();
        let labels: Vec<&str> = tabs.iter().map(|(l, _)| l.as_str()).collect();
        let selected = tabs.iter().position(|(_, on)| *on);
        page_head_with(
            ui,
            title,
            |ui| {
                ui.label(para_text(&sub, crate::theme::TEXT_BODY, t.text_2));
            },
            |ui| {
                if !drill_level {
                    ends.draw(ui);
                }
                if drawing_tabs {
                    let size = egui::vec2(tab_strip_width(ui, &labels), ui.available_height());
                    clicked = ui
                        .allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                            tab_strip(ui, &labels, selected).clicked
                        })
                        .inner;
                    if matches!(m, mock::Mock::Outstanding { .. }) {
                        let label = crate::i18n::t("s110.docs.open");
                        letters =
                            button(ui, &label, Some("Alt+L"), ButtonKind::Secondary).clicked();
                    }
                    return;
                }
                match m {
                    mock::Mock::Trial => {
                        goto = button(
                            ui,
                            &crate::i18n::lit("Budget Variance"),
                            Some("F10"),
                            ButtonKind::Secondary,
                        )
                        .clicked();
                        auto = button(
                            ui,
                            &crate::i18n::lit("Auto Column"),
                            Some("Alt+N"),
                            ButtonKind::Secondary,
                        )
                        .clicked();
                    }
                    mock::Mock::Stock => {
                        drill = button(
                            ui,
                            &crate::i18n::lit("Stock items"),
                            Some("Enter"),
                            ButtonKind::Secondary,
                        )
                        .clicked();
                        auto = button(
                            ui,
                            &crate::i18n::lit("Auto Column"),
                            Some("Alt+N"),
                            ButtonKind::Secondary,
                        )
                        .clicked();
                    }
                    mock::Mock::Godowns => {
                        detail = button(
                            ui,
                            &crate::i18n::lit(detail_switch),
                            Some("Alt+F1"),
                            ButtonKind::Secondary,
                        )
                        .clicked();
                    }
                    mock::Mock::ProfitLoss => {
                        detail = button(
                            ui,
                            &crate::i18n::lit(detail_switch),
                            Some("Alt+F1"),
                            ButtonKind::Secondary,
                        )
                        .clicked();
                        auto = button(
                            ui,
                            &crate::i18n::lit("Auto Column"),
                            Some("Alt+N"),
                            ButtonKind::Secondary,
                        )
                        .clicked();
                    }
                    mock::Mock::Outstanding { .. }
                    | mock::Mock::Audit(_)
                    | mock::Mock::Batches
                    | mock::Mock::CostSummary
                    | mock::Mock::Cheques
                    | mock::Mock::Forex
                    | mock::Mock::ForexOutstanding { .. }
                    | mock::Mock::Ratios
                    | mock::Mock::Flow(_)
                    | mock::Mock::Register(_) => {}
                }
            },
        );
        self.take_head_clicks(ends);
        if goto {
            self.budget_list_wanted = true;
        }
        if drill {
            self.drill_wanted = true;
        }
        if letters {
            self.letters_wanted = true;
        }
        if detail {
            self.toggle_detail();
        }
        if auto {
            self.auto_column.wanted = true;
        }
        if let Some(i) = clicked {
            let kind = match m {
                mock::Mock::Audit(_) => mock::AuditTab::ALL.get(i).map(|t| t.kind()),
                mock::Mock::Outstanding { .. } => {
                    Some(ReportKind::Outstanding { receivable: i == 0 })
                }
                mock::Mock::Trial
                | mock::Mock::Stock
                | mock::Mock::Godowns
                | mock::Mock::Batches
                | mock::Mock::ProfitLoss
                | mock::Mock::CostSummary
                | mock::Mock::Cheques
                | mock::Mock::Forex
                | mock::Mock::ForexOutstanding { .. }
                | mock::Mock::Ratios
                | mock::Mock::Flow(_)
                | mock::Mock::Register(_) => None,
            };
            if let Some(kind) = kind {
                self.switch_kind(kind);
            }
        }
    }

    /// Shows another report of the same family (a tab): the placeholder until the engine answers,
    /// so the old report is never shown under the new tab.
    fn switch_kind(&mut self, kind: ReportKind) {
        let Some(run) = self.worker.as_mut() else {
            return;
        };
        if run.engine.kind == kind {
            return;
        }
        run.engine.kind = kind;
        // The period asked for, not the one the previous report carried (the audit reports carry
        // the whole calendar).
        let params = ViewParams {
            period: run.engine.period,
            ..self.report.params
        };
        self.report = pending_report(params);
        self.lines = None;
        self.read.take();
        self.selected = 0;
        self.refresh(params);
    }

    fn draw(&mut self, ui: &mut Ui) -> ScreenAction {
        if self.print.preview().is_some() {
            return self.draw_print_preview(ui);
        }
        let keys = self.take_keys(ui.ctx());
        let mut action = ScreenAction::Stay;
        for cmd in &keys {
            if let ScreenAction::Push(screen) = self.run(*cmd) {
                action = ScreenAction::Push(screen);
            }
        }
        let look = self.look();
        self.draw_head(ui, look);
        if self.print.is_rendering() {
            crate::screens::print_preview::draw_busy(ui);
        }
        if self.report.columns.is_empty()
            && self.report.rows.is_empty()
            && !self.is_loading()
            && matches!(self.notice, Some(Notice::Error(_)))
        {
            // The engine refused the report: the note above says why, and there is no table to
            // draw (no empty card, no figure).
            self.footer = None;
            self.selected_line = None;
            return action;
        }
        if self.is_loading() && self.report.rows.is_empty() {
            // Nothing has arrived yet: say so, and draw no figure.
            self.draw_waiting(ui);
            self.footer = None;
            self.selected_line = None;
            return action;
        }

        let balance = if look == Look::BalanceSheet {
            balance::vertical_balance(&self.report)
        } else {
            None
        };
        let day_cols = if look == Look::DayBook {
            day_book::day_columns(&self.report.columns)
        } else {
            None
        };
        let (selected, scroll) = (self.selected, self.scroll_pending);
        let day_card = day_cols.filter(|_| !self.report.rows.is_empty());
        let events = if let Some(cols) = day_card {
            // The day book draws its own card with the footnote under it (B7 holds).
            let (events, foot) = egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    day_book::draw(ui, &self.report, cols, selected, scroll)
                })
                .inner;
            self.footer = Some(foot);
            events
        } else if let Some(b) = &balance {
            // The balance sheet draws its own card with the check and the notes pinned under the
            // statement (B7 holds inside the card).
            let (events, foot) = egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    balance::draw(ui, &self.report, b, selected, scroll)
                })
                .inner;
            self.footer = Some(foot);
            if events.open_stock {
                self.open_stock_items();
            }
            events
        } else {
            self.draw_plain(ui, look, selected, scroll)
        };
        self.scroll_pending = false;
        if let Some(i) = events.clicked {
            self.selected = i.min(self.last_row());
        }
        if let Some(i) = events.opened {
            self.selected = i.min(self.last_row());
            if let ScreenAction::Push(screen) = self.drill() {
                action = ScreenAction::Push(screen);
            }
        }
        if !keys.is_empty() {
            ui.ctx().request_repaint();
        }
        action
    }

    /// The skeleton of this report's table while nothing has arrived (s28).
    fn draw_waiting(&self, ui: &mut Ui) {
        let title = self.page_title(&crate::i18n::current());
        draw_loading(
            ui,
            &title,
            loading_cols(self.source.worker_base().map(|p| &p.kind)),
        );
    }

    /// The print preview in place of the report: the page head as on the report, then the
    /// engine's pages and the card that saves them (the mock's `profit-and-loss.print-preview`).
    fn draw_print_preview(&mut self, ui: &mut Ui) -> ScreenAction {
        let look = self.look();
        self.draw_head(ui, look);
        self.footer = None;
        self.selected_line = None;
        self.print.draw_preview(ui);
        ui.ctx().request_repaint();
        ScreenAction::Stay
    }

    /// The warning note over a stock summary whose items have no value, when some have none
    /// (round s96): the engine's reason for each, as the mock's `stock-summary.item-refused`.
    fn unshown_banner(&self, look: Look) -> Option<(String, String)> {
        match look {
            Look::Mock(mock::Mock::Stock | mock::Mock::Godowns | mock::Mock::Batches) => {
                stock_words::banner(&self.report)
            }
            Look::Mock(
                mock::Mock::ProfitLoss
                | mock::Mock::Trial
                | mock::Mock::Outstanding { .. }
                | mock::Mock::Audit(_)
                | mock::Mock::CostSummary
                | mock::Mock::Cheques
                | mock::Mock::Forex
                | mock::Mock::ForexOutstanding { .. }
                | mock::Mock::Ratios
                | mock::Mock::Flow(_)
                | mock::Mock::Register(_),
            )
            | Look::Generic
            | Look::DayBook
            | Look::BalanceSheet => None,
        }
    }

    /// The warning note a provisional stock puts over the figures of `look`, when it does.
    fn provisional_banner(&self, look: Look) -> Option<(String, String)> {
        match look {
            Look::Mock(
                m @ (mock::Mock::ProfitLoss
                | mock::Mock::Stock
                | mock::Mock::Godowns
                | mock::Mock::Batches),
            ) => {
                let items = if matches!(
                    m,
                    mock::Mock::Stock | mock::Mock::Godowns | mock::Mock::Batches
                ) {
                    mock::provisional_row_labels(&self.report)
                } else {
                    Vec::new()
                };
                mock::provisional_banner(m, &mock::pl_provisional_reasons(&self.report), &items)
            }
            Look::Mock(
                mock::Mock::Trial
                | mock::Mock::Outstanding { .. }
                | mock::Mock::Audit(_)
                | mock::Mock::CostSummary
                | mock::Mock::Cheques
                | mock::Mock::Forex
                | mock::Mock::ForexOutstanding { .. }
                | mock::Mock::Ratios
                | mock::Mock::Flow(_)
                | mock::Mock::Register(_),
            )
            | Look::Generic
            | Look::DayBook
            | Look::BalanceSheet => None,
        }
    }

    /// The generic table, or the empty day book's card, with the footnote under it.
    fn draw_plain(
        &mut self,
        ui: &mut Ui,
        look: Look,
        selected: usize,
        scroll: bool,
    ) -> TableEvents {
        let empty_day = look == Look::DayBook && self.report.rows.is_empty();
        if empty_day {
            // The empty day book is a card with its voucher buttons, the footnote under it.
            let (chosen, foot) = egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    day_book::draw_empty(ui, &self.report, self.types.name())
                })
                .inner;
            self.footer = Some(foot);
            self.open_wanted = chosen;
            TableEvents::default()
        } else {
            // The footnote is a bottom panel added before the table, so the table takes the
            // space left above it and the footnote stays inside the screen, above the key bar
            // (B7).
            let footer = egui::Panel::bottom("u7-footer")
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 6)))
                .show(ui, |ui| self.draw_footer(ui, look))
                .response
                .rect;
            self.footer = Some(footer);
            let (report, read) = (self.shown(), self.read());
            let side = &self.side;
            let (mut side_click, mut open_stock) = (None, false);
            // index.html `plScreen` and `stockScreen`: a provisional stock puts a warning note
            // over the figures. The engine's reason (it names the item) is the note's text; the
            // marked lines say which figures depend on it.
            let mut banners: Vec<(String, String)> =
                self.provisional_banner(look).into_iter().collect();
            banners.extend(self.unshown_banner(look));
            let drawn = egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    for (lead, rest) in &banners {
                        // Both banners carry the "Open stock items" button (index.html:1661
                        // `plScreen`, index.html:2237 `stockScreen`). A summary with some items
                        // provisional and others refused tells both.
                        open_stock |= draw_provisional_banner(ui, lead, rest, true);
                        ui.add_space(8.0);
                    }
                    if look == Look::Mock(mock::Mock::Audit(mock::AuditTab::Integrity)) {
                        generic::draw_certificate(ui, report)
                    } else if side.ledger().is_some() {
                        let (drawn, click) =
                            draw_beside_card(ui, (report, read), side, selected, scroll);
                        side_click = click;
                        drawn
                    } else {
                        generic::draw(ui, report, read, selected, scroll)
                    }
                })
                .inner;
            match side_click {
                Some(ledger_side::SideClick::Alter) => self.alter_wanted = true,
                Some(ledger_side::SideClick::Letters) => self.letters_wanted = true,
                None => {}
            }
            if open_stock {
                self.open_stock_items();
            }
            self.selected_line = drawn.selected;
            drawn.events
        }
    }

    /// The banner's "Open stock items" button: the next frame opens the stock items master (the
    /// mock's `data-go` to `masters` / `items`).
    pub fn open_stock_items(&mut self) {
        self.stock_items_wanted = true;
    }

    /// The footnote under a table: the report's notes, and what the day book does not show yet.
    /// The balance sheet draws its own (see [`balance::draw`]).
    fn draw_footer(&self, ui: &mut Ui, look: Look) {
        let t = crate::ui::tokens(ui);
        for line in &self.report.notes {
            // A note the catalogue knows reads in the screen's language; others stay as written.
            // A date in it reads as every shown date does (UX review F-40).
            ui.label(
                egui::RichText::new(crate::ui::format::dates_in_text(&note_words::note_words(
                    line,
                )))
                .size(crate::theme::TEXT_META)
                .color(t.text_3),
            );
        }
        // The AI badge sentence only in a release with the assistant (UX review F-24).
        if look == Look::DayBook && crate::release::ai_enabled() {
            note(
                ui,
                NoteKind::Info,
                &crate::i18n::lit(day_book::NOT_RECORDED),
            );
        }
    }

    fn draw_period_editor(&mut self, ui: &mut Ui) {
        let base = ui.scope_id().with("u7-period");
        let Some(edit) = self.period_edit.as_mut() else {
            return;
        };
        let (mut apply, mut cancel) = (false, false);
        let kind = edit.kind;
        ui.group(|ui| {
            ui.label(crate::i18n::lit(match kind {
                EditorKind::Date => "Date (DD-MM-YYYY)",
                EditorKind::Period => "Period (DD-MM-YYYY)",
            }));
            ui.horizontal(|ui| {
                ui.label(crate::i18n::lit(match kind {
                    EditorKind::Date => "Date",
                    EditorKind::Period => "From",
                }));
                // A date typed replaces the one the field was filled with.
                for (field, text) in [("from", &edit.from), ("to", &edit.to)] {
                    super::voucher_sheet::select_when_reached(ui, base.with(field), text);
                }
                let from = ui.add(
                    crate::ui::form::line(&mut edit.from)
                        .id(base.with("from"))
                        .desired_width(110.0),
                );
                if edit.focus_pending {
                    from.request_focus();
                    edit.focus_pending = false;
                }
                match kind {
                    EditorKind::Date => {}
                    EditorKind::Period => {
                        ui.label(crate::i18n::lit("To"));
                        ui.add(
                            crate::ui::form::line(&mut edit.to)
                                .id(base.with("to"))
                                .desired_width(110.0),
                        );
                    }
                }
            });
            ui.horizontal(|ui| {
                let button = |ui: &mut Ui, words: &str, key: &str, kind: ButtonKind| {
                    button(ui, &crate::i18n::lit(words), Some(key), kind).clicked()
                };
                apply = button(ui, "Apply", "Enter", ButtonKind::Primary);
                cancel = button(ui, "Cancel", "Esc", ButtonKind::Secondary);
            });
        });
        if apply {
            self.apply_period_edit();
        } else if cancel {
            self.cancel_period_edit();
        }
    }
}

/// Body rows of the report skeleton (mock `reportLoading`: ten rows).
const LOADING_ROWS: usize = 10;

/// The receivables skeleton's columns (mock `receivables.loading`): date, reference, party,
/// pending, due on, overdue days.
const OUTSTANDING_COLS: [crate::ui::skeleton::Col; 6] = [
    crate::ui::skeleton::Col::text(1.0, 0.7),
    crate::ui::skeleton::Col::text(1.0, 0.6),
    crate::ui::skeleton::Col::text(3.0, 0.55),
    crate::ui::skeleton::Col::figure(1.0, 0.7),
    crate::ui::skeleton::Col::text(1.0, 0.6),
    crate::ui::skeleton::Col::figure(1.0, 0.4),
];

/// The stock summary skeleton's columns (mock `stock-summary.loading`): item, quantity, rate,
/// value.
const STOCK_COLS: [crate::ui::skeleton::Col; 4] = [
    crate::ui::skeleton::Col::text(3.0, 0.55),
    crate::ui::skeleton::Col::figure(1.0, 0.6),
    crate::ui::skeleton::Col::figure(1.0, 0.6),
    crate::ui::skeleton::Col::figure(1.0, 0.7),
];

/// The skeleton columns for a report of `kind`: the shape of its table to come.
fn loading_cols(kind: Option<&ReportKind>) -> &'static [crate::ui::skeleton::Col] {
    if matches!(kind, Some(ReportKind::Outstanding { .. })) {
        &OUTSTANDING_COLS
    } else if matches!(kind, Some(ReportKind::StockSummary)) {
        &STOCK_COLS
    } else {
        &crate::ui::skeleton::REPORT_COLS
    }
}

/// The report while it computes (index.html `balance-sheet.loading`): a card with a line that
/// says so, then a table skeleton shaped like the report, named "Loading <title>", that never
/// looks like a figure.
fn draw_loading(ui: &mut Ui, title: &str, cols: &[crate::ui::skeleton::Col]) {
    let t = crate::ui::tokens(ui);
    let k = crate::ui::kind(ui);
    egui::Frame::new()
        .fill(t.surface)
        .stroke(egui::Stroke::new(crate::theme::border_width(k), t.border))
        .corner_radius(crate::theme::RADIUS_M)
        .shadow(crate::theme::shadow_1(k))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            // index.html:1579: a clock, the line, an Esc keycap, then the rest of the sentence.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = crate::theme::SPACE_2;
                crate::ui::icon::icon(ui, crate::ui::icon::Icon::Clock, t.text_2);
                ui.label(
                    egui::RichText::new(crate::i18n::lit("Computing from all vouchers\u{2026}"))
                        .size(crate::theme::TEXT_BODY)
                        .color(t.text_2),
                );
                keycap(ui, "Esc");
                ui.label(
                    egui::RichText::new(crate::i18n::lit(
                        "cancels. The previous result is not shown as current.",
                    ))
                    .size(crate::theme::TEXT_BODY)
                    .color(t.text_2),
                );
            });
            // index.html reportLoading puts the table 12px under the line; the line's Esc keycap
            // makes it 4px taller here than there, so 8px keeps the table where the mock has it.
            ui.add_space(8.0);
            crate::ui::skeleton::table(
                ui,
                &crate::ui::skeleton::loading(title),
                cols,
                LOADING_ROWS,
            );
        });
}

/// Draws a subtitle made of text and keycaps on one line, in the subtitle's ink.
fn draw_sub_parts(ui: &mut Ui, parts: &[day_book::SubPart]) {
    let t = crate::ui::tokens(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for part in parts {
            match part {
                day_book::SubPart::Text(text) => {
                    ui.label(para_text(text, crate::theme::TEXT_BODY, t.text_2));
                }
                day_book::SubPart::Key(key) => {
                    keycap(ui, key);
                }
            }
        }
    });
}

/// Reads this frame's keys. While the period editor is open only Enter and Esc count, so the
/// arrows belong to the text fields. Alt+F1 comes first in the table because egui ignores extra
/// Alt and Shift when it matches a plain key.
/// `auto_column`: the report takes Alt+N ([`ReportViewScreen::has_auto_column`]).
/// The rows after the opening balance of a ledger's Ledger Monthly Summary (its months) or Daily
/// Breakup of Ledger (its days, round s56): `None` for any other report, the reason in words
/// when the period's months cannot be laid out.
fn breakup_periods(params: &ReportParams) -> Option<Result<Vec<ledgerly_core::Period>, String>> {
    if !matches!(params.kind, ReportKind::LedgerVouchers(_)) {
        return None;
    }
    match &params.columns {
        ledgerly_api::ColumnSpec::Monthly => Some(
            ledgerly_core::FinancialYear::containing(params.period.from())
                .map_err(|e| e.to_string())
                .and_then(|fy| {
                    ledgerly_api::month_periods(params.period, fy).map_err(|e| e.to_string())
                }),
        ),
        ledgerly_api::ColumnSpec::Comparative(days) => {
            let wanted = ledgerly_api::day_periods(params.period).ok()?;
            (*days == wanted).then_some(Ok(wanted))
        }
        ledgerly_api::ColumnSpec::Single
        | ledgerly_api::ColumnSpec::ValuationMethods
        | ledgerly_api::ColumnSpec::Layout(_) => None,
    }
}

/// The layout of a ledger's report (rounds s44, s56, s57).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LedgerLayout {
    /// The Ledger Monthly Summary: a row per month.
    Monthly,
    /// The summary with Auto Column, Quarterly: a column per quarter, then the engine's Total.
    Quarterly,
    /// The Daily Breakup of Ledger: a row per day.
    Daily,
}

/// The summary layout `params` asks of a ledger's report, or `None` for its vouchers in one
/// column and for any other report. Quarters and days are recognised exactly as the engine
/// recognises them: the period's own, in order.
pub(super) fn ledger_layout(params: &ReportParams) -> Option<LedgerLayout> {
    if !matches!(params.kind, ReportKind::LedgerVouchers(_)) {
        return None;
    }
    match &params.columns {
        ledgerly_api::ColumnSpec::Monthly => Some(LedgerLayout::Monthly),
        ledgerly_api::ColumnSpec::Single
        | ledgerly_api::ColumnSpec::ValuationMethods
        | ledgerly_api::ColumnSpec::Layout(_) => None,
        ledgerly_api::ColumnSpec::Comparative(periods) => {
            // The engine takes days first, so a one-day period reads as days.
            if ledgerly_api::day_periods(params.period).is_ok_and(|days| *periods == days) {
                return Some(LedgerLayout::Daily);
            }
            let quarters = ledgerly_core::FinancialYear::containing(params.period.from())
                .ok()
                .and_then(|fy| ledgerly_api::quarter_periods(params.period, fy).ok());
            (quarters.as_ref() == Some(periods)).then_some(LedgerLayout::Quarterly)
        }
    }
}

/// A line under a Daily Breakup naming `extreme` and every day that closed on it, with the day
/// labels the breakup's own rows carry (round s57).
fn extreme_row(
    name: &str,
    extreme: &ledgerly_api::BalanceExtreme,
    report: &ViewReport,
) -> Option<ViewRow> {
    let days = ledgerly_api::day_periods(report.params.period).ok()?;
    let labels = extreme
        .days
        .iter()
        .map(|day| {
            let at = days.iter().position(|p| p.from() == *day)?;
            report.rows.get(at + 1).map(|r| r.label.clone())
        })
        .collect::<Option<Vec<_>>>()?;
    Some(ViewRow {
        key: None,
        label: format!("{name} · {}", labels.join(", ")),
        depth: 0,
        kind: ViewRowKind::Text,
        cells: vec![
            ViewCell::Empty,
            ViewCell::Empty,
            ViewCell::Amount(extreme.balance),
        ],
    })
}

fn ledger_layout_of(run: Option<&WorkerRun>) -> Option<LedgerLayout> {
    ledger_layout(&run?.engine)
}

/// The ledger keys a report takes: F6 (Monthly, round s44) and Ctrl+F6 (Daily, round s56).
#[derive(Debug, Clone, Copy)]
pub(super) struct LedgerKeys {
    pub(super) monthly: bool,
    pub(super) daily: bool,
    /// F12 sets an option of the report (round s57).
    pub(super) configure: bool,
}

fn read_keys(
    ctx: &Context,
    editing: bool,
    look: Look,
    auto_column: bool,
    ledger: LedgerKeys,
) -> Vec<KeyCmd> {
    let LedgerKeys {
        monthly,
        daily,
        configure,
    } = ledger;
    let mut out = Vec::new();
    ctx.input_mut(|i| {
        if editing {
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                out.push(KeyCmd::ApplyPeriod);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                out.push(KeyCmd::CancelPeriod);
            }
            return;
        }
        // TallyHelp "Viewing Day Book": in the day book F2 changes the date and Alt+F2 the
        // period; elsewhere F2 edits the period. Alt+F2 comes before F2 for the reason above.
        let f2 = match look {
            Look::DayBook => KeyCmd::EditDate,
            Look::BalanceSheet | Look::Generic | Look::Mock(_) => KeyCmd::EditPeriod,
        };
        let table = [
            (Modifiers::ALT, Key::F1, KeyCmd::ToggleDetail),
            (Modifiers::ALT, Key::F2, KeyCmd::EditPeriod),
            (Modifiers::NONE, Key::F2, f2),
            (Modifiers::NONE, Key::Enter, KeyCmd::Open),
            (Modifiers::NONE, Key::ArrowUp, KeyCmd::Up),
            (Modifiers::NONE, Key::ArrowDown, KeyCmd::Down),
            // index.html:1634 and 1656: "J / K" Move.
            (Modifiers::NONE, Key::J, KeyCmd::Down),
            (Modifiers::NONE, Key::K, KeyCmd::Up),
            (Modifiers::NONE, Key::PageUp, KeyCmd::PageUp),
            (Modifiers::NONE, Key::PageDown, KeyCmd::PageDown),
            (Modifiers::NONE, Key::Home, KeyCmd::First),
            (Modifiers::NONE, Key::End, KeyCmd::Last),
            // index.html:1624 and 1634: Ctrl+E exports.
            (Modifiers::COMMAND, Key::E, KeyCmd::Export),
            // Ctrl+P prints the open report (index.html:1839); see design/PARITY-GAPS.md.
            (Modifiers::COMMAND, Key::P, KeyCmd::Print),
        ];
        if look == Look::Mock(mock::Mock::Trial) && i.consume_key(Modifiers::NONE, Key::F10) {
            out.push(KeyCmd::BudgetVariance);
        }
        if look == Look::DayBook && i.consume_key(Modifiers::NONE, Key::F4) {
            out.push(KeyCmd::ChooseType);
        }
        if auto_column && i.consume_key(Modifiers::ALT, Key::N) {
            out.push(KeyCmd::AutoColumn);
        }
        // Ctrl+F6 before F6 (round s56).
        if daily && i.consume_key(Modifiers::COMMAND, Key::F6) {
            out.push(KeyCmd::Daily);
        }
        if monthly && i.consume_key(Modifiers::NONE, Key::F6) {
            out.push(KeyCmd::Monthly);
        }
        if configure && i.consume_key(Modifiers::NONE, Key::F12) {
            out.push(KeyCmd::Configure);
        }
        for (modifiers, key, cmd) in table {
            if i.consume_key(modifiers, key) {
                out.push(cmd);
            }
        }
    });
    out
}

impl ReportViewScreen {
    /// The letters to the parties this report is about (round s110): from the bills receivable or
    /// payable, every party with a line, a reminder or a statement; from a customer's or a
    /// supplier's vouchers, that party's statement for the period shown.
    /// `None` until Alt+L or a button asks.
    fn take_letters(&mut self) -> Option<crate::screens::party_docs::PartyDocsScreen> {
        use ledgerly_api::PartyDocKind;
        if !std::mem::take(&mut self.letters_wanted) {
            return None;
        }
        let engine = &self.worker.as_ref()?.engine;
        let (kind, parties) = if let ReportKind::Outstanding { receivable } = engine.kind {
            let parties = self
                .report
                .rows
                .iter()
                .filter_map(|row| match row.key {
                    Some(ViewKey::Ledger(id)) => Some(id),
                    Some(_) | None => None,
                })
                .collect();
            let kind = if receivable {
                PartyDocKind::Reminder
            } else {
                PartyDocKind::Statement
            };
            (kind, parties)
        } else {
            (PartyDocKind::Statement, vec![self.side.party()?])
        };
        Some(crate::screens::party_docs::PartyDocsScreen::new(
            kind,
            engine.period,
            engine.as_of,
            parties,
        ))
    }

    /// Alt+L asks for the letters, on the reports that offer them and while nothing is typed.
    fn read_letters_key(&mut self, ui: &Ui) {
        let offered = self.side.party().is_some()
            || matches!(self.look(), Look::Mock(mock::Mock::Outstanding { .. }));
        if offered
            && self.period_edit.is_none()
            && self.print.preview().is_none()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(Modifiers::ALT, Key::L))
        {
            self.letters_wanted = true;
        }
    }

    /// `hints` with Alt+I, Alt+A and Alt+2 added, before Esc, when the cursor is on a voucher of a
    /// register or a ledger (round s103): the Day Book lists them itself.
    fn with_voucher_keys(&self, mut hints: Vec<KeyHint>) -> Vec<KeyHint> {
        if !matches!(self.look(), Look::Generic | Look::Mock(_))
            || self.voucher_under_cursor().is_none()
        {
            return hints;
        }
        let at = hints
            .iter()
            .position(|hint| hint.keys == "Esc")
            .unwrap_or(hints.len());
        let tail = hints.split_off(at);
        hints.extend([
            KeyHint::new("Alt+I", crate::i18n::lit("Insert")),
            KeyHint::new("Alt+A", crate::i18n::lit("Add")),
            KeyHint::new("Alt+2", crate::i18n::lit("Duplicate")),
        ]);
        hints.extend(tail);
        hints
    }
}

impl Screen for ReportViewScreen {
    fn voucher_under_cursor(&self) -> Option<ledgerly_core::VoucherId> {
        if self.period_edit.is_some()
            || self.types.is_open()
            || self.auto_column.is_open()
            || self.configure.is_open()
            || self.choices.is_open()
            || self.print.preview().is_some()
        {
            return None;
        }
        match self.shown().rows.get(self.selected)?.key {
            Some(ViewKey::Voucher(id)) => Some(id),
            Some(_) | None => None,
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        let row = self.selected_row()?;
        // A voucher line is named by its voucher number (its label is the other ledger's name,
        // which many vouchers share).
        if row.kind == ViewRowKind::Voucher {
            let number = self
                .report
                .columns
                .iter()
                .position(|c| c == "Voucher No")
                .and_then(|i| row.cells.get(i));
            if let Some(ViewCell::Text(number)) = number {
                return Some(number.clone());
            }
        }
        Some(row.label.clone())
    }

    fn title(&self, tr: &crate::i18n::Tr) -> String {
        // The crumb uses the page title's wording for the screens drawn to the mock
        // (index.html:1572: "Balance sheet").
        match self.look() {
            Look::BalanceSheet | Look::DayBook => self.page_title(tr),
            Look::Mock(m) => tr.lit(m.crumb()),
            Look::Generic => self.generic_title(tr),
        }
    }

    fn crumb(&self, tr: &crate::i18n::Tr) -> String {
        // Round s56: the mock's crumbs for a ledger's summary and breakup
        // (`balance-sheet.ledger-monthly`, `.ledger-daily`); round s57: the quarters are the
        // summary too (`balance-sheet.ledger-quarterly`).
        match ledger_layout_of(self.worker.as_ref()) {
            Some(LedgerLayout::Monthly | LedgerLayout::Quarterly) => tr.lit("Monthly summary"),
            Some(LedgerLayout::Daily) => tr.lit("Daily breakup"),
            None => self.title(tr),
        }
    }

    fn page_title(&self, tr: &crate::i18n::Tr) -> String {
        match self.look() {
            Look::BalanceSheet => tr.t("report.balance_sheet"),
            Look::DayBook => tr.t("report.day_book"),
            Look::Mock(m) => tr.lit(m.page_title()),
            Look::Generic => self.generic_title(tr),
        }
    }

    fn subtitle(&self, tr: &crate::i18n::Tr) -> Option<String> {
        let period = self.report.params.period;
        if let Some(sub) = self.layout_subtitle() {
            return Some(sub);
        }
        match self.look() {
            Look::BalanceSheet => {
                let as_of = self
                    .worker
                    .as_ref()
                    .map_or(period.to(), |run| run.engine.as_of);
                let sub = balance::subtitle(as_of);
                Some(match self.auto_column.chosen {
                    auto_column::AutoColumns::None => sub,
                    other @ (auto_column::AutoColumns::Daily
                    | auto_column::AutoColumns::Monthly
                    | auto_column::AutoColumns::Quarterly
                    | auto_column::AutoColumns::HalfYearly
                    | auto_column::AutoColumns::Yearly
                    | auto_column::AutoColumns::ValuationMethods) => {
                        format!("{sub} · {}", crate::i18n::lit(other.label()))
                    }
                })
            }
            Look::DayBook => Some(day_book::subtitle(period)),
            Look::Mock(m) => {
                let as_of = self
                    .worker
                    .as_ref()
                    .map_or(period.to(), |run| run.engine.as_of);
                // The period asked for, not the one the report carries: the audit reports carry
                // the whole calendar.
                let asked = self.worker.as_ref().map_or(period, |run| run.engine.period);
                let sub = m.subtitle(as_of, asked, self.report.params.detail);
                // Mock `profit-and-loss.monthly`: "... · by group · Monthly".
                Some(match self.auto_column.chosen {
                    auto_column::AutoColumns::None => sub,
                    other @ (auto_column::AutoColumns::Daily
                    | auto_column::AutoColumns::Monthly
                    | auto_column::AutoColumns::Quarterly
                    | auto_column::AutoColumns::HalfYearly
                    | auto_column::AutoColumns::Yearly
                    | auto_column::AutoColumns::ValuationMethods) => {
                        format!("{sub} · {}", crate::i18n::lit(other.label()))
                    }
                })
            }
            Look::Generic if self.is_drill_level() => {
                let as_of = self
                    .worker
                    .as_ref()
                    .map_or(period.to(), |run| run.engine.as_of);
                let sub = balance::drill_subtitle(as_of);
                // Mock `balance-sheet.group-monthly`: "... · Monthly" (round s42).
                Some(match self.auto_column.chosen {
                    auto_column::AutoColumns::None => sub,
                    other @ (auto_column::AutoColumns::Daily
                    | auto_column::AutoColumns::Monthly
                    | auto_column::AutoColumns::Quarterly
                    | auto_column::AutoColumns::HalfYearly
                    | auto_column::AutoColumns::Yearly
                    | auto_column::AutoColumns::ValuationMethods) => {
                        format!("{sub} · {}", crate::i18n::lit(other.label()))
                    }
                })
            }
            Look::Generic => Some(format!(
                "{}  |  {}",
                period_text(period),
                tr.lit(self.report.params.detail.label())
            )),
        }
    }

    fn sidebar_title(&self, tr: &crate::i18n::Tr) -> String {
        if let Some(origin) = &self.origin {
            return origin.clone();
        }
        match self.look() {
            Look::Mock(mock::Mock::Outstanding { .. }) => tr.t("sidebar.outstanding"),
            Look::BalanceSheet | Look::DayBook | Look::Mock(_) | Look::Generic => self.title(tr),
        }
    }

    fn key_bar_name(&self, tr: &crate::i18n::Tr) -> String {
        if self.print.preview().is_some() {
            return tr.lit("Print preview");
        }
        if self.is_computing() {
            // index.html:1579: while the report computes the bar says so and offers only Esc.
            return tr.lit("Computing");
        }
        match self.look() {
            Look::Mock(m) => tr.lit(m.key_bar_name()),
            Look::BalanceSheet | Look::DayBook | Look::Generic => self.page_title(tr),
        }
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        if self.print.preview().is_some() {
            // index.html:2272: the preview's key bar.
            return vec![
                KeyHint::new("P", crate::i18n::lit("Print")),
                KeyHint::new("Ctrl+P", crate::i18n::lit("Save as PDF")),
                KeyHint::new("Esc", crate::i18n::lit("Close")),
            ];
        }
        if self.is_computing() {
            return vec![KeyHint::new("Esc", crate::i18n::lit("Cancel"))];
        }
        let hints: Vec<KeyHint> = match self.look() {
            Look::BalanceSheet => vec![
                KeyHint::new("J / K", crate::i18n::lit("Move")),
                KeyHint::new("Enter", crate::i18n::lit("Drill in")),
                KeyHint::new("Esc", crate::i18n::lit("Back up")),
                KeyHint::new("Alt+F1", crate::i18n::lit(self.detail_switch())),
                KeyHint::new("Alt+N", crate::i18n::lit("Auto Column")),
                KeyHint::new("Ctrl+E", crate::i18n::lit("Export")),
                KeyHint::new("F2", crate::i18n::lit("Period")),
            ],
            Look::DayBook => vec![
                KeyHint::new("J / K", crate::i18n::lit("Move")),
                KeyHint::new("Enter", crate::i18n::lit("Alter voucher")),
                KeyHint::new("Ctrl+Enter", crate::i18n::lit("Display voucher")),
                KeyHint::new("Alt+X", crate::i18n::lit("Cancel")),
                KeyHint::new("Alt+D", crate::i18n::lit("Delete")),
                KeyHint::new("Alt+I", crate::i18n::lit("Insert")),
                KeyHint::new("Alt+A", crate::i18n::lit("Add")),
                KeyHint::new("Alt+2", crate::i18n::lit("Duplicate")),
                KeyHint::new("F2", crate::i18n::lit("Date")),
                KeyHint::new("F4", crate::i18n::lit("Voucher type")),
                KeyHint::new("Esc", crate::i18n::lit("Back")),
            ],
            Look::Mock(m) => m
                .keys()
                .into_iter()
                .map(|(k, a)| KeyHint::new(k, crate::i18n::lit(a)))
                .collect(),
            Look::Generic => vec![
                KeyHint::new("J / K", crate::i18n::lit("Move")),
                KeyHint::new("Enter", crate::i18n::lit("Open")),
                KeyHint::new("Esc", crate::i18n::lit("Back up")),
                KeyHint::new("Alt+F1", crate::i18n::lit("Condensed or detailed")),
            ]
            .into_iter()
            // Mock `balance-sheet.group`'s key bar: Alt+N after Alt+F1 (round s42).
            // Mock `balance-sheet.ledger`'s key bar: F6 Monthly after Alt+F1 (round s44).
            .chain(
                self.ledger_of_vouchers()
                    .map(|_| KeyHint::new("F6", crate::i18n::lit("Monthly"))),
            )
            // Mock `balance-sheet.ledger` and `.ledger-monthly`: Ctrl+F6 Daily (round s56).
            .chain(
                self.has_daily()
                    .then(|| KeyHint::new("Ctrl+F6", crate::i18n::lit("Daily"))),
            )
            .chain(
                (self.group_of_drill().is_some() || self.ledger_summary())
                    .then(|| KeyHint::new("Alt+N", crate::i18n::lit("Auto Column"))),
            )
            // Mock `balance-sheet.ledger-quarterly` and `.ledger-daily`: F12 Configure (round s57).
            .chain(
                self.config_option()
                    .map(|_| KeyHint::new("F12", crate::i18n::lit("Configure"))),
            )
            .chain(
                self.side
                    .party()
                    .map(|_| KeyHint::new("Alt+L", crate::i18n::t("s110.docs.open"))),
            )
            .chain([
                KeyHint::new("Ctrl+E", crate::i18n::lit("Export")),
                KeyHint::new("F2", crate::i18n::lit("Period")),
            ])
            .collect(),
        };
        self.with_choice_keys(self.with_voucher_keys(hints))
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tick(ctx.api.as_ref());
        self.poll_export();
        self.follow_side(ctx);
        self.types.open(ctx.books.as_ref());
        let valuation = self.valuation_columns_offered(ctx.books.as_ref());
        self.auto_column
            .open(self.ledger_summary(), valuation, self.stock_summary_open());
        self.configure.open(self.config_option());
        let mut action = ScreenAction::Stay;
        // Ctrl+Enter alters the ledger (index.html:1620) when the cursor is not on a voucher;
        // taken before the table reads Enter. On a voucher it opens it for display.
        if self.side.ledger().is_some()
            && !self.on_voucher()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))
        {
            self.alter_wanted = true;
        }
        self.read_letters_key(ui);
        self.run_choices(ui, ctx);
        self.read_display_key(ui);
        if let ScreenAction::Push(screen) = self.draw(ui) {
            action = ScreenAction::Push(screen);
        }
        if std::mem::take(&mut self.alter_wanted)
            && let Some(ledger) = self.side.ledger()
        {
            action = ScreenAction::Push(Box::new(
                crate::screens::masters::MastersScreen::altering_ledger(ledger),
            ));
        }
        if let Some(screen) = self.take_letters() {
            action = ScreenAction::Push(Box::new(screen));
        }
        if std::mem::take(&mut self.stock_items_wanted) {
            action =
                ScreenAction::Push(Box::new(crate::screens::masters::MastersScreen::with_kind(
                    crate::screens::masters::MasterKind::StockItem,
                )));
        }
        if std::mem::take(&mut self.budget_list_wanted) {
            // The List of Budgets for the trial balance as it is shown: its period and date.
            match self
                .worker
                .as_ref()
                .map(|run| with_view(&run.engine, self.report.params, run.engine.as_of))
            {
                Some(params) => {
                    action = ScreenAction::Push(Box::new(
                        crate::screens::budgets::BudgetPickScreen::new(params),
                    ));
                }
                None => self.fail(crate::i18n::lit(
                    "This report has no worker to compare a budget with.",
                )),
            }
        }
        if std::mem::take(&mut self.drill_wanted)
            && let ScreenAction::Push(screen) = self.drill()
        {
            action = ScreenAction::Push(screen);
        }
        if let Some(wanted) = self.open_wanted.take() {
            match crate::screens::ai_gate::open_voucher(wanted, ctx) {
                Ok(open) => action = open,
                Err(why) => self.notice = Some(Notice::Error(why)),
            }
        }
        self.run_export_request(ctx.api.as_ref());
        let was_previewing = self.print.preview().is_some();
        if let Some(note) = self.print.tick() {
            self.notice = Some(note);
        }
        if !was_previewing && self.print.preview().is_some() {
            // The preview opens on a clean page: an older note is not about this print.
            self.notice = None;
        }
        self.print.run_update(ctx.api.as_ref());
        self.run_print_request(ctx.api.as_ref());
        if self.is_exporting() || self.print.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        action
    }
}

/// A ledger's table with its card at the right (index.html:1609). Where the page is too narrow for
/// the table's names and figures beside the card, the table takes the whole width and the card goes
/// under it, a scroll away, so no name and no balance is cut (round s110).
fn draw_beside_card(
    ui: &mut egui::Ui,
    (report, read): (&ViewReport, &generic::Read),
    side: &ledger_side::LedgerSide,
    selected: usize,
    scroll: bool,
) -> (generic::Drawn, Option<ledger_side::SideClick>) {
    let room = ui.available_size();
    let beside = crate::screens::home::main_columns(room.x)
        .is_some_and(|(left, _)| left >= generic::ledger_width(report, read));
    let (mut drawn, mut click) = (None, None);
    if beside {
        crate::screens::home::draw::split(
            ui,
            |ui| drawn = Some(generic::draw(ui, report, read, selected, scroll)),
            |ui| click = side.draw(ui),
        );
    } else {
        egui::ScrollArea::vertical()
            .id_salt("ledger-and-card")
            .show(ui, |ui| {
                ui.allocate_ui(room, |ui| {
                    drawn = Some(generic::draw(ui, report, read, selected, scroll));
                });
                ui.add_space(12.0);
                click = side.draw(ui);
            });
    }
    (
        drawn.unwrap_or_else(|| generic::draw(ui, report, read, selected, scroll)),
        click,
    )
}

/// The amber note over a report with provisional figures: an alert icon, the lead sentence in bold
/// and the rest (the mock's `.note.warn`).
/// Returns whether its "Open stock items" button (drawn only with `with_button`) was clicked.
pub(super) fn draw_provisional_banner(
    ui: &mut Ui,
    lead: &str,
    rest: &str,
    with_button: bool,
) -> bool {
    let mut clicked = false;
    crate::ui::note::note_with_icon(ui, NoteKind::Warn, Icon::Alert, |ui, ink| {
        // One paragraph: the lead in bold, the rest after it on the same line (the mock's `<b>`).
        let size = crate::theme::TEXT_META;
        let mut job = egui::text::LayoutJob::default();
        job.append(
            lead,
            0.0,
            egui::TextFormat::simple(crate::ui::bold_font(ui, size), ink),
        );
        job.append(
            &format!(" {rest}"),
            0.0,
            egui::TextFormat::simple(egui::FontId::proportional(size), ink),
        );
        // The button sits at the end of the paragraph, as the mock's inline `<button>` does.
        ui.horizontal_wrapped(|ui| {
            ui.label(job);
            if with_button {
                clicked = button(
                    ui,
                    &crate::i18n::lit("Open stock items"),
                    None,
                    ButtonKind::Secondary,
                )
                .clicked();
            }
        });
    });
    clicked
}

/// The green note over a report after something went right (an export, a saved PDF). A saved PDF
/// gets the mock's "PDF saved." lead and an Open file button; the return is `true` when it was
/// clicked (the mock's `profit-and-loss.print-saved`).
fn draw_info(ui: &mut Ui, text: &str, saved_pdf: bool) -> bool {
    let mut open = false;
    let (lead, rest) = match text.strip_prefix("Saved PDF to ") {
        Some(path) if saved_pdf => ("PDF saved.", format!("It was written to {path}")),
        Some(_) | None => ("", text.to_owned()),
    };
    crate::ui::note::note_with_icon(ui, NoteKind::Ok, Icon::Check, |ui, ink| {
        ui.horizontal_wrapped(|ui| {
            if !lead.is_empty() {
                ui.label(
                    egui::RichText::new(lead)
                        .font(crate::ui::bold_font(ui, crate::theme::TEXT_META))
                        .color(ink),
                );
            }
            ui.label(para_text(&rest, crate::theme::TEXT_META, ink));
            if saved_pdf {
                open = button(
                    ui,
                    &crate::i18n::lit("Open file"),
                    None,
                    ButtonKind::Secondary,
                )
                .clicked();
            }
        });
    });
    ui.add_space(8.0);
    open
}

/// The red note over a report the engine refused or could not run: the words the engine gave,
/// with the lead sentence in bold (the mock's `audit.unsupported`).
fn draw_error(ui: &mut Ui, text: &str) {
    let (lead, rest) = match text.split_once(": ") {
        Some((lead, rest)) => {
            let lead = crate::i18n::lit(lead);
            let lead = crate::i18n::tf("report.error_lead", &[("lead", &lead)]);
            (lead, rest.to_owned())
        }
        None => (crate::i18n::t("report.not_shown"), text.to_owned()),
    };
    crate::ui::note::note_with_icon(ui, NoteKind::Bad, Icon::Alert, |ui, ink| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(lead)
                    .font(crate::ui::bold_font(ui, crate::theme::TEXT_META))
                    .color(ink),
            );
            ui.label(para_text(&rest, crate::theme::TEXT_META, ink));
        });
    });
    ui.add_space(8.0);
}

/// The placeholder a worker-mode screen shows until its first report arrives: no rows, no
/// figures.
fn pending_report(params: ViewParams) -> ViewReport {
    ViewReport {
        token: ReportToken("pending".to_owned()),
        title: "Report".to_owned(),
        params,
        columns: Vec::new(),
        rows: Vec::new(),
        totals: Vec::new(),
        notes: Vec::new(),
    }
}

#[cfg(test)]
mod loading_card {
    //! The loading state is a card that says what is happening, with placeholder bars, never a
    //! figure (mock v2 `balance-sheet.loading`).
    //!
    //! provenance: index.html:1579: "Computing from all vouchers… Esc cancels. The previous
    //! result is not shown as current." over a table skeleton (s28: `reportLoading`).
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "test code: the fixture is known to build"
    )]

    use super::*;
    use egui::Shape;
    use ledgerly_api::{ColumnSpec, Detail};
    use time::macros::date;

    fn texts(shape: &Shape, out: &mut Vec<String>) {
        if let Shape::Text(t) = shape {
            out.push(t.galley.text().to_owned());
        } else if let Shape::Vec(inner) = shape {
            for s in inner {
                texts(s, out);
            }
        }
    }

    #[test]
    fn a_pending_balance_sheet_says_it_is_computing() {
        let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 11 - 21)).unwrap();
        let params = ReportParams {
            kind: ReportKind::BalanceSheet,
            period,
            as_of: date!(2026 - 11 - 21),
            scenario: ledgerly_model::Scenario::Actual,
            detail: Detail::Condensed,
            columns: ColumnSpec::Single,
            filter: ledgerly_api::ReportFilter::default(),
            exceptions_only: false,
        };
        let mut screen = ReportViewScreen::worker(ReportSource::worker(params)).unwrap();
        assert!(screen.is_loading());
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            screen.draw(ui);
        });
        let mut drawn = Vec::new();
        for clipped in &out.shapes {
            texts(&clipped.shape, &mut drawn);
        }
        out.drop_without_applying_deltas();
        assert!(
            drawn
                .iter()
                .any(|t| t.starts_with("Computing from all vouchers")),
            "texts drawn: {drawn:?}"
        );
        assert!(
            drawn.iter().all(|t| !t.contains("Loading the report")),
            "texts drawn: {drawn:?}"
        );
        // s28: the placeholder is a table skeleton named for the report (index.html
        // `reportLoading(head,'Loading Balance sheet')`), drawn with the line above.
        assert_eq!(
            crate::ui::skeleton::shown(&ctx),
            vec!["Loading Balance sheet".to_owned()]
        );
    }
}

#[cfg(test)]
mod saved_pdf_note {
    //! A saved PDF is announced as the mock's `profit-and-loss.print-saved` does.
    //!
    //! provenance: design/mock-v2/index.html, state `profit-and-loss.print-saved`: a green note
    //! that leads with "PDF saved." and offers an "Open file" button.

    use super::*;

    fn painted(saved: bool) -> Vec<String> {
        fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                egui::Shape::Noop
                | egui::Shape::Circle(_)
                | egui::Shape::Ellipse(_)
                | egui::Shape::LineSegment { .. }
                | egui::Shape::Path(_)
                | egui::Shape::Band(_)
                | egui::Shape::Rect(_)
                | egui::Shape::Mesh(_)
                | egui::Shape::QuadraticBezier(_)
                | egui::Shape::CubicBezier(_)
                | egui::Shape::Callback(_) => {}
            }
        }
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _clicked = draw_info(ui, "Saved PDF to /books/pl.pdf.", saved);
        });
        let mut texts = Vec::new();
        for clipped in &out.shapes {
            walk(&clipped.shape, &mut texts);
        }
        out.drop_without_applying_deltas();
        texts
    }

    #[test]
    fn a_saved_pdf_leads_with_pdf_saved_and_offers_open_file() {
        let texts = painted(true);
        assert!(texts.iter().any(|t| t == "PDF saved."), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Open file"), "{texts:?}");
        assert!(
            texts
                .iter()
                .any(|t| t.contains("It was written to /books/pl.pdf.")),
            "{texts:?}"
        );
    }

    #[test]
    fn any_other_note_has_no_open_file_button() {
        let texts = painted(false);
        assert!(!texts.iter().any(|t| t == "Open file"), "{texts:?}");
    }
}
