//! The payroll screen's Masters tab (mock `payroll.masters`, `payroll.unit-create`,
//! `payroll.group-create`, `payroll.type-create`, `payroll.master-in-use`,
//! `payroll.settings-view`, `payroll.settings`, `payroll.employee-list`,
//! `payroll.employee-create` and `payroll.employee-refused`): the payroll settings (shown, and
//! altered with Ctrl+Enter, `settings_form`), the units of work, the employee groups, the
//! attendance/production types and the employees (`employee_form`), one kind at a time, with
//! their create, alter and delete.
//!
//! The fields follow the help pages, read 2026-11-30:
//! * units: <https://help.tallysolutions.com/create-payroll-units-tally/> (a simple unit has a
//!   type, a symbol, a formal name and a number of decimal places; a compound unit has a first
//!   unit, a conversion and a second unit);
//! * employee groups: <https://help.tallysolutions.com/payroll-create-employee-group-master-tally/>
//!   (a name and the group it is under);
//! * attendance/production types:
//!   <https://help.tallysolutions.com/create-attendance-or-production-types-payroll/> (a name, the
//!   type it is under, the attendance type and, for a production type, its unit).
//!
//! The screen keeps no rule of its own: a save or a delete goes to the API on the worker, and
//! what the API refuses is shown as it says it. A new master's id comes from the API's `next_*`
//! calls, made on the worker with the write.

use ledgerly_api::Api;
use ledgerly_api::payroll::masters::{
    ATTENDANCE_TYPE_PREFIX, CONFIG_KEY, EMPLOYEE_PREFIX, GROUP_PREFIX, PAY_HEAD_PREFIX,
    PayrollConfig, PayrollMasters, SALARY_PREFIX, UNIT_PREFIX,
};
use ledgerly_api::payroll::rules::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, CompoundUnit, EmployeeGroup, EmployeeGroupId,
    EmployeeId, PayrollUnit, PayrollUnitId, SalaryOwner,
};
use ledgerly_core::{Date, Decimal, LedgerId, Outcome};

use super::employee_form::{self, EmpPick, EmployeeDraft, EmployeeForm};
use super::opened::{Opened, save_over};
use super::pay_head_form::{self, HeadPick, PayHeadBooks, PayHeadDraft, PayHeadForm};
use super::salary_form::{self, SalPick, SalaryDraft, SalaryForm};
use super::settings_form::{SettingsDraft, view_lines};
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest, unsupported_text};

/// What a write came back with: the notice, and whether it went wrong.
type Reply = Result<Saved, String>;

/// A write that went right: its notice, and the salary details form to open next (after an
/// employee group or employee saved with "Define salary details" set to Yes).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Saved {
    /// The notice.
    text: String,
    /// The salary details form to open.
    then: Option<SalaryDraft>,
    /// The employee group created, which an employee form waiting on it takes as its Under.
    group: Option<EmployeeGroupId>,
}

impl From<String> for Saved {
    fn from(text: String) -> Self {
        Self {
            text,
            then: None,
            group: None,
        }
    }
}

/// The kinds of payroll master the tab lists, one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayMasterKind {
    /// The company's payroll settings (one record: altered, not created or deleted).
    Settings,
    /// Units of work.
    Units,
    /// Employee groups.
    Groups,
    /// Attendance and production types.
    Types,
    /// Employees.
    Employees,
    /// Pay heads, with their ledgers.
    PayHeads,
    /// Salary details, one row per revision.
    Salary,
}

impl PayMasterKind {
    /// The kinds, in the order of the tab's sub-tabs.
    pub const ALL: [PayMasterKind; 7] = [
        PayMasterKind::Settings,
        PayMasterKind::Units,
        PayMasterKind::Groups,
        PayMasterKind::Types,
        PayMasterKind::Employees,
        PayMasterKind::PayHeads,
        PayMasterKind::Salary,
    ];

    /// The kind's place among [`PayMasterKind::ALL`].
    #[must_use]
    pub fn index(self) -> usize {
        match self {
            PayMasterKind::Settings => 0,
            PayMasterKind::Units => 1,
            PayMasterKind::Groups => 2,
            PayMasterKind::Types => 3,
            PayMasterKind::Employees => 4,
            PayMasterKind::PayHeads => 5,
            PayMasterKind::Salary => 6,
        }
    }
}

/// A field whose value is picked from a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickField {
    /// A unit's type: simple or compound.
    UnitType,
    /// A compound unit's first unit.
    FirstUnit,
    /// A compound unit's second unit.
    SecondUnit,
    /// The group an employee group is under.
    GroupUnder,
    /// The type an attendance/production type is under.
    TypeUnder,
    /// The attendance type.
    AttendanceKind,
    /// A production type's unit.
    Unit,
    /// An employee group's "Define salary details".
    DefineSalary,
}

/// A unit of work as the form edits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitDraft {
    /// The unit altered; `None` for a new one.
    pub id: Option<PayrollUnitId>,
    /// Whether it is a compound unit.
    pub compound: bool,
    /// A simple unit's symbol.
    pub symbol: String,
    /// A simple unit's formal name.
    pub formal_name: String,
    /// A simple unit's number of decimal places, as typed.
    pub decimal_places: String,
    /// A compound unit's first unit.
    pub first: Option<PayrollUnitId>,
    /// A compound unit's conversion, as typed.
    pub conversion: String,
    /// A compound unit's second unit.
    pub second: Option<PayrollUnitId>,
}

/// An employee group as the form edits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupDraft {
    /// The group altered; `None` for a new one.
    pub id: Option<EmployeeGroupId>,
    /// The name.
    pub name: String,
    /// The group it is under; `None` is Primary.
    pub under: Option<EmployeeGroupId>,
    /// "Define salary details": Yes opens the group's salary details once it is saved (the
    /// help's group creation screen,
    /// <https://help.tallysolutions.com/payroll-create-employee-group-master-tally/>).
    pub define_salary: bool,
}

/// An attendance/production type as the form edits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeDraft {
    /// The type altered; `None` for a new one.
    pub id: Option<AttendanceTypeId>,
    /// The name.
    pub name: String,
    /// The type it is under; `None` is Primary.
    pub under: Option<AttendanceTypeId>,
    /// The attendance type.
    pub kind: AttendanceKind,
    /// A production type's unit: the symbol of a unit of work.
    pub unit: String,
}

/// The master the form edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayMasterDraft {
    /// A unit of work.
    Unit(UnitDraft),
    /// An employee group.
    Group(GroupDraft),
    /// An attendance/production type.
    Type(TypeDraft),
}

impl PayMasterDraft {
    /// Whether the draft alters a recorded master.
    #[must_use]
    pub fn alters(&self) -> bool {
        match self {
            PayMasterDraft::Unit(d) => d.id.is_some(),
            PayMasterDraft::Group(d) => d.id.is_some(),
            PayMasterDraft::Type(d) => d.id.is_some(),
        }
    }
}

/// The open create or alter form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterForm {
    /// What is being edited.
    pub draft: PayMasterDraft,
    /// The first field takes the keyboard on the next frame.
    pub(super) focus_first: bool,
    /// The open pick list and the line under its cursor.
    pub(super) pick: Option<(PickField, usize)>,
}

/// What the tab shows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Mode {
    /// The list of the kind.
    List,
    /// The Y/N question before a delete.
    Asking {
        /// The master.
        id: RowId,
        /// Its name.
        name: String,
    },
    /// The create or alter form.
    Form(MasterForm),
    /// The payroll settings form.
    Settings(SettingsForm),
    /// The employee create or alter form (boxed: it is far larger than the other modes).
    Employee(Box<EmployeeForm>),
    /// The pay head create or alter form (boxed, as the employee's).
    PayHead(Box<PayHeadForm>),
    /// The salary details create or alter form (boxed, as the employee's).
    Salary(Box<SalaryForm>),
}

/// The open payroll settings form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsForm {
    /// What is being edited.
    pub draft: SettingsDraft,
    /// The first field takes the keyboard on the next frame.
    pub(super) focus_first: bool,
}

/// One recorded master, as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    /// Which master.
    pub(super) id: RowId,
    /// Its name (a unit's symbol).
    pub(super) name: String,
    /// The cells, in the order of the kind's columns.
    pub(super) cells: Vec<String>,
}

/// A recorded master.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowId {
    /// A line of the payroll settings.
    Settings,
    Unit(PayrollUnitId),
    Group(EmployeeGroupId),
    Type(AttendanceTypeId),
    Employee(EmployeeId),
    PayHead(LedgerId),
    /// One revision of an owner's salary details.
    Salary(SalaryOwner, Date),
}

