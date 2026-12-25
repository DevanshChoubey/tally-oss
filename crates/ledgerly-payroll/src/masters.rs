//! Payroll masters: employee groups, employees, attendance and production types, pay heads and
//! salary details.
//!
//! The fields follow the accounting product's public payroll help pages
//! (help.tallysolutions.com/tally-prime/payroll/..., read 2026-11-30): "Create Employee Groups",
//! "Create Employees" (statutory details: PAN, Aadhaar, UAN, PF number, ESI number, PRAN, EPS
//! account number, tax regime, separation details), "Attendance/Production Types", "Pay Heads"
//! (pay head type, income type, affect net salary, statutory pay type, calculation type,
//! calculation period, per-day basis, rounding, compute and slabs) and "Salary Details".
//!
//! Units of work follow <https://help.tallysolutions.com/create-payroll-units-tally/> (read
//! 2026-11-30): a simple unit has a symbol, a formal name and a number of decimal places; a
//! compound unit is a first unit, a conversion and a second unit, both picked from the units.
//!
//! A pay head is a ledger in the books; its payroll settings are keyed by the ledger's id.

use ledgerly_core::{Date, Decimal, LedgerId, Paise, Rate, StateCode};
use serde::{Deserialize, Serialize};

use crate::tax_claims::TaxClaims;

/// An employee group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EmployeeGroupId(pub u64);

/// An employee.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EmployeeId(pub u64);

/// An attendance or production type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AttendanceTypeId(pub u64);

/// A payroll unit of work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PayrollUnitId(pub u64);

/// The compound part of a unit of work: one `first` unit is `conversion` `second` units (the
/// help's example: Hrs, 60, Mins).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompoundUnit {
    /// "First Unit", a simple unit.
    pub first: PayrollUnitId,
    /// "Conversion": how many second units make one first unit.
    pub conversion: Decimal,
    /// "Second Unit" (the tail unit), a simple unit.
    pub second: PayrollUnitId,
}

/// A unit of work ("Units (Work)"), which production types are counted in. A simple unit has a
/// symbol, a formal name and decimal places and no compound part; a compound unit has only the
/// compound part (the help gives it no symbol of its own).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayrollUnit {
    /// Identifier.
    pub id: PayrollUnitId,
    /// "Symbol", such as `min`; empty for a compound unit.
    pub symbol: String,
    /// "Formal Name", such as `Minutes`; empty for a compound unit.
    pub formal_name: String,
    /// "Number of decimal places"; 0 for a compound unit.
    pub decimal_places: u8,
    /// The compound part; `None` for a simple unit.
    pub compound: Option<CompoundUnit>,
}

/// An employee group ("Under" is another group, or the primary level when `None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmployeeGroup {
    /// Identifier.
    pub id: EmployeeGroupId,
    /// Name, such as `Production`.
    pub name: String,
    /// The parent group; `None` is Primary.
    pub under: Option<EmployeeGroupId>,
}

/// Gender, as the employee master records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gender {
    /// Male.
    Male,
    /// Female.
    Female,
    /// Other.
    Other,
}

/// The PAN field of an employee: a PAN, or one of the three markers the help lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "pan", rename_all = "snake_case")]
pub enum PanEntry {
    /// A PAN.
    Pan(String),
    /// `PANAPPLIED`: the employee has applied for a PAN.
    Applied,
    /// `PANINVALID`: the PAN furnished is invalid.
    Invalid,
    /// `PANNOTAVBL`: no PAN is available.
    NotAvailable,
}

impl PanEntry {
    /// Whether a valid PAN is on record.
    pub fn furnished(&self) -> bool {
        match self {
            PanEntry::Pan(_) => true,
            PanEntry::Applied | PanEntry::Invalid | PanEntry::NotAvailable => false,
        }
    }

