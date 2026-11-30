//! Salary details as the Masters tab lists, creates and alters them (mock `payroll.salary-list`,
//! `payroll.salary-edit`, `payroll.salary-copy` and `payroll.salary-refused`).
//!
//! The fields follow <https://help.tallysolutions.com/define-salary-structure-for-employees-and-employee-groups/>
//! (read 2026-11-30): the employee group or employee, an Effective From date, then one line per
//! pay head with a Rate where its calculation type takes one (the help skips the Rate for "As
//! User Defined Value" and "As Computed Value"). Per, Pay Head Type, Calculation Type and
//! Computed On are the pay head's, shown read-only in that order (Ledgerly's order of what the
//! help lists). A new revision may copy the latest lines of another employee or group, or start
//! afresh. No amount is shown: the engine works the salary when it is processed.
//!
//! Every rule is the API's (`Api::put_salary_details`, `Api::delete_salary_details`): the order
//! of the lines, the rates, the owner. The form only reads a typed date and typed rates.

use ledgerly_api::Api;
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::rules::masters::{
    CalcPeriod, Calculation, ComputeOn, PayHead, SalaryDetails, SalaryLine, SalaryOwner,
};
use ledgerly_core::{Date, LedgerId, Outcome};

use super::employee_form::{date_text, parse_date};
use super::pay_head_form::{PayHeadBooks, calc_kind, calc_label, kind_label, ledger_name};
use crate::i18n::Tr;

/// A field of the salary details form whose value is picked from a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SalPick {
    /// The employee group or employee the salary details are of.
    Owner,
    /// The owner whose latest salary details a new revision copies.
    CopyFrom,
    /// The pay head of line `n` (from 0); the line after the last adds one.
    PayHead(usize),
}

/// A value a line of a salary details pick list stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SalValue {
    Owner(Option<SalaryOwner>),
    Head(Option<LedgerId>),
}

/// One line of the salary details, as the form edits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaryLineDraft {
    /// The pay head.
    pub pay_head: LedgerId,
    /// The rate as typed; empty when the pay head takes none.
    pub rate: String,
}

/// Salary details as the form edits them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SalaryDraft {
    /// The revision altered: its owner and its Effective From; `None` for a new one.
    pub alters: Option<(SalaryOwner, Date)>,
    /// The owner; `None` until picked.
    pub owner: Option<SalaryOwner>,
    /// Effective From, DD-MM-YYYY.
    pub from: String,
    /// The owner copied from; `None` is "Start afresh".
    pub copy: Option<SalaryOwner>,
    /// The lines, in the order they are worked.
    pub lines: Vec<SalaryLineDraft>,
}

/// The open salary details form.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SalaryForm {
    /// What is being edited.
    pub draft: SalaryDraft,
    /// The line under the cursor, which Alt+Up and Alt+Down move.
    pub line: usize,
    /// The first text field takes the keyboard on the next frame.
    pub(super) focus_first: bool,
    /// The open pick list and the line under its cursor.
    pub(super) pick: Option<(SalPick, usize)>,
}

/// The lines of `details` as the form shows them: a rate in rupees with the Indian grouping and
/// two decimals, empty when there is none.
fn lines_of(details: &SalaryDetails) -> Vec<SalaryLineDraft> {
    details
        .lines
        .iter()
        .map(|l| SalaryLineDraft {
            pay_head: l.pay_head,
            rate: l.rate.map_or_else(String::new, crate::ui::format::amount),
        })
        .collect()
}

/// The latest revision of `owner`'s salary details.
fn latest(m: &PayrollMasters, owner: SalaryOwner) -> Option<&SalaryDetails> {
    m.salary
        .iter()
        .filter(|d| d.owner == owner)
        .max_by_key(|d| d.from)
}

impl SalaryDraft {
    /// The alter form of the revision `d`, holding every line as stored.
    #[must_use]
    pub fn of(d: &SalaryDetails) -> Self {
        Self {
            alters: Some((d.owner, d.from)),
            owner: Some(d.owner),
            from: date_text(d.from),
            copy: None,
            lines: lines_of(d),
        }
    }

    /// The form "Define salary details" opens for `owner`: its latest revision, or a new one.
    #[must_use]
    pub fn opening(m: &PayrollMasters, owner: SalaryOwner) -> Self {
        latest(m, owner).map_or_else(
            || Self {
                owner: Some(owner),
                ..Self::default()
            },
            Self::of,
        )
    }

