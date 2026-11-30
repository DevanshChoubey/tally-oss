//! Multi Create of employee groups and employees (mock `payroll.group-multi-create`,
//! `payroll.employee-multi-create` and `payroll.multi-create-refused`).
//!
//! <https://help.tallysolutions.com/payroll-create-employee-group-master-tally/> and
//! <https://help.tallysolutions.com/payroll-create-employees-tally/> (read 2026-11-30): Alt+H on
//! the masters opens Multi Create; "Under Employee Group" is All Items (each row names its own
//! Under) or one group (every row goes under it); the rows are Name of Employee Group and Under,
//! or Employee Name, Under and Date of joining; Ctrl+A saves them.
//!
//! Ledgerly saves every row in one API call (`Api::create_employee_groups`,
//! `Api::create_employees`), on the worker: a row the API refuses shows its reason, naming the
//! row, and no row is saved. An employee also needs a PAN (or one of its markers) and the four
//! choices that change a figure (EPS membership, ESI disability, tax regime, residence), which
//! the API refuses to assume: the PAN is a column of each row, the four choices are picked once
//! for the batch (design/PARITY-GAPS.md, DELIBERATE).

use egui::{Key, Modifiers, Ui};
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::rules::masters::{Employee, EmployeeGroup, EmployeeGroupId};
use ledgerly_core::Outcome;

use super::employee_form::{self, EmpPick, EmpValue, EmployeeDraft};
use super::masters_tab::PayMasterKind;
use super::{PayrollFeed, PayrollScreen, PayrollTab};
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest};
/// What a Multi Create makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiKind {
    /// Employee groups.
    Groups,
    /// Employees.
    Employees,
}

/// One row of a Multi Create.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiRow {
    /// Name of Employee Group, or Employee Name.
    pub name: String,
    /// Under; `None` is Primary. Not used while "Under Employee Group" names a group.
    pub under: Option<EmployeeGroupId>,
    /// Date of joining, as typed (employees).
    pub joined: String,
    /// PAN, or PANAPPLIED, PANINVALID or PANNOTAVBL, as typed (employees).
    pub pan: String,
}

/// A pick list of a Multi Create.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MPick {
    /// "Under Employee Group": All Items or a group.
    Every,
    /// The Under of a row.
    Row(usize),
    /// One of the employees' four choices.
    Choice(EmpPick),
}

/// A key or click of an open Multi Create.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MuCmd {
    /// A pick box was clicked: its list opens, or closes when open.
    Pick(MPick),
    /// Up in the open list.
    Up,
    /// Down in the open list.
    Down,
    /// Enter in the open list.
    Choose,
    /// A line of the open list was clicked.
    Line(usize),
    /// Esc in the open list.
    ClosePick,
    /// Ctrl+A: save every row.
    Save,
    /// Esc: back to the list, saving nothing.
    Close,
}

/// What a line of a Multi Create's pick list puts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MValue {
    /// "Under Employee Group": All Items.
    AllItems,
    /// "Under Employee Group": a group (`None` is Primary).
    Every(Option<EmployeeGroupId>),
    /// A value of the employee form's lists.
    Emp(EmpValue),
}

/// An open Multi Create.
#[derive(Debug)]
pub struct MultiCreate {
    /// What it makes.
    pub kind: MultiKind,
    /// "Under Employee Group": `None` is All Items; a group (`Some(None)` is Primary) puts every
    /// row under it.
    pub every: Option<Option<EmployeeGroupId>>,
    /// The rows, in order.
    pub rows: Vec<MultiRow>,
    /// The choices every employee takes (EPS membership, ESI disability, tax regime, residence).
    pub choices: EmployeeDraft,
    /// The open pick list and the line under its cursor.
    pub(super) pick: Option<(MPick, usize)>,
    /// The save in flight.
    action: Latest<Result<String, String>>,
}

impl MultiCreate {
    /// A Multi Create of `kind`: All Items and one empty row.
    #[must_use]
    pub fn new(kind: MultiKind) -> Self {
        Self {
            kind,
            every: None,
            rows: vec![MultiRow::default()],
            choices: EmployeeDraft::default(),
            pick: None,
            action: Latest::default(),
        }
    }
}