    /// The text shown in the master and in returns.
    pub fn shown(&self) -> &str {
        match self {
            PanEntry::Pan(p) => p,
            PanEntry::Applied => "PANAPPLIED",
            PanEntry::Invalid => "PANINVALID",
            PanEntry::NotAvailable => "PANNOTAVBL",
        }
    }
}

/// The income-tax regime the employee's salary is taxed under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaxRegime {
    /// The default rates of Income-tax Act 2025 s.202(1) (the "new" regime).
    Section202,
    /// The rates of the First Schedule, after an option under s.202(4) (the "regular" regime).
    Regular,
}

impl TaxRegime {
    /// The label shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            TaxRegime::Section202 => "Tax regime under section 202",
            TaxRegime::Regular => "Regular tax regime",
        }
    }
}

/// How salary is paid into the employee's bank account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalaryBank {
    /// Account number.
    pub account_number: String,
    /// IFS code.
    pub ifsc: String,
    /// Bank name.
    pub bank_name: String,
    /// Branch.
    pub branch: String,
    /// Transaction type, such as `Inter Bank Transfer`.
    pub transaction_type: String,
}

/// The employee's provident fund details.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PfDetails {
    /// Universal account number.
    pub uan: String,
    /// PF account number.
    pub pf_number: String,
    /// Whether the employee is a member of the Employees' Pension Scheme.
    pub eps_member: bool,
    /// EPS account number.
    pub eps_number: String,
    /// Date of joining the fund.
    pub joined: Option<Date>,
    /// PF date of relieving.
    pub relieved: Option<Date>,
    /// Date of joining the pension scheme (not in files written before the field).
    #[serde(default)]
    pub eps_joined: Option<Date>,
    /// Confirmed as staying outside the pension scheme under the rule of 17-09-2026.
    #[serde(default)]
    pub outside_eps_confirmed: bool,
}

/// The employee's ESI details.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EsiDetails {
    /// ESI number.
    pub esi_number: String,
    /// ESI dispensary name.
    pub dispensary: String,
    /// A person with disability (ESIC's higher coverage ceiling applies).
    pub disabled: bool,
}

/// Salary and tax from an earlier employer in the same tax year (Income-tax Act 2025
/// s.392(4)(a)(i) and (v)), as the employee furnished them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviousEmployment {
    /// The tax year, by the calendar year it starts in (2026 for 2026-27).
    pub tax_year: i32,
    /// Salary from the other employer.
    pub salary: Paise,
    /// Tax deducted by the other employer.
    pub tax_deducted: Paise,
}

/// An employee.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Employee {
    /// Identifier.
    pub id: EmployeeId,
    /// Name.
    pub name: String,
    /// Employee group; `None` is Primary.
    pub group: Option<EmployeeGroupId>,
    /// Date of joining.
    pub joined: Date,
    /// Employee number.
    pub number: String,
    /// Designation.
    pub designation: String,
    /// Location.
    pub location: String,
    /// Gender.
    pub gender: Option<Gender>,
    /// Date of birth.
    pub date_of_birth: Option<Date>,
    /// Blood group.
    pub blood_group: String,
    /// Address.
    pub address: String,
    /// Bank details for salary.
    pub bank: Option<SalaryBank>,
    /// PAN.
    pub pan: PanEntry,
    /// Aadhaar number.
    pub aadhaar: String,
    /// Provident fund.
    pub pf: PfDetails,
    /// ESI.
    pub esi: EsiDetails,
    /// Permanent retirement account number (NPS).
    pub pran: String,
    /// The state whose professional tax applies (the place of work).
    pub pt_state: Option<StateCode>,
    /// The tax regime.
    pub tax_regime: TaxRegime,
    /// Whether the employee is resident in India for the tax year (the s.156 rebate is for
    /// residents).
    pub resident: bool,
    /// Earlier employers' salary and tax this year.
    pub previous_employment: Vec<PreviousEmployment>,
    /// What the employee claims against the tax in the regular regime (round s111).
    #[serde(default, skip_serializing_if = "TaxClaims::is_empty")]
    pub tax_claims: TaxClaims,
    /// Date of resignation or retirement.
    pub resigned: Option<Date>,
    /// Reason for leaving.
    pub leaving_reason: String,
}

