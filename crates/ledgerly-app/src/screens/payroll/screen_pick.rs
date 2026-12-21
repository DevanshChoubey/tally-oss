//! The payroll screen's own pick lists (mock `payroll.pick-employee` and `payroll.pick-month`):
//! F4 lists the employee groups (with every employee after them) or the employees, Alt+F2 the
//! months. Typing filters the list; Up, Down and Enter choose; Esc closes it.
//!
//! The months are those the engine has something for: a posted salary voucher or an attendance
//! voucher (`PayrollData::months`), newest first. A month with attendance and no salary is
//! listed, so its attendance vouchers can be shown and altered before the salary is processed.

use egui::{Event, Key, Modifiers, Rect, Ui};
use ledgerly_api::payroll::rules::masters::{EmployeeGroupId, EmployeeId};
use ledgerly_core::{Date, LedgerId};

use super::fetch::PayrollData;
use super::{PayrollScreen, PayrollTab};
use crate::i18n::Tr;

/// What a pick list chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    /// The employee group of the pay sheet, attendance and statutory tabs.
    Group,
    /// The employee group the process tab processes.
    ProcessGroup,
    /// The employee of the pay slip.
    Employee,
    /// The employee of Form 16.
    Form16,
    /// The month of the pay sheet, pay slip, attendance and statutory tabs.
    Month,
    /// The payroll ledger the process tab credits.
    Ledger,
}

/// An open pick list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenPick {
    /// What it chooses.
    pub kind: ListKind,
    /// What was typed: the lines whose name holds it, in any case, are shown.
    pub filter: String,
    /// The shown line under the cursor.
    pub at: usize,
}

/// What a line of a pick list stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Group(Option<EmployeeGroupId>),
    Employee(Option<EmployeeId>),
    Month(Date),
    Ledger(LedgerId),
}

/// A key the open list acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PCmd {
    Up,
    Down,
    Choose,
    Close,
    Type(String),
    Erase,
}

/// Every line of a `kind` list, with what it stands for, before the filter.
fn lines(kind: ListKind, data: &PayrollData, tr: &Tr) -> Vec<(String, Target)> {
    match kind {
        ListKind::Group | ListKind::ProcessGroup => {
            let mut out: Vec<(String, Target)> = data
                .groups
                .iter()
                .map(|(id, name)| (name.clone(), Target::Group(Some(*id))))
                .collect();
            out.push((tr.t("payroll.all_employees"), Target::Group(None)));
            out
        }
        ListKind::Employee | ListKind::Form16 => data
            .employees
            .values()
            .map(|e| {
                let line = if e.number.is_empty() {
                    e.name.clone()
                } else {
                    format!("{}   {}", e.name, e.number)
                };
                (line, Target::Employee(Some(e.id)))
            })
            .collect(),
        ListKind::Ledger => data
            .payroll_ledgers
            .iter()
            .map(|(id, name)| (name.clone(), Target::Ledger(*id)))
            .collect(),
        ListKind::Month => data
            .months
            .iter()
            .map(|(month, salary)| {
                let note = if *salary {
                    tr.t("payroll.pick.salary_posted")
                } else {
                    tr.t("payroll.pick.attendance_only")
                };
                (
                    format!("{}   {note}", super::draw::month_year(*month, tr)),
                    Target::Month(*month),
                )
            })
            .collect(),
    }
}

/// The lines of `pick` its filter keeps.
fn shown(pick: &ScreenPick, data: &PayrollData, tr: &Tr) -> Vec<(String, Target)> {
    let filter = pick.filter.to_lowercase();
    lines(pick.kind, data, tr)
        .into_iter()
        .filter(|(line, _)| {
            crate::screens::voucher_sheet::split_entry(line)
                .0
                .to_lowercase()
                .contains(&filter)
        })
        .collect()
}

/// The key of the caption of a `kind` list.
pub(super) fn caption_key(kind: ListKind) -> &'static str {
    match kind {
        ListKind::Group | ListKind::ProcessGroup => "payroll.pick.groups",
        ListKind::Employee | ListKind::Form16 => "payroll.pick.employees",
        ListKind::Month => "payroll.pick.months",
        ListKind::Ledger => "payroll.pick.ledgers",
    }
}

/// The list F4 opens on `tab`; none on the Masters tab, which has its own lists.
fn f4_kind(tab: PayrollTab) -> Option<ListKind> {
    match tab {
        PayrollTab::PaySheet | PayrollTab::Attendance | PayrollTab::Statutory => {
            Some(ListKind::Group)
        }
        PayrollTab::Process => Some(ListKind::ProcessGroup),
        PayrollTab::PaySlip => Some(ListKind::Employee),
        PayrollTab::IncomeTax => Some(ListKind::Form16),
        PayrollTab::Masters => None,
    }
}

/// Reads the open list's keys: Up, Down, Enter, Esc, Backspace and the typed text.
pub(super) fn read_keys(ui: &Ui) -> Vec<PCmd> {
    let mut out = Vec::new();
    ui.ctx().input_mut(|i| {
        let mut typed = String::new();
        i.events.retain(|e| {
            if let Event::Text(t) = e {
                typed.push_str(t);
                false
            } else {
                true
            }
        });
        if !typed.is_empty() {
            out.push(PCmd::Type(typed));
        }
        if i.consume_key(Modifiers::NONE, Key::Backspace) {
            out.push(PCmd::Erase);
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            out.push(PCmd::Up);
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            out.push(PCmd::Down);
        }
        if i.consume_key(Modifiers::NONE, Key::Enter) {
            out.push(PCmd::Choose);
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(PCmd::Close);
        }
    });
    out
}

