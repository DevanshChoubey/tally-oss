//! An employee as the Masters tab lists, creates and alters it (mock `payroll.employee-list`,
//! `payroll.employee-create` and `payroll.employee-refused`).
//!
//! The fields follow the help pages, read 2026-11-30:
//! <https://help.tallysolutions.com/payroll-create-employees-tally/> (Name, Under, Date of
//! joining; General information: Employee Number, Designation, Location, Gender, Blood Group,
//! Date of Birth, Address; "Provide bank details": A/c No., IFS Code, Bank Name, Branch,
//! Transaction Type; statutory details: PAN, Aadhaar, UAN, PF number, ESI number, PRAN) and
//! <https://help.tallysolutions.com/create-employees-with-statutory/> (EPS account number, Date
//! of joining for PF, ESI dispensary name, Applicable Tax Regime). The engine's own fields that
//! change a figure (EPS membership, ESI disability, residence, the professional tax state) are
//! picked on the form; none is assumed. The separation fields (date of resignation, reason for
//! leaving, PF date of relieving) are the employee master's.
//!
//! Previous employment is a section of its own ([`super::employee_previous`]), and so
//! are the deductions and rent declared ([`super::employee_claims`]). Every rule is the API's (`Api::put_employee`); the form only reads typed dates.

use ledgerly_api::Api;
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::rules::masters::{
    Employee, EmployeeGroupId, EmployeeId, EsiDetails, Gender, PanEntry, PfDetails, SalaryBank,
    TaxRegime,
};
use ledgerly_api::payroll::rules::tax_claims::RentCity;
use ledgerly_core::{Date, Outcome, StateCode};

use super::employee_claims::{CITIES, ClaimsDraft};
use super::employee_previous::{self, PreviousDraft};
use crate::i18n::Tr;
use crate::screens::wire::unsupported_text;

/// A field of the employee form whose value is picked from a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmpPick {
    /// The employee group the employee is under.
    Under,
    /// Gender.
    Gender,
    /// Whether bank details are provided.
    Bank,
    /// Whether the employee is a member of the Employees' Pension Scheme.
    EpsMember,
    /// Whether a member of the fund outside EPS is confirmed as staying outside it.
    OutsideEps,
    /// Whether the employee is a person with disability (ESI).
    EsiDisabled,
    /// The state whose professional tax applies.
    PtState,
    /// The applicable tax regime.
    TaxRegime,
    /// Whether the employee is resident in India.
    Resident,
    /// "Define salary details".
    DefineSalary,
    /// Whether a senior citizen is in the family insured, in declaration `n`.
    FamilySenior(usize),
    /// Whether a parent is a senior citizen, in declaration `n`.
    ParentsSenior(usize),
    /// Where the home of rent `n` is.
    RentCity(usize),
}

impl EmpPick {
    /// The row the field is in, for a field shown once for each row.
    pub(super) fn row(self) -> Option<usize> {
        match self {
            Self::FamilySenior(n) | Self::ParentsSenior(n) | Self::RentCity(n) => Some(n),
            Self::Under
            | Self::Gender
            | Self::Bank
            | Self::EpsMember
            | Self::OutsideEps
            | Self::EsiDisabled
            | Self::PtState
            | Self::TaxRegime
            | Self::Resident
            | Self::DefineSalary => None,
        }
    }
}

/// A value a line of an employee pick list stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EmpValue {
    Group(Option<EmployeeGroupId>),
    Gender(Option<Gender>),
    Flag(Option<bool>),
    State(Option<StateCode>),
    Regime(Option<TaxRegime>),
    City(Option<RentCity>),
}

/// General information, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GeneralDraft {
    /// Employee number.
    pub number: String,
    /// Designation.
    pub designation: String,
    /// Location.
    pub location: String,
    /// Gender; `None` is not recorded.
    pub gender: Option<Gender>,
    /// Blood group.
    pub blood_group: String,
    /// Date of birth, DD-MM-YYYY; empty when not recorded.
    pub date_of_birth: String,
    /// Address.
    pub address: String,
}