/// What an attendance or production type counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttendanceKind {
    /// "Attendance / Leave with Pay": days that are paid.
    AttendanceWithPay,
    /// "Leave without Pay": days that are not paid.
    LeaveWithoutPay,
    /// "Production": units produced, in the type's unit.
    Production,
    /// "User Defined Calendar Type": a number of days per period the user sets.
    UserDefinedCalendar,
}

/// An attendance or production type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttendanceType {
    /// Identifier.
    pub id: AttendanceTypeId,
    /// Name, such as `Present`.
    pub name: String,
    /// The parent type; `None` is Primary.
    pub under: Option<AttendanceTypeId>,
    /// What it counts.
    pub kind: AttendanceKind,
    /// The unit for a production type: the symbol of a simple unit of work (for example `Pcs`);
    /// empty for the others.
    pub unit: String,
}

/// The pay head type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayHeadType {
    /// Earnings for employees.
    Earnings,
    /// Reimbursements to employees.
    Reimbursements,
    /// Deductions from employees.
    Deductions,
    /// Loans and advances.
    LoansAndAdvances,
    /// Employees' statutory deductions.
    EmployeeStatutoryDeductions,
    /// Employer's statutory contributions.
    EmployerStatutoryContributions,
    /// Employer's other charges.
    EmployerOtherCharges,
    /// Gratuity.
    Gratuity,
    /// Not applicable.
    NotApplicable,
}

impl PayHeadType {
    /// The label shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            PayHeadType::Earnings => "Earnings for Employees",
            PayHeadType::Reimbursements => "Reimbursements to Employees",
            PayHeadType::Deductions => "Deductions from Employees",
            PayHeadType::LoansAndAdvances => "Loans and Advances",
            PayHeadType::EmployeeStatutoryDeductions => "Employees' Statutory Deductions",
            PayHeadType::EmployerStatutoryContributions => "Employer's Statutory Contributions",
            PayHeadType::EmployerOtherCharges => "Employer's Other Charges",
            PayHeadType::Gratuity => "Gratuity",
            PayHeadType::NotApplicable => "Not Applicable",
        }
    }

    /// The pay head's effect on the employee's net salary: `Some(true)` adds, `Some(false)`
    /// subtracts, `None` leaves it alone (employer contributions and charges).
    pub fn net_effect(self) -> Option<bool> {
        match self {
            PayHeadType::Earnings | PayHeadType::Reimbursements => Some(true),
            PayHeadType::Deductions
            | PayHeadType::LoansAndAdvances
            | PayHeadType::EmployeeStatutoryDeductions => Some(false),
            PayHeadType::EmployerStatutoryContributions
            | PayHeadType::EmployerOtherCharges
            | PayHeadType::Gratuity
            | PayHeadType::NotApplicable => None,
        }
    }

    /// Whether it is an earning (counted in the current earnings total and the gross).
    pub fn is_earning(self) -> bool {
        matches!(self, PayHeadType::Earnings)
    }
}

/// Fixed or variable income.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncomeType {
    /// Fixed: projected over the year for income tax.
    Fixed,
    /// Variable: taken as paid.
    Variable,
}

