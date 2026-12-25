//! A pay head as the Masters tab lists, creates and alters it (mock `payroll.pay-head-list`,
//! `payroll.pay-head-attendance`, `payroll.pay-head-computed`, `payroll.pay-head-pt` and
//! `payroll.pay-head-refused`).
//!
//! The fields follow the help pages, read 2026-11-30, in their order: Name, Pay head type,
//! Statutory pay type, Registration Number (professional tax), Income type, Under, Affect net
//! salary, Name to be displayed in payslip, Use for calculation of gratuity, the income tax
//! details, Calculation type and the fields of the calculation type
//! (<https://help.tallysolutions.com/earnings-pay-head-with-calculation-type-as-attendance-payroll/>,
//! <https://help.tallysolutions.com/professional-tax-deduction-pay-head-tally/>,
//! <https://help.tallysolutions.com/payroll-create-loans-and-advances-pay-head-tally/>,
//! <https://help.tallysolutions.com/payroll-employers-eps-contribution-pay-head/>,
//! <https://help.tallysolutions.com/payroll-create-gratuity-pay-head-tally/>). A statutory pay
//! type whose rates the law fixes shows the rule pack's statement in place of the slabs.
//!
//! The ledger is the pay head's: Name and Under are the ledger's, saved with the pay head in one
//! commit (`Api::create_pay_head`, `Api::alter_pay_head`). Every rule is the API's; the form only
//! reads typed dates and amounts and asks for the choices that change a figure.

use std::collections::BTreeMap;
use std::str::FromStr;

use ledgerly_api::Api;
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::pay_heads::PayHeadLedger;
use ledgerly_api::payroll::rules::masters::{
    AttendanceKind, AttendanceTypeId, CalcPeriod, Calculation, ComputeOn, IncomeType, PayHead,
    PayHeadType, PerDayBasis, Rounding, RoundingMethod, Slab, SlabRevision, SlabValue,
    StatutoryType, TaxBasis, TaxComponent,
};
use ledgerly_core::{
    Decimal, GroupId, LedgerId, Outcome, Paise, Rate, RoundingRule, round_rupees_to_paise,
};

use super::employee_form::{date_text, parse_date};
use crate::i18n::Tr;
use crate::ui::format::amount;

/// The ledgers and account groups the pay head form names and picks from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PayHeadBooks {
    /// Ledger names, by id.
    pub names: BTreeMap<LedgerId, String>,
    /// The group each ledger is under.
    pub ledger_groups: BTreeMap<LedgerId, GroupId>,
    /// The account groups, by name.
    pub groups: Vec<(GroupId, String)>,
    /// Payroll statutory is off (F11): no statutory pay type is offered, and the payroll
    /// settings are not.
    pub statutory_off: bool,
}

/// "Calculation type".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcKind {
    /// As Computed Value.
    Computed,
    /// As Per Income Tax Slab.
    IncomeTaxSlab,
    /// As User Defined Value.
    UserDefined,
    /// Flat Rate.
    FlatRate,
    /// On Attendance.
    OnAttendance,
    /// On Production.
    OnProduction,
}

/// "Compute": what a computed pay head is worked on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputeKind {
    /// On Current Earnings Total.
    CurrentEarnings,
    /// On PF Gross.
    PfGross,
    /// On Specified Formula.
    Formula,
}

/// "Per Day Calculation Basis".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerDayKind {
    /// As per Calendar Period.
    CalendarPeriod,
    /// User Defined: a number of days.
    UserDefined,
    /// User Defined Calendar Type.
    UserDefinedCalendar,
}

/// "Slab Type".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlabKind {
    /// Percentage.
    Percentage,
    /// Value.
    Value,
}

/// One slab line, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SlabDraft {
    /// "Amount Greater Than".
    pub greater_than: String,
    /// "Amount Up To"; empty is no upper limit.
    pub up_to: String,
    /// "Slab Type"; `None` until picked.
    pub kind: Option<SlabKind>,
    /// "Value Basis": the percentage or the amount.
    pub value: String,
}

/// The slabs from an "Effective From" date, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RevisionDraft {
    /// "Effective From", DD-MM-YYYY.
    pub from: String,
    /// The slab lines.
    pub slabs: Vec<SlabDraft>,
}

/// A field of the pay head form whose value is picked from a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadPick {
    /// Pay head type.
    Kind,
    /// Statutory pay type.
    Statutory,
    /// Income type.
    Income,
    /// Under: the account group.
    Under,
    /// Affect net salary.
    AffectsNet,
    /// Use for calculation of gratuity.
    Gratuity,
    /// Whether the earning is taxable salary.
    Taxable,
    /// Whether the earning is basic pay or dearness allowance, for the employer's NPS limit.
    NpsSalary,
    /// Income tax component of an earning.
    TaxComponent,
    /// Tax calculation basis of an earning.
    TaxBasis,
    /// Calculation type.
    Calculation,
    /// The attendance type an attendance head is worked on.
    Attendance,
    /// Calculation period.
    Period,
    /// Per day calculation basis.
    PerDay,
    /// The user-defined calendar type of the per day basis.
    Calendar,
    /// The production type.
    Production,
    /// Compute.
    Compute,
    /// Line `n` of the formula's added pay heads (`n` = their count is the new line).
    Add(usize),
    /// Line `n` of the formula's subtracted pay heads.
    Subtract(usize),
    /// The slab type of slab `.1` of revision `.0`.
    SlabType(usize, usize),
    /// Rounding method.
    Rounding,
}

