//! The payroll screen, laid out as the mock's `payroll.*` states (`design/mock-v2/index.html`,
//! `SCREENS.payroll`): the pay sheet, an employee's pay slip, the attendance sheet, the salary
//! processed by the engine's auto-fill, the PF, ESI and professional tax statements, and the
//! Form 24Q and Form 16 data.
//!
//! Every figure is the engine's ([`ledgerly_api::Api::pay_sheet`], [`ledgerly_api::Api::pay_slip`],
//! [`ledgerly_api::Api::payroll_draft`] and the other payroll reports). The screen only lists
//! them; a total the engine does not give is left empty. A company with no payroll settings sees
//! why, and no figure. The first period, group, employee and quarter are picked as
//! `fetch::resolve` documents.

mod draw;
mod fetch;

use egui::Ui;
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{EmployeeGroupId, EmployeeId};
use ledgerly_core::{Date, Outcome};

pub use fetch::{EsiTotals, PayrollData, PayrollFeed, PfTotals, Selection, quarter_dates};

use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest};
use crate::{AppCtx, Screen, ScreenAction};

/// The tabs of the screen, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayrollTab {
    /// The pay sheet (1).
    PaySheet,
    /// One employee's pay slip (2).
    PaySlip,
    /// The attendance sheet (3).
    Attendance,
    /// The salary filled by the engine, to post (4).
    Process,
    /// PF, ESI and professional tax (5).
    Statutory,
    /// Form 24Q and Form 16 (6).
    IncomeTax,
}

impl PayrollTab {
    const ALL: [PayrollTab; 6] = [
        PayrollTab::PaySheet,
        PayrollTab::PaySlip,
        PayrollTab::Attendance,
        PayrollTab::Process,
        PayrollTab::Statutory,
        PayrollTab::IncomeTax,
    ];

    fn index(self) -> usize {
        match self {
            PayrollTab::PaySheet => 0,
            PayrollTab::PaySlip => 1,
            PayrollTab::Attendance => 2,
            PayrollTab::Process => 3,
            PayrollTab::Statutory => 4,
            PayrollTab::IncomeTax => 5,
        }
    }
}

/// A key or click the screen acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmd {
    /// 1 to 6: that tab.
    Tab(PayrollTab),
    /// Ctrl+F4: the process tab.
    Process,
    /// Enter: the pay slip of the pay sheet's cursor row.
    Open,
    /// J or Down: the next pay sheet row.
    Down,
    /// K or Up: the previous pay sheet row.
    Up,
    /// F4: the next group, or employee on the slip and Form 16.
    Next,
    /// Alt+F2: the next month with posted salary, going back.
    Period,
    /// Q: the next quarter of Form 24Q.
    Quarter,
    /// The "process for" box was clicked: the next process.
    NextProcess,
    /// Ctrl+A: post the voucher of the process tab.
    Post,
    /// Esc: back.
    Back,
}

/// What a post came back with.
type ActionReply = Result<String, String>;

/// The payroll screen.
pub struct PayrollScreen {
    /// The date the first period falls back to.
    today: Date,
    /// The tab on show.
    tab: PayrollTab,
    /// What the engine said.
    feed: PayrollFeed,
    /// What the reports are asked for; `None` until the first answer picks it.
    selection: Option<Selection>,
    /// The pay sheet row under the cursor.
    row: usize,
    /// The read in flight.
    call: Latest<PayrollFeed>,
    /// A read is wanted.
    wanted: bool,
    /// The post in flight.
    action: Latest<ActionReply>,
    /// What the last post said, and whether it went wrong.
    notice: Option<(String, bool)>,
    /// The strings of the current language.
    tr: Tr,
}

/// The item after `current` in `items`, wrapping; the first item when `current` is not there.
fn after<T: Copy + PartialEq>(items: &[T], current: T) -> Option<T> {
    let at = items.iter().position(|i| *i == current);
    match at {
        Some(i) => items.get(i + 1).or_else(|| items.first()).copied(),
        None => items.first().copied(),
    }
}

impl PayrollScreen {
    /// The screen; the period falls back to the month of `today` when no salary is posted.
    #[must_use]
    pub fn new(today: Date) -> Self {
        Self {
            today,
            tab: PayrollTab::PaySheet,
            feed: PayrollFeed::Loading,
            selection: None,
            row: 0,
            call: Latest::default(),
            wanted: true,
            action: Latest::default(),
            notice: None,
            tr: crate::i18n::current(),
        }
    }

    /// What the engine said last.
    #[must_use]
    pub fn feed(&self) -> &PayrollFeed {
        &self.feed
    }