/// The help's "Income Tax Component" of an earning, as far as the engine tells them apart: its
/// list is not in the help's text, which names "Other Earnings/Allowances (Fully Taxable)" and
/// "Bonus" (taxed alike) and works the exemption of house rent allowance from the rent declared
/// (<https://help.tallysolutions.com/income-tax-declarations-tally/>, read 2026-12-25).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TaxComponent {
    /// Fully taxable.
    #[default]
    FullyTaxable,
    /// House rent allowance, exempt within limits in the regular regime
    /// ([`crate::tax_claims::rent_exempt`]).
    HouseRent,
    /// An allowance or reimbursement for travel on tour or transfer, the daily charges of it, or
    /// conveyance in the performance of duties, spent in full on them: not taxed in either
    /// regime. Schedule III Table Sl. 12 with Rule 280(1)(a) to (d) exempts it to the extent the
    /// expense is incurred, under s.202(1) too (ICAI's unit on salaries for 2026-27, 3.25 to
    /// 3.29, resource.cdn.icai.org/93396bos-aps5909-ch3u1.pdf, read 2026-12-25). What is not
    /// spent is taxable, and belongs in a pay head of its own.
    OnDuty,
}

impl TaxComponent {
    /// Whether it is the default, which is not stored.
    #[must_use]
    pub fn is_fully_taxable(&self) -> bool {
        *self == Self::FullyTaxable
    }
}

/// The help's "Tax Calculation Basis" and "Deduct TDS Across Periods" of an earning
/// (<https://help.tallysolutions.com/payroll-computation-based-earning-pay-head-tally/>, read
/// 2026-12-25): a bonus is taxed "On Actual Value", and "Deduct TDS Across Periods ... is set to
/// No because tax is deducted in the same month as when the bonus is paid". Whether an amount is
/// projected follows the Salary Projection report's "projected earnings ... for the remaining
/// months" (<https://help.tallysolutions.com/salary-projection-tally/>, read 2026-12-25). The
/// year's tax is the same on each; only the month it is deducted in differs, which Income-tax
/// Act 2025 s.392(5) allows (an excess or shortfall is adjusted in later deductions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TaxBasis {
    /// By the income type: a fixed earning is projected, a variable one is taken as paid, and
    /// the tax is spread over the months left.
    #[default]
    ByIncomeType,
    /// On Projected Value: the months left are estimated too.
    Projected,
    /// On Actual Value, Deduct TDS Across Periods Yes: only what is paid counts, its tax spread
    /// over the months left.
    ActualAcrossPeriods,
    /// On Actual Value, Deduct TDS Across Periods No: only what is paid counts, and the tax it
    /// adds to the year is deducted in the month it is paid.
    ActualInMonth,
}

impl TaxBasis {
    /// Whether it is the default, which is not stored.
    #[must_use]
    pub fn is_by_income_type(&self) -> bool {
        *self == Self::ByIncomeType
    }
}

impl PayHead {
    /// Whether the pay head is an earning the tax on salary counts.
    #[must_use]
    pub fn taxed(&self) -> bool {
        self.kind.is_earning() && self.taxable && self.tax_component != TaxComponent::OnDuty
    }

    /// Whether the months left in the tax year are estimated to pay the head too.
    #[must_use]
    pub fn projected(&self) -> bool {
        let fixed = match self.income {
            IncomeType::Fixed => true,
            IncomeType::Variable => false,
        };
        if !self.kind.is_earning() {
            return fixed;
        }
        match self.tax_basis {
            TaxBasis::ByIncomeType => fixed,
            TaxBasis::Projected => true,
            TaxBasis::ActualAcrossPeriods | TaxBasis::ActualInMonth => false,
        }
    }
}

/// The statutory pay type of a pay head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatutoryType {
    /// PF Account (A/c No. 1): the employee's share, or the employer's share net of EPS.
    PfAccount,
    /// EPS Account (A/c No. 10).
    EpsAccount,
    /// EDLI Contribution (A/c No. 21).
    EdliContribution,
    /// Admin Charges (A/c No. 2).
    AdminCharges,
    /// Employee State Insurance.
    EmployeeStateInsurance,
    /// Professional Tax.
    ProfessionalTax,
    /// National Pension Scheme (Tier I).
    NpsTier1,
    /// National Pension Scheme (Tier II).
    NpsTier2,
    /// Income Tax.
    IncomeTax,
}