    /// The salary details the form gives. Only a choice not made, or a typed date or rate that
    /// cannot be read, is refused here.
    pub(super) fn build(&self, tr: &Tr) -> Result<SalaryDetails, String> {
        let Some(owner) = self.owner else {
            return Err(tr.t("payroll.salary.need_owner"));
        };
        let from = parse_date(&self.from, &tr.t("payroll.salary.field.from"), tr)?;
        let mut lines = Vec::with_capacity(self.lines.len());
        for l in &self.lines {
            let rate = if l.rate.trim().is_empty() {
                None
            } else {
                Some(super::pay_head_form::parse_amount(
                    &l.rate,
                    "payroll.salary.col.rate",
                    tr,
                )?)
            };
            lines.push(SalaryLine {
                pay_head: l.pay_head,
                rate,
            });
        }
        Ok(SalaryDetails { owner, from, lines })
    }
}

/// The name of a salary details owner; its number when it is no longer recorded.
pub(super) fn owner_name(m: &PayrollMasters, owner: SalaryOwner) -> String {
    match owner {
        SalaryOwner::Employee(e) => m
            .employees
            .get(&e)
            .map_or_else(|| e.0.to_string(), |x| x.name.clone()),
        SalaryOwner::Group(g) => m
            .groups
            .get(&g)
            .map_or_else(|| g.0.to_string(), |x| x.name.clone()),
    }
}

/// The owners: the groups by name, then the employees by name.
fn owners(m: &PayrollMasters) -> Vec<(String, SalaryOwner)> {
    let mut groups: Vec<(String, SalaryOwner)> = m
        .groups
        .values()
        .map(|g| (g.name.clone(), SalaryOwner::Group(g.id)))
        .collect();
    groups.sort_by_key(|(name, o)| (name.to_lowercase(), *o));
    let mut employees: Vec<(String, SalaryOwner)> = m
        .employees
        .values()
        .map(|e| (e.name.clone(), SalaryOwner::Employee(e.id)))
        .collect();
    employees.sort_by_key(|(name, o)| (name.to_lowercase(), *o));
    groups.extend(employees);
    groups
}

/// The lines of the pick list of `field`: the label and the value of each.
pub(super) fn options(
    m: &PayrollMasters,
    books: &PayHeadBooks,
    d: &SalaryDraft,
    field: SalPick,
    tr: &Tr,
) -> Vec<(String, SalValue)> {
    match field {
        SalPick::Owner => owners(m)
            .into_iter()
            .map(|(name, o)| (name, SalValue::Owner(Some(o))))
            .collect(),
        SalPick::CopyFrom => {
            let mut out = vec![(tr.t("payroll.salary.afresh"), SalValue::Owner(None))];
            out.extend(
                owners(m)
                    .into_iter()
                    .filter(|(_, o)| Some(*o) != d.owner && latest(m, *o).is_some())
                    .map(|(name, o)| (name, SalValue::Owner(Some(o)))),
            );
            out
        }
        SalPick::PayHead(i) => {
            let mut heads: Vec<(String, LedgerId)> = m
                .pay_heads
                .keys()
                .map(|id| (ledger_name(books, *id), *id))
                .collect();
            heads.sort_by_key(|(name, id)| (name.to_lowercase(), *id));
            let mut out: Vec<(String, SalValue)> = heads
                .into_iter()
                .map(|(name, id)| (name, SalValue::Head(Some(id))))
                .collect();
            if i < d.lines.len() {
                out.push((tr.t("payroll.head.end_of_list"), SalValue::Head(None)));
            }
            out
        }
    }
}

/// The value `field` holds in `d`.
fn current(d: &SalaryDraft, field: SalPick) -> SalValue {
    match field {
        SalPick::Owner => SalValue::Owner(d.owner),
        SalPick::CopyFrom => SalValue::Owner(d.copy),
        SalPick::PayHead(i) => SalValue::Head(d.lines.get(i).map(|l| l.pay_head)),
    }
}

/// The label `field` shows for `d`: its value's name, empty while nothing is picked.
pub(super) fn shown(
    m: &PayrollMasters,
    books: &PayHeadBooks,
    d: &SalaryDraft,
    field: SalPick,
    tr: &Tr,
) -> String {
    match current(d, field) {
        SalValue::Owner(Some(o)) => owner_name(m, o),
        SalValue::Owner(None) if field == SalPick::CopyFrom => tr.t("payroll.salary.afresh"),
        SalValue::Head(Some(h)) => ledger_name(books, h),
        SalValue::Owner(None) | SalValue::Head(None) => String::new(),
    }
}

/// Whether line `head` has a Rate field: a pay head that takes one, or one no longer recorded
/// (so that a stored rate stays in view; the API names the pay head when it is saved).
pub(super) fn takes_rate(m: &PayrollMasters, head: LedgerId) -> bool {
    m.pay_heads
        .get(&head)
        .is_none_or(|h| h.calculation.takes_rate())
}

