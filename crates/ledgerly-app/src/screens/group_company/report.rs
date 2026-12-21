//! An open group company: its Trial Balance, Balance Sheet and Profit & Loss A/c (mock `group.*`).
//!
//! The report is `GroupCompany::report_typed`, run on a file job; this screen only draws the
//! answer. A refusal (a member that is missing, protected or newer) comes as a kind that names the
//! member, and is worded here in the language on screen (`words`); no report is drawn with it. A
//! group has no vouchers, masters or returns: no company is open, so the shell answers the keys of
//! those screens in words.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{Key, Modifiers, RichText};
use ledgerly_api::{
    Cell, ColumnSpec, Detail, ExportFormat, GroupCompany, GroupError, GroupExport, GroupRefusal,
    GroupReport, MemberLayout, Report, ReportFilter, ReportKind, ReportParams,
};
use ledgerly_core::{FinancialYear, Period};
use ledgerly_model::Scenario;

use super::period::{Edit, PeriodEdit};
use super::words;
use crate::i18n::{Tr, lit};
use crate::screens::report_view::export_file_name_as;
use crate::shell::{KeyHint, spawn_file_job};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::format;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::{para, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// What the screen shows of the last answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// The group's report.
    Table {
        /// The group's name.
        group: String,
        /// The first day of the period and the last.
        period: (ledgerly_core::Date, ledgerly_core::Date),
        /// The column headings. The first is the word "Particulars" in English, put in the
        /// language on screen when it is drawn; the others are the report's own.
        heads: Vec<String>,
        /// The rows: the label, then one text per column.
        rows: Vec<Vec<String>>,
        /// The totals row, one text per column, or none. The first is the word "Total" in English,
        /// put in the language on screen when it is drawn.
        totals: Vec<String>,
        /// The notes under the table.
        notes: Vec<String>,
    },
    /// No report: the group or a member cannot be had, in words that name it.
    Refused(String),
}

/// Which of the three reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    TrialBalance,
    BalanceSheet,
    ProfitAndLoss,
}

impl Kind {
    fn title(self) -> String {
        match self {
            Kind::TrialBalance => lit("Trial Balance"),
            Kind::BalanceSheet => lit("Balance Sheet"),
            Kind::ProfitAndLoss => lit("Profit & Loss A/c"),
        }
    }

    fn engine(self) -> ReportKind {
        match self {
            Kind::TrialBalance => ReportKind::TrialBalance,
            Kind::BalanceSheet => ReportKind::BalanceSheet,
            Kind::ProfitAndLoss => ReportKind::ProfitAndLoss,
        }
    }
}

/// What a frame asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Show(Kind),
    OpenAuto,
    Export(ExportFormat),
    Print,
    Switch,
    OpenPeriod,
    Period(Edit),
    Leave,
}

/// What stopped a report or an export, kept as the program's own kinds so it can be said in the
/// language on screen.
#[derive(Debug)]
enum Stopped {
    /// The group or a member refuses the report.
    Group(GroupRefusal),
    /// The group's file cannot be read.
    Load(GroupError),
    /// Anything else, in the words the program gave.
    Text(String),
}

impl Stopped {
    /// The words in English, as the API gives them.
    fn english(&self) -> String {
        match self {
            Stopped::Group(refusal) => refusal.to_unsupported().reason,
            Stopped::Load(error) => error.to_string(),
            Stopped::Text(text) => text.clone(),
        }
    }

    /// The words in the language on screen.
    fn words(&self) -> String {
        match self {
            Stopped::Group(refusal) => words::refusal_text(refusal),
            Stopped::Load(error) => words::error_text(error),
            Stopped::Text(text) => text.clone(),
        }
    }
}

/// What a notice under the head says.
#[derive(Debug)]
enum Said {
    /// A sentence of the screen's own, or a path written to.
    Text(String),
    /// A refusal of an export or of the print.
    Stopped(Stopped),
}

/// The answer a report job sends back.
struct Answer {
    shown: Shown,
    stopped: Option<Stopped>,
}