/// Bank details, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BankDraft {
    /// "Provide bank details".
    pub provide: bool,
    /// A/c No.
    pub account_number: String,
    /// IFS code.
    pub ifsc: String,
    /// Bank name.
    pub bank_name: String,
    /// Branch.
    pub branch: String,
    /// Transaction type.
    pub transaction_type: String,
}

/// Statutory details, as typed and picked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatutoryDraft {
    /// PAN, or PANAPPLIED, PANINVALID or PANNOTAVBL.
    pub pan: String,
    /// Aadhaar.
    pub aadhaar: String,
    /// UAN.
    pub uan: String,
    /// PF number.
    pub pf_number: String,
    /// Member of EPS; `None` until picked.
    pub eps_member: Option<bool>,
    /// EPS account number.
    pub eps_number: String,
    /// Date of joining for PF, DD-MM-YYYY; empty when none.
    pub pf_joined: String,
    /// Date of joining EPS, DD-MM-YYYY; empty when none.
    pub eps_joined: String,
    /// Confirmed as staying outside EPS under the rule of 17-09-2026.
    pub outside_eps_confirmed: bool,
    /// ESI number.
    pub esi_number: String,
    /// ESI dispensary name.
    pub dispensary: String,
    /// A person with disability (ESI); `None` until picked.
    pub esi_disabled: Option<bool>,
    /// PRAN.
    pub pran: String,
    /// The professional tax state; `None` is not recorded.
    pub pt_state: Option<StateCode>,
    /// The applicable tax regime; `None` until picked.
    pub tax_regime: Option<TaxRegime>,
    /// Resident in India; `None` until picked.
    pub resident: Option<bool>,
}

/// Separation, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeparationDraft {
    /// Date of resignation or retirement, DD-MM-YYYY; empty when none.
    pub resigned: String,
    /// Reason for leaving.
    pub leaving_reason: String,
    /// PF date of relieving, DD-MM-YYYY; empty when none.
    pub pf_relieved: String,
}

/// An employee as the form edits it: every field of [`Employee`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EmployeeDraft {
    /// The employee altered; `None` for a new one.
    pub id: Option<EmployeeId>,
    /// Name.
    pub name: String,
    /// The group; `None` is Primary.
    pub group: Option<EmployeeGroupId>,
    /// Date of joining, DD-MM-YYYY.
    pub joined: String,
    /// General information.
    pub general: GeneralDraft,
    /// Bank details.
    pub bank: BankDraft,
    /// Statutory details.
    pub statutory: StatutoryDraft,
    /// Separation.
    pub separation: SeparationDraft,
    /// Previous employers' salary and tax this year, a row each; a blank row is left out.
    pub previous: Vec<PreviousDraft>,
    /// Deductions and rent declared for the regular tax regime.
    pub claims: ClaimsDraft,
    /// "Define salary details": Yes opens the employee's salary details once the employee is
    /// saved (the help's employee creation screen). It is a choice of this save, not stored.
    pub define_salary: bool,
}

/// The open employee form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeeForm {
    /// What is being edited.
    pub draft: EmployeeDraft,
    /// The first field takes the keyboard on the next frame.
    pub(super) focus_first: bool,
    /// The open pick list and the line under its cursor.
    pub(super) pick: Option<(EmpPick, usize)>,
}

/// A date as the form shows it: DD-MM-YYYY.
pub(super) fn date_text(date: Date) -> String {
    let format = time::macros::format_description!("[day]-[month]-[year]");
    date.format(&format).unwrap_or_else(|_| date.to_string())
}

fn opt_date_text(date: Option<Date>) -> String {
    date.map_or_else(String::new, date_text)
}

/// A typed DD-MM-YYYY date; the reason, naming the field, when it is not one.
pub(super) fn parse_date(text: &str, field: &str, tr: &Tr) -> Result<Date, String> {
    let format = time::macros::format_description!("[day]-[month]-[year]");
    Date::parse(text.trim(), &format).map_err(|_| {
        tr.tf(
            "payroll.employee.bad_date",
            &[("field", field), ("text", text)],
        )
    })
}

/// A typed optional date: empty is none.
fn parse_opt_date(text: &str, key: &str, tr: &Tr) -> Result<Option<Date>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    parse_date(text, &tr.t(key), tr).map(Some)
}