/// A pay head as the form edits it: every field of [`PayHead`] and its ledger's name and Under.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PayHeadDraft {
    /// The pay head (its ledger) altered; `None` for a new one.
    pub id: Option<LedgerId>,
    /// Name: the ledger's.
    pub name: String,
    /// Pay head type; `None` until picked.
    pub kind: Option<PayHeadType>,
    /// Statutory pay type; `None` is Not Applicable.
    pub statutory: Option<StatutoryType>,
    /// Registration Number (professional tax).
    pub registration: String,
    /// Income type; `None` until picked.
    pub income: Option<IncomeType>,
    /// Under: the ledger's account group; `None` until picked.
    pub under: Option<GroupId>,
    /// Affect net salary; `None` until picked.
    pub affects_net: Option<bool>,
    /// Name to be displayed in payslip.
    pub payslip_name: String,
    /// Use for calculation of gratuity.
    pub gratuity: bool,
    /// Taxable salary for income tax; `None` until picked (asked for an earning).
    pub taxable: Option<bool>,
    /// Basic pay or dearness allowance, which the employer's NPS deduction is limited by.
    pub nps_salary: bool,
    /// Income tax component of an earning.
    pub tax_component: TaxComponent,
    /// Tax calculation basis, with whether the tax is deducted across periods.
    pub tax_basis: TaxBasis,
    /// Calculation type; `None` until picked.
    pub calculation: Option<CalcKind>,
    /// On Attendance: the attendance type.
    pub attendance: Option<AttendanceTypeId>,
    /// On Attendance: the calculation period.
    pub period: Option<CalcPeriod>,
    /// On Attendance: the per day calculation basis.
    pub per_day: Option<PerDayKind>,
    /// On Attendance, User Defined basis: the days, as typed.
    pub per_day_days: String,
    /// On Attendance, User Defined Calendar Type basis: the calendar type.
    pub calendar: Option<AttendanceTypeId>,
    /// On Production: the production type.
    pub production: Option<AttendanceTypeId>,
    /// As Computed Value: what it is worked on.
    pub compute: Option<ComputeKind>,
    /// On Specified Formula: the pay heads added.
    pub add: Vec<LedgerId>,
    /// On Specified Formula: the pay heads subtracted.
    pub subtract: Vec<LedgerId>,
    /// As Computed Value: the slabs by Effective From date.
    pub revisions: Vec<RevisionDraft>,
    /// Rounding method; `None` until picked.
    pub rounding: Option<RoundingMethod>,
    /// Rounding limit in rupees, as typed.
    pub rounding_limit: String,
}

/// The open pay head form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayHeadForm {
    /// What is being edited.
    pub draft: PayHeadDraft,
    /// The first field takes the keyboard on the next frame.
    pub(super) focus_first: bool,
    /// The open pick list and the line under its cursor.
    pub(super) pick: Option<(HeadPick, usize)>,
}

/// A value a line of a pay head pick list stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeadValue {
    Kind(Option<PayHeadType>),
    Statutory(Option<StatutoryType>),
    Income(Option<IncomeType>),
    Group(Option<GroupId>),
    Flag(Option<bool>),
    Calc(Option<CalcKind>),
    Type(Option<AttendanceTypeId>),
    Period(Option<CalcPeriod>),
    PerDay(Option<PerDayKind>),
    Compute(Option<ComputeKind>),
    Head(Option<LedgerId>),
    Slab(Option<SlabKind>),
    Rounding(Option<RoundingMethod>),
    TaxComponent(TaxComponent),
    TaxBasis(TaxBasis),
}

/// The pay head types, in the help's order.
const KINDS: [PayHeadType; 9] = [
    PayHeadType::Earnings,
    PayHeadType::Reimbursements,
    PayHeadType::Deductions,
    PayHeadType::LoansAndAdvances,
    PayHeadType::EmployeeStatutoryDeductions,
    PayHeadType::EmployerStatutoryContributions,
    PayHeadType::EmployerOtherCharges,
    PayHeadType::Gratuity,
    PayHeadType::NotApplicable,
];

/// The statutory pay types, in the engine's order.
const STATUTORY: [StatutoryType; 9] = [
    StatutoryType::PfAccount,
    StatutoryType::EpsAccount,
    StatutoryType::EdliContribution,
    StatutoryType::AdminCharges,
    StatutoryType::EmployeeStateInsurance,
    StatutoryType::ProfessionalTax,
    StatutoryType::NpsTier1,
    StatutoryType::NpsTier2,
    StatutoryType::IncomeTax,
];

/// The calculation types, in the help's (alphabetical) order.
const CALCS: [CalcKind; 6] = [
    CalcKind::Computed,
    CalcKind::IncomeTaxSlab,
    CalcKind::UserDefined,
    CalcKind::FlatRate,
    CalcKind::OnAttendance,
    CalcKind::OnProduction,
];

/// A pay head type's label.
pub(super) fn kind_label(kind: PayHeadType, tr: &Tr) -> String {
    tr.t(match kind {
        PayHeadType::Earnings => "payroll.head.type.earnings",
        PayHeadType::Reimbursements => "payroll.head.type.reimbursements",
        PayHeadType::Deductions => "payroll.head.type.deductions",
        PayHeadType::LoansAndAdvances => "payroll.head.type.loans",
        PayHeadType::EmployeeStatutoryDeductions => "payroll.head.type.employee_statutory",
        PayHeadType::EmployerStatutoryContributions => "payroll.head.type.employer_statutory",
        PayHeadType::EmployerOtherCharges => "payroll.head.type.employer_other",
        PayHeadType::Gratuity => "payroll.head.type.gratuity",
        PayHeadType::NotApplicable => "payroll.head.not_applicable",
    })
}