impl RowId {
    /// The setting key the master is stored under.
    fn key(self) -> String {
        match self {
            RowId::Unit(id) => format!("{UNIT_PREFIX}{}", id.0),
            RowId::Group(id) => format!("{GROUP_PREFIX}{}", id.0),
            RowId::Type(id) => format!("{ATTENDANCE_TYPE_PREFIX}{}", id.0),
            RowId::Employee(id) => format!("{EMPLOYEE_PREFIX}{}", id.0),
            RowId::PayHead(id) => format!("{PAY_HEAD_PREFIX}{}", id.0),
            RowId::Salary(SalaryOwner::Employee(id), _) => {
                format!("{SALARY_PREFIX}employee.{}", id.0)
            }
            RowId::Salary(SalaryOwner::Group(id), _) => format!("{SALARY_PREFIX}group.{}", id.0),
            RowId::Settings => CONFIG_KEY.to_owned(),
        }
    }
}

/// A value a pick list line stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PickValue {
    Compound(bool),
    UnitId(Option<PayrollUnitId>),
    Group(Option<EmployeeGroupId>),
    Type(Option<AttendanceTypeId>),
    Kind(AttendanceKind),
    Symbol(String),
    Flag(bool),
}

/// A key or click the tab acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MCmd {
    /// Alt+Left: the kind before.
    PrevKind,
    /// Alt+Right: the kind after.
    NextKind,
    /// A sub-tab was clicked.
    Kind(PayMasterKind),
    /// Alt+C: the create form.
    Create,
    /// Ctrl+Enter: the alter form of the cursor row.
    Alter,
    /// Alt+D: ask before deleting the cursor row.
    Delete,
    /// Y: delete.
    Yes,
    /// N or Esc: keep it.
    No,
    /// Ctrl+A or the Save button.
    Save,
    /// Esc or the Cancel button: back to the list.
    Close,
    /// A pick box was clicked: open or close its list.
    Pick(PickField),
    /// Up in an open pick list.
    PickUp,
    /// Down in an open pick list.
    PickDown,
    /// Enter in an open pick list.
    PickChoose,
    /// A line of the open pick list was clicked.
    PickLine(usize),
    /// Esc in an open pick list.
    PickClose,
    /// A pick box of the employee form was clicked: open or close its list.
    EmpPick(EmpPick),
    /// A pick box of the pay head form was clicked: open or close its list.
    HeadPick(HeadPick),
    /// A pick box of the salary details form was clicked: open or close its list.
    SalPick(SalPick),
    /// A line of the salary details took the keyboard: the cursor goes to it.
    SalLine(usize),
    /// Alt+Up on the salary details: the cursor line goes up.
    LineUp,
    /// Alt+Down on the salary details: the cursor line goes down.
    LineDown,
    /// Alt+C in the employee form's Under list: an employee group is created on the fly.
    PickCreate,
}

/// The attendance types, in the order the help page lists them.
const KINDS: [AttendanceKind; 4] = [
    AttendanceKind::AttendanceWithPay,
    AttendanceKind::LeaveWithoutPay,
    AttendanceKind::Production,
    AttendanceKind::UserDefinedCalendar,
];

/// An attendance type's label.
pub(super) fn kind_label(kind: AttendanceKind, tr: &Tr) -> String {
    match kind {
        AttendanceKind::AttendanceWithPay => tr.t("payroll.masters.kind.with_pay"),
        AttendanceKind::LeaveWithoutPay => tr.t("payroll.masters.kind.without_pay"),
        AttendanceKind::Production => tr.t("payroll.masters.kind.production"),
        AttendanceKind::UserDefinedCalendar => tr.t("payroll.masters.kind.calendar"),
    }
}

/// A unit's name: its symbol, or "compound unit N" for a compound unit (which has none).
pub(super) fn unit_name(unit: &PayrollUnit, tr: &Tr) -> String {
    if unit.compound.is_some() {
        tr.tf(
            "payroll.masters.compound_name",
            &[("id", &unit.id.0.to_string())],
        )
    } else {
        unit.symbol.clone()
    }
}

/// A unit's symbol by id; its number when there is no such unit.
fn symbol_of(m: &PayrollMasters, id: PayrollUnitId) -> String {
    m.units
        .get(&id)
        .map_or_else(|| id.0.to_string(), |u| u.symbol.clone())
}