impl StatutoryType {
    /// The label shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            StatutoryType::PfAccount => "PF Account (A/c No. 1)",
            StatutoryType::EpsAccount => "EPS Account (A/c No. 10)",
            StatutoryType::EdliContribution => "EDLI Contribution (A/c No. 21)",
            StatutoryType::AdminCharges => "Admin Charges (A/c No. 2)",
            StatutoryType::EmployeeStateInsurance => "Employee State Insurance",
            StatutoryType::ProfessionalTax => "Professional Tax",
            StatutoryType::NpsTier1 => "National Pension Scheme (Tier I)",
            StatutoryType::NpsTier2 => "National Pension Scheme (Tier II)",
            StatutoryType::IncomeTax => "Income Tax",
        }
    }

    /// Whether the figure comes from a rule pack (rate, ceiling and rounding fixed by law) rather
    /// than the pay head's own slabs. NPS has no statutory rate, so its heads use slabs.
    pub fn from_rule_pack(self) -> bool {
        match self {
            StatutoryType::PfAccount
            | StatutoryType::EpsAccount
            | StatutoryType::EdliContribution
            | StatutoryType::AdminCharges
            | StatutoryType::EmployeeStateInsurance
            | StatutoryType::ProfessionalTax
            | StatutoryType::IncomeTax => true,
            StatutoryType::NpsTier1 | StatutoryType::NpsTier2 => false,
        }
    }

    /// What the rule pack works for this statutory type, shown on the pay head screen in place
    /// of the slabs, which the law fixes for it; `None` for NPS, whose heads have their own slabs.
    pub fn rule_pack_statement(self) -> Option<&'static str> {
        match self {
            StatutoryType::PfAccount => Some(
                "From the rule pack: the company's PF rate (10% or 12%, Code on Social Security 2020 s.16(1)(a)) of the PF wages within the wage ceiling, the employer's share less the EPS share, rounded to the nearest rupee (EPF Scheme 1952 para 29).",
            ),
            StatutoryType::EpsAccount => Some(
                "From the rule pack: 8.33% of the PF wages within the wage ceiling, for a member of the pension scheme (EPFO wage ceiling FAQs, Q13), rounded to the nearest rupee.",
            ),
            StatutoryType::EdliContribution => Some(
                "From the rule pack: 0.5% of the PF wages within the wage ceiling (EPFO wage ceiling FAQs, Q13).",
            ),
            StatutoryType::AdminCharges => Some(
                "From the rule pack: 0.5% of the PF wages within the wage ceiling, at least Rs 500 a month for the establishment (EPFO wage ceiling FAQs, Q13).",
            ),
            StatutoryType::EmployeeStateInsurance => Some(
                "From the rule pack: employer 3.25% and employee 0.75% of the wages within the ESI ceiling, each rounded to the next higher rupee (Social Security (Central) Rules 2026, rule 19).",
            ),
            StatutoryType::ProfessionalTax => Some(
                "From the rule pack: the slab of the employee's professional tax state for the month's salary (Maharashtra, Gujarat, West Bengal up to September 2026, Karnataka, Telangana, Andhra Pradesh, Nagaland and Assam up to March 2025; other states are refused).",
            ),
            StatutoryType::IncomeTax => Some(
                "From the rule pack: the year's tax on the estimated salary under the employee's tax regime, less the tax already deducted, spread over the months left (Income-tax Act 2025 s.392).",
            ),
            StatutoryType::NpsTier1 | StatutoryType::NpsTier2 => None,
        }
    }

    /// The pay head types this statutory type may be used under.
    pub fn allowed_under(self, ty: PayHeadType) -> bool {
        match self {
            StatutoryType::PfAccount
            | StatutoryType::EmployeeStateInsurance
            | StatutoryType::NpsTier1 => matches!(
                ty,
                PayHeadType::EmployeeStatutoryDeductions
                    | PayHeadType::EmployerStatutoryContributions
            ),
            StatutoryType::NpsTier2 | StatutoryType::ProfessionalTax | StatutoryType::IncomeTax => {
                matches!(ty, PayHeadType::EmployeeStatutoryDeductions)
            }
            StatutoryType::EpsAccount | StatutoryType::EdliContribution => {
                matches!(ty, PayHeadType::EmployerStatutoryContributions)
            }
            StatutoryType::AdminCharges => matches!(ty, PayHeadType::EmployerOtherCharges),
        }
    }
}