fn statutory_label(ty: Option<StatutoryType>, tr: &Tr) -> String {
    tr.t(match ty {
        None => "payroll.head.not_applicable",
        Some(StatutoryType::PfAccount) => "payroll.head.stat.pf",
        Some(StatutoryType::EpsAccount) => "payroll.head.stat.eps",
        Some(StatutoryType::EdliContribution) => "payroll.head.stat.edli",
        Some(StatutoryType::AdminCharges) => "payroll.head.stat.admin",
        Some(StatutoryType::EmployeeStateInsurance) => "payroll.head.stat.esi",
        Some(StatutoryType::ProfessionalTax) => "payroll.head.stat.pt",
        Some(StatutoryType::NpsTier1) => "payroll.head.stat.nps1",
        Some(StatutoryType::NpsTier2) => "payroll.head.stat.nps2",
        Some(StatutoryType::IncomeTax) => "payroll.head.stat.income_tax",
    })
}

pub(super) fn calc_label(calc: CalcKind, tr: &Tr) -> String {
    tr.t(match calc {
        CalcKind::Computed => "payroll.head.calc.computed",
        CalcKind::IncomeTaxSlab => "payroll.head.calc.income_tax_slab",
        CalcKind::UserDefined => "payroll.head.calc.user_defined",
        CalcKind::FlatRate => "payroll.head.calc.flat_rate",
        CalcKind::OnAttendance => "payroll.head.calc.attendance",
        CalcKind::OnProduction => "payroll.head.calc.production",
    })
}

/// The form's calculation type of a stored calculation.
pub(super) fn calc_kind(calculation: &Calculation) -> CalcKind {
    match calculation {
        Calculation::FlatRate => CalcKind::FlatRate,
        Calculation::UserDefined => CalcKind::UserDefined,
        Calculation::OnAttendance { .. } => CalcKind::OnAttendance,
        Calculation::OnProduction { .. } => CalcKind::OnProduction,
        Calculation::Computed { .. } | Calculation::Statutory { .. } => CalcKind::Computed,
        Calculation::IncomeTaxSlab => CalcKind::IncomeTaxSlab,
    }
}

fn compute_label(compute: ComputeKind, tr: &Tr) -> String {
    tr.t(match compute {
        ComputeKind::CurrentEarnings => "payroll.head.compute.earnings",
        ComputeKind::PfGross => "payroll.head.compute.pf_gross",
        ComputeKind::Formula => "payroll.head.compute.formula",
    })
}

fn rounding_label(method: RoundingMethod, tr: &Tr) -> String {
    tr.t(match method {
        RoundingMethod::NotApplicable => "payroll.head.not_applicable",
        RoundingMethod::Normal => "payroll.head.round.normal",
        RoundingMethod::Upward => "payroll.head.round.upward",
        RoundingMethod::Downward => "payroll.head.round.downward",
    })
}

/// A ledger's name; its number when it has none.
pub(super) fn ledger_name(books: &PayHeadBooks, id: LedgerId) -> String {
    books
        .names
        .get(&id)
        .cloned()
        .unwrap_or_else(|| id.0.to_string())
}

/// A typed amount in rupees; the reason, naming the field, when it is not one.
pub(super) fn parse_amount(text: &str, key: &str, tr: &Tr) -> Result<Paise, String> {
    let bad = || {
        tr.tf(
            "payroll.head.bad_amount",
            &[("field", &tr.t(key)), ("text", text.trim())],
        )
    };
    let value = Decimal::from_str(text.trim().replace(',', "").as_str()).map_err(|_| bad())?;
    if value.is_sign_negative() || value.round_dp(2) != value {
        return Err(bad());
    }
    round_rupees_to_paise(value, RoundingRule::Truncate).map_err(|_| bad())
}

/// A picked value the save needs; the reason, naming the field, when none is picked.
fn chosen<T: Copy>(value: Option<T>, key: &str, tr: &Tr) -> Result<T, String> {
    value.ok_or_else(|| tr.tf("payroll.employee.choose", &[("field", &tr.t(key))]))
}

impl SlabDraft {
    /// Whether nothing is typed or picked on the line.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.greater_than.trim().is_empty()
            && self.up_to.trim().is_empty()
            && self.kind.is_none()
            && self.value.trim().is_empty()
    }

    fn of(slab: &Slab) -> Self {
        let (kind, value) = match slab.value {
            SlabValue::Percent(rate) => (SlabKind::Percentage, rate.0.to_string()),
            SlabValue::Amount(p) => (SlabKind::Value, amount(p)),
        };
        Self {
            greater_than: amount(slab.greater_than),
            up_to: slab.up_to.map_or_else(String::new, amount),
            kind: Some(kind),
            value,
        }
    }

    fn build(&self, tr: &Tr) -> Result<Slab, String> {
        let up_to = if self.up_to.trim().is_empty() {
            None
        } else {
            Some(parse_amount(&self.up_to, "payroll.head.field.up_to", tr)?)
        };
        let value = match chosen(self.kind, "payroll.head.field.slab_type", tr)? {
            SlabKind::Percentage => {
                let rate = Decimal::from_str(self.value.trim()).map_err(|_| {
                    tr.tf(
                        "payroll.head.bad_rate",
                        &[
                            ("field", &tr.t("payroll.head.field.value")),
                            ("text", self.value.trim()),
                        ],
                    )
                })?;
                SlabValue::Percent(Rate(rate))
            }
            SlabKind::Value => {
                SlabValue::Amount(parse_amount(&self.value, "payroll.head.field.value", tr)?)
            }
        };
        Ok(Slab {
            greater_than: parse_amount(&self.greater_than, "payroll.head.field.greater_than", tr)?,
            up_to,
            value,
        })
    }
}

