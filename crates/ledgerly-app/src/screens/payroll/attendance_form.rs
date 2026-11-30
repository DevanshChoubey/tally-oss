//! The attendance voucher as the attendance tab creates and alters it (mock
//! `payroll.attendance-voucher` and `payroll.attendance-autofill`).
//!
//! The fields follow <https://help.tallysolutions.com/create-attendance-or-production-vouchers-payroll-tally/>
//! (read 2026-11-30): the voucher's date, then one line per employee with the Attendance/Production
//! Type and the Value (days, or units of a production type), each employee and type picked from a
//! list, then the Narration; Ctrl+A saves. Ctrl+F opens the Autofill dialog on a new voucher with
//! the help's fields in its order: Type of transaction (Attendance Autofill), Voucher Date (the
//! voucher's, which is the last entry date), Employee/Group, Attendance/Production Type, Default
//! Value to Fill and Sort by. The help says Autofill is not available in the alteration screen,
//! so an altered voucher has none. The help does not say whether Autofill adds to the lines or
//! replaces them; Ledgerly replaces them, and the Value of each filled line stays editable.
//! Employee Category is not built (Ledgerly has no employee categories).
//!
//! Every rule is the API's (`Api::put_attendance_voucher`, `Api::attendance_autofill`): the
//! employees, the types, the dates, the values. The form only reads typed dates and values, and
//! adds nothing up.

use std::str::FromStr;

use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::rules::masters::{AttendanceTypeId, EmployeeGroupId, EmployeeId};
use ledgerly_api::payroll::vouchers::{
    AttendanceEntry, AttendanceFill, AttendanceVoucher, FillOrder,
};
use ledgerly_core::{Date, Decimal};

use super::employee_form::{date_text, parse_date};
use crate::i18n::Tr;

/// A field of the attendance voucher or its Autofill dialog whose value is picked from a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttPick {
    /// The employee of line `n` (from 0); the line after the last adds one.
    Employee(usize),
    /// The attendance or production type of line `n`.
    Type(usize),
    /// The Autofill's Employee/Group.
    FillGroup,
    /// The Autofill's Attendance/Production Type.
    FillType,
    /// The Autofill's Sort by.
    FillOrder,
}

/// A value a line of a pick list stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AttValue {
    Employee(Option<EmployeeId>),
    Type(Option<AttendanceTypeId>),
    Group(Option<EmployeeGroupId>),
    Order(FillOrder),
}

/// One line of the voucher, as the form edits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttendanceLineDraft {
    /// The employee; `None` until picked.
    pub employee: Option<EmployeeId>,
    /// The attendance or production type; `None` until picked.
    pub attendance_type: Option<AttendanceTypeId>,
    /// The value as typed.
    pub value: String,
}

/// An attendance voucher as the form edits it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AttendanceDraft {
    /// The number of the voucher altered; `None` for a new one.
    pub alters: Option<u64>,
    /// The number shown: the altered voucher's, or the API's next number (a new voucher takes
    /// the API's next number again when it is saved).
    pub number: u64,
    /// The date, DD-MM-YYYY.
    pub date: String,
    /// The narration.
    pub narration: String,
    /// The lines.
    pub lines: Vec<AttendanceLineDraft>,
}

/// The Autofill dialog as the form edits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillDraft {
    /// Voucher Date, DD-MM-YYYY.
    pub date: String,
    /// Employee/Group: a group, or every employee (`None`).
    pub group: Option<EmployeeGroupId>,
    /// Attendance/Production Type; `None` until picked.
    pub attendance_type: Option<AttendanceTypeId>,
    /// Default Value to Fill, as typed.
    pub value: String,
    /// Sort by.
    pub order: FillOrder,
}

/// The open attendance voucher form.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AttendanceForm {
    /// What is being edited.
    pub draft: AttendanceDraft,
    /// The open Autofill dialog.
    pub fill: Option<FillDraft>,
    /// The line under the cursor.
    pub line: usize,
    /// The first text field takes the keyboard on the next frame.
    pub(super) focus_first: bool,
    /// The open pick list and the line under its cursor.
    pub(super) pick: Option<(AttPick, usize)>,
}

/// A value as the form shows it: as stored, so that an untouched save keeps it.
fn value_text(v: Decimal) -> String {
    v.to_string()
}

/// The lines of `entries` as the form shows them.
fn lines_of(entries: &[AttendanceEntry]) -> Vec<AttendanceLineDraft> {
    entries
        .iter()
        .map(|e| AttendanceLineDraft {
            employee: Some(e.employee),
            attendance_type: Some(e.attendance_type),
            value: value_text(e.value),
        })
        .collect()
}