/// A picked value the save needs; the reason, naming the field, when none is picked.
fn chosen<T: Copy>(value: Option<T>, key: &str, tr: &Tr) -> Result<T, String> {
    value.ok_or_else(|| tr.tf("payroll.employee.choose", &[("field", &tr.t(key))]))
}

/// The PAN field as typed: one of the three markers, or a PAN (which the API checks).
fn pan_of(text: &str) -> PanEntry {
    match text {
        "PANAPPLIED" => PanEntry::Applied,
        "PANINVALID" => PanEntry::Invalid,
        "PANNOTAVBL" => PanEntry::NotAvailable,
        other => PanEntry::Pan(other.to_owned()),
    }
}

impl GeneralDraft {
    fn of(e: &Employee) -> Self {
        Self {
            number: e.number.clone(),
            designation: e.designation.clone(),
            location: e.location.clone(),
            gender: e.gender,
            blood_group: e.blood_group.clone(),
            date_of_birth: opt_date_text(e.date_of_birth),
            address: e.address.clone(),
        }
    }
}

impl BankDraft {
    fn of(bank: Option<&SalaryBank>) -> Self {
        bank.map_or_else(Self::default, |b| Self {
            provide: true,
            account_number: b.account_number.clone(),
            ifsc: b.ifsc.clone(),
            bank_name: b.bank_name.clone(),
            branch: b.branch.clone(),
            transaction_type: b.transaction_type.clone(),
        })
    }

    fn build(&self) -> Option<SalaryBank> {
        self.provide.then(|| SalaryBank {
            account_number: self.account_number.clone(),
            ifsc: self.ifsc.clone(),
            bank_name: self.bank_name.clone(),
            branch: self.branch.clone(),
            transaction_type: self.transaction_type.clone(),
        })
    }
}

impl StatutoryDraft {
    fn of(e: &Employee) -> Self {
        Self {
            pan: e.pan.shown().to_owned(),
            aadhaar: e.aadhaar.clone(),
            uan: e.pf.uan.clone(),
            pf_number: e.pf.pf_number.clone(),
            eps_member: Some(e.pf.eps_member),
            eps_number: e.pf.eps_number.clone(),
            pf_joined: opt_date_text(e.pf.joined),
            eps_joined: opt_date_text(e.pf.eps_joined),
            outside_eps_confirmed: e.pf.outside_eps_confirmed,
            esi_number: e.esi.esi_number.clone(),
            dispensary: e.esi.dispensary.clone(),
            esi_disabled: Some(e.esi.disabled),
            pran: e.pran.clone(),
            pt_state: e.pt_state,
            tax_regime: Some(e.tax_regime),
            resident: Some(e.resident),
        }
    }

    /// The PF details, with the PF date of relieving from the separation section.
    fn pf(&self, relieved: Option<Date>, tr: &Tr) -> Result<PfDetails, String> {
        Ok(PfDetails {
            uan: self.uan.clone(),
            pf_number: self.pf_number.clone(),
            eps_member: chosen(self.eps_member, "payroll.employee.field.eps_member", tr)?,
            eps_number: self.eps_number.clone(),
            joined: parse_opt_date(&self.pf_joined, "payroll.employee.field.pf_joined", tr)?,
            relieved,
            eps_joined: parse_opt_date(&self.eps_joined, "payroll.employee.field.eps_joined", tr)?,
            outside_eps_confirmed: self.outside_eps_confirmed,
        })
    }

    fn esi(&self, tr: &Tr) -> Result<EsiDetails, String> {
        Ok(EsiDetails {
            esi_number: self.esi_number.clone(),
            dispensary: self.dispensary.clone(),
            disabled: chosen(self.esi_disabled, "payroll.employee.field.esi_disabled", tr)?,
        })
    }
}

impl EmployeeDraft {
    /// The empty create form: under Primary, with every choice still to make.
    #[must_use]
    pub fn blank() -> Self {
        Self::default()
    }