impl RevisionDraft {
    /// Whether nothing is typed or picked in the revision.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.from.trim().is_empty() && self.slabs.iter().all(SlabDraft::is_blank)
    }
}

impl PayHeadDraft {
    /// The empty create form: no rounding (Not Applicable, with a limit of one rupee should a
    /// method be picked), no gratuity, and every choice that changes a figure still to make.
    #[must_use]
    pub fn blank() -> Self {
        Self {
            rounding: Some(RoundingMethod::NotApplicable),
            rounding_limit: amount(Paise::new(100)),
            ..Self::default()
        }
    }

    /// The alter form of `head`, with its ledger's name and group from `books`, holding every
    /// field.
    #[must_use]
    pub fn of(head: &PayHead, books: &PayHeadBooks) -> Self {
        let mut d = Self {
            id: Some(head.ledger),
            name: ledger_name(books, head.ledger),
            kind: Some(head.kind),
            statutory: head.statutory,
            registration: head.registration.clone(),
            income: Some(head.income),
            under: books.ledger_groups.get(&head.ledger).copied(),
            affects_net: Some(head.affects_net),
            payslip_name: head.payslip_name.clone(),
            gratuity: head.gratuity,
            taxable: Some(head.taxable),
            nps_salary: head.nps_salary,
            tax_component: head.tax_component,
            tax_basis: head.tax_basis,
            calculation: Some(calc_kind(&head.calculation)),
            rounding: Some(head.rounding.method),
            rounding_limit: amount(head.rounding.limit),
            ..Self::default()
        };
        d.take_calculation(&head.calculation);
        d
    }

    /// Puts the fields of `calculation` into the draft.
    fn take_calculation(&mut self, calculation: &Calculation) {
        match calculation {
            Calculation::FlatRate | Calculation::UserDefined | Calculation::IncomeTaxSlab => {}
            Calculation::OnAttendance {
                attendance,
                period,
                per_day,
            } => {
                self.attendance = Some(*attendance);
                self.period = Some(*period);
                match per_day {
                    PerDayBasis::CalendarPeriod => self.per_day = Some(PerDayKind::CalendarPeriod),
                    PerDayBasis::UserDefined { days } => {
                        self.per_day = Some(PerDayKind::UserDefined);
                        self.per_day_days = days.to_string();
                    }
                    PerDayBasis::UserDefinedCalendar { calendar } => {
                        self.per_day = Some(PerDayKind::UserDefinedCalendar);
                        self.calendar = Some(*calendar);
                    }
                }
            }
            Calculation::OnProduction { production } => self.production = Some(*production),
            Calculation::Computed { compute, revisions } => {
                self.take_compute(compute);
                self.revisions = revisions
                    .iter()
                    .map(|r| RevisionDraft {
                        from: date_text(r.from),
                        slabs: r.slabs.iter().map(SlabDraft::of).collect(),
                    })
                    .collect();
            }
            Calculation::Statutory { compute } => self.take_compute(compute),
        }
    }

    fn take_compute(&mut self, compute: &ComputeOn) {
        self.compute = Some(match compute {
            ComputeOn::Formula { add, subtract } => {
                self.add.clone_from(add);
                self.subtract.clone_from(subtract);
                ComputeKind::Formula
            }
            ComputeOn::CurrentEarningsTotal => ComputeKind::CurrentEarnings,
            ComputeOn::PfGross => ComputeKind::PfGross,
        });
    }

    /// Whether the statutory pay type's rates come from the rule pack, so the head has no slabs.
    #[must_use]
    pub fn from_rule_pack(&self) -> bool {
        self.statutory.is_some_and(StatutoryType::from_rule_pack)
    }

    /// The ledger and the pay head the form gives (ledger id 0 for a new one, which the API
    /// gives its id). Only a typed date or amount that cannot be read, or a choice not made, is
    /// refused here.
    pub(super) fn build(&self, tr: &Tr) -> Result<(PayHeadLedger, PayHead), String> {
        let kind = chosen(self.kind, "payroll.head.field.type", tr)?;
        let taxable = match self.taxable {
            Some(t) => t,
            // Only an earning asks for it; any other pay head is not salary.
            None if kind.is_earning() => {
                return Err(tr.tf(
                    "payroll.employee.choose",
                    &[("field", &tr.t("payroll.head.field.taxable"))],
                ));
            }
            None => false,
        };
        let ledger = PayHeadLedger {
            name: self.name.clone(),
            under: chosen(self.under, "payroll.head.field.under", tr)?,
        };
        let head = PayHead {
            ledger: self.id.unwrap_or(LedgerId(0)),
            kind,
            income: chosen(self.income, "payroll.head.field.income", tr)?,
            affects_net: chosen(self.affects_net, "payroll.head.field.affects_net", tr)?,
            gratuity: self.gratuity,
            statutory: self.statutory,
            calculation: self.calculation_built(tr)?,
            rounding: Rounding {
                method: chosen(self.rounding, "payroll.head.field.rounding", tr)?,
                limit: parse_amount(&self.rounding_limit, "payroll.head.field.limit", tr)?,
            },
            taxable,
            nps_salary: self.nps_salary && kind.is_earning(),
            tax_component: match (kind, self.tax_component) {
                (PayHeadType::Earnings, c) => c,
                (PayHeadType::Reimbursements, TaxComponent::OnDuty) => TaxComponent::OnDuty,
                (_, _) => TaxComponent::FullyTaxable,
            },
            tax_basis: if kind.is_earning() {
                self.tax_basis
            } else {
                TaxBasis::ByIncomeType
            },
            payslip_name: self.payslip_name.clone(),
            registration: self.registration.clone(),
        };
        Ok((ledger, head))
    }