impl PayrollScreen {
    /// F4: opens the group or employee list of the tab, its cursor on the current choice.
    pub(super) fn open_f4(&mut self) {
        if let Some(kind) = f4_kind(self.tab) {
            self.open_list(kind);
        }
    }

    /// Alt+F2: opens the month list, its cursor on the period's month.
    pub(super) fn open_months(&mut self) {
        if self.tab != PayrollTab::Masters {
            self.open_list(ListKind::Month);
        }
    }

    /// Alt+L or a click on its box: opens the list of payroll ledgers on the process tab.
    pub(super) fn open_ledgers(&mut self) {
        if self.tab == PayrollTab::Process {
            self.open_list(ListKind::Ledger);
        }
    }

    fn open_list(&mut self, kind: ListKind) {
        let (Some(data), Some(s)) = (self.data(), self.selection.as_ref()) else {
            return;
        };
        let current = match kind {
            ListKind::Group => Target::Group(s.group),
            ListKind::ProcessGroup => Target::Group(s.process_group),
            ListKind::Employee => Target::Employee(s.employee),
            ListKind::Form16 => Target::Employee(s.form16),
            ListKind::Month => Target::Month(s.period.0),
            // With none yet, no line is current: the cursor is on the first.
            ListKind::Ledger => data.ledger.map_or(Target::Group(None), Target::Ledger),
        };
        let at = lines(kind, data, &self.tr)
            .iter()
            .position(|(_, t)| *t == current)
            .unwrap_or(0);
        self.pick = Some(ScreenPick {
            kind,
            filter: String::new(),
            at,
        });
    }

    /// The lines the open list shows.
    pub(super) fn shown_lines(&self) -> Vec<String> {
        match (self.pick.as_ref(), self.data()) {
            (Some(pick), Some(data)) => shown(pick, data, &self.tr)
                .into_iter()
                .map(|(line, _)| line)
                .collect(),
            (None, _) | (_, None) => Vec::new(),
        }
    }

    /// Acts on a key of the open list.
    pub(super) fn pick_key(&mut self, cmd: PCmd) {
        let len = self.shown_lines().len();
        let Some(pick) = self.pick.as_mut() else {
            return;
        };
        match cmd {
            PCmd::Up => pick.at = pick.at.saturating_sub(1),
            PCmd::Down => {
                if pick.at + 1 < len {
                    pick.at += 1;
                }
            }
            PCmd::Type(text) => {
                pick.filter.push_str(&text);
                pick.at = 0;
            }
            PCmd::Erase => {
                pick.filter.pop();
                pick.at = 0;
            }
            PCmd::Close => self.pick = None,
            PCmd::Choose => {
                let at = pick.at;
                self.choose_line(at);
            }
        }
    }

    /// Chooses the shown line `at` (Enter, or a click on it) and closes the list.
    pub(super) fn choose_line(&mut self, at: usize) {
        let Some(pick) = self.pick.take() else {
            return;
        };
        let Some(data) = self.data() else {
            return;
        };
        let Some(target) = shown(&pick, data, &self.tr).get(at).map(|(_, t)| *t) else {
            // Nothing the filter keeps: the list stays open for the typing to be mended.
            self.pick = Some(pick);
            return;
        };
        let Some(s) = self.selection.as_mut() else {
            return;
        };
        match (pick.kind, target) {
            (ListKind::Group, Target::Group(g)) => {
                s.group = g;
                self.row = 0;
            }
            (ListKind::ProcessGroup, Target::Group(g)) => s.process_group = g,
            (ListKind::Employee, Target::Employee(e)) => s.employee = e,
            (ListKind::Form16, Target::Employee(e)) => s.form16 = e,
            (ListKind::Month, Target::Month(m)) => {
                if let Some(period) = crate::screens::tds::month_of(m) {
                    s.period = period;
                    self.row = 0;
                }
            }
            (ListKind::Ledger, Target::Ledger(l)) => s.process_ledger = Some(l),
            (
                ListKind::Group | ListKind::ProcessGroup,
                Target::Employee(_) | Target::Month(_) | Target::Ledger(_),
            )
            | (
                ListKind::Employee | ListKind::Form16,
                Target::Group(_) | Target::Month(_) | Target::Ledger(_),
            )
            | (ListKind::Month, Target::Group(_) | Target::Employee(_) | Target::Ledger(_))
            | (ListKind::Ledger, Target::Group(_) | Target::Employee(_) | Target::Month(_)) => {}
        }
    }

    /// Draws the open list under `below`; a clicked line is chosen.
    pub(super) fn draw_pick(&mut self, ui: &Ui, below: Rect) {
        let Some(pick) = self.pick.as_ref() else {
            return;
        };
        let key = caption_key(pick.kind);
        let caption = if pick.filter.is_empty() {
            self.tr.t(key)
        } else {
            self.tr.tf(
                "payroll.pick.filtered",
                &[("list", &self.tr.t(key)), ("typed", &pick.filter)],
            )
        };
        let at = pick.at;
        let entries = self.shown_lines();
        let (_, clicked) = crate::screens::voucher_sheet::type_ahead(
            ui,
            ui.scope_id().with("payroll-screen-pick"),
            below,
            &caption,
            &entries,
            at,
        );
        if let Some(line) = clicked {
            self.choose_line(line);
        }
    }
}