    /// The alter form of `e`, holding every field.
    #[must_use]
    pub fn of(e: &Employee) -> Self {
        Self {
            id: Some(e.id),
            name: e.name.clone(),
            group: e.group,
            joined: date_text(e.joined),
            general: GeneralDraft::of(e),
            bank: BankDraft::of(e.bank.as_ref()),
            statutory: StatutoryDraft::of(e),
            separation: SeparationDraft {
                resigned: opt_date_text(e.resigned),
                leaving_reason: e.leaving_reason.clone(),
                pf_relieved: opt_date_text(e.pf.relieved),
            },
            previous: e
                .previous_employment
                .iter()
                .map(PreviousDraft::of)
                .collect(),
            claims: ClaimsDraft::of(&e.tax_claims),
            define_salary: false,
        }
    }

    /// The employee the form gives (id 0 for a new one, which the API's next id replaces). Only
    /// a typed date that cannot be read, or a choice not made, is refused here.
    pub(super) fn build(&self, tr: &Tr) -> Result<Employee, String> {
        let s = &self.statutory;
        let g = &self.general;
        let sep = &self.separation;
        let joined = if self.joined.trim().is_empty() {
            return Err(tr.t("payroll.employee.need_joined"));
        } else {
            parse_date(&self.joined, &tr.t("payroll.employee.field.joined"), tr)?
        };
        let relieved = parse_opt_date(&sep.pf_relieved, "payroll.employee.field.pf_relieved", tr)?;
        Ok(Employee {
            id: self.id.unwrap_or(EmployeeId(0)),
            name: self.name.clone(),
            group: self.group,
            joined,
            number: g.number.clone(),
            designation: g.designation.clone(),
            location: g.location.clone(),
            gender: g.gender,
            date_of_birth: parse_opt_date(&g.date_of_birth, "payroll.employee.field.dob", tr)?,
            blood_group: g.blood_group.clone(),
            address: g.address.clone(),
            bank: self.bank.build(),
            pan: pan_of(&s.pan),
            aadhaar: s.aadhaar.clone(),
            pf: s.pf(relieved, tr)?,
            esi: s.esi(tr)?,
            pran: s.pran.clone(),
            pt_state: s.pt_state,
            tax_regime: chosen(s.tax_regime, "payroll.employee.field.regime", tr)?,
            resident: chosen(s.resident, "payroll.employee.field.resident", tr)?,
            previous_employment: employee_previous::read_all(&self.previous, tr)?,
            tax_claims: self.claims.read(tr)?,
            resigned: parse_opt_date(&sep.resigned, "payroll.employee.field.resigned", tr)?,
            leaving_reason: sep.leaving_reason.clone(),
        })
    }
}

/// A gender's label.
fn gender_label(gender: Option<Gender>, tr: &Tr) -> String {
    match gender {
        None => tr.t("payroll.employee.not_recorded"),
        Some(Gender::Male) => tr.t("payroll.employee.gender.male"),
        Some(Gender::Female) => tr.t("payroll.employee.gender.female"),
        Some(Gender::Other) => tr.t("payroll.employee.gender.other"),
    }
}

/// A tax regime's label.
fn regime_label(regime: TaxRegime, tr: &Tr) -> String {
    match regime {
        TaxRegime::Section202 => tr.t("payroll.employee.regime.s202"),
        TaxRegime::Regular => tr.t("payroll.employee.regime.regular"),
    }
}

/// The employee groups, Primary first, then by name.
fn group_lines(m: &PayrollMasters, tr: &Tr) -> Vec<(String, EmpValue)> {
    let mut groups: Vec<_> = m.groups.values().collect();
    groups.sort_by_key(|g| (g.name.to_lowercase(), g.id));
    let mut out = vec![(tr.t("payroll.masters.primary"), EmpValue::Group(None))];
    out.extend(
        groups
            .into_iter()
            .map(|g| (g.name.clone(), EmpValue::Group(Some(g.id)))),
    );
    out
}