    fn calculation_built(&self, tr: &Tr) -> Result<Calculation, String> {
        Ok(
            match chosen(self.calculation, "payroll.head.field.calculation", tr)? {
                CalcKind::FlatRate => Calculation::FlatRate,
                CalcKind::UserDefined => Calculation::UserDefined,
                CalcKind::IncomeTaxSlab => Calculation::IncomeTaxSlab,
                CalcKind::OnAttendance => {
                    let period = chosen(self.period, "payroll.head.field.period", tr)?;
                    Calculation::OnAttendance {
                        attendance: chosen(self.attendance, "payroll.head.field.attendance", tr)?,
                        period,
                        per_day: self.per_day_built(period, tr)?,
                    }
                }
                CalcKind::OnProduction => Calculation::OnProduction {
                    production: chosen(self.production, "payroll.head.field.production", tr)?,
                },
                CalcKind::Computed => {
                    let compute = self.compute_built(tr)?;
                    if self.from_rule_pack() {
                        Calculation::Statutory { compute }
                    } else {
                        Calculation::Computed {
                            compute,
                            revisions: self.revisions_built(tr)?,
                        }
                    }
                }
            },
        )
    }

    fn per_day_built(&self, period: CalcPeriod, tr: &Tr) -> Result<PerDayBasis, String> {
        Ok(match self.per_day {
            Some(PerDayKind::CalendarPeriod) => PerDayBasis::CalendarPeriod,
            Some(PerDayKind::UserDefined) => {
                let days = self.per_day_days.trim().parse::<u8>().map_err(|_| {
                    tr.tf(
                        "payroll.head.bad_days",
                        &[
                            ("field", &tr.t("payroll.head.field.days")),
                            ("text", self.per_day_days.trim()),
                        ],
                    )
                })?;
                PerDayBasis::UserDefined { days }
            }
            Some(PerDayKind::UserDefinedCalendar) => PerDayBasis::UserDefinedCalendar {
                calendar: chosen(self.calendar, "payroll.head.field.calendar", tr)?,
            },
            // A rate stated per day is not divided (the engine reads the basis for a month's
            // rate alone), and the help asks for the basis only then.
            None if period == CalcPeriod::Days => PerDayBasis::CalendarPeriod,
            None => {
                return Err(tr.tf(
                    "payroll.employee.choose",
                    &[("field", &tr.t("payroll.head.field.per_day"))],
                ));
            }
        })
    }

    fn compute_built(&self, tr: &Tr) -> Result<ComputeOn, String> {
        Ok(
            match chosen(self.compute, "payroll.head.field.compute", tr)? {
                ComputeKind::CurrentEarnings => ComputeOn::CurrentEarningsTotal,
                ComputeKind::PfGross => ComputeOn::PfGross,
                ComputeKind::Formula => ComputeOn::Formula {
                    add: self.add.clone(),
                    subtract: self.subtract.clone(),
                },
            },
        )
    }

    /// The typed slab revisions; a revision or slab line with nothing typed is no revision or
    /// slab.
    fn revisions_built(&self, tr: &Tr) -> Result<Vec<SlabRevision>, String> {
        self.revisions
            .iter()
            .filter(|r| !r.is_blank())
            .map(|r| {
                Ok(SlabRevision {
                    from: parse_date(&r.from, &tr.t("payroll.head.field.from"), tr)?,
                    slabs: r
                        .slabs
                        .iter()
                        .filter(|s| !s.is_blank())
                        .map(|s| s.build(tr))
                        .collect::<Result<_, _>>()?,
                })
            })
            .collect()
    }

    /// Keeps one blank revision after the last, and one blank slab line after the last of each
    /// revision, for the next to be typed.
    pub(super) fn keep_blank_lines(&mut self) {
        if self.revisions.last().is_none_or(|r| !r.is_blank()) {
            self.revisions.push(RevisionDraft::default());
        }
        for r in &mut self.revisions {
            if r.slabs.last().is_none_or(|s| !s.is_blank()) {
                r.slabs.push(SlabDraft::default());
            }
        }
    }
}

/// The attendance/production types of `kinds`, by name.
fn type_lines(m: &PayrollMasters, kinds: &[AttendanceKind]) -> Vec<(String, HeadValue)> {
    let mut types: Vec<_> = m
        .attendance_types
        .values()
        .filter(|t| kinds.contains(&t.kind))
        .collect();
    types.sort_by_key(|t| (t.name.to_lowercase(), t.id));
    types
        .into_iter()
        .map(|t| (t.name.clone(), HeadValue::Type(Some(t.id))))
        .collect()
}