/// A typed value; the reason, naming the line, when it is not a number.
fn parse_value(text: &str, line: usize, tr: &Tr) -> Result<Decimal, String> {
    Decimal::from_str(text.trim()).map_err(|_| {
        tr.tf(
            "payroll.voucher.bad_value",
            &[("line", &(line + 1).to_string()), ("text", text)],
        )
    })
}

impl AttendanceDraft {
    /// A new voucher numbered `number` (the API's next) dated `date`.
    #[must_use]
    pub fn new(number: u64, date: Date) -> Self {
        Self {
            alters: None,
            number,
            date: date_text(date),
            narration: String::new(),
            lines: Vec::new(),
        }
    }

    /// The alter form of `v`, holding every line as stored.
    #[must_use]
    pub fn of(v: &AttendanceVoucher) -> Self {
        Self {
            alters: Some(v.number),
            number: v.number,
            date: date_text(v.date),
            narration: v.narration.clone(),
            lines: lines_of(&v.entries),
        }
    }

    /// The voucher the form gives. Only a choice not made, or a typed date or value that cannot
    /// be read, is refused here.
    pub(super) fn build(&self, tr: &Tr) -> Result<AttendanceVoucher, String> {
        let date = parse_date(&self.date, &tr.t("payroll.voucher.field.date"), tr)?;
        let mut entries = Vec::with_capacity(self.lines.len());
        for (i, l) in self.lines.iter().enumerate() {
            let n = (i + 1).to_string();
            let Some(employee) = l.employee else {
                return Err(tr.tf("payroll.voucher.need_employee", &[("line", &n)]));
            };
            let Some(attendance_type) = l.attendance_type else {
                return Err(tr.tf("payroll.voucher.need_type", &[("line", &n)]));
            };
            entries.push(AttendanceEntry {
                employee,
                attendance_type,
                value: parse_value(&l.value, i, tr)?,
            });
        }
        Ok(AttendanceVoucher {
            number: self.number,
            date,
            narration: self.narration.clone(),
            entries,
        })
    }
}

impl FillDraft {
    /// The dialog as Ctrl+F opens it: the voucher's date, every employee, no type, no value,
    /// by name.
    #[must_use]
    pub fn opening(draft: &AttendanceDraft) -> Self {
        Self {
            date: draft.date.clone(),
            group: None,
            attendance_type: None,
            value: String::new(),
            order: FillOrder::EmployeeName,
        }
    }

    /// The auto-fill the dialog asks for.
    pub(super) fn build(&self, tr: &Tr) -> Result<AttendanceFill, String> {
        let date = parse_date(&self.date, &tr.t("payroll.voucher.fill.date"), tr)?;
        let Some(attendance_type) = self.attendance_type else {
            return Err(tr.t("payroll.voucher.fill.need_type"));
        };
        let value = Decimal::from_str(self.value.trim()).map_err(|_| {
            tr.tf(
                "payroll.voucher.fill.bad_value",
                &[("text", self.value.as_str())],
            )
        })?;
        Ok(AttendanceFill {
            date,
            group: self.group,
            attendance_type,
            value,
            order: self.order,
        })
    }
}

/// The employees by name.
fn employees(m: &PayrollMasters) -> Vec<(String, EmployeeId)> {
    let mut out: Vec<(String, EmployeeId)> = m
        .employees
        .values()
        .map(|e| (e.name.clone(), e.id))
        .collect();
    out.sort_by_key(|(name, id)| (name.to_lowercase(), *id));
    out
}

/// The attendance and production types by name.
fn types(m: &PayrollMasters) -> Vec<(String, AttendanceTypeId)> {
    let mut out: Vec<(String, AttendanceTypeId)> = m
        .attendance_types
        .values()
        .map(|t| (t.name.clone(), t.id))
        .collect();
    out.sort_by_key(|(name, id)| (name.to_lowercase(), *id));
    out
}

/// A Sort by choice's label.
fn order_label(order: FillOrder, tr: &Tr) -> String {
    tr.t(match order {
        FillOrder::EmployeeName => "payroll.voucher.fill.by_name",
        FillOrder::EmployeeNumber => "payroll.voucher.fill.by_number",
    })
}