    /// The tab on show.
    #[must_use]
    pub fn tab(&self) -> PayrollTab {
        self.tab
    }

    /// What the reports are asked for, once the first answer has picked it.
    #[must_use]
    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    /// What the last post said.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(t, _)| t.as_str())
    }

    /// Whether a call is running or wanted, or the first answer has not come.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.wanted
            || self.call.is_pending()
            || self.action.is_pending()
            || matches!(self.feed, PayrollFeed::Loading)
    }

    fn data(&self) -> Option<&PayrollData> {
        match &self.feed {
            PayrollFeed::Ready(d) => Some(d),
            PayrollFeed::Loading | PayrollFeed::NotSet { .. } | PayrollFeed::Failed(_) => None,
        }
    }

    /// The employee on the pay sheet's cursor row.
    fn sheet_employee(&self) -> Option<EmployeeId> {
        match &self.data()?.sheet {
            Outcome::Value(s) => s
                .rows
                .get(self.row.min(s.rows.len().saturating_sub(1)))
                .map(|r| r.employee),
            Outcome::Unsupported(_) => None,
        }
    }

    fn employee_name(&self, id: Option<EmployeeId>) -> Option<String> {
        let id = id?;
        self.data()?.employees.get(&id).map(|e| e.name.clone())
    }

    fn tick(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        if let Some(worker) = worker {
            if !self.wanted
                && !self.call.is_pending()
                && let Some(data) = self.data()
                && self.selection.as_ref() != Some(&data.selection)
            {
                self.wanted = true;
            }
            if self.wanted {
                self.wanted = false;
                let (today, selection) = (self.today, self.selection.clone());
                self.call
                    .start(worker, move |api| fetch::fetch(api, today, selection));
            }
        }
        match self.call.poll() {
            Some(Done::Ready(feed)) => {
                if let PayrollFeed::Ready(data) = &feed
                    && self.selection.is_none()
                {
                    self.selection = Some(data.selection.clone());
                }
                self.feed = feed;
            }
            Some(Done::Lost) => self.feed = PayrollFeed::Failed(self.tr.t("payroll.lost")),
            None => {}
        }
        match self.action.poll() {
            Some(Done::Ready(Ok(text))) => {
                self.notice = Some((text, false));
                self.wanted = true;
            }
            Some(Done::Ready(Err(text))) => self.notice = Some((text, true)),
            Some(Done::Lost) => self.notice = Some((self.tr.t("payroll.lost"), true)),
            None => {}
        }
    }

    /// F4: the next group (with every employee after the last), or the next employee on the
    /// slip and Form 16.
    fn next(&mut self) {
        let Some(data) = self.data() else {
            return;
        };
        let mut groups: Vec<Option<EmployeeGroupId>> =
            data.groups.iter().map(|(id, _)| Some(*id)).collect();
        groups.push(None);
        let employees: Vec<Option<EmployeeId>> =
            data.employees.keys().map(|id| Some(*id)).collect();
        let tab = self.tab;
        let Some(s) = self.selection.as_mut() else {
            return;
        };
        match tab {
            PayrollTab::PaySheet | PayrollTab::Attendance | PayrollTab::Statutory => {
                if let Some(g) = after(&groups, s.group) {
                    s.group = g;
                    self.row = 0;
                }
            }
            PayrollTab::Process => {
                if let Some(g) = after(&groups, s.process_group) {
                    s.process_group = g;
                }
            }
            PayrollTab::PaySlip => {
                if let Some(e) = after(&employees, s.employee) {
                    s.employee = e;
                }
            }
            PayrollTab::IncomeTax => {
                if let Some(e) = after(&employees, s.form16) {
                    s.form16 = e;
                }
            }
        }
    }

    /// Alt+F2: the month before the period that has posted salary, wrapping to the newest.
    fn period(&mut self) {
        let Some(data) = self.data() else {
            return;
        };
        let months = data.salary_months.clone();
        let Some(s) = self.selection.as_mut() else {
            return;
        };
        let older = months.iter().rev().copied().find(|m| *m < s.period.0);
        if let Some(period) = older
            .or_else(|| months.last().copied())
            .and_then(crate::screens::tds::month_of)
        {
            s.period = period;
            self.row = 0;
        }
    }

    fn apply(&mut self, cmd: Cmd, worker: Option<&crate::worker::ApiWorker>) -> ScreenAction {
        if matches!(self.feed, PayrollFeed::NotSet { .. }) {
            return match cmd {
                Cmd::Back => ScreenAction::Pop,
                Cmd::Tab(_)
                | Cmd::Process
                | Cmd::Open
                | Cmd::Down
                | Cmd::Up
                | Cmd::Next
                | Cmd::Period
                | Cmd::Quarter
                | Cmd::NextProcess
                | Cmd::Post => ScreenAction::Stay,
            };
        }
        match cmd {
            Cmd::Back => return ScreenAction::Pop,
            Cmd::Tab(tab) => self.tab = tab,
            Cmd::Process => self.tab = PayrollTab::Process,
            Cmd::Open => {
                if self.tab == PayrollTab::PaySheet
                    && let Some(employee) = self.sheet_employee()
                    && let Some(s) = self.selection.as_mut()
                {
                    s.employee = Some(employee);
                    self.tab = PayrollTab::PaySlip;
                }
            }
            Cmd::Down => {
                if self.tab == PayrollTab::PaySheet
                    && let Some(Outcome::Value(sheet)) = self.data().map(|d| &d.sheet)
                    && self.row + 1 < sheet.rows.len()
                {
                    self.row += 1;
                }
            }
            Cmd::Up => {
                if self.tab == PayrollTab::PaySheet {
                    self.row = self.row.saturating_sub(1);
                }
            }
            Cmd::Next => self.next(),
            Cmd::Period => self.period(),
            Cmd::Quarter => {
                if let Some(s) = self.selection.as_mut() {
                    s.quarter = s.quarter % 4 + 1;
                }
            }
            Cmd::NextProcess => {
                if let Some(s) = self.selection.as_mut() {
                    s.process = match s.process {
                        Process::Salary => Process::PfContribution,
                        Process::PfContribution => Process::EsiContribution,
                        Process::EsiContribution => Process::NpsContribution,
                        Process::NpsContribution => Process::Salary,
                    };
                }
            }
            Cmd::Post => {
                if self.tab == PayrollTab::Process {
                    self.post(worker);
                }
            }
        }
        ScreenAction::Stay
    }

    /// Posts the voucher the process tab shows. After the post the process tab keeps its
    /// choices, so it then shows the engine's reason why the same salary cannot be processed
    /// twice; the reports read again.
    fn post(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        if self.action.is_pending() {
            return;
        }
        let Some(data) = self.data() else {
            return;
        };
        if !matches!(data.draft, Some(Outcome::Value(_))) {
            self.notice = Some((self.tr.t("payroll.process.nothing"), true));
            return;
        }
        let Some(selection) = self.selection.clone() else {
            return;
        };
        let tr = self.tr.clone();
        self.action.start(worker, move |api| {
            fetch::post(api, &selection)
                .map(|number| tr.tf("payroll.process.posted", &[("number", &number)]))
        });
    }

    /// The group's name in `data`; "All employees" for none, its number when it has no name.
    fn group_name(&self, data: &PayrollData, group: Option<EmployeeGroupId>) -> String {
        match group {
            None => self.tr.t("payroll.all_employees"),
            Some(g) => data
                .groups
                .iter()
                .find(|(id, _)| *id == g)
                .map_or_else(|| g.0.to_string(), |(_, n)| n.clone()),
        }
    }

    fn subtitle_text(&self, tr: &Tr) -> String {
        match &self.feed {
            PayrollFeed::Ready(data) => tr.tf(
                "payroll.subtitle",
                &[
                    ("company", &data.company),
                    ("pf", &data.config.pf_establishment),
                    ("esi", &data.config.esi_employer_code),
                ],
            ),
            PayrollFeed::NotSet { company } => {
                tr.tf("payroll.subtitle_off", &[("company", company)])
            }
            PayrollFeed::Loading | PayrollFeed::Failed(_) => String::new(),
        }
    }
}