/// The pay heads other than the one edited, by name, then End of List when `line` is a line
/// already there (choosing it takes the line away).
fn head_lines(
    m: &PayrollMasters,
    books: &PayHeadBooks,
    d: &PayHeadDraft,
    line: usize,
    of: &[LedgerId],
    tr: &Tr,
) -> Vec<(String, HeadValue)> {
    let mut heads: Vec<(String, LedgerId)> = m
        .pay_heads
        .keys()
        .filter(|id| Some(**id) != d.id)
        .map(|id| (ledger_name(books, *id), *id))
        .collect();
    heads.sort_by_key(|(name, id)| (name.to_lowercase(), *id));
    let mut out: Vec<(String, HeadValue)> = heads
        .into_iter()
        .map(|(name, id)| (name, HeadValue::Head(Some(id))))
        .collect();
    if line < of.len() {
        out.push((tr.t("payroll.head.end_of_list"), HeadValue::Head(None)));
    }
    out
}

/// The lines of the pick list of `field`: the label and the value of each.
pub(super) fn options(
    m: &PayrollMasters,
    books: &PayHeadBooks,
    d: &PayHeadDraft,
    field: HeadPick,
    tr: &Tr,
) -> Vec<(String, HeadValue)> {
    let yes_no = || {
        vec![
            (tr.t("payroll.employee.yes"), HeadValue::Flag(Some(true))),
            (tr.t("payroll.employee.no"), HeadValue::Flag(Some(false))),
        ]
    };
    match field {
        HeadPick::Kind => KINDS
            .into_iter()
            .map(|k| (kind_label(k, tr), HeadValue::Kind(Some(k))))
            .collect(),
        HeadPick::Statutory => std::iter::once(None)
            .chain(
                STATUTORY
                    .into_iter()
                    .filter(|_| !books.statutory_off)
                    .map(Some),
            )
            .map(|s| (statutory_label(s, tr), HeadValue::Statutory(s)))
            .collect(),
        HeadPick::Income => income_options(tr),
        HeadPick::Under => books
            .groups
            .iter()
            .map(|(id, name)| (name.clone(), HeadValue::Group(Some(*id))))
            .collect(),
        HeadPick::AffectsNet | HeadPick::Gratuity | HeadPick::Taxable | HeadPick::NpsSalary => {
            yes_no()
        }
        HeadPick::TaxComponent => [
            (TaxComponent::FullyTaxable, "payroll.head.component.taxable"),
            (TaxComponent::HouseRent, "payroll.head.component.house_rent"),
            (TaxComponent::OnDuty, "payroll.head.component.on_duty"),
        ]
        .into_iter()
        .filter(|(c, _)| {
            *c != TaxComponent::HouseRent || d.kind != Some(PayHeadType::Reimbursements)
        })
        .map(|(c, key)| (tr.t(key), HeadValue::TaxComponent(c)))
        .collect(),
        HeadPick::TaxBasis => tax_basis_options(tr),
        HeadPick::Calculation => CALCS
            .into_iter()
            .map(|c| (calc_label(c, tr), HeadValue::Calc(Some(c))))
            .collect(),
        HeadPick::Attendance => type_lines(
            m,
            &[
                AttendanceKind::AttendanceWithPay,
                AttendanceKind::LeaveWithoutPay,
            ],
        ),
        HeadPick::Calendar => type_lines(m, &[AttendanceKind::UserDefinedCalendar]),
        HeadPick::Production => type_lines(m, &[AttendanceKind::Production]),
        HeadPick::Period => period_options(tr),
        HeadPick::PerDay => per_day_options(tr),
        HeadPick::Compute => compute_options(tr),
        HeadPick::Add(i) => head_lines(m, books, d, i, &d.add, tr),
        HeadPick::Subtract(i) => head_lines(m, books, d, i, &d.subtract, tr),
        HeadPick::SlabType(..) => slab_options(tr),
        HeadPick::Rounding => rounding_options(tr),
    }
}

/// The lines of the "Income Type" pick list.
fn income_options(tr: &Tr) -> Vec<(String, HeadValue)> {
    vec![
        (
            tr.t("payroll.head.income.fixed"),
            HeadValue::Income(Some(IncomeType::Fixed)),
        ),
        (
            tr.t("payroll.head.income.variable"),
            HeadValue::Income(Some(IncomeType::Variable)),
        ),
    ]
}

/// The lines of the "Tax calculation basis" pick list.
fn tax_basis_options(tr: &Tr) -> Vec<(String, HeadValue)> {
    [
        (TaxBasis::ByIncomeType, "payroll.head.tax_basis.by_income"),
        (TaxBasis::Projected, "payroll.head.tax_basis.projected"),
        (TaxBasis::ActualInMonth, "payroll.head.tax_basis.in_month"),
        (
            TaxBasis::ActualAcrossPeriods,
            "payroll.head.tax_basis.across",
        ),
    ]
    .into_iter()
    .map(|(b, key)| (tr.t(key), HeadValue::TaxBasis(b)))
    .collect()
}

/// The lines of the "Calculation Period" pick list.
fn period_options(tr: &Tr) -> Vec<(String, HeadValue)> {
    vec![
        (
            tr.t("payroll.head.period.months"),
            HeadValue::Period(Some(CalcPeriod::Months)),
        ),
        (
            tr.t("payroll.head.period.days"),
            HeadValue::Period(Some(CalcPeriod::Days)),
        ),
    ]
}