impl MultiCreate {
    /// A copy to draw the pick boxes from while the rows are typed in (no save in flight).
    pub(super) fn view_of(mc: &Self) -> Self {
        Self {
            kind: mc.kind,
            every: mc.every,
            rows: mc.rows.clone(),
            choices: mc.choices.clone(),
            pick: mc.pick,
            action: Latest::default(),
        }
    }

    /// The key of the title: "Employee group multi creation" or "Employee multi creation".
    pub(super) fn title_key(&self) -> &'static str {
        match self.kind {
            MultiKind::Groups => "payroll.multi.title.groups",
            MultiKind::Employees => "payroll.multi.title.employees",
        }
    }

    /// Whether the save is running.
    pub(super) fn busy(&self) -> bool {
        self.action.is_pending()
    }

    /// The rows sent: every row up to the last named one (a blank row between is sent, and
    /// the API refuses it with its place).
    fn sent(&self) -> &[MultiRow] {
        let last = self.rows.iter().rposition(|r| !r.name.trim().is_empty());
        last.and_then(|l| self.rows.get(..=l)).unwrap_or(&[])
    }

    /// The Under a row is saved with.
    fn under_of(&self, row: &MultiRow) -> Option<EmployeeGroupId> {
        self.every.unwrap_or(row.under)
    }

    /// The lines of the pick list `field`, with what each puts.
    fn lines(m: &PayrollMasters, field: MPick, tr: &Tr) -> Vec<(String, MValue)> {
        let emp = |f: EmpPick| {
            employee_form::options(m, f, tr)
                .into_iter()
                .map(|(l, v)| (l, MValue::Emp(v)))
                .collect::<Vec<_>>()
        };
        match field {
            MPick::Every => {
                let mut out = vec![(tr.t("payroll.multi.all_items"), MValue::AllItems)];
                for (line, value) in employee_form::options(m, EmpPick::Under, tr) {
                    if let EmpValue::Group(g) = value {
                        out.push((line, MValue::Every(g)));
                    }
                }
                out
            }
            MPick::Row(_) => emp(EmpPick::Under),
            MPick::Choice(f) => emp(f),
        }
    }

    /// The value `field` holds.
    fn current(&self, field: MPick) -> Option<MValue> {
        match field {
            MPick::Every => Some(self.every.map_or(MValue::AllItems, MValue::Every)),
            MPick::Row(i) => self
                .rows
                .get(i)
                .map(|r| MValue::Emp(EmpValue::Group(r.under))),
            MPick::Choice(f) => Some(MValue::Emp(employee_form::current(&self.choices, f))),
        }
    }

    /// The label `field` shows: its value's line, empty while nothing is picked.
    pub(super) fn shown(&self, m: &PayrollMasters, field: MPick, tr: &Tr) -> String {
        let now = self.current(field);
        Self::lines(m, field, tr)
            .into_iter()
            .find(|(_, v)| Some(*v) == now)
            .map_or_else(String::new, |(l, _)| l)
    }

    /// The lines of the open list, for drawing.
    pub(super) fn open_lines(&self, m: &PayrollMasters, tr: &Tr) -> Vec<String> {
        self.pick.map_or_else(Vec::new, |(f, _)| {
            Self::lines(m, f, tr).into_iter().map(|(l, _)| l).collect()
        })
    }

    fn put(&mut self, field: MPick, value: MValue) {
        match (field, value) {
            (MPick::Every, MValue::AllItems) => self.every = None,
            (MPick::Every, MValue::Every(g)) => self.every = Some(g),
            (MPick::Row(i), MValue::Emp(EmpValue::Group(g))) => {
                if let Some(r) = self.rows.get_mut(i) {
                    r.under = g;
                }
            }
            (MPick::Choice(f), MValue::Emp(v)) => employee_form::set(&mut self.choices, f, v),
            (MPick::Every, MValue::Emp(_))
            | (MPick::Row(_), MValue::AllItems | MValue::Every(_) | MValue::Emp(_))
            | (MPick::Choice(_), MValue::AllItems | MValue::Every(_)) => {}
        }
    }

    /// Acts on a key or click that is not the save.
    fn act(&mut self, cmd: MuCmd, m: &PayrollMasters, tr: &Tr) {
        match cmd {
            MuCmd::Pick(field) => {
                if self.pick.map(|p| p.0) == Some(field) {
                    self.pick = None;
                } else {
                    let now = self.current(field);
                    let at = Self::lines(m, field, tr)
                        .iter()
                        .position(|(_, v)| Some(*v) == now)
                        .unwrap_or(0);
                    self.pick = Some((field, at));
                }
            }
            MuCmd::Up | MuCmd::Down => {
                if let Some((field, at)) = self.pick {
                    let len = Self::lines(m, field, tr).len();
                    let at = if cmd == MuCmd::Down {
                        (at + 1).min(len.saturating_sub(1))
                    } else {
                        at.saturating_sub(1)
                    };
                    self.pick = Some((field, at));
                }
            }
            MuCmd::Choose | MuCmd::Line(_) => {
                if let Some((field, at)) = self.pick.take() {
                    let line = if let MuCmd::Line(i) = cmd { i } else { at };
                    if let Some((_, v)) = Self::lines(m, field, tr).into_iter().nth(line) {
                        self.put(field, v);
                    }
                }
            }
            MuCmd::ClosePick => self.pick = None,
            MuCmd::Save | MuCmd::Close => {}
        }
    }

    /// The employees of the rows, built as the employee form builds one; the refusal of the
    /// first row that cannot be read, naming it.
    fn employees(&self, tr: &Tr) -> Result<Vec<Employee>, String> {
        let mut out = Vec::new();
        for (at, row) in self.sent().iter().enumerate() {
            let mut draft = self.choices.clone();
            draft.id = None;
            row.name.clone_into(&mut draft.name);
            draft.group = self.under_of(row);
            row.joined.clone_into(&mut draft.joined);
            row.pan.trim().clone_into(&mut draft.statutory.pan);
            let employee = draft.build(tr).map_err(|reason| {
                tr.tf(
                    "payroll.multi.row",
                    &[("row", &(at + 1).to_string()), ("reason", &reason)],
                )
            })?;
            out.push(employee);
        }
        Ok(out)
    }

    /// Ctrl+A: every row through the API in one action on the worker. A row the form cannot
    /// read is refused here with the form's own words; the API refuses the rest.
    fn save(&mut self, worker: &crate::worker::ApiWorker, tr: &Tr) -> Option<(String, bool)> {
        if self.action.is_pending() {
            return None;
        }
        let not_saved = |what: &str, reason: &str| {
            tr.tf(
                "payroll.masters.not_saved",
                &[("what", what), ("reason", reason)],
            )
        };
        let tr = tr.clone();
        match self.kind {
            MultiKind::Groups => {
                let rows: Vec<EmployeeGroup> = self
                    .sent()
                    .iter()
                    .map(|r| EmployeeGroup {
                        id: EmployeeGroupId(0),
                        name: r.name.clone(),
                        under: self.under_of(r),
                    })
                    .collect();
                let names: Vec<String> = rows.iter().map(|g| g.name.trim().to_owned()).collect();
                self.action.start(worker, move |api| {
                    reply(api.create_employee_groups(&rows), &names, &tr)
                });
            }
            MultiKind::Employees => {
                let rows = match self.employees(&tr) {
                    Ok(rows) => rows,
                    Err(reason) => {
                        return Some((not_saved(&tr.t("payroll.employee.what"), &reason), true));
                    }
                };
                let names: Vec<String> = rows.iter().map(|e| e.name.trim().to_owned()).collect();
                self.action.start(worker, move |api| {
                    reply(api.create_employees(&rows), &names, &tr)
                });
            }
        }
        None
    }
}