/// Reads the screen's keys. The letter and number keys and Enter are not read while a text
/// field has the keyboard. Ctrl+F4 is read before F4 and Alt+F2 before anything else on F2,
/// since a key read with fewer modifiers also matches one pressed with more.
fn read_keys(ui: &Ui) -> Vec<Cmd> {
    use egui::{Key, Modifiers};
    let ctx = ui.ctx();
    let typing = ctx.egui_wants_keyboard_input();
    let mut out = Vec::new();
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::COMMAND, Key::F4) {
            out.push(Cmd::Process);
        }
        if i.consume_key(Modifiers::ALT, Key::F2) {
            out.push(Cmd::Period);
        }
        if i.consume_key(Modifiers::NONE, Key::F4) {
            out.push(Cmd::Next);
        }
        if i.consume_key(Modifiers::COMMAND, Key::A) {
            out.push(Cmd::Post);
        }
        if !typing {
            for (tab, key) in PayrollTab::ALL.into_iter().zip([
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
            ]) {
                if i.consume_key(Modifiers::NONE, key) {
                    out.push(Cmd::Tab(tab));
                }
            }
            if i.consume_key(Modifiers::NONE, Key::Q) {
                out.push(Cmd::Quarter);
            }
            if i.consume_key(Modifiers::NONE, Key::J)
                || i.consume_key(Modifiers::NONE, Key::ArrowDown)
            {
                out.push(Cmd::Down);
            }
            if i.consume_key(Modifiers::NONE, Key::K)
                || i.consume_key(Modifiers::NONE, Key::ArrowUp)
            {
                out.push(Cmd::Up);
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                out.push(Cmd::Open);
            }
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(Cmd::Back);
        }
    });
    out
}