/// The lines of the "Per Day Calculation Basis" pick list.
fn per_day_options(tr: &Tr) -> Vec<(String, HeadValue)> {
    [
        (PerDayKind::CalendarPeriod, "payroll.head.per_day.calendar"),
        (PerDayKind::UserDefined, "payroll.head.per_day.user"),
        (
            PerDayKind::UserDefinedCalendar,
            "payroll.head.per_day.user_calendar",
        ),
    ]
    .into_iter()
    .map(|(k, key)| (tr.t(key), HeadValue::PerDay(Some(k))))
    .collect()
}

/// The lines of the "Compute" pick list.
fn compute_options(tr: &Tr) -> Vec<(String, HeadValue)> {
    [
        ComputeKind::CurrentEarnings,
        ComputeKind::PfGross,
        ComputeKind::Formula,
    ]
    .into_iter()
    .map(|c| (compute_label(c, tr), HeadValue::Compute(Some(c))))
    .collect()
}

/// The lines of the "Slab Type" pick list.
fn slab_options(tr: &Tr) -> Vec<(String, HeadValue)> {
    vec![
        (
            tr.t("payroll.head.slab.percentage"),
            HeadValue::Slab(Some(SlabKind::Percentage)),
        ),
        (
            tr.t("payroll.head.slab.value"),
            HeadValue::Slab(Some(SlabKind::Value)),
        ),
    ]
}

/// The lines of the "Rounding Method" pick list.
fn rounding_options(tr: &Tr) -> Vec<(String, HeadValue)> {
    [
        RoundingMethod::NotApplicable,
        RoundingMethod::Normal,
        RoundingMethod::Upward,
        RoundingMethod::Downward,
    ]
    .into_iter()
    .map(|r| (rounding_label(r, tr), HeadValue::Rounding(Some(r))))
    .collect()
}

/// The slab line `(r, j)` of `d`.
fn slab(d: &PayHeadDraft, r: usize, j: usize) -> Option<&SlabDraft> {
    d.revisions.get(r).and_then(|rev| rev.slabs.get(j))
}

/// The value `field` holds in `d`.
pub(super) fn current(d: &PayHeadDraft, field: HeadPick) -> HeadValue {
    match field {
        HeadPick::Kind => HeadValue::Kind(d.kind),
        HeadPick::Statutory => HeadValue::Statutory(d.statutory),
        HeadPick::Income => HeadValue::Income(d.income),
        HeadPick::Under => HeadValue::Group(d.under),
        HeadPick::AffectsNet => HeadValue::Flag(d.affects_net),
        HeadPick::Gratuity => HeadValue::Flag(Some(d.gratuity)),
        HeadPick::Taxable => HeadValue::Flag(d.taxable),
        HeadPick::NpsSalary => HeadValue::Flag(Some(d.nps_salary)),
        HeadPick::TaxComponent => HeadValue::TaxComponent(d.tax_component),
        HeadPick::TaxBasis => HeadValue::TaxBasis(d.tax_basis),
        HeadPick::Calculation => HeadValue::Calc(d.calculation),
        HeadPick::Attendance => HeadValue::Type(d.attendance),
        HeadPick::Calendar => HeadValue::Type(d.calendar),
        HeadPick::Production => HeadValue::Type(d.production),
        HeadPick::Period => HeadValue::Period(d.period),
        HeadPick::PerDay => HeadValue::PerDay(d.per_day),
        HeadPick::Compute => HeadValue::Compute(d.compute),
        HeadPick::Add(i) => HeadValue::Head(d.add.get(i).copied()),
        HeadPick::Subtract(i) => HeadValue::Head(d.subtract.get(i).copied()),
        HeadPick::SlabType(r, j) => HeadValue::Slab(slab(d, r, j).and_then(|s| s.kind)),
        HeadPick::Rounding => HeadValue::Rounding(d.rounding),
    }
}

/// Line `i` of a formula's list set to `head`: replaced, added after the last, or (End of List)
/// taken away.
fn set_line(lines: &mut Vec<LedgerId>, i: usize, head: Option<LedgerId>) {
    match (head, lines.get_mut(i)) {
        (Some(h), Some(line)) => *line = h,
        (Some(h), None) => lines.push(h),
        (None, Some(_)) => {
            lines.remove(i);
        }
        (None, None) => {}
    }
}