/// The notice of a Multi Create's save: the names saved, or the API's refusal.
fn reply<T>(
    outcome: Result<Outcome<T>, ledgerly_api::ApiError>,
    names: &[String],
    tr: &Tr,
) -> Result<String, String> {
    match outcome {
        Ok(Outcome::Value(_)) => {
            crate::shell::submit::note_changed();
            Ok(tr.tf("payroll.masters.saved", &[("name", &names.join(", "))]))
        }
        Ok(Outcome::Unsupported(u)) => Err(tr.tf(
            "payroll.masters.not_saved",
            &[("what", &u.what), ("reason", &u.reason)],
        )),
        Err(e) => Err(tr.tf("payroll.masters.failed", &[("error", &e.to_string())])),
    }
}

/// Reads the keys of an open Multi Create: the open list's, or Ctrl+A and Esc.
pub(super) fn read_keys(ui: &Ui, picking: bool) -> Vec<MuCmd> {
    let mut out = Vec::new();
    ui.ctx().input_mut(|i| {
        let table: &[(Modifiers, Key, MuCmd)] = if picking {
            &[
                (Modifiers::NONE, Key::ArrowUp, MuCmd::Up),
                (Modifiers::NONE, Key::ArrowDown, MuCmd::Down),
                (Modifiers::NONE, Key::Enter, MuCmd::Choose),
                (Modifiers::NONE, Key::Escape, MuCmd::ClosePick),
            ]
        } else {
            &[
                (Modifiers::COMMAND, Key::A, MuCmd::Save),
                (Modifiers::COMMAND, Key::S, MuCmd::Save),
                (Modifiers::NONE, Key::Escape, MuCmd::Close),
            ]
        };
        for (modifiers, key, cmd) in table {
            if i.consume_key(*modifiers, *key) && !out.contains(cmd) {
                out.push(*cmd);
            }
        }
    });
    out
}