/// "Per": what a rate is stated for. A flat rate is for the month (the engine pays it whatever
/// the attendance); an attendance pay head's rate is for its period; a production pay head's is
/// for the production type's unit. Empty for a pay head that takes no rate.
fn per_label(m: &PayrollMasters, head: &PayHead, tr: &Tr) -> String {
    match &head.calculation {
        Calculation::FlatRate
        | Calculation::OnAttendance {
            period: CalcPeriod::Months,
            ..
        } => tr.t("payroll.salary.per.month"),
        Calculation::OnAttendance {
            period: CalcPeriod::Days,
            ..
        } => tr.t("payroll.salary.per.day"),
        Calculation::OnProduction { production } => m
            .attendance_types
            .get(production)
            .map(|t| t.unit.clone())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| tr.t("payroll.salary.per.unit")),
        Calculation::UserDefined
        | Calculation::Computed { .. }
        | Calculation::Statutory { .. }
        | Calculation::IncomeTaxSlab => String::new(),
    }
}

/// "Computed On": the base of a computed pay head (a formula's pay heads, added with " + " and
/// subtracted with " - "); empty for the others.
fn computed_on(head: &PayHead, books: &PayHeadBooks, tr: &Tr) -> String {
    let compute = match &head.calculation {
        Calculation::Computed { compute, .. } | Calculation::Statutory { compute } => compute,
        Calculation::FlatRate
        | Calculation::UserDefined
        | Calculation::OnAttendance { .. }
        | Calculation::OnProduction { .. }
        | Calculation::IncomeTaxSlab => return String::new(),
    };
    match compute {
        ComputeOn::CurrentEarningsTotal => tr.t("payroll.head.compute.earnings"),
        ComputeOn::PfGross => tr.t("payroll.head.compute.pf_gross"),
        ComputeOn::Formula { add, subtract } => {
            let mut text = add
                .iter()
                .map(|id| ledger_name(books, *id))
                .collect::<Vec<_>>()
                .join(" + ");
            for id in subtract {
                text.push_str(" - ");
                text.push_str(&ledger_name(books, *id));
            }
            text
        }
    }
}

/// The read-only labels of the line of `head`: Per, Pay Head Type, Calculation Type and
/// Computed On; empty for a pay head no longer recorded (the API names it on save).
pub(super) fn labels(
    m: &PayrollMasters,
    books: &PayHeadBooks,
    head: LedgerId,
    tr: &Tr,
) -> [String; 4] {
    m.pay_heads.get(&head).map_or_else(
        || [String::new(), String::new(), String::new(), String::new()],
        |h| {
            [
                per_label(m, h, tr),
                kind_label(h.kind, tr),
                calc_label(calc_kind(&h.calculation), tr),
                computed_on(h, books, tr),
            ]
        },
    )
}

impl SalaryForm {
    /// The form of `draft`, its cursor on the first line.
    #[must_use]
    pub fn editing(draft: SalaryDraft) -> Self {
        Self {
            draft,
            line: 0,
            focus_first: true,
            pick: None,
        }
    }

    /// The open pick list and its cursor line.
    #[must_use]
    pub fn pick(&self) -> Option<(SalPick, usize)> {
        self.pick
    }

    /// Opens the pick list of `field` with its cursor on the field's value (the first line when
    /// it is on none), or closes it when it is open. A recorded revision's owner is fixed, and
    /// only a new revision copies.
    pub fn open_pick(&mut self, m: &PayrollMasters, books: &PayHeadBooks, field: SalPick, tr: &Tr) {
        if self.pick.map(|p| p.0) == Some(field) {
            self.pick = None;
            return;
        }
        if self.draft.alters.is_some() && matches!(field, SalPick::Owner | SalPick::CopyFrom) {
            return;
        }
        if let SalPick::PayHead(i) = field
            && i < self.draft.lines.len()
        {
            self.line = i;
        }
        let now = current(&self.draft, field);
        let at = options(m, books, &self.draft, field, tr)
            .iter()
            .position(|(_, v)| *v == now)
            .unwrap_or(0);
        self.pick = Some((field, at));
    }

    /// Moves the open list's cursor down (`down`) or up.
    pub(super) fn move_pick(
        &mut self,
        m: &PayrollMasters,
        books: &PayHeadBooks,
        down: bool,
        tr: &Tr,
    ) {
        let Some((field, at)) = self.pick else {
            return;
        };
        let len = options(m, books, &self.draft, field, tr).len();
        let at = if down {
            (at + 1).min(len.saturating_sub(1))
        } else {
            at.saturating_sub(1)
        };
        self.pick = Some((field, at));
    }