fn unit_rows(m: &PayrollMasters, tr: &Tr) -> Vec<Row> {
    let mut units: Vec<&PayrollUnit> = m.units.values().collect();
    units.sort_by(|a, b| {
        (a.compound.is_some(), a.symbol.to_lowercase(), a.id).cmp(&(
            b.compound.is_some(),
            b.symbol.to_lowercase(),
            b.id,
        ))
    });
    units
        .into_iter()
        .map(|u| {
            let name = unit_name(u, tr);
            let cells = match &u.compound {
                None => vec![
                    name.clone(),
                    u.formal_name.clone(),
                    tr.t("payroll.masters.simple"),
                    u.decimal_places.to_string(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
                Some(c) => vec![
                    name.clone(),
                    String::new(),
                    tr.t("payroll.masters.compound"),
                    String::new(),
                    symbol_of(m, c.first),
                    c.conversion.normalize().to_string(),
                    symbol_of(m, c.second),
                ],
            };
            Row {
                id: RowId::Unit(u.id),
                name,
                cells,
            }
        })
        .collect()
}

fn group_rows(m: &PayrollMasters, tr: &Tr) -> Vec<Row> {
    let mut groups: Vec<&EmployeeGroup> = m.groups.values().collect();
    groups.sort_by_key(|a| (a.name.to_lowercase(), a.id));
    groups
        .into_iter()
        .map(|g| {
            let under = g.under.map_or_else(
                || tr.t("payroll.masters.primary"),
                |p| {
                    m.groups
                        .get(&p)
                        .map_or_else(|| p.0.to_string(), |pg| pg.name.clone())
                },
            );
            Row {
                id: RowId::Group(g.id),
                name: g.name.clone(),
                cells: vec![g.name.clone(), under],
            }
        })
        .collect()
}

fn type_rows(m: &PayrollMasters, tr: &Tr) -> Vec<Row> {
    let mut types: Vec<&AttendanceType> = m.attendance_types.values().collect();
    types.sort_by_key(|a| (a.name.to_lowercase(), a.id));
    types
        .into_iter()
        .map(|t| {
            let under = t.under.map_or_else(
                || tr.t("payroll.masters.primary"),
                |p| {
                    m.attendance_types
                        .get(&p)
                        .map_or_else(|| p.0.to_string(), |pt| pt.name.clone())
                },
            );
            Row {
                id: RowId::Type(t.id),
                name: t.name.clone(),
                cells: vec![
                    t.name.clone(),
                    under,
                    kind_label(t.kind, tr),
                    t.unit.clone(),
                ],
            }
        })
        .collect()
}

/// The payroll settings, a line per field; none when no settings are recorded.
fn settings_rows(m: &PayrollMasters, tr: &Tr) -> Vec<Row> {
    m.config.as_ref().map_or_else(Vec::new, |c| {
        view_lines(c, tr)
            .into_iter()
            .map(|(label, value)| Row {
                id: RowId::Settings,
                name: label.clone(),
                cells: vec![label, value],
            })
            .collect()
    })
}

/// The recorded masters of `kind`, in the list's order; a pay head is named by its ledger in
/// `books`.
pub(super) fn rows(
    m: &PayrollMasters,
    books: &PayHeadBooks,
    kind: PayMasterKind,
    tr: &Tr,
) -> Vec<Row> {
    match kind {
        PayMasterKind::Settings => settings_rows(m, tr),
        PayMasterKind::Units => unit_rows(m, tr),
        PayMasterKind::Groups => group_rows(m, tr),
        PayMasterKind::Types => type_rows(m, tr),
        PayMasterKind::Employees => employee_form::rows(m, tr)
            .into_iter()
            .map(|(id, name, cells)| Row {
                id: RowId::Employee(id),
                name,
                cells,
            })
            .collect(),
        PayMasterKind::PayHeads => pay_head_form::rows(m, books, tr)
            .into_iter()
            .map(|(id, name, cells)| Row {
                id: RowId::PayHead(id),
                name,
                cells,
            })
            .collect(),
        PayMasterKind::Salary => salary_form::rows(m, tr)
            .into_iter()
            .map(|(owner, from, name, cells)| Row {
                id: RowId::Salary(owner, from),
                name,
                cells,
            })
            .collect(),
    }
}

/// The column heads of `kind`.
pub(super) fn columns(kind: PayMasterKind, tr: &Tr) -> Vec<String> {
    let keys: &[&str] = match kind {
        PayMasterKind::Settings => &["payroll.settings.col.setting", "payroll.settings.col.value"],
        PayMasterKind::Units => &[
            "payroll.masters.col.symbol",
            "payroll.masters.col.formal_name",
            "payroll.masters.col.type",
            "payroll.masters.col.decimal_places",
            "payroll.masters.col.first_unit",
            "payroll.masters.col.conversion",
            "payroll.masters.col.second_unit",
        ],
        PayMasterKind::Groups => &["payroll.masters.col.name", "payroll.masters.col.under"],
        PayMasterKind::Types => &[
            "payroll.masters.col.name",
            "payroll.masters.col.under",
            "payroll.masters.col.attendance_type",
            "payroll.masters.col.unit",
        ],
        PayMasterKind::Employees => &[
            "payroll.masters.col.name",
            "payroll.masters.col.under",
            "payroll.employee.col.number",
            "payroll.employee.col.designation",
            "payroll.employee.col.joined",
        ],
        PayMasterKind::PayHeads => &[
            "payroll.masters.col.name",
            "payroll.head.col.type",
            "payroll.masters.col.under",
            "payroll.head.col.calculation",
        ],
        PayMasterKind::Salary => &[
            "payroll.masters.col.name",
            "payroll.salary.col.of",
            "payroll.salary.col.from",
            "payroll.salary.col.heads",
        ],
    };
    keys.iter().map(|k| tr.t(k)).collect()
}

/// The lines of the pick list of `field`, for `draft`: the label and the value of each.
pub(super) fn options(
    m: &PayrollMasters,
    draft: &PayMasterDraft,
    field: PickField,
    tr: &Tr,
) -> Vec<(String, PickValue)> {
    let primary = tr.t("payroll.masters.primary");
    let simple = || {
        let mut units: Vec<&PayrollUnit> =
            m.units.values().filter(|u| u.compound.is_none()).collect();
        units.sort_by_key(|a| (a.symbol.to_lowercase(), a.id));
        units
    };
    match field {
        PickField::UnitType => vec![
            (tr.t("payroll.masters.simple"), PickValue::Compound(false)),
            (tr.t("payroll.masters.compound"), PickValue::Compound(true)),
        ],
        PickField::FirstUnit | PickField::SecondUnit => simple()
            .into_iter()
            .map(|u| (u.symbol.clone(), PickValue::UnitId(Some(u.id))))
            .collect(),
        PickField::Unit => simple()
            .into_iter()
            .map(|u| (u.symbol.clone(), PickValue::Symbol(u.symbol.clone())))
            .collect(),
        PickField::GroupUnder => {
            let me = match draft {
                PayMasterDraft::Group(d) => d.id,
                PayMasterDraft::Unit(_) | PayMasterDraft::Type(_) => None,
            };
            let mut out = vec![(primary, PickValue::Group(None))];
            out.extend(group_rows(m, tr).into_iter().filter_map(|r| match r.id {
                RowId::Group(id) if Some(id) != me => Some((r.name, PickValue::Group(Some(id)))),
                RowId::Group(_)
                | RowId::Unit(_)
                | RowId::Type(_)
                | RowId::Settings
                | RowId::Employee(_)
                | RowId::PayHead(_)
                | RowId::Salary(..) => None,
            }));
            out
        }
        PickField::TypeUnder => {
            let me = match draft {
                PayMasterDraft::Type(d) => d.id,
                PayMasterDraft::Unit(_) | PayMasterDraft::Group(_) => None,
            };
            let mut out = vec![(primary, PickValue::Type(None))];
            out.extend(type_rows(m, tr).into_iter().filter_map(|r| match r.id {
                RowId::Type(id) if Some(id) != me => Some((r.name, PickValue::Type(Some(id)))),
                RowId::Type(_)
                | RowId::Unit(_)
                | RowId::Group(_)
                | RowId::Settings
                | RowId::Employee(_)
                | RowId::PayHead(_)
                | RowId::Salary(..) => None,
            }));
            out
        }
        PickField::DefineSalary => vec![
            (tr.t("payroll.employee.yes"), PickValue::Flag(true)),
            (tr.t("payroll.employee.no"), PickValue::Flag(false)),
        ],
        PickField::AttendanceKind => KINDS
            .into_iter()
            .map(|k| (kind_label(k, tr), PickValue::Kind(k)))
            .collect(),
    }
}

/// The value `field` holds in `draft`.
pub(super) fn current(draft: &PayMasterDraft, field: PickField) -> Option<PickValue> {
    match (draft, field) {
        (PayMasterDraft::Unit(d), PickField::UnitType) => Some(PickValue::Compound(d.compound)),
        (PayMasterDraft::Unit(d), PickField::FirstUnit) => Some(PickValue::UnitId(d.first)),
        (PayMasterDraft::Unit(d), PickField::SecondUnit) => Some(PickValue::UnitId(d.second)),
        (PayMasterDraft::Group(d), PickField::GroupUnder) => Some(PickValue::Group(d.under)),
        (PayMasterDraft::Group(d), PickField::DefineSalary) => {
            Some(PickValue::Flag(d.define_salary))
        }
        (PayMasterDraft::Type(d), PickField::TypeUnder) => Some(PickValue::Type(d.under)),
        (PayMasterDraft::Type(d), PickField::AttendanceKind) => Some(PickValue::Kind(d.kind)),
        (PayMasterDraft::Type(d), PickField::Unit) => Some(PickValue::Symbol(d.unit.clone())),
        (
            PayMasterDraft::Unit(_),
            PickField::GroupUnder
            | PickField::TypeUnder
            | PickField::AttendanceKind
            | PickField::Unit
            | PickField::DefineSalary,
        )
        | (
            PayMasterDraft::Group(_),
            PickField::UnitType
            | PickField::FirstUnit
            | PickField::SecondUnit
            | PickField::TypeUnder
            | PickField::AttendanceKind
            | PickField::Unit,
        )
        | (
            PayMasterDraft::Type(_),
            PickField::UnitType
            | PickField::FirstUnit
            | PickField::SecondUnit
            | PickField::GroupUnder
            | PickField::DefineSalary,
        ) => None,
    }
}

/// Puts `value` into `field` of `draft`; a value of another field changes nothing.
fn set(draft: &mut PayMasterDraft, field: PickField, value: PickValue) {
    match (draft, field, value) {
        (PayMasterDraft::Unit(d), PickField::UnitType, PickValue::Compound(c)) => d.compound = c,
        (PayMasterDraft::Unit(d), PickField::FirstUnit, PickValue::UnitId(u)) => d.first = u,
        (PayMasterDraft::Unit(d), PickField::SecondUnit, PickValue::UnitId(u)) => d.second = u,
        (PayMasterDraft::Group(d), PickField::GroupUnder, PickValue::Group(g)) => d.under = g,
        (PayMasterDraft::Group(d), PickField::DefineSalary, PickValue::Flag(f)) => {
            d.define_salary = f;
        }
        (PayMasterDraft::Type(d), PickField::TypeUnder, PickValue::Type(t)) => d.under = t,
        (PayMasterDraft::Type(d), PickField::AttendanceKind, PickValue::Kind(k)) => d.kind = k,
        (PayMasterDraft::Type(d), PickField::Unit, PickValue::Symbol(s)) => d.unit = s,
        (_, _, _) => {}
    }
}

/// The label `field` shows for `draft`: the label of its value's line, empty when none.
pub(super) fn shown(
    m: &PayrollMasters,
    draft: &PayMasterDraft,
    field: PickField,
    tr: &Tr,
) -> String {
    let now = current(draft, field);
    let lines = options(m, draft, field, tr);
    match (lines.iter().find(|(_, v)| Some(v) == now.as_ref()), now) {
        (Some((label, _)), _) => label.clone(),
        // A value no line has (a unit symbol no unit has now): shown as stored.
        (None, Some(PickValue::Symbol(s))) => s,
        (None, Some(PickValue::UnitId(Some(id)))) => symbol_of(m, id),
        (None, _) => String::new(),
    }
}

/// A new master of `kind`, as the create form starts it; `None` for the settings, which are
/// not created from the list, and for an employee, which has its own form.
fn blank(kind: PayMasterKind) -> Option<PayMasterDraft> {
    Some(match kind {
        PayMasterKind::Settings
        | PayMasterKind::Employees
        | PayMasterKind::PayHeads
        | PayMasterKind::Salary => {
            return None;
        }
        PayMasterKind::Units => PayMasterDraft::Unit(UnitDraft {
            id: None,
            compound: false,
            symbol: String::new(),
            formal_name: String::new(),
            decimal_places: "0".to_owned(),
            first: None,
            conversion: String::new(),
            second: None,
        }),
        PayMasterKind::Groups => PayMasterDraft::Group(GroupDraft {
            id: None,
            name: String::new(),
            under: None,
            define_salary: false,
        }),
        PayMasterKind::Types => PayMasterDraft::Type(TypeDraft {
            id: None,
            name: String::new(),
            under: None,
            kind: AttendanceKind::AttendanceWithPay,
            unit: String::new(),
        }),
    })
}

/// The alter form's draft of a recorded master, holding every stored field.
fn draft_of(m: &PayrollMasters, id: RowId) -> Option<PayMasterDraft> {
    match id {
        // The settings, the employees, the pay heads and the salary details have their own forms.
        RowId::Settings | RowId::Employee(_) | RowId::PayHead(_) | RowId::Salary(..) => None,
        RowId::Unit(id) => m.units.get(&id).map(|u| {
            PayMasterDraft::Unit(UnitDraft {
                id: Some(u.id),
                compound: u.compound.is_some(),
                symbol: u.symbol.clone(),
                formal_name: u.formal_name.clone(),
                decimal_places: u.decimal_places.to_string(),
                first: u.compound.as_ref().map(|c| c.first),
                conversion: u
                    .compound
                    .as_ref()
                    .map_or_else(String::new, |c| c.conversion.to_string()),
                second: u.compound.as_ref().map(|c| c.second),
            })
        }),
        RowId::Group(id) => m.groups.get(&id).map(|g| {
            PayMasterDraft::Group(GroupDraft {
                id: Some(g.id),
                name: g.name.clone(),
                under: g.under,
                define_salary: false,
            })
        }),
        RowId::Type(id) => m.attendance_types.get(&id).map(|t| {
            PayMasterDraft::Type(TypeDraft {
                id: Some(t.id),
                name: t.name.clone(),
                under: t.under,
                kind: t.kind,
                unit: t.unit.clone(),
            })
        }),
    }
}

/// A master built from a draft, its id still to come for a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Built {
    Unit(PayrollUnit),
    Group(EmployeeGroup),
    Type(AttendanceType),
}

impl Built {
    /// What a message calls it.
    fn name(&self) -> &str {
        match self {
            Built::Unit(u) => &u.symbol,
            Built::Group(g) => &g.name,
            Built::Type(t) => &t.name,
        }
    }
}

/// Reads the typed numbers of a unit draft. Only what cannot be read as a number, or a unit not
/// picked, is refused here; every rule of the unit is the API's.
fn build_unit(d: &UnitDraft, tr: &Tr) -> Result<PayrollUnit, String> {
    let id = d.id.unwrap_or(PayrollUnitId(0));
    if !d.compound {
        let Ok(decimal_places) = d.decimal_places.trim().parse::<u8>() else {
            return Err(tr.t("payroll.masters.bad_decimals"));
        };
        return Ok(PayrollUnit {
            id,
            symbol: d.symbol.clone(),
            formal_name: d.formal_name.clone(),
            decimal_places,
            compound: None,
        });
    }
    let (Some(first), Some(second)) = (d.first, d.second) else {
        return Err(tr.t("payroll.masters.pick_units"));
    };
    let Ok(conversion) = d.conversion.trim().parse::<Decimal>() else {
        return Err(tr.t("payroll.masters.bad_conversion"));
    };
    // A compound unit is named by its two units: it has no symbol, formal name or decimal places
    // of its own (the help page lists none).
    Ok(PayrollUnit {
        id,
        symbol: String::new(),
        formal_name: String::new(),
        decimal_places: 0,
        compound: Some(CompoundUnit {
            first,
            conversion,
            second,
        }),
    })
}

fn build(draft: &PayMasterDraft, tr: &Tr) -> Result<Built, String> {
    match draft {
        PayMasterDraft::Unit(d) => build_unit(d, tr).map(Built::Unit),
        PayMasterDraft::Group(d) => Ok(Built::Group(EmployeeGroup {
            id: d.id.unwrap_or(EmployeeGroupId(0)),
            name: d.name.clone(),
            under: d.under,
        })),
        PayMasterDraft::Type(d) => Ok(Built::Type(AttendanceType {
            id: d.id.unwrap_or(AttendanceTypeId(0)),
            name: d.name.clone(),
            under: d.under,
            kind: d.kind,
            // Only a production type has a unit (the help page shows the field for it alone).
            unit: if d.kind == AttendanceKind::Production {
                d.unit.clone()
            } else {
                String::new()
            },
        })),
    }
}

/// The id the API gives the next master, or the refusal's words.
fn next<T>(outcome: Result<Outcome<T>, ledgerly_api::ApiError>) -> Result<T, String> {
    match outcome.map_err(|e| e.to_string())? {
        Outcome::Value(v) => Ok(v),
        Outcome::Unsupported(u) => Err(unsupported_text(&u)),
    }
}

/// Saves `built` on the worker: a new master first takes the API's next id. Returns the name
/// saved and, for an employee group, the owner its salary details are under; or the API's
/// refusal as `(what, reason)`; an error of the store is the second `Err`.
fn save(
    api: &mut Api,
    built: Built,
    create: bool,
) -> employee_form::Written<(String, Option<SalaryOwner>)> {
    let outcome = match built {
        Built::Unit(mut u) => {
            if create {
                u.id = next(api.next_payroll_unit_id())?;
            }
            let name = u.symbol.clone();
            api.put_payroll_unit(&u).map(|o| o.map(|()| (name, None)))
        }
        Built::Group(mut g) => {
            if create {
                g.id = next(api.next_employee_group_id())?;
            }
            let name = g.name.clone();
            let owner = Some(SalaryOwner::Group(g.id));
            api.put_employee_group(&g)
                .map(|o| o.map(|()| (name, owner)))
        }
        Built::Type(mut t) => {
            if create {
                t.id = next(api.next_attendance_type_id())?;
            }
            let name = t.name.clone();
            api.put_attendance_type(&t)
                .map(|o| o.map(|()| (name, None)))
        }
    };
    match outcome.map_err(|e| e.to_string())? {
        Outcome::Value(name) => Ok(Ok(name)),
        Outcome::Unsupported(u) => Ok(Err((u.what, u.reason))),
    }
}

/// The Masters tab's state.
#[derive(Debug, Default)]
pub struct MastersTab {
    /// The kind on show.
    kind: KindSlot,
    /// The cursor row of each kind.
    rows: [usize; PayMasterKind::ALL.len()],
    /// What the tab shows.
    mode: ModeSlot,
    /// The save or delete in flight.
    action: Latest<Reply>,
    /// The ledgers and groups the pay heads are named by and put under.
    books: PayHeadBooks,
    /// The employee form waiting while a group is created from its Under list (Alt+C).
    waiting: Option<Box<EmployeeForm>>,
    /// The master being altered as it was when its form opened.
    opened: Option<Opened>,
}

/// The kind on show; the first, the payroll settings, until another is picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KindSlot(PayMasterKind);

impl Default for KindSlot {
    fn default() -> Self {
        Self(PayMasterKind::Settings)
    }
}

/// The mode; the list until a form or a question opens.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ModeSlot(Mode);

impl Default for ModeSlot {
    fn default() -> Self {
        Self(Mode::List)
    }
}

/// A notice to show, and whether it went wrong; the screen reads the masters again when it went
/// right.
pub(super) type Finished = (String, bool);

impl MastersTab {
    /// Whether a form is open.
    #[must_use]
    pub(super) fn is_editing(&self) -> bool {
        !matches!(self.mode.0, Mode::List | Mode::Asking { .. })
    }

    /// The kind on show.
    #[must_use]
    pub fn kind(&self) -> PayMasterKind {
        self.kind.0
    }

    /// The open form.
    #[must_use]
    pub fn form(&self) -> Option<&MasterForm> {
        match &self.mode.0 {
            Mode::Form(f) => Some(f),
            Mode::List
            | Mode::Asking { .. }
            | Mode::Settings(_)
            | Mode::Employee(_)
            | Mode::PayHead(_)
            | Mode::Salary(_) => None,
        }
    }

    /// The open form, to change.
    pub fn form_mut(&mut self) -> Option<&mut MasterForm> {
        match &mut self.mode.0 {
            Mode::Form(f) => Some(f),
            Mode::List
            | Mode::Asking { .. }
            | Mode::Settings(_)
            | Mode::Employee(_)
            | Mode::PayHead(_)
            | Mode::Salary(_) => None,
        }
    }

    /// The open payroll settings form.
    #[must_use]
    pub fn settings(&self) -> Option<&SettingsForm> {
        match &self.mode.0 {
            Mode::Settings(f) => Some(f),
            Mode::List
            | Mode::Asking { .. }
            | Mode::Form(_)
            | Mode::Employee(_)
            | Mode::PayHead(_)
            | Mode::Salary(_) => None,
        }
    }

    /// The open payroll settings form, to change.
    pub fn settings_mut(&mut self) -> Option<&mut SettingsForm> {
        match &mut self.mode.0 {
            Mode::Settings(f) => Some(f),
            Mode::List
            | Mode::Asking { .. }
            | Mode::Form(_)
            | Mode::Employee(_)
            | Mode::PayHead(_)
            | Mode::Salary(_) => None,
        }
    }

    /// The open employee form.
    #[must_use]
    pub fn employee(&self) -> Option<&EmployeeForm> {
        match &self.mode.0 {
            Mode::Employee(f) => Some(f),
            Mode::List
            | Mode::Asking { .. }
            | Mode::Form(_)
            | Mode::Settings(_)
            | Mode::PayHead(_)
            | Mode::Salary(_) => None,
        }
    }

    /// The open employee form, to change (a test fills its draft as typing would).
    pub fn employee_mut(&mut self) -> Option<&mut EmployeeForm> {
        match &mut self.mode.0 {
            Mode::Employee(f) => Some(&mut **f),
            Mode::List
            | Mode::Asking { .. }
            | Mode::Form(_)
            | Mode::Settings(_)
            | Mode::PayHead(_)
            | Mode::Salary(_) => None,
        }
    }

    /// Opens the pick list of `field` on the open employee form, or closes it when it is open.
    pub fn open_employee_pick(&mut self, m: &PayrollMasters, field: EmpPick, tr: &Tr) {
        if let Some(form) = self.employee_mut() {
            form.open_pick(m, field, tr);
        }
    }

    /// The open pay head form.
    #[must_use]
    pub fn pay_head(&self) -> Option<&PayHeadForm> {
        match &self.mode.0 {
            Mode::PayHead(f) => Some(f),
            Mode::List
            | Mode::Asking { .. }
            | Mode::Form(_)
            | Mode::Settings(_)
            | Mode::Employee(_)
            | Mode::Salary(_) => None,
        }
    }

    /// The open pay head form, to change (a test fills its draft as typing would).
    pub fn pay_head_mut(&mut self) -> Option<&mut PayHeadForm> {
        match &mut self.mode.0 {
            Mode::PayHead(f) => Some(&mut **f),
            Mode::List
            | Mode::Asking { .. }
            | Mode::Form(_)
            | Mode::Settings(_)
            | Mode::Employee(_)
            | Mode::Salary(_) => None,
        }
    }

    /// The open salary details form.
    #[must_use]
    pub fn salary(&self) -> Option<&SalaryForm> {
        match &self.mode.0 {
            Mode::Salary(f) => Some(f),
            Mode::List
            | Mode::Asking { .. }
            | Mode::Form(_)
            | Mode::Settings(_)
            | Mode::Employee(_)
            | Mode::PayHead(_) => None,
        }
    }

    /// The open salary details form, to change (a test fills its draft as typing would).
    pub fn salary_mut(&mut self) -> Option<&mut SalaryForm> {
        match &mut self.mode.0 {
            Mode::Salary(f) => Some(&mut **f),
            Mode::List
            | Mode::Asking { .. }
            | Mode::Form(_)
            | Mode::Settings(_)
            | Mode::Employee(_)
            | Mode::PayHead(_) => None,
        }
    }

    /// Opens the pick list of `field` on the open salary details form, or closes it when it is
    /// open.
    pub fn open_salary_pick(&mut self, m: &PayrollMasters, field: SalPick, tr: &Tr) {
        let books = self.books.clone();
        if let Some(form) = self.salary_mut() {
            form.open_pick(m, &books, field, tr);
        }
    }

    /// Opens the salary details form of `draft` on the salary details kind.
    fn open_salary(&mut self, draft: SalaryDraft) {
        self.kind = KindSlot(PayMasterKind::Salary);
        self.mode = ModeSlot(Mode::Salary(Box::new(SalaryForm::editing(draft))));
    }

    /// Opens the pick list of `field` on the open pay head form, or closes it when it is open.
    pub fn open_head_pick(&mut self, m: &PayrollMasters, field: HeadPick, tr: &Tr) {
        let books = self.books.clone();
        if let Some(form) = self.pay_head_mut() {
            form.open_pick(m, &books, field, tr);
        }
    }

    /// The ledgers and groups the pay heads are named by.
    /// Whether payroll statutory is off (F11), so the payroll settings are not offered.
    #[must_use]
    pub fn statutory_off(&self) -> bool {
        self.books.statutory_off
    }

    pub(super) fn books(&self) -> &PayHeadBooks {
        &self.books
    }

    /// Keeps the ledgers and groups the screen read last.
    pub(super) fn set_books(&mut self, books: PayHeadBooks) {
        self.books = books;
    }

    /// The number of rows of the kind on show.
    pub(super) fn row_count(&self, m: &PayrollMasters, tr: &Tr) -> usize {
        rows(m, &self.books, self.kind.0, tr).len()
    }

    /// Whether a pick list is open, on any form.
    #[must_use]
    pub fn picking(&self) -> bool {
        self.pick().is_some()
            || self.employee().and_then(EmployeeForm::pick).is_some()
            || self.pay_head().and_then(PayHeadForm::pick).is_some()
            || self.salary().and_then(SalaryForm::pick).is_some()
    }

    /// Opens the payroll settings form: the alter form of `config`, or the empty form when no
    /// settings are recorded.
    pub(super) fn open_settings(&mut self, config: Option<&PayrollConfig>) {
        self.opened = Some(Opened::settings(config));
        self.kind = KindSlot(PayMasterKind::Settings);
        self.mode = ModeSlot(Mode::Settings(SettingsForm {
            draft: config.map_or_else(SettingsDraft::blank, SettingsDraft::of),
            focus_first: true,
        }));
    }

    /// The name of the master the Y/N question asks about.
    #[must_use]
    pub fn asking(&self) -> Option<&str> {
        match &self.mode.0 {
            Mode::Asking { name, .. } => Some(name),
            Mode::List
            | Mode::Form(_)
            | Mode::Settings(_)
            | Mode::Employee(_)
            | Mode::PayHead(_)
            | Mode::Salary(_) => None,
        }
    }

    /// The field whose pick list is open, and the line under its cursor.
    #[must_use]
    pub fn pick(&self) -> Option<(PickField, usize)> {
        self.form().and_then(|f| f.pick)
    }

    /// Whether a form or a question is open: the screen's other keys then do nothing.
    #[must_use]
    pub fn modal(&self) -> bool {
        !matches!(self.mode.0, Mode::List)
    }

    /// Whether a write is running.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.action.is_pending()
    }

    /// The cursor row of the kind on show.
    pub(super) fn row(&self) -> usize {
        self.rows.get(self.kind.0.index()).copied().unwrap_or(0)
    }

    /// Moves the cursor row down (`down`) or up, within `len` rows.
    pub(super) fn step(&mut self, down: bool, len: usize) {
        if let Some(r) = self.rows.get_mut(self.kind.0.index()) {
            *r = if down {
                (*r + 1).min(len.saturating_sub(1))
            } else {
                r.saturating_sub(1)
            };
        }
    }

    /// Opens the create form of `kind`.
    pub(super) fn create(&mut self, kind: PayMasterKind) {
        self.kind = KindSlot(kind);
        if kind == PayMasterKind::Employees {
            self.mode = ModeSlot(Mode::Employee(Box::default()));
        } else if kind == PayMasterKind::PayHeads {
            self.mode = ModeSlot(Mode::PayHead(Box::default()));
        } else if kind == PayMasterKind::Salary {
            self.open_salary(SalaryDraft::default());
        } else if let Some(draft) = blank(kind) {
            self.mode = ModeSlot(Mode::Form(MasterForm {
                draft,
                focus_first: true,
                pick: None,
            }));
        }
    }

    /// Opens the pick list of `field` with its cursor on the field's value (on the first line
    /// when the value is on none), or closes it when it is open.
    pub fn open_pick(&mut self, m: &PayrollMasters, field: PickField, tr: &Tr) {
        let Some(form) = self.form_mut() else {
            return;
        };
        if form.pick.map(|p| p.0) == Some(field) {
            form.pick = None;
            return;
        }
        let now = current(&form.draft, field);
        let at = options(m, &form.draft, field, tr)
            .iter()
            .position(|(_, v)| Some(v) == now.as_ref())
            .unwrap_or(0);
        form.pick = Some((field, at));
    }

    fn choose(&mut self, m: &PayrollMasters, line: Option<usize>, tr: &Tr) {
        let Some(form) = self.form_mut() else {
            return;
        };
        let Some((field, at)) = form.pick else {
            return;
        };
        let lines = options(m, &form.draft, field, tr);
        if let Some((_, value)) = lines.into_iter().nth(line.unwrap_or(at)) {
            set(&mut form.draft, field, value);
        }
        form.pick = None;
    }

    fn move_pick(&mut self, m: &PayrollMasters, down: bool, tr: &Tr) {
        let Some(form) = self.form_mut() else {
            return;
        };
        let Some((field, at)) = form.pick else {
            return;
        };
        let len = options(m, &form.draft, field, tr).len();
        let at = if down {
            (at + 1).min(len.saturating_sub(1))
        } else {
            at.saturating_sub(1)
        };
        form.pick = Some((field, at));
    }

    /// Acts on `cmd` with the masters `m` on show.
    pub(super) fn apply(
        &mut self,
        cmd: MCmd,
        m: &PayrollMasters,
        worker: Option<&crate::worker::ApiWorker>,
        tr: &Tr,
    ) -> Option<Finished> {
        let kind = self.kind.0;
        match cmd {
            MCmd::PrevKind | MCmd::NextKind => {
                let at = kind.index();
                let to = if cmd == MCmd::NextKind {
                    at + 1
                } else {
                    at.saturating_sub(1)
                };
                if let Some(k) = PayMasterKind::ALL.get(to) {
                    self.kind = KindSlot(*k);
                }
            }
            MCmd::Kind(k) => self.kind = KindSlot(k),
            MCmd::Create => self.create(kind),
            MCmd::Alter if kind == PayMasterKind::Settings => {
                if !self.books.statutory_off
                    && let Some(c) = &m.config
                {
                    self.open_settings(Some(c));
                }
            }
            // The settings are one record: nothing to delete.
            MCmd::Delete if kind == PayMasterKind::Settings => {}
            MCmd::Alter => self.alter(m, tr),
            MCmd::Delete => {
                if let Some(r) = rows(m, &self.books, kind, tr).into_iter().nth(self.row()) {
                    self.mode = ModeSlot(Mode::Asking {
                        id: r.id,
                        name: r.name,
                    });
                }
            }
            MCmd::Yes => return self.delete(worker, tr),
            MCmd::No | MCmd::Close => {
                // Esc on a group made from the employee form's Under list goes back to that form.
                let back = if matches!(self.mode.0, Mode::Form(_)) {
                    self.waiting.take()
                } else {
                    None
                };
                self.mode = ModeSlot(back.map_or(Mode::List, Mode::Employee));
            }
            MCmd::PickCreate => self.under_create(),
            MCmd::Save => return self.save(m, worker, tr),
            MCmd::Pick(field) => self.open_pick(m, field, tr),
            MCmd::EmpPick(field) => self.open_employee_pick(m, field, tr),
            MCmd::HeadPick(field) => self.open_head_pick(m, field, tr),
            MCmd::SalPick(field) => self.open_salary_pick(m, field, tr),
            MCmd::SalLine(i) => {
                if let Some(form) = self.salary_mut() {
                    form.line = i.min(form.draft.lines.len().saturating_sub(1));
                }
            }
            MCmd::LineUp | MCmd::LineDown => {
                if let Some(form) = self.salary_mut() {
                    form.move_line(cmd == MCmd::LineUp);
                }
            }
            MCmd::PickUp | MCmd::PickDown | MCmd::PickChoose | MCmd::PickLine(_) => {
                self.in_pick(cmd, m, tr);
            }
            MCmd::PickClose => {
                if let Some(form) = self.form_mut() {
                    form.pick = None;
                }
                if let Some(form) = self.employee_mut() {
                    form.pick = None;
                }
                if let Some(form) = self.pay_head_mut() {
                    form.pick = None;
                }
                if let Some(form) = self.salary_mut() {
                    form.pick = None;
                }
            }
        }
        None
    }

    /// Ctrl+Enter: the alter form of the cursor row.
    fn alter(&mut self, m: &PayrollMasters, tr: &Tr) {
        let row = rows(m, &self.books, self.kind.0, tr)
            .into_iter()
            .nth(self.row());
        self.opened = row.as_ref().map(|r| Opened::of(r.id, m, &self.books));
        match row.map(|r| r.id) {
            Some(RowId::Employee(id)) => {
                if let Some(e) = m.employees.get(&id) {
                    let form = EmployeeForm::editing(EmployeeDraft::of(e));
                    self.mode = ModeSlot(Mode::Employee(Box::new(form)));
                }
            }
            Some(RowId::PayHead(id)) => {
                if let Some(h) = m.pay_heads.get(&id) {
                    let form = PayHeadForm::editing(PayHeadDraft::of(h, &self.books));
                    self.mode = ModeSlot(Mode::PayHead(Box::new(form)));
                }
            }
            Some(RowId::Salary(owner, from)) => {
                if let Some(d) = m.salary.iter().find(|d| d.owner == owner && d.from == from) {
                    self.open_salary(SalaryDraft::of(d));
                }
            }
            other => {
                if let Some(draft) = other.and_then(|id| draft_of(m, id)) {
                    self.mode = ModeSlot(Mode::Form(MasterForm {
                        draft,
                        focus_first: true,
                        pick: None,
                    }));
                }
            }
        }
    }

    /// Up, Down, Enter or a click in the open pick list, of the employee form or the other.
    fn in_pick(&mut self, cmd: MCmd, m: &PayrollMasters, tr: &Tr) {
        if matches!(cmd, MCmd::PickUp | MCmd::PickDown) {
            let down = cmd == MCmd::PickDown;
            let books = self.books.clone();
            if let Some(form) = self.employee_mut() {
                form.move_pick(m, down, tr);
            } else if let Some(form) = self.pay_head_mut() {
                form.move_pick(m, &books, down, tr);
            } else if let Some(form) = self.salary_mut() {
                form.move_pick(m, &books, down, tr);
            } else {
                self.move_pick(m, down, tr);
            }
            return;
        }
        let line = if let MCmd::PickLine(i) = cmd {
            Some(i)
        } else if cmd == MCmd::PickChoose {
            None
        } else {
            return;
        };
        let books = self.books.clone();
        if let Some(form) = self.employee_mut() {
            form.choose(m, line, tr);
        } else if let Some(form) = self.pay_head_mut() {
            form.choose(m, &books, line, tr);
        } else if let Some(form) = self.salary_mut() {
            form.choose(m, &books, line, tr);
        } else {
            self.choose(m, line, tr);
        }
    }

    /// Ctrl+A: saves the form's master through the API on the worker.
    fn save(
        &mut self,
        m: &PayrollMasters,
        worker: Option<&crate::worker::ApiWorker>,
        tr: &Tr,
    ) -> Option<Finished> {
        let worker = worker?;
        if self.action.is_pending() {
            return None;
        }
        if let Some(form) = self.salary() {
            return self.save_salary(m, worker, &form.draft.clone(), tr);
        }
        if let Some(settings) = self.settings() {
            return self.save_settings(worker, &settings.draft.clone(), tr);
        }
        if let Some(form) = self.employee() {
            return self.save_employee(worker, &form.draft.clone(), tr);
        }
        if let Some(form) = self.pay_head() {
            return self.save_pay_head(worker, &form.draft.clone(), tr);
        }
        let form = self.form()?;
        let create = !form.draft.alters();
        // A group made from the employee form's Under list goes back to that form, not on to
        // its salary details.
        let define = matches!(&form.draft, PayMasterDraft::Group(d) if d.define_salary)
            && self.waiting.is_none();
        let built = match build(&form.draft, tr) {
            Ok(b) => b,
            Err(reason) => {
                let what = what_of(&form.draft, tr);
                return Some((
                    tr.tf(
                        "payroll.masters.not_saved",
                        &[("what", &what), ("reason", &reason)],
                    ),
                    true,
                ));
            }
        };
        let tr = tr.clone();
        let opened = self.opened.clone().filter(|_| !create);
        self.action.start(worker, move |api| {
            let name = built.name().to_owned();
            let saved = save_over(api, &name, opened.as_ref(), |api| save(api, built, create))?;
            match saved {
                Ok(Ok((name, owner))) => {
                    crate::shell::submit::note_changed();
                    Ok(Saved {
                        text: tr.tf("payroll.masters.saved", &[("name", &name)]),
                        group: match owner {
                            Some(SalaryOwner::Group(g)) => Some(g),
                            Some(SalaryOwner::Employee(_)) | None => None,
                        },
                        then: owner
                            .filter(|_| define)
                            .and_then(|o| salary_form::define(api, o)),
                    })
                }
                Ok(Err((what, reason))) => Err(tr.tf(
                    "payroll.masters.not_saved",
                    &[("what", &what), ("reason", &reason)],
                )),
                Err(error) => Err(tr.tf("payroll.masters.failed", &[("error", &error)])),
            }
        });
        None
    }

    /// Ctrl+A on the settings form: saves them through the API on the worker.
    fn save_settings(
        &mut self,
        worker: &crate::worker::ApiWorker,
        draft: &SettingsDraft,
        tr: &Tr,
    ) -> Option<Finished> {
        let what = tr.t("payroll.settings.what");
        let config = match draft.build(tr) {
            Ok(c) => c,
            Err(reason) => {
                return Some((
                    tr.tf(
                        "payroll.masters.not_saved",
                        &[("what", &what), ("reason", &reason)],
                    ),
                    true,
                ));
            }
        };
        let tr = tr.clone();
        let opened = self.opened.clone();
        self.action.start(worker, move |api| {
            let saved = save_over(api, &what, opened.as_ref(), |api| {
                api.set_payroll_config(&config)
            })?;
            match saved {
                Ok(Outcome::Value(())) => {
                    crate::shell::submit::note_changed();
                    Ok(tr.tf("payroll.masters.saved", &[("name", &what)]).into())
                }
                Ok(Outcome::Unsupported(u)) => Err(tr.tf(
                    "payroll.masters.not_saved",
                    &[("what", &u.what), ("reason", &u.reason)],
                )),
                Err(e) => Err(tr.tf("payroll.masters.failed", &[("error", &e.to_string())])),
            }
        });
        None
    }

    /// Ctrl+A on the employee form: saves the employee through the API on the worker; a new one
    /// first takes the API's next id.
    fn save_employee(
        &mut self,
        worker: &crate::worker::ApiWorker,
        draft: &EmployeeDraft,
        tr: &Tr,
    ) -> Option<Finished> {
        let employee = match draft.build(tr) {
            Ok(e) => e,
            Err(reason) => {
                let what = tr.t("payroll.employee.what");
                return Some((
                    tr.tf(
                        "payroll.masters.not_saved",
                        &[("what", &what), ("reason", &reason)],
                    ),
                    true,
                ));
            }
        };
        let create = draft.id.is_none();
        let define = draft.define_salary;
        let tr = tr.clone();
        let opened = self.opened.clone().filter(|_| !create);
        self.action.start(worker, move |api| {
            let name = employee.name.clone();
            let saved = save_over(api, &name, opened.as_ref(), |api| {
                employee_form::save(api, employee, create)
            })?;
            match saved {
                Ok(Ok((name, id))) => {
                    crate::shell::submit::note_changed();
                    Ok(Saved {
                        text: tr.tf("payroll.masters.saved", &[("name", &name)]),
                        then: define
                            .then(|| salary_form::define(api, SalaryOwner::Employee(id)))
                            .flatten(),
                        group: None,
                    })
                }
                Ok(Err((what, reason))) => Err(tr.tf(
                    "payroll.masters.not_saved",
                    &[("what", &what), ("reason", &reason)],
                )),
                Err(error) => Err(tr.tf("payroll.masters.failed", &[("error", &error)])),
            }
        });
        None
    }

    /// Ctrl+A on the pay head form: saves the pay head and its ledger through the API on the
    /// worker.
    fn save_pay_head(
        &mut self,
        worker: &crate::worker::ApiWorker,
        draft: &PayHeadDraft,
        tr: &Tr,
    ) -> Option<Finished> {
        let (ledger, head) = match draft.build(tr) {
            Ok(built) => built,
            Err(reason) => {
                let what = tr.t("payroll.head.what");
                return Some((
                    tr.tf(
                        "payroll.masters.not_saved",
                        &[("what", &what), ("reason", &reason)],
                    ),
                    true,
                ));
            }
        };
        let create = draft.id.is_none();
        let tr = tr.clone();
        let opened = self.opened.clone().filter(|_| !create);
        self.action.start(worker, move |api| {
            let saved = save_over(api, &ledger.name, opened.as_ref(), |api| {
                pay_head_form::save(api, &ledger, &head, create)
            })?;
            match saved {
                Ok(Ok(name)) => {
                    crate::shell::submit::note_changed();
                    Ok(tr.tf("payroll.masters.saved", &[("name", &name)]).into())
                }
                Ok(Err((what, reason))) => Err(tr.tf(
                    "payroll.masters.not_saved",
                    &[("what", &what), ("reason", &reason)],
                )),
                Err(error) => Err(tr.tf("payroll.masters.failed", &[("error", &error)])),
            }
        });
        None
    }

    /// Ctrl+A on the salary details form: saves the revision through the API on the worker. A
    /// revision altered to another Effective From is saved as a new one, and the one it came
    /// from stays (the API keeps each revision by its date).
    fn save_salary(
        &mut self,
        m: &PayrollMasters,
        worker: &crate::worker::ApiWorker,
        draft: &SalaryDraft,
        tr: &Tr,
    ) -> Option<Finished> {
        let details = match draft.build(tr) {
            Ok(d) => d,
            Err(reason) => {
                let what = tr.t("payroll.salary.what");
                return Some((
                    tr.tf(
                        "payroll.masters.not_saved",
                        &[("what", &what), ("reason", &reason)],
                    ),
                    true,
                ));
            }
        };
        let name = salary_form::owner_name(m, details.owner);
        let from = employee_form::date_text(details.from);
        let text = match draft.alters {
            Some((_, old)) if old != details.from => tr.tf(
                "payroll.salary.saved_new",
                &[
                    ("name", &name),
                    ("from", &from),
                    ("old", &employee_form::date_text(old)),
                ],
            ),
            Some(_) | None => tr.tf("payroll.salary.saved", &[("name", &name), ("from", &from)]),
        };
        let tr = tr.clone();
        // Saved over the revision of its date: the one the form opened, or the one listed.
        let id = RowId::Salary(details.owner, details.from);
        let opened = self
            .opened
            .clone()
            .filter(|o| o.id == id && draft.alters.is_some())
            .unwrap_or_else(|| Opened::of(id, m, &self.books));
        self.action.start(worker, move |api| {
            let saved = save_over(api, &name, Some(&opened), |api| {
                salary_form::save(api, &details)
            })?;
            match saved {
                Ok(Ok(())) => {
                    crate::shell::submit::note_changed();
                    Ok(text.into())
                }
                Ok(Err((what, reason))) => Err(tr.tf(
                    "payroll.masters.not_saved",
                    &[("what", &what), ("reason", &reason)],
                )),
                Err(error) => Err(tr.tf("payroll.masters.failed", &[("error", &error)])),
            }
        });
        None
    }

    /// Y: deletes the asked-about master through the API on the worker; a pay head goes with
    /// its ledger.
    fn delete(&mut self, worker: Option<&crate::worker::ApiWorker>, tr: &Tr) -> Option<Finished> {
        let worker = worker?;
        let Mode::Asking { id, name } = std::mem::replace(&mut self.mode.0, Mode::List) else {
            return None;
        };
        let tr = tr.clone();
        let remove = move |api: &mut Api| match id {
            RowId::PayHead(ledger) => api.delete_pay_head(ledger),
            RowId::Salary(owner, from) => api.delete_salary_details(owner, from),
            RowId::Settings
            | RowId::Unit(_)
            | RowId::Group(_)
            | RowId::Type(_)
            | RowId::Employee(_) => api.remove_payroll_master(&id.key()),
        };
        self.action.start(worker, move |api| match remove(api) {
            Ok(Outcome::Value(())) => {
                crate::shell::submit::note_changed();
                Ok(tr.tf("payroll.masters.deleted", &[("name", &name)]).into())
            }
            Ok(Outcome::Unsupported(u)) => Err(tr.tf(
                "payroll.masters.not_deleted",
                &[("what", &u.what), ("reason", &u.reason)],
            )),
            Err(e) => Err(tr.tf("payroll.masters.failed", &[("error", &e.to_string())])),
        });
        None
    }

    /// Alt+C in the employee form's Under list: the employee form waits while the group
    /// creation opens; its save comes back to the employee form with the new group chosen, and
    /// Esc comes back to it untouched.
    fn under_create(&mut self) {
        let under = self
            .employee()
            .and_then(EmployeeForm::pick)
            .is_some_and(|(f, _)| f == EmpPick::Under);
        if !under || self.action.is_pending() {
            return;
        }
        let Some(draft) = blank(PayMasterKind::Groups) else {
            return;
        };
        let Mode::Employee(mut employee) = std::mem::replace(
            &mut self.mode.0,
            Mode::Form(MasterForm {
                draft,
                focus_first: true,
                pick: None,
            }),
        ) else {
            return;
        };
        employee.pick = None;
        self.waiting = Some(employee);
    }

    /// Looks at the write in flight: a save that went right closes the form.
    pub(super) fn poll(&mut self, tr: &Tr) -> Option<Finished> {
        match self.action.poll()? {
            Done::Ready(Ok(Saved { text, then, group })) => {
                if let Some(mut employee) = self.waiting.take() {
                    // The group made from the employee form's Under list: back to that form,
                    // with the new group chosen.
                    employee.draft.group = group.or(employee.draft.group);
                    self.mode = ModeSlot(Mode::Employee(employee));
                    return Some((text, false));
                }
                if matches!(
                    self.mode.0,
                    Mode::Form(_)
                        | Mode::Settings(_)
                        | Mode::Employee(_)
                        | Mode::PayHead(_)
                        | Mode::Salary(_)
                ) {
                    self.mode = ModeSlot(Mode::List);
                }
                if let Some(draft) = then {
                    self.open_salary(draft);
                }
                Some((text, false))
            }
            Done::Ready(Err(text)) => Some((text, true)),
            Done::Lost => Some((tr.t("payroll.lost"), true)),
        }
    }

    /// The form's title, such as "Employee group creation".
    pub(super) fn form_title(&self, tr: &Tr) -> Option<String> {
        if let Some(s) = self.settings() {
            let key = if s.draft.alters {
                "payroll.settings.alter_title"
            } else {
                "payroll.settings.title"
            };
            return Some(tr.t(key));
        }
        if let Some(e) = self.employee() {
            let key = if e.draft.id.is_some() {
                "payroll.employee.alter_title"
            } else {
                "payroll.employee.create_title"
            };
            return Some(tr.t(key));
        }
        if let Some(h) = self.pay_head() {
            let key = if h.draft.id.is_some() {
                "payroll.head.alter_title"
            } else {
                "payroll.head.create_title"
            };
            return Some(tr.t(key));
        }
        if let Some(f) = self.salary() {
            let key = if f.draft.alters.is_some() {
                "payroll.salary.alter_title"
            } else {
                "payroll.salary.create_title"
            };
            return Some(tr.t(key));
        }
        let form = self.form()?;
        let key = match (&form.draft, form.draft.alters()) {
            (PayMasterDraft::Unit(_), false) => "payroll.masters.unit_create",
            (PayMasterDraft::Unit(_), true) => "payroll.masters.unit_alter",
            (PayMasterDraft::Group(_), false) => "payroll.masters.group_create",
            (PayMasterDraft::Group(_), true) => "payroll.masters.group_alter",
            (PayMasterDraft::Type(_), false) => "payroll.masters.type_create",
            (PayMasterDraft::Type(_), true) => "payroll.masters.type_alter",
        };
        Some(tr.t(key))
    }

    /// The name of the cursor row of the kind on show.
    pub(super) fn cursor_name(&self, m: &PayrollMasters, tr: &Tr) -> Option<String> {
        if let Some(name) = self.asking() {
            return Some(name.to_owned());
        }
        rows(m, &self.books, self.kind.0, tr)
            .into_iter()
            .nth(self.row())
            .map(|r| r.name)
    }
}