/// The lines of the pick list of `field`: the label and the value of each.
pub(super) fn options(
    m: &PayrollMasters,
    form: &AttendanceForm,
    field: AttPick,
    tr: &Tr,
) -> Vec<(String, AttValue)> {
    match field {
        AttPick::Employee(i) => {
            let mut out: Vec<(String, AttValue)> = employees(m)
                .into_iter()
                .map(|(name, id)| (name, AttValue::Employee(Some(id))))
                .collect();
            if i < form.draft.lines.len() {
                out.push((tr.t("payroll.head.end_of_list"), AttValue::Employee(None)));
            }
            out
        }
        AttPick::Type(_) | AttPick::FillType => types(m)
            .into_iter()
            .map(|(name, id)| (name, AttValue::Type(Some(id))))
            .collect(),
        AttPick::FillGroup => {
            let mut groups: Vec<(String, EmployeeGroupId)> =
                m.groups.values().map(|g| (g.name.clone(), g.id)).collect();
            groups.sort_by_key(|(name, id)| (name.to_lowercase(), *id));
            let mut out = vec![(tr.t("payroll.all_employees"), AttValue::Group(None))];
            out.extend(
                groups
                    .into_iter()
                    .map(|(name, id)| (name, AttValue::Group(Some(id)))),
            );
            out
        }
        AttPick::FillOrder => [FillOrder::EmployeeName, FillOrder::EmployeeNumber]
            .into_iter()
            .map(|o| (order_label(o, tr), AttValue::Order(o)))
            .collect(),
    }
}

/// The value `field` holds; `None` for a field of a closed dialog.
fn current(form: &AttendanceForm, field: AttPick) -> Option<AttValue> {
    let line = |i: usize| form.draft.lines.get(i);
    match field {
        AttPick::Employee(i) => Some(AttValue::Employee(line(i).and_then(|l| l.employee))),
        AttPick::Type(i) => Some(AttValue::Type(line(i).and_then(|l| l.attendance_type))),
        AttPick::FillGroup => form.fill.as_ref().map(|f| AttValue::Group(f.group)),
        AttPick::FillType => form
            .fill
            .as_ref()
            .map(|f| AttValue::Type(f.attendance_type)),
        AttPick::FillOrder => form.fill.as_ref().map(|f| AttValue::Order(f.order)),
    }
}

/// The name of employee `id`; its number when it is no longer recorded.
pub(super) fn employee_name(m: &PayrollMasters, id: EmployeeId) -> String {
    m.employees
        .get(&id)
        .map_or_else(|| id.0.to_string(), |e| e.name.clone())
}

/// The name of type `id`; its number when it is no longer recorded.
fn type_name(m: &PayrollMasters, id: AttendanceTypeId) -> String {
    m.attendance_types
        .get(&id)
        .map_or_else(|| id.0.to_string(), |t| t.name.clone())
}

/// The label `field` shows: its value's name, empty while nothing is picked.
pub(super) fn shown(m: &PayrollMasters, form: &AttendanceForm, field: AttPick, tr: &Tr) -> String {
    match current(form, field) {
        Some(AttValue::Employee(Some(e))) => employee_name(m, e),
        Some(AttValue::Type(Some(t))) => type_name(m, t),
        Some(AttValue::Group(None)) => tr.t("payroll.all_employees"),
        Some(AttValue::Group(Some(g))) => m
            .groups
            .get(&g)
            .map_or_else(|| g.0.to_string(), |x| x.name.clone()),
        Some(AttValue::Order(o)) => order_label(o, tr),
        Some(AttValue::Employee(None) | AttValue::Type(None)) | None => String::new(),
    }
}

/// The unit of a line's value: the production type's unit, else "days"; empty while no type is
/// picked.
pub(super) fn unit(
    m: &PayrollMasters,
    attendance_type: Option<AttendanceTypeId>,
    tr: &Tr,
) -> String {
    let Some(id) = attendance_type else {
        return String::new();
    };
    m.attendance_types
        .get(&id)
        .map(|t| t.unit.clone())
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| tr.t("payroll.voucher.days"))
}

impl AttendanceForm {
    /// The form of `draft`.
    #[must_use]
    pub fn editing(draft: AttendanceDraft) -> Self {
        Self {
            draft,
            fill: None,
            line: 0,
            focus_first: true,
            pick: None,
        }
    }

    /// The open pick list and its cursor line.
    #[must_use]
    pub fn pick(&self) -> Option<(AttPick, usize)> {
        self.pick
    }

    /// Ctrl+F: opens the Autofill dialog on a new voucher. The help says Autofill is not
    /// available when a voucher is altered, so there it does nothing.
    pub(super) fn open_fill(&mut self) {
        if self.draft.alters.is_none() && self.fill.is_none() {
            self.fill = Some(FillDraft::opening(&self.draft));
            self.pick = None;
            self.focus_first = true;
        }
    }