/// The answer an export job sends back.
enum Exported {
    /// The file written.
    Written(String),
    /// Why nothing was written.
    Stopped(Stopped),
}

/// The open group company.
pub struct GroupReportScreen {
    file: PathBuf,
    dir: PathBuf,
    folder: Option<PathBuf>,
    /// Opened from the company switch (F3): Esc goes back to where F3 was pressed.
    from_switch: bool,
    kind: Kind,
    layout: MemberLayout,
    auto: Option<usize>,
    /// The period chosen with Alt+F2; none is the group's first financial year.
    period: Option<Period>,
    /// The period field, while it is open.
    edit: Option<PeriodEdit>,
    job: Option<Receiver<Result<Answer, String>>>,
    export: Option<Receiver<Result<Exported, String>>>,
    shown: Option<Shown>,
    stopped: Option<Stopped>,
    selected: usize,
    notice: Option<(NoteKind, Said)>,
    written: Option<String>,
}

impl std::fmt::Debug for GroupReportScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupReportScreen")
            .field("file", &self.file)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// The parameters of `kind` for `group`: the period `chosen`, or its own financial year from the
/// day it starts. The as-of date is the period's end.
fn params_for(
    group: &GroupCompany,
    kind: Kind,
    chosen: Option<Period>,
) -> Result<ReportParams, String> {
    let period = if let Some(period) = chosen {
        period
    } else {
        let year = FinancialYear::containing(group.from)
            .and_then(FinancialYear::end)
            .map_err(|e| e.to_string())?;
        Period::new(group.from, year).map_err(|e| e.to_string())?
    };
    Ok(ReportParams {
        kind: kind.engine(),
        period,
        as_of: period.to(),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    })
}

/// A cell as text, as the engine gave it.
fn cell_text(cell: &Cell) -> String {
    match cell {
        Cell::Amount(a) => format::balance(*a),
        Cell::Signed(p) => format::amount(*p),
        Cell::Qty(q) => format::quantity(*q),
        Cell::Text(s) => s.clone(),
        Cell::Date(d) => format::date(*d),
        Cell::Empty => String::new(),
        Cell::Provisional { amount, reason } => {
            format!("{} (provisional: {reason})", format::balance(*amount))
        }
        Cell::Unsupported(u) => format!("Unsupported: {} ({})", u.what, u.reason),
    }
}

/// The table for `report`. It runs on a file job, where the language on screen is not known, so its
/// own words stay in English here and [`GroupReportScreen::draw_table`] translates them.
fn table_of(group: &GroupCompany, period: Period, report: &Report) -> Shown {
    let mut heads = vec!["Particulars".to_owned()];
    heads.extend(report.columns.iter().map(|c| c.label.clone()));
    let rows = report
        .rows
        .iter()
        .map(|row| {
            let indent = " ".repeat(usize::from(row.depth).saturating_mul(2));
            let mut line = vec![format!("{indent}{}", row.label)];
            line.extend(row.cells.iter().map(cell_text));
            line
        })
        .collect();
    let totals = if report.totals.is_empty() {
        Vec::new()
    } else {
        let mut line = vec!["Total".to_owned()];
        line.extend(report.totals.iter().map(cell_text));
        line
    };
    Shown::Table {
        group: group.name.clone(),
        period: (period.from(), period.to()),
        heads,
        rows,
        totals,
        notes: report.notes.clone(),
    }
}

/// The refusal as the answer of a report job.
fn stopped_answer(stopped: Stopped) -> Answer {
    Answer {
        shown: Shown::Refused(stopped.english()),
        stopped: Some(stopped),
    }
}

/// Loads the group and adds up its report. Runs on a file job.
fn run_report(file: &Path, kind: Kind, layout: MemberLayout, chosen: Option<Period>) -> Answer {
    let group = match GroupCompany::load(file) {
        Ok(group) => group,
        Err(error) => return stopped_answer(Stopped::Load(error)),
    };
    let params = match params_for(&group, kind, chosen) {
        Ok(params) => params,
        Err(why) => return stopped_answer(Stopped::Text(why)),
    };
    match group.report_typed(&params, layout) {
        Ok(GroupReport::Report(report)) => Answer {
            shown: table_of(&group, params.period, &report),
            stopped: None,
        },
        Ok(GroupReport::Refused(refused)) => stopped_answer(Stopped::Group(refused)),
        Err(error) => stopped_answer(Stopped::Text(error.to_string())),
    }
}