impl Screen for PayrollScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("payroll.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(self.subtitle_text(tr))
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        match self.tab {
            PayrollTab::Process if !matches!(self.feed, PayrollFeed::NotSet { .. }) => {
                tr.t("payroll.key.process_name")
            }
            PayrollTab::IncomeTax if !matches!(self.feed, PayrollFeed::NotSet { .. }) => {
                tr.t("payroll.tab.income_tax")
            }
            PayrollTab::PaySheet
            | PayrollTab::PaySlip
            | PayrollTab::Attendance
            | PayrollTab::Process
            | PayrollTab::Statutory
            | PayrollTab::IncomeTax => tr.t("payroll.title"),
        }
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        if matches!(self.feed, PayrollFeed::NotSet { .. }) {
            return vec![KeyHint::new("Esc", tr.t("chrome.back"))];
        }
        match self.tab {
            PayrollTab::Process => vec![
                KeyHint::new("F4", tr.t("payroll.key.group")),
                KeyHint::new("Ctrl+A", tr.t("payroll.key.post")),
                KeyHint::new("1-6", tr.t("payroll.key.tabs")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            PayrollTab::IncomeTax => vec![
                KeyHint::new("Q", tr.t("payroll.key.quarter")),
                KeyHint::new("F4", tr.t("payroll.key.employee")),
                KeyHint::new("1-6", tr.t("payroll.key.tabs")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            PayrollTab::PaySlip => vec![
                KeyHint::new("1-6", tr.t("payroll.key.tabs")),
                KeyHint::new("Alt+F2", tr.t("payroll.key.period")),
                KeyHint::new("F4", tr.t("payroll.key.employee")),
                KeyHint::new("Ctrl+F4", tr.t("payroll.key.process")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            PayrollTab::PaySheet | PayrollTab::Attendance | PayrollTab::Statutory => vec![
                KeyHint::new("1-6", tr.t("payroll.key.tabs")),
                KeyHint::new("Alt+F2", tr.t("payroll.key.period")),
                KeyHint::new("F4", tr.t("payroll.key.group")),
                KeyHint::new("Ctrl+F4", tr.t("payroll.key.process")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        let s = self.selection.as_ref();
        let named = match self.tab {
            PayrollTab::PaySheet => self.employee_name(self.sheet_employee()),
            PayrollTab::PaySlip => self.employee_name(s.and_then(|s| s.employee)),
            PayrollTab::IncomeTax => self.employee_name(s.and_then(|s| s.form16)),
            PayrollTab::Process => {
                let first = match self.data().and_then(|d| d.draft.as_ref()) {
                    Some(Outcome::Value(d)) => d.record.workings.first().map(|w| w.employee),
                    Some(Outcome::Unsupported(_)) | None => None,
                };
                self.employee_name(first)
            }
            // The highlighted row of the attendance sheet and of the PF statement: their first.
            PayrollTab::Attendance => self.employee_name(
                self.data()
                    .and_then(|d| d.attendance.rows.first().map(|r| r.0)),
            ),
            PayrollTab::Statutory => {
                let first = match self.data().map(|d| &d.pf) {
                    Some(Outcome::Value(rows)) => rows.first().map(|r| r.employee),
                    Some(Outcome::Unsupported(_)) | None => None,
                };
                self.employee_name(first)
            }
        };
        Some(named.unwrap_or_else(|| self.key_bar_name(&self.tr)))
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        let worker = ctx.api.as_ref();
        let mut action = ScreenAction::Stay;
        for cmd in read_keys(ui) {
            if matches!(self.apply(cmd, worker), ScreenAction::Pop) {
                action = ScreenAction::Pop;
            }
        }
        self.tick(worker);
        for cmd in self.draw(ui) {
            if matches!(self.apply(cmd, worker), ScreenAction::Pop) {
                action = ScreenAction::Pop;
            }
        }
        if self.busy() {
            ui.ctx().request_repaint();
        }
        action
    }
}