    /// Opens the pick list of `field` with its cursor on the field's value (the first line when
    /// it is on none), or closes it when it is open. The Autofill's fields open only while the
    /// dialog is, and the voucher's only while it is not.
    pub fn open_pick(&mut self, m: &PayrollMasters, field: AttPick, tr: &Tr) {
        if self.pick.map(|p| p.0) == Some(field) {
            self.pick = None;
            return;
        }
        let in_fill = matches!(
            field,
            AttPick::FillGroup | AttPick::FillType | AttPick::FillOrder
        );
        if in_fill != self.fill.is_some() {
            return;
        }
        if let AttPick::Employee(i) | AttPick::Type(i) = field {
            if i > self.draft.lines.len()
                || (matches!(field, AttPick::Type(_)) && i == self.draft.lines.len())
            {
                return;
            }
            self.line = i.min(self.draft.lines.len().saturating_sub(1));
        }
        let now = current(self, field);
        let at = options(m, self, field, tr)
            .iter()
            .position(|(_, v)| Some(*v) == now)
            .unwrap_or(0);
        self.pick = Some((field, at));
    }

    /// Moves the open list's cursor down (`down`) or up.
    pub(super) fn move_pick(&mut self, m: &PayrollMasters, down: bool, tr: &Tr) {
        let Some((field, at)) = self.pick else {
            return;
        };
        let len = options(m, self, field, tr).len();
        let at = if down {
            (at + 1).min(len.saturating_sub(1))
        } else {
            at.saturating_sub(1)
        };
        self.pick = Some((field, at));
    }

    /// Chooses line `line` (the cursor line when `None`) of the open list, and closes it.
    pub(super) fn choose(&mut self, m: &PayrollMasters, line: Option<usize>, tr: &Tr) {
        let Some((field, at)) = self.pick else {
            return;
        };
        let value = options(m, self, field, tr)
            .into_iter()
            .nth(line.unwrap_or(at))
            .map(|(_, v)| v);
        if let Some(value) = value {
            self.set(field, value);
        }
        self.pick = None;
    }

    /// Puts `value` into `field`: an employee picked on the blank line adds a line; End of List
    /// removes one.
    fn set(&mut self, field: AttPick, value: AttValue) {
        let d = &mut self.draft;
        match (field, value) {
            (AttPick::Employee(i), AttValue::Employee(Some(e))) => {
                if let Some(l) = d.lines.get_mut(i) {
                    l.employee = Some(e);
                } else {
                    d.lines.push(AttendanceLineDraft {
                        employee: Some(e),
                        attendance_type: None,
                        value: String::new(),
                    });
                }
                self.line = i.min(d.lines.len().saturating_sub(1));
            }
            (AttPick::Employee(i), AttValue::Employee(None)) => {
                if i < d.lines.len() {
                    d.lines.remove(i);
                }
                self.line = self.line.min(d.lines.len().saturating_sub(1));
            }
            (AttPick::Type(i), AttValue::Type(t)) => {
                if let Some(l) = d.lines.get_mut(i) {
                    l.attendance_type = t;
                }
            }
            (AttPick::FillGroup, AttValue::Group(g)) => {
                if let Some(f) = self.fill.as_mut() {
                    f.group = g;
                }
            }
            (AttPick::FillType, AttValue::Type(t)) => {
                if let Some(f) = self.fill.as_mut() {
                    f.attendance_type = t;
                }
            }
            (AttPick::FillOrder, AttValue::Order(o)) => {
                if let Some(f) = self.fill.as_mut() {
                    f.order = o;
                }
            }
            (AttPick::Employee(_), AttValue::Type(_) | AttValue::Group(_) | AttValue::Order(_))
            | (
                AttPick::Type(_) | AttPick::FillType,
                AttValue::Employee(_) | AttValue::Group(_) | AttValue::Order(_),
            )
            | (
                AttPick::FillGroup,
                AttValue::Employee(_) | AttValue::Type(_) | AttValue::Order(_),
            )
            | (
                AttPick::FillOrder,
                AttValue::Employee(_) | AttValue::Type(_) | AttValue::Group(_),
            ) => {}
        }
    }

    /// The Autofill's answer: its entries become the lines and its date the voucher's; the
    /// dialog closes.
    pub(super) fn filled(&mut self, date: &str, entries: &[AttendanceEntry]) {
        date.clone_into(&mut self.draft.date);
        self.draft.lines = lines_of(entries);
        self.line = 0;
        self.fill = None;
        self.pick = None;
    }
}