/// The kind a draft is, as the API names it in a refusal.
fn what_of(draft: &PayMasterDraft, tr: &Tr) -> String {
    match draft {
        PayMasterDraft::Unit(_) => tr.t("payroll.masters.what.unit"),
        PayMasterDraft::Group(_) => tr.t("payroll.masters.what.group"),
        PayMasterDraft::Type(_) => tr.t("payroll.masters.what.type"),
    }
}

/// Reads the tab's keys before the screen's own. While a pick list is open it takes Up, Down,
/// Enter and Esc; the Y/N question takes Y, N and Esc; the form takes Ctrl+A (and Ctrl+S) and
/// Esc; the list takes Alt+Left, Alt+Right, Alt+C, Ctrl+Enter and Alt+D. Ctrl+Enter is read
/// before the screen's Enter, since a key read with fewer modifiers also matches one pressed with
/// more.
pub(super) fn read_keys(ui: &egui::Ui, tab: &MastersTab, on_tab: bool) -> Vec<MCmd> {
    use egui::{Key, Modifiers};
    let mut out = Vec::new();
    let exact = |i: &mut egui::InputState, key: Key, modifiers: Modifiers| {
        let before = i.events.len();
        i.events.retain(|event| {
            !matches!(
                event,
                egui::Event::Key { key: pressed, modifiers: held, pressed: true, .. }
                    if *pressed == key && held.matches_exact(modifiers)
            )
        });
        i.events.len() != before
    };
    ui.ctx().input_mut(|i| match &tab.mode.0 {
        Mode::Form(_) | Mode::Employee(_) | Mode::PayHead(_) | Mode::Salary(_) if tab.picking() => {
            let table = [
                (Key::ArrowUp, MCmd::PickUp),
                (Key::ArrowDown, MCmd::PickDown),
                (Key::Enter, MCmd::PickChoose),
                (Key::Escape, MCmd::PickClose),
            ];
            for (key, cmd) in table {
                if i.consume_key(Modifiers::NONE, key) {
                    out.push(cmd);
                }
            }
            let under = tab.employee().and_then(EmployeeForm::pick);
            if under.is_some_and(|(f, _)| f == EmpPick::Under) && exact(i, Key::C, Modifiers::ALT) {
                out.push(MCmd::PickCreate);
            }
        }
        Mode::Form(_)
        | Mode::Settings(_)
        | Mode::Employee(_)
        | Mode::PayHead(_)
        | Mode::Salary(_) => {
            if matches!(tab.mode.0, Mode::Salary(_)) {
                if exact(i, Key::ArrowUp, Modifiers::ALT) {
                    out.push(MCmd::LineUp);
                }
                if exact(i, Key::ArrowDown, Modifiers::ALT) {
                    out.push(MCmd::LineDown);
                }
            }
            let save = i.consume_key(Modifiers::COMMAND, Key::A);
            if save | i.consume_key(Modifiers::COMMAND, Key::S) {
                out.push(MCmd::Save);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                out.push(MCmd::Close);
            }
        }
        Mode::Asking { .. } => {
            if exact(i, Key::Y, Modifiers::NONE) {
                out.push(MCmd::Yes);
            }
            if exact(i, Key::N, Modifiers::NONE) || exact(i, Key::Escape, Modifiers::NONE) {
                out.push(MCmd::No);
            }
        }
        Mode::List if on_tab => {
            let table = [
                (Modifiers::ALT, Key::ArrowLeft, MCmd::PrevKind),
                (Modifiers::ALT, Key::ArrowRight, MCmd::NextKind),
                (Modifiers::ALT, Key::C, MCmd::Create),
                (Modifiers::COMMAND, Key::Enter, MCmd::Alter),
                (Modifiers::ALT, Key::D, MCmd::Delete),
            ];
            for (modifiers, key, cmd) in table {
                if i.consume_key(modifiers, key) {
                    out.push(cmd);
                }
            }
        }
        Mode::List => {}
    });
    out
}