/// The period a rate is stated for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalcPeriod {
    /// Per month.
    Months,
    /// Per day.
    Days,
}

/// How many days a month's rate is divided by ("Per Day Calculation Basis").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "basis", rename_all = "snake_case")]
pub enum PerDayBasis {
    /// "As per Calendar Period": the days in the month.
    CalendarPeriod,
    /// "User Defined": a fixed number of days, such as 26 or 30.
    UserDefined {
        /// Days in a month.
        days: u8,
    },
    /// "User Defined Calendar Type": the days of a user-defined calendar type entered for the
    /// employee in the attendance voucher.
    UserDefinedCalendar {
        /// The calendar type.
        calendar: AttendanceTypeId,
    },
}

/// What a computed pay head is worked on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "snake_case")]
pub enum ComputeOn {
    /// "On Specified Formula": the sum of `add` less the sum of `subtract`.
    Formula {
        /// Pay heads added.
        add: Vec<LedgerId>,
        /// Pay heads subtracted.
        subtract: Vec<LedgerId>,
    },
    /// "On Current Earnings Total": the earnings computed before this head.
    CurrentEarningsTotal,
    /// "On PF Gross": the wages the PF Account pay head is worked on.
    PfGross,
}

/// The value of a slab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum SlabValue {
    /// A percentage of the computed base.
    Percent(Rate),
    /// A fixed amount.
    Amount(Paise),
}

/// One slab: applies when the base is greater than `greater_than` and not above `up_to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Slab {
    /// "Amount Greater Than".
    pub greater_than: Paise,
    /// "Amount Up To"; `None` is no upper limit.
    pub up_to: Option<Paise>,
    /// The slab's value.
    pub value: SlabValue,
}

/// The slabs in force from a date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlabRevision {
    /// "Effective From".
    pub from: Date,
    /// The slabs.
    pub slabs: Vec<Slab>,
}

/// The calculation type of a pay head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Calculation {
    /// "Flat Rate": the salary details' rate for the month, regardless of attendance.
    FlatRate,
    /// "As User Defined Value": typed in the payroll voucher.
    UserDefined,
    /// "On Attendance": the rate scaled by the days of an attendance type.
    OnAttendance {
        /// The attendance type (with pay, or without pay).
        attendance: AttendanceTypeId,
        /// The period the rate is stated for.
        period: CalcPeriod,
        /// The days a month's rate is divided by (used when `period` is months).
        per_day: PerDayBasis,
    },
    /// "On Production": the rate per unit times the units of a production type.
    OnProduction {
        /// The production type.
        production: AttendanceTypeId,
    },
    /// "As Computed Value": a base and slabs.
    Computed {
        /// The base.
        compute: ComputeOn,
        /// The slabs by effective date.
        revisions: Vec<SlabRevision>,
    },
    /// "As Computed Value" on a statutory pay type whose rates come from the rule pack: the
    /// user chooses the base only.
    Statutory {
        /// The base.
        compute: ComputeOn,
    },
    /// "As Per Income Tax Slab".
    IncomeTaxSlab,
}

impl Calculation {
    /// Whether salary details give the pay head a rate: flat rate, on attendance and on
    /// production do; the help skips the Rate field for "As User Defined Value" and "As
    /// Computed Value" (<https://help.tallysolutions.com/define-salary-structure-for-employees-and-employee-groups/>,
    /// read 2026-11-30), and the income tax slab takes none either.
    pub fn takes_rate(&self) -> bool {
        match self {
            Calculation::FlatRate
            | Calculation::OnAttendance { .. }
            | Calculation::OnProduction { .. } => true,
            Calculation::UserDefined
            | Calculation::Computed { .. }
            | Calculation::Statutory { .. }
            | Calculation::IncomeTaxSlab => false,
        }
    }
}