/// The lines of the pick list of `field`: the label and the value of each.
pub(super) fn options(m: &PayrollMasters, field: EmpPick, tr: &Tr) -> Vec<(String, EmpValue)> {
    let yes_no = || {
        vec![
            (tr.t("payroll.employee.yes"), EmpValue::Flag(Some(true))),
            (tr.t("payroll.employee.no"), EmpValue::Flag(Some(false))),
        ]
    };
    match field {
        EmpPick::Under => group_lines(m, tr),
        EmpPick::Gender => [
            None,
            Some(Gender::Male),
            Some(Gender::Female),
            Some(Gender::Other),
        ]
        .into_iter()
        .map(|g| (gender_label(g, tr), EmpValue::Gender(g)))
        .collect(),
        EmpPick::Bank
        | EmpPick::EpsMember
        | EmpPick::OutsideEps
        | EmpPick::EsiDisabled
        | EmpPick::Resident
        | EmpPick::DefineSalary
        | EmpPick::FamilySenior(_)
        | EmpPick::ParentsSenior(_) => yes_no(),
        EmpPick::RentCity(_) => CITIES
            .into_iter()
            .map(|(c, key)| (tr.t(key), EmpValue::City(Some(c))))
            .collect(),
        EmpPick::PtState => {
            let mut out = vec![(tr.t("payroll.employee.not_recorded"), EmpValue::State(None))];
            out.extend(StateCode::all().map(|s| (s.name().to_owned(), EmpValue::State(Some(s)))));
            out
        }
        EmpPick::TaxRegime => [TaxRegime::Section202, TaxRegime::Regular]
            .into_iter()
            .map(|r| (regime_label(r, tr), EmpValue::Regime(Some(r))))
            .collect(),
    }
}

/// The value `field` holds in `d`.
pub(super) fn current(d: &EmployeeDraft, field: EmpPick) -> EmpValue {
    let s = &d.statutory;
    match field {
        EmpPick::Under => EmpValue::Group(d.group),
        EmpPick::Gender => EmpValue::Gender(d.general.gender),
        EmpPick::Bank => EmpValue::Flag(Some(d.bank.provide)),
        EmpPick::EpsMember => EmpValue::Flag(s.eps_member),
        EmpPick::OutsideEps => EmpValue::Flag(Some(s.outside_eps_confirmed)),
        EmpPick::EsiDisabled => EmpValue::Flag(s.esi_disabled),
        EmpPick::PtState => EmpValue::State(s.pt_state),
        EmpPick::TaxRegime => EmpValue::Regime(s.tax_regime),
        EmpPick::Resident => EmpValue::Flag(s.resident),
        EmpPick::DefineSalary => EmpValue::Flag(Some(d.define_salary)),
        EmpPick::FamilySenior(n) => {
            EmpValue::Flag(Some(d.claims.years.get(n).is_some_and(|y| y.family_senior)))
        }
        EmpPick::ParentsSenior(n) => EmpValue::Flag(Some(
            d.claims.years.get(n).is_some_and(|y| y.parents_senior),
        )),
        EmpPick::RentCity(n) => EmpValue::City(d.claims.rents.get(n).and_then(|r| r.city)),
    }
}

/// Puts `value` into `field` of `d`; a value of another field changes nothing.
pub(super) fn set(d: &mut EmployeeDraft, field: EmpPick, value: EmpValue) {
    let s = &mut d.statutory;
    match (field, value) {
        (EmpPick::Under, EmpValue::Group(g)) => d.group = g,
        (EmpPick::Gender, EmpValue::Gender(g)) => d.general.gender = g,
        (EmpPick::Bank, EmpValue::Flag(Some(b))) => d.bank.provide = b,
        (EmpPick::EpsMember, EmpValue::Flag(f)) => s.eps_member = f,
        (EmpPick::OutsideEps, EmpValue::Flag(Some(f))) => s.outside_eps_confirmed = f,
        (EmpPick::EsiDisabled, EmpValue::Flag(f)) => s.esi_disabled = f,
        (EmpPick::PtState, EmpValue::State(st)) => s.pt_state = st,
        (EmpPick::TaxRegime, EmpValue::Regime(r)) => s.tax_regime = r,
        (EmpPick::Resident, EmpValue::Flag(f)) => s.resident = f,
        (EmpPick::DefineSalary, EmpValue::Flag(Some(f))) => d.define_salary = f,
        (EmpPick::FamilySenior(n), EmpValue::Flag(Some(f))) => {
            if let Some(y) = d.claims.years.get_mut(n) {
                y.family_senior = f;
            }
        }
        (EmpPick::ParentsSenior(n), EmpValue::Flag(Some(f))) => {
            if let Some(y) = d.claims.years.get_mut(n) {
                y.parents_senior = f;
            }
        }
        (EmpPick::RentCity(n), EmpValue::City(c)) => {
            if let Some(r) = d.claims.rents.get_mut(n) {
                r.city = c;
            }
        }
        (_, _) => {}
    }
}