    /// Chooses line `line` (the cursor line when `None`) of the open list, and closes it.
    pub(super) fn choose(
        &mut self,
        m: &PayrollMasters,
        books: &PayHeadBooks,
        line: Option<usize>,
        tr: &Tr,
    ) {
        let Some((field, at)) = self.pick else {
            return;
        };
        let value = options(m, books, &self.draft, field, tr)
            .into_iter()
            .nth(line.unwrap_or(at))
            .map(|(_, v)| v);
        if let Some(value) = value {
            self.set(m, field, value);
        }
        self.pick = None;
    }

    /// Puts `value` into `field`: a copied owner's latest lines replace the lines ("Start
    /// afresh" empties them); End of List removes a line; a pay head that takes no rate leaves
    /// its line with none.
    fn set(&mut self, m: &PayrollMasters, field: SalPick, value: SalValue) {
        let d = &mut self.draft;
        match (field, value) {
            (SalPick::Owner, SalValue::Owner(o)) => d.owner = o,
            (SalPick::CopyFrom, SalValue::Owner(o)) => {
                d.copy = o;
                d.lines = o.and_then(|o| latest(m, o)).map_or_else(Vec::new, lines_of);
                self.line = 0;
            }
            (SalPick::PayHead(i), SalValue::Head(Some(h))) => {
                let keeps_rate = takes_rate(m, h);
                if let Some(l) = d.lines.get_mut(i) {
                    l.pay_head = h;
                    if !keeps_rate {
                        l.rate.clear();
                    }
                } else {
                    d.lines.push(SalaryLineDraft {
                        pay_head: h,
                        rate: String::new(),
                    });
                }
                self.line = i.min(d.lines.len().saturating_sub(1));
            }
            (SalPick::PayHead(i), SalValue::Head(None)) => {
                if i < d.lines.len() {
                    d.lines.remove(i);
                }
                self.line = self.line.min(d.lines.len().saturating_sub(1));
            }
            (SalPick::Owner | SalPick::CopyFrom, SalValue::Head(_))
            | (SalPick::PayHead(_), SalValue::Owner(_)) => {}
        }
    }

    /// Alt+Up (`up`) or Alt+Down: moves the line under the cursor, the cursor with it.
    pub(super) fn move_line(&mut self, up: bool) {
        let at = self.line;
        let to = if up {
            at.checked_sub(1)
        } else {
            Some(at + 1).filter(|t| *t < self.draft.lines.len())
        };
        if let Some(to) = to
            && at < self.draft.lines.len()
        {
            self.draft.lines.swap(at, to);
            self.line = to;
        }
    }
}

/// One revision as the list shows it: its owner, its Effective From, its name ("Factory from
/// 01-04-2026") and the cells (name, of, effective from, the number of pay heads). The groups
/// come first by name, then the employees by name, each owner's revisions by date.
pub(super) fn rows(m: &PayrollMasters, tr: &Tr) -> Vec<(SalaryOwner, Date, String, Vec<String>)> {
    let mut out = Vec::new();
    for (name, owner) in owners(m) {
        let mut revisions: Vec<&SalaryDetails> =
            m.salary.iter().filter(|d| d.owner == owner).collect();
        revisions.sort_by_key(|d| d.from);
        let of = tr.t(match owner {
            SalaryOwner::Group(_) => "payroll.salary.of.group",
            SalaryOwner::Employee(_) => "payroll.salary.of.employee",
        });
        for d in revisions {
            let from = date_text(d.from);
            let row_name = revision_name(&name, d.from, tr);
            let cells = vec![name.clone(), of.clone(), from, d.lines.len().to_string()];
            out.push((owner, d.from, row_name, cells));
        }
    }
    out
}

/// A revision's name: "Factory from 01-04-2026".
pub(super) fn revision_name(owner: &str, from: Date, tr: &Tr) -> String {
    tr.tf(
        "payroll.salary.row_name",
        &[("name", owner), ("from", &date_text(from))],
    )
}

/// Saves `details` on the worker. Returns the API's refusal as `(what, reason)`; an error of the
/// store is the second `Err`.
pub(super) fn save(
    api: &mut Api,
    details: &SalaryDetails,
) -> Result<Result<(), (String, String)>, String> {
    match api.put_salary_details(details).map_err(|e| e.to_string())? {
        Outcome::Value(()) => Ok(Ok(())),
        Outcome::Unsupported(u) => Ok(Err((u.what, u.reason))),
    }
}

/// The form "Define salary details" opens once `owner` is saved, read on the worker; `None`
/// when the masters cannot be read (the list then shows as it is).
pub(super) fn define(api: &Api, owner: SalaryOwner) -> Option<SalaryDraft> {
    api.payroll_masters()
        .ok()
        .map(|m| SalaryDraft::opening(&m, owner))
}