/// The rounding method of a pay head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundingMethod {
    /// Not applicable: to the paisa.
    NotApplicable,
    /// Normal rounding: to the nearest multiple of the limit, halves up.
    Normal,
    /// Upward rounding: to the next multiple of the limit.
    Upward,
    /// Downward rounding: to the multiple of the limit below.
    Downward,
}

/// A pay head's rounding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rounding {
    /// The method.
    pub method: RoundingMethod,
    /// The rounding limit (for example one rupee).
    pub limit: Paise,
}

/// A pay head's payroll settings (the pay head is the ledger `ledger`).
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a separate Yes or No question of the pay head form"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayHead {
    /// The ledger.
    pub ledger: LedgerId,
    /// The pay head type.
    pub kind: PayHeadType,
    /// Fixed or variable.
    pub income: IncomeType,
    /// Whether it affects net salary.
    pub affects_net: bool,
    /// "Use for calculation of gratuity".
    pub gratuity: bool,
    /// The statutory pay type, if any.
    pub statutory: Option<StatutoryType>,
    /// The calculation type.
    pub calculation: Calculation,
    /// Rounding.
    pub rounding: Rounding,
    /// Whether the earning is taxable salary for income tax (the help's "Income Tax Component"
    /// other than an exempt one). Only meaningful for earnings.
    pub taxable: bool,
    /// Whether the earning is basic pay, or dearness allowance the terms of employment count:
    /// the salary the limit on the deduction for the employer's NPS contribution is worked on
    /// ([`crate::income_tax::NpsInput`]). Only meaningful for earnings; absent in pay heads
    /// saved before it was asked, which is No.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nps_salary: bool,
    /// The help's "Income Tax Component" of an earning. Only meaningful for earnings; absent in
    /// pay heads saved before it was asked, which is fully taxable.
    #[serde(default, skip_serializing_if = "TaxComponent::is_fully_taxable")]
    pub tax_component: TaxComponent,
    /// How the earning counts in the month's income tax. Only meaningful for earnings; absent in
    /// pay heads saved before it was asked, which is [`TaxBasis::ByIncomeType`].
    #[serde(default, skip_serializing_if = "TaxBasis::is_by_income_type")]
    pub tax_basis: TaxBasis,
    /// "Name to be displayed in payslip": the pay slip shows it in place of the ledger's name;
    /// empty shows the pay head's own name ("By default, ... displays the name you create",
    /// <https://help.tallysolutions.com/earnings-pay-head-with-calculation-type-as-attendance-payroll/>,
    /// read 2026-11-30). It changes no figure.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub payslip_name: String,
    /// The professional tax pay head's "Registration Number"
    /// (<https://help.tallysolutions.com/professional-tax-deduction-pay-head-tally/>, read
    /// 2026-11-30), shown on the pay head only; the statements use the company's number in the
    /// payroll settings. It changes no figure.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub registration: String,
}

/// Whose salary details these are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "of", content = "id", rename_all = "snake_case")]
pub enum SalaryOwner {
    /// An employee's own.
    Employee(EmployeeId),
    /// A group's, used by its employees without their own.
    Group(EmployeeGroupId),
}

/// One pay head in salary details.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalaryLine {
    /// The pay head.
    pub pay_head: LedgerId,
    /// The rate: per month (flat rate, on attendance by months), per day (on attendance by
    /// days) or per unit (on production). `None` for computed and user-defined heads.
    pub rate: Option<Paise>,
}

/// Salary details effective from a date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalaryDetails {
    /// Whose.
    pub owner: SalaryOwner,
    /// "Effective From".
    pub from: Date,
    /// The pay heads, in the order they are computed.
    pub lines: Vec<SalaryLine>,
}