/// The label `field` shows for `d`: its value's line, empty while nothing is picked.
pub(super) fn shown(m: &PayrollMasters, d: &EmployeeDraft, field: EmpPick, tr: &Tr) -> String {
    let now = current(d, field);
    match (
        options(m, field, tr).into_iter().find(|(_, v)| *v == now),
        now,
    ) {
        (Some((label, _)), _) => label,
        // A group no longer recorded: its number.
        (None, EmpValue::Group(Some(g))) => g.0.to_string(),
        (None, _) => String::new(),
    }
}

impl EmployeeForm {
    /// The create form.
    #[must_use]
    pub fn new() -> Self {
        Self::editing(EmployeeDraft::blank())
    }

    /// The form of `draft`.
    #[must_use]
    pub fn editing(draft: EmployeeDraft) -> Self {
        Self {
            draft,
            focus_first: true,
            pick: None,
        }
    }

    /// The open pick list and its cursor line.
    #[must_use]
    pub fn pick(&self) -> Option<(EmpPick, usize)> {
        self.pick
    }

    /// Opens the pick list of `field` with its cursor on the field's value (the first line when
    /// it is on none), or closes it when it is open.
    pub fn open_pick(&mut self, m: &PayrollMasters, field: EmpPick, tr: &Tr) {
        if self.pick.map(|p| p.0) == Some(field) {
            self.pick = None;
            return;
        }
        let now = current(&self.draft, field);
        let at = options(m, field, tr)
            .iter()
            .position(|(_, v)| *v == now)
            .unwrap_or(0);
        self.pick = Some((field, at));
    }

    /// Moves the open list's cursor down (`down`) or up.
    pub(super) fn move_pick(&mut self, m: &PayrollMasters, down: bool, tr: &Tr) {
        let Some((field, at)) = self.pick else {
            return;
        };
        let len = options(m, field, tr).len();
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
        if let Some((_, value)) = options(m, field, tr).into_iter().nth(line.unwrap_or(at)) {
            set(&mut self.draft, field, value);
        }
        self.pick = None;
    }
}

impl Default for EmployeeForm {
    fn default() -> Self {
        Self::new()
    }
}

/// One employee as the list shows it: its id, its name and the cells (name, under, number,
/// designation, date of joining), by name.
pub(super) fn rows(m: &PayrollMasters, tr: &Tr) -> Vec<(EmployeeId, String, Vec<String>)> {
    let mut list: Vec<&Employee> = m.employees.values().collect();
    list.sort_by_key(|e| (e.name.to_lowercase(), e.id));
    list.into_iter()
        .map(|e| {
            let under = e.group.map_or_else(
                || tr.t("payroll.masters.primary"),
                |g| {
                    m.groups
                        .get(&g)
                        .map_or_else(|| g.0.to_string(), |eg| eg.name.clone())
                },
            );
            let cells = vec![
                e.name.clone(),
                under,
                e.number.clone(),
                e.designation.clone(),
                date_text(e.joined),
            ];
            (e.id, e.name.clone(), cells)
        })
        .collect()
}

/// What a write on the worker gives: its value, or the API's refusal as `(what, reason)`; an
/// error of the store is the outer `Err`.
pub(super) type Written<T> = Result<Result<T, (String, String)>, String>;

/// Saves `e` on the worker: a new employee first takes the API's next id. Returns the name and
/// id saved, or the API's refusal as `(what, reason)`; an error of the store is the second
/// `Err`.
pub(super) fn save(api: &mut Api, mut e: Employee, create: bool) -> Written<(String, EmployeeId)> {
    if create {
        e.id = match api.next_employee_id().map_err(|err| err.to_string())? {
            Outcome::Value(id) => id,
            Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
        };
    }
    match api.put_employee(&e).map_err(|err| err.to_string())? {
        Outcome::Value(()) => Ok(Ok((e.name, e.id))),
        Outcome::Unsupported(u) => Ok(Err((u.what, u.reason))),
    }
}