/// Writes the report to the data folder, or says why not. Runs on a file job.
fn run_export(
    file: &Path,
    kind: Kind,
    layout: MemberLayout,
    chosen: Option<Period>,
    format: ExportFormat,
) -> Exported {
    let group = match GroupCompany::load(file) {
        Ok(group) => group,
        Err(error) => return Exported::Stopped(Stopped::Load(error)),
    };
    let params = match params_for(&group, kind, chosen) {
        Ok(params) => params,
        Err(why) => return Exported::Stopped(Stopped::Text(why)),
    };
    // The title holds a slash (Profit & Loss A/c), and the group's name is whatever its file says.
    let title = format!("{} {}", group.name, kind.title());
    let target = file.with_file_name(export_file_name_as(&title, format));
    match group.export_typed(&params, layout, format, &target) {
        Ok(GroupExport::Written) => Exported::Written(target.display().to_string()),
        Ok(GroupExport::Refused(refused)) => Exported::Stopped(Stopped::Group(refused)),
        Err(error) => Exported::Stopped(Stopped::Text(error.to_string())),
    }
}

impl GroupReportScreen {
    /// The group in `file`, opened on its Trial Balance. `dir` and `folder` are the picker's list
    /// folder and data folder, so Esc lists the picker again.
    #[must_use]
    pub fn new(file: PathBuf, dir: PathBuf, folder: Option<PathBuf>) -> Self {
        let mut screen = Self {
            file,
            dir,
            folder,
            from_switch: false,
            kind: Kind::TrialBalance,
            layout: MemberLayout::Total,
            auto: None,
            period: None,
            edit: None,
            job: None,
            export: None,
            shown: None,
            stopped: None,
            selected: 0,
            notice: None,
            written: None,
        };
        screen.refresh();
        screen
    }

    /// The same screen, opened from the company switch (F3) when `yes`: Esc then goes back to
    /// where F3 was pressed, not to the picker.
    #[must_use]
    pub fn opened_from_switch(mut self, yes: bool) -> Self {
        self.from_switch = yes;
        self
    }

    /// The company switch (F3) on top of this screen: the companies and the group companies of the
    /// data folder, with `open_now` marked when a company is open.
    fn switch_screen(&self, open_now: Option<&Path>) -> crate::screens::start::StartScreen {
        let listed = crate::recent::load(&self.dir).unwrap_or_default();
        let entries = crate::recent::switch_list(self.folder.as_deref(), listed);
        crate::screens::start::StartScreen::new(self.dir.clone(), entries)
            .for_switch(open_now)
            .with_group_folder(self.folder.clone())
            .with_folder(self.folder.clone())
    }

    /// Adds up the report again for the report and layout chosen.
    fn refresh(&mut self) {
        let (file, kind, layout) = (self.file.clone(), self.kind, self.layout);
        let chosen = self.period;
        self.selected = 0;
        match spawn_file_job(move || Ok(run_report(&file, kind, layout, chosen))) {
            Ok(rx) => self.job = Some(rx),
            Err(why) => {
                self.stopped = Some(Stopped::Text(why.clone()));
                self.shown = Some(Shown::Refused(why));
            }
        }
    }