/// Puts `value` into `field` of `d`; a value of another field changes nothing.
fn set(d: &mut PayHeadDraft, field: HeadPick, value: HeadValue) {
    match (field, value) {
        (HeadPick::Kind, HeadValue::Kind(k)) => d.kind = k,
        (HeadPick::Statutory, HeadValue::Statutory(s)) => d.statutory = s,
        (HeadPick::Income, HeadValue::Income(i)) => d.income = i,
        (HeadPick::Under, HeadValue::Group(g)) => d.under = g,
        (HeadPick::AffectsNet, HeadValue::Flag(f)) => d.affects_net = f,
        (HeadPick::Gratuity, HeadValue::Flag(Some(f))) => d.gratuity = f,
        (HeadPick::Taxable, HeadValue::Flag(f)) => d.taxable = f,
        (HeadPick::NpsSalary, HeadValue::Flag(Some(f))) => d.nps_salary = f,
        (HeadPick::TaxComponent, HeadValue::TaxComponent(c)) => d.tax_component = c,
        (HeadPick::TaxBasis, HeadValue::TaxBasis(b)) => d.tax_basis = b,
        (HeadPick::Calculation, HeadValue::Calc(c)) => d.calculation = c,
        (HeadPick::Attendance, HeadValue::Type(t)) => d.attendance = t,
        (HeadPick::Calendar, HeadValue::Type(t)) => d.calendar = t,
        (HeadPick::Production, HeadValue::Type(t)) => d.production = t,
        (HeadPick::Period, HeadValue::Period(p)) => d.period = p,
        (HeadPick::PerDay, HeadValue::PerDay(p)) => d.per_day = p,
        (HeadPick::Compute, HeadValue::Compute(c)) => d.compute = c,
        (HeadPick::Add(i), HeadValue::Head(h)) => set_line(&mut d.add, i, h),
        (HeadPick::Subtract(i), HeadValue::Head(h)) => set_line(&mut d.subtract, i, h),
        (HeadPick::SlabType(r, j), HeadValue::Slab(k)) => {
            d.keep_blank_lines();
            if let Some(s) = d.revisions.get_mut(r).and_then(|rev| rev.slabs.get_mut(j)) {
                s.kind = k;
            }
        }
        (HeadPick::Rounding, HeadValue::Rounding(m)) => d.rounding = m,
        (_, _) => {}
    }
}

/// The label `field` shows for `d`: its value's line, empty while nothing is picked.
pub(super) fn shown(
    m: &PayrollMasters,
    books: &PayHeadBooks,
    d: &PayHeadDraft,
    field: HeadPick,
    tr: &Tr,
) -> String {
    let now = current(d, field);
    match (
        options(m, books, d, field, tr)
            .into_iter()
            .find(|(_, v)| *v == now),
        now,
    ) {
        (Some((label, _)), _) => label,
        // A ledger, group or type no longer on the list: its name or number.
        (None, HeadValue::Head(Some(id))) => ledger_name(books, id),
        (None, HeadValue::Group(Some(g))) => g.0.to_string(),
        (None, HeadValue::Type(Some(t))) => m
            .attendance_types
            .get(&t)
            .map_or_else(|| t.0.to_string(), |x| x.name.clone()),
        (None, _) => String::new(),
    }
}

impl PayHeadForm {
    /// The create form.
    #[must_use]
    pub fn new() -> Self {
        Self::editing(PayHeadDraft::blank())
    }

    /// The form of `draft`.
    #[must_use]
    pub fn editing(draft: PayHeadDraft) -> Self {
        Self {
            draft,
            focus_first: true,
            pick: None,
        }
    }

    /// The open pick list and its cursor line.
    #[must_use]
    pub fn pick(&self) -> Option<(HeadPick, usize)> {
        self.pick
    }

    /// Opens the pick list of `field` with its cursor on the field's value (the first line when
    /// it is on none), or closes it when it is open.
    pub fn open_pick(
        &mut self,
        m: &PayrollMasters,
        books: &PayHeadBooks,
        field: HeadPick,
        tr: &Tr,
    ) {
        if self.pick.map(|p| p.0) == Some(field) {
            self.pick = None;
            return;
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
        if let Some((_, value)) = options(m, books, &self.draft, field, tr)
            .into_iter()
            .nth(line.unwrap_or(at))
        {
            set(&mut self.draft, field, value);
        }
        self.pick = None;
    }
}

impl Default for PayHeadForm {
    fn default() -> Self {
        Self::new()
    }
}

/// One pay head as the list shows it: its ledger, its name and the cells (name, pay head type,
/// under, calculation type), by name.
pub(super) fn rows(
    m: &PayrollMasters,
    books: &PayHeadBooks,
    tr: &Tr,
) -> Vec<(LedgerId, String, Vec<String>)> {
    let group_name = |g: GroupId| {
        books
            .groups
            .iter()
            .find(|(id, _)| *id == g)
            .map_or_else(|| g.0.to_string(), |(_, n)| n.clone())
    };
    let mut list: Vec<(String, &PayHead)> = m
        .pay_heads
        .values()
        .map(|h| (ledger_name(books, h.ledger), h))
        .collect();
    list.sort_by_key(|(name, h)| (name.to_lowercase(), h.ledger));
    list.into_iter()
        .map(|(name, h)| {
            let under = books
                .ledger_groups
                .get(&h.ledger)
                .map_or_else(String::new, |g| group_name(*g));
            let cells = vec![
                name.clone(),
                kind_label(h.kind, tr),
                under,
                calc_label(calc_kind(&h.calculation), tr),
            ];
            (h.ledger, name, cells)
        })
        .collect()
}

/// Saves the pay head and its ledger on the worker: a new one is created with its ledger, a
/// recorded one altered with it. Returns the name saved, or the API's refusal as `(what,
/// reason)`; an error of the store or the engine is the second `Err`.
pub(super) fn save(
    api: &mut Api,
    ledger: &PayHeadLedger,
    head: &PayHead,
    create: bool,
) -> Result<Result<String, (String, String)>, String> {
    let outcome = if create {
        api.create_pay_head(ledger, head).map(|o| o.map(|_| ()))
    } else {
        api.alter_pay_head(ledger, head)
    };
    match outcome.map_err(|e| e.to_string())? {
        Outcome::Value(()) => Ok(Ok(ledger.name.clone())),
        Outcome::Unsupported(u) => Ok(Err((u.what, u.reason))),
    }
}