impl PayrollScreen {
    /// The open Multi Create.
    #[must_use]
    pub fn multi_create(&self) -> Option<&MultiCreate> {
        self.multi.as_ref()
    }

    /// The open Multi Create, to change (a test fills its rows as typing would).
    pub fn multi_create_mut(&mut self) -> Option<&mut MultiCreate> {
        self.multi.as_mut()
    }

    /// Alt+H on the employee groups or employees of the Masters tab, with no form open.
    pub(super) fn read_multi_open(&mut self, ui: &Ui) {
        let kind = match self.masters.kind() {
            PayMasterKind::Groups => MultiKind::Groups,
            PayMasterKind::Employees => MultiKind::Employees,
            PayMasterKind::Settings
            | PayMasterKind::Units
            | PayMasterKind::Types
            | PayMasterKind::PayHeads
            | PayMasterKind::Salary => return,
        };
        if self.tab != PayrollTab::Masters
            || self.masters.modal()
            || !matches!(self.feed, PayrollFeed::Ready(_))
        {
            return;
        }
        if ui
            .ctx()
            .input_mut(|i| i.consume_key(Modifiers::ALT, Key::H))
        {
            self.multi = Some(MultiCreate::new(kind));
        }
    }

    /// Acts on a key or click of the open Multi Create.
    pub(super) fn multi_cmd(&mut self, cmd: MuCmd, worker: Option<&crate::worker::ApiWorker>) {
        let Some(mc) = self.multi.as_mut() else {
            return;
        };
        match cmd {
            MuCmd::Close => self.multi = None,
            MuCmd::Save => {
                if let Some(worker) = worker
                    && let Some(notice) = mc.save(worker, &self.tr)
                {
                    self.notice = Some(notice);
                }
            }
            MuCmd::Pick(_)
            | MuCmd::Up
            | MuCmd::Down
            | MuCmd::Choose
            | MuCmd::Line(_)
            | MuCmd::ClosePick => {
                if let PayrollFeed::Ready(data) = &self.feed {
                    mc.act(cmd, &data.masters, &self.tr);
                }
            }
        }
    }

    /// Looks at the save in flight: a save that went right closes Multi Create.
    pub(super) fn poll_multi(&mut self) {
        let Some(done) = self.multi.as_mut().and_then(|mc| mc.action.poll()) else {
            return;
        };
        match done {
            Done::Ready(Ok(text)) => {
                self.notice = Some((text, false));
                self.multi = None;
                self.wanted = true;
            }
            Done::Ready(Err(text)) => self.notice = Some((text, true)),
            Done::Lost => self.notice = Some((self.tr.t("payroll.lost"), true)),
        }
    }
}