    fn collect(&mut self) {
        if let Some(rx) = self.job.as_ref() {
            let answer = match rx.try_recv() {
                Ok(answer) => Some(answer),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    Some(Err(lit("The report could not be added up; try again.")))
                }
            };
            if let Some(answer) = answer {
                self.job = None;
                match answer {
                    Ok(done) => {
                        self.shown = Some(done.shown);
                        self.stopped = done.stopped;
                    }
                    Err(why) => {
                        self.shown = Some(Shown::Refused(why.clone()));
                        self.stopped = Some(Stopped::Text(why));
                    }
                }
            }
        }
        if let Some(rx) = self.export.as_ref() {
            let answer = match rx.try_recv() {
                Ok(answer) => Some(answer),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    Some(Err(lit("The file could not be written; try again.")))
                }
            };
            if let Some(answer) = answer {
                self.export = None;
                match answer {
                    Ok(Exported::Written(path)) => {
                        self.notice = Some((NoteKind::Ok, Said::Text(lit("Written to"))));
                        self.written = Some(path);
                    }
                    Ok(Exported::Stopped(stopped)) => {
                        self.notice = Some((NoteKind::Bad, Said::Stopped(stopped)));
                        self.written = None;
                    }
                    Err(why) => {
                        self.notice = Some((NoteKind::Bad, Said::Text(why)));
                        self.written = None;
                    }
                }
            }
        }
    }

    /// Shows the report `kind` ("1", "2", "3" on the keyboard).
    fn show(&mut self, kind: Kind) {
        if self.kind != kind || self.shown.is_none() {
            self.kind = kind;
            self.notice = None;
            self.refresh();
        }
    }

    /// Starts an export (or the print, which is refused in words by the API).
    fn export(&mut self, format: ExportFormat) {
        if self.export.is_some() {
            return;
        }
        let (file, kind, layout) = (self.file.clone(), self.kind, self.layout);
        let chosen = self.period;
        match spawn_file_job(move || Ok(run_export(&file, kind, layout, chosen, format))) {
            Ok(rx) => self.export = Some(rx),
            Err(why) => self.notice = Some((NoteKind::Bad, Said::Text(why))),
        }
    }

    /// Choices of the Auto Column list, top first.
    fn choices() -> [(MemberLayout, String); 2] {
        [
            (MemberLayout::Total, lit("None")),
            (MemberLayout::ByMember, lit("Member Companies")),
        ]
    }

    /// The first day and the last of the period the report is for: the one chosen, else the one
    /// the last report showed.
    #[must_use]
    pub fn period(&self) -> Option<(ledgerly_core::Date, ledgerly_core::Date)> {
        self.period
            .map(|p| (p.from(), p.to()))
            .or_else(|| match self.shown.as_ref()? {
                Shown::Table { period, .. } => Some(*period),
                Shown::Refused(_) => None,
            })
    }

    /// Whether the period field is open.
    #[must_use]
    pub fn period_editor_open(&self) -> bool {
        self.edit.is_some()
    }

    /// What is wrong with the dates typed into the period field, in the language on screen.
    #[must_use]
    pub fn period_error(&self) -> Option<&str> {
        self.edit.as_ref().and_then(PeriodEdit::error)
    }

    /// Types the two dates into the open period field (for a capture or a test that does not
    /// drive the text fields). Nothing happens while the field is closed.
    pub fn set_period_text(&mut self, from: &str, to: &str) {
        if let Some(edit) = self.edit.as_mut() {
            edit.set(from, to);
        }
    }

    /// Opens the period field, filled with the period on screen.
    fn open_period(&mut self) {
        self.edit = Some(PeriodEdit::open(self.period()));
    }

    /// Uses the dates typed: the reports are added up again for them. Dates that are not a period
    /// stay in the field with the words that say so.
    fn apply_period(&mut self) {
        let Some(edit) = self.edit.as_mut() else {
            return;
        };
        if let Some(period) = edit.period() {
            self.edit = None;
            self.period = Some(period);
            self.notice = None;
            self.refresh();
        }
    }

    /// The Auto Column list is open.
    #[must_use]
    pub fn auto_column_list_open(&self) -> bool {
        self.auto.is_some()
    }

    /// Whether the report shows a column for each member.
    #[must_use]
    pub fn shows_member_columns(&self) -> bool {
        self.layout == MemberLayout::ByMember
    }

    /// Whether a report or an export is still being worked out.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.export.is_some()
    }

    /// The title of the report on screen.
    #[must_use]
    pub fn report_title(&self) -> String {
        self.kind.title()
    }

    /// What the last answer shows, once there is one.
    #[must_use]
    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    /// The notice under the head (a file written, an export or print refused), as text in the
    /// language on screen.
    #[must_use]
    pub fn notice_text(&self) -> Option<String> {
        self.notice.as_ref().map(|(_, said)| self.notice_line(said))
    }

    /// What the report is refused for, in the language on screen, once it is.
    #[must_use]
    pub fn refusal_words(&self) -> Option<String> {
        match self.shown.as_ref()? {
            Shown::Refused(english) => Some(
                self.stopped
                    .as_ref()
                    .map_or_else(|| english.clone(), Stopped::words),
            ),
            Shown::Table { .. } => None,
        }
    }

    fn notice_line(&self, said: &Said) -> String {
        let text = match said {
            Said::Text(text) => text.clone(),
            Said::Stopped(stopped) => stopped.words(),
        };
        self.written
            .as_ref()
            .map_or_else(|| text.clone(), |path| format!("{text} {path}"))
    }

    fn take_keys(&mut self, ui: &egui::Ui) -> Option<Act> {
        ui.input_mut(|i| {
            if let Some(cursor) = self.auto {
                if i.consume_key(Modifiers::NONE, Key::Escape) {
                    self.auto = None;
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    self.auto = Some(cursor.saturating_add(1).min(1));
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    self.auto = Some(cursor.saturating_sub(1));
                }
                if i.consume_key(Modifiers::NONE, Key::Enter) {
                    let (layout, _) = Self::choices()
                        .into_iter()
                        .nth(cursor)
                        .unwrap_or((MemberLayout::Total, String::new()));
                    self.auto = None;
                    if layout != self.layout {
                        self.layout = layout;
                        self.refresh();
                    }
                }
                return None;
            }
            if let Some(edit) = self.edit.as_mut() {
                return edit.keys(i).map(Act::Period);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                return Some(Act::Leave);
            }
            if i.consume_key(Modifiers::ALT, Key::F2) || i.consume_key(Modifiers::NONE, Key::F2) {
                return Some(Act::OpenPeriod);
            }
            if i.consume_key(Modifiers::NONE, Key::F3) {
                return Some(Act::Switch);
            }
            if i.consume_key(Modifiers::ALT, Key::N) {
                return Some(Act::OpenAuto);
            }
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::E) {
                return Some(Act::Export(ExportFormat::Xlsx));
            }
            if i.consume_key(Modifiers::COMMAND, Key::E) {
                return Some(Act::Export(ExportFormat::Csv));
            }
            if i.consume_key(Modifiers::COMMAND, Key::P) {
                return Some(Act::Print);
            }
            for (key, kind) in [
                (Key::Num1, Kind::TrialBalance),
                (Key::Num2, Kind::BalanceSheet),
                (Key::Num3, Kind::ProfitAndLoss),
            ] {
                if i.consume_key(Modifiers::NONE, key) {
                    return Some(Act::Show(kind));
                }
            }
            if i.consume_key(Modifiers::NONE, Key::J)
                || i.consume_key(Modifiers::NONE, Key::ArrowDown)
            {
                self.selected = self.selected.saturating_add(1);
            }
            if i.consume_key(Modifiers::NONE, Key::K)
                || i.consume_key(Modifiers::NONE, Key::ArrowUp)
            {
                self.selected = self.selected.saturating_sub(1);
            }
            None
        })
    }

    fn draw_actions(&self, ui: &mut egui::Ui) -> Option<Act> {
        let mut act = None;
        ui.horizontal(|ui| {
            for (kind, key) in [
                (Kind::TrialBalance, "1"),
                (Kind::BalanceSheet, "2"),
                (Kind::ProfitAndLoss, "3"),
            ] {
                let style = if kind == self.kind {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                if button(ui, &kind.title(), Some(key), style).clicked() {
                    act = Some(Act::Show(kind));
                }
            }
            if button(ui, &lit("Period"), Some("Alt+F2"), ButtonKind::Secondary).clicked() {
                act = Some(Act::OpenPeriod);
            }
            if button(
                ui,
                &lit("Auto Column"),
                Some("Alt+N"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                act = Some(Act::OpenAuto);
            }
            if button(
                ui,
                &lit("Export to CSV"),
                Some("Ctrl+E"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                act = Some(Act::Export(ExportFormat::Csv));
            }
            if button(
                ui,
                &lit("Export to Excel"),
                Some("Ctrl+Shift+E"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                act = Some(Act::Export(ExportFormat::Xlsx));
            }
            if button(ui, &lit("Print"), Some("Ctrl+P"), ButtonKind::Secondary).clicked() {
                act = Some(Act::Print);
            }
        });
        act
    }

    fn draw_auto_list(ui: &mut egui::Ui, cursor: usize) {
        let t = tokens(ui);
        ui.label(
            RichText::new(lit("Auto Column"))
                .size(TEXT_META)
                .color(t.text_2),
        );
        for (i, (_, label)) in Self::choices().into_iter().enumerate() {
            let text = RichText::new(label).size(TEXT_BODY).color(t.text);
            // The list is chosen with the keys; the row only shows where the cursor is.
            let _row = ui.selectable_label(i == cursor, text);
        }
        ui.add_space(8.0);
    }

    fn draw_table(&self, ui: &mut egui::Ui, shown: &Shown) {
        let t = tokens(ui);
        match shown {
            Shown::Refused(english) => {
                let why = self
                    .stopped
                    .as_ref()
                    .map_or_else(|| english.clone(), Stopped::words);
                note(ui, NoteKind::Bad, &why);
                ui.add_space(6.0);
                para(
                    ui,
                    &lit("No report is shown with a member company left out."),
                    TEXT_META,
                    t.text_2,
                );
            }
            Shown::Table {
                heads,
                rows,
                totals,
                notes,
                ..
            } => {
                egui::ScrollArea::both().show(ui, |ui| {
                    egui::Grid::new(egui::Id::unique("group_report"))
                        .striped(true)
                        .num_columns(heads.len())
                        .show(ui, |ui| {
                            for (col, head) in heads.iter().enumerate() {
                                let head = own_word(head, col);
                                ui.label(
                                    RichText::new(head).size(TEXT_META).strong().color(t.text_3),
                                );
                            }
                            ui.end_row();
                            for (n, line) in rows.iter().enumerate() {
                                for (col, text) in line.iter().enumerate() {
                                    let mut text =
                                        RichText::new(text).size(TEXT_BODY).color(t.text);
                                    if n == self.selected {
                                        text = text.strong();
                                    }
                                    cell(ui, text, col > 0);
                                }
                                ui.end_row();
                            }
                            for (col, text) in totals.iter().enumerate() {
                                let text = RichText::new(own_word(text, col))
                                    .size(TEXT_BODY)
                                    .strong()
                                    .color(t.text);
                                cell(ui, text, col > 0);
                            }
                            ui.end_row();
                        });
                });
                for text in notes {
                    ui.add_space(6.0);
                    note(ui, NoteKind::Info, text);
                }
            }
        }
    }

    fn sub_text(&self, shown: Option<&Shown>) -> String {
        let layout = match self.layout {
            MemberLayout::Total => lit("Total of the member companies"),
            MemberLayout::ByMember => lit("Member Companies"),
        };
        match shown {
            Some(Shown::Table { group, period, .. }) => format!(
                "{group} · {} – {} · {layout}",
                format::date(period.0),
                format::date(period.1)
            ),
            Some(Shown::Refused(_)) | None => self.period.map_or_else(
                || layout.clone(),
                |period| {
                    format!(
                        "{} – {} · {layout}",
                        format::date(period.from()),
                        format::date(period.to())
                    )
                },
            ),
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui) -> Option<Act> {
        let sub = self.sub_text(self.shown.as_ref());
        page_head(ui, &self.kind.title(), Some(&sub), |_| {});
        let act = self.draw_actions(ui);
        ui.add_space(8.0);
        if let Some((kind, said)) = &self.notice {
            note(ui, *kind, &self.notice_line(said));
            ui.add_space(8.0);
        }
        let edited = self.edit.as_mut().and_then(|edit| edit.draw(ui));
        if let Some(cursor) = self.auto {
            Self::draw_auto_list(ui, cursor);
        }
        if self.job.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
            para(
                ui,
                &lit("Adding up the member companies..."),
                TEXT_BODY,
                tokens(ui).text_2,
            );
        } else if let Some(shown) = &self.shown {
            self.draw_table(ui, shown);
        }
        edited.map(Act::Period).or(act)
    }

    fn back(&self) -> ScreenAction {
        if self.from_switch {
            return ScreenAction::Pop;
        }
        ScreenAction::Replace(Box::new(crate::screens::start::start_again(
            &self.dir,
            self.folder.as_deref(),
        )))
    }
}

/// The text of a heading or of the totals row in column `col`: the first is the screen's own word, in
/// the language on screen; the others are the report's (figures, and headings that can be a
/// member's name) and are drawn as they are.
fn own_word(text: &str, col: usize) -> String {
    if col == 0 { lit(text) } else { text.to_owned() }
}

/// One grid cell: a figure is right-aligned.
fn cell(ui: &mut egui::Ui, text: RichText, figure: bool) {
    if figure {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(text);
        });
    } else {
        ui.label(text);
    }
}

impl Screen for GroupReportScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.lit("Group company")
    }

    fn shows_breadcrumbs(&self) -> bool {
        false
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        if self.edit.is_some() {
            return vec![
                KeyHint::new("", tr.lit("Period")),
                KeyHint::new("Tab", tr.lit("Next field")),
                KeyHint::new("Enter", tr.lit("Apply")),
                KeyHint::new("Esc", tr.lit("Cancel")),
            ];
        }
        if self.auto.is_some() {
            return vec![
                KeyHint::new("", tr.lit("Auto Column")),
                KeyHint::new("Up/Down", tr.lit("Choose")),
                KeyHint::new("Enter", tr.lit("Show")),
                KeyHint::new("Esc", tr.lit("Cancel")),
            ];
        }
        vec![
            KeyHint::new("", tr.lit("Group company")),
            KeyHint::new("1 / 2 / 3", tr.lit("Report")),
            KeyHint::new("J / K", tr.lit("Move")),
            KeyHint::new("Alt+F2", tr.lit("Period")),
            KeyHint::new("Alt+N", tr.lit("Auto Column")),
            KeyHint::new("Ctrl+E", tr.lit("Export to CSV")),
            KeyHint::new("Ctrl+Shift+E", tr.lit("Export to Excel")),
            KeyHint::new("Ctrl+P", tr.lit("Print")),
            KeyHint::new("F3", tr.lit("Switch company")),
            KeyHint::new("Esc", tr.lit("Back")),
        ]
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        match self.shown.as_ref()? {
            Shown::Table { rows, .. } => rows.get(self.selected)?.first().cloned(),
            Shown::Refused(_) => None,
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.collect();
        if self.export.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let keyed = self.take_keys(ui);
        let drawn = self.draw(ui);
        match keyed.or(drawn) {
            None => ScreenAction::Stay,
            Some(Act::Show(kind)) => {
                self.show(kind);
                ScreenAction::Stay
            }
            Some(Act::OpenAuto) => {
                self.auto = Some(usize::from(self.layout == MemberLayout::ByMember));
                ScreenAction::Stay
            }
            Some(Act::Export(format)) => {
                self.export(format);
                ScreenAction::Stay
            }
            Some(Act::Print) => {
                self.export(ExportFormat::Pdf);
                ScreenAction::Stay
            }
            Some(Act::Switch) => {
                let screen = self.switch_screen(ctx.company_file.as_deref());
                ScreenAction::Push(Box::new(screen))
            }
            Some(Act::OpenPeriod) => {
                self.open_period();
                ScreenAction::Stay
            }
            Some(Act::Period(Edit::Apply)) => {
                self.apply_period();
                ScreenAction::Stay
            }
            Some(Act::Period(Edit::Cancel)) => {
                self.edit = None;
                ScreenAction::Stay
            }
            Some(Act::Leave) => self.back(),
        }
    }
}
