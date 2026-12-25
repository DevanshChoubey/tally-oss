//! Checks on payroll masters, the salary details in force on a date, and pay head rounding.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Decimal, Outcome, Paise, Pan, RoundingRule, round_rupees_to_paise};
use rust_decimal::RoundingStrategy;

use crate::error::PayrollError;
use crate::masters::{
    AttendanceKind, AttendanceType, Calculation, Employee, EmployeeGroup, EmployeeGroupId,
    PanEntry, PayHead, Rounding, RoundingMethod, SalaryDetails, SalaryOwner, Slab, SlabRevision,
    StatutoryType,
};

fn refuse(what: &str, reason: impl Into<String>) -> Outcome<()> {
    Outcome::unsupported(what, reason)
}

/// Whether a pay head's settings hang together.
///
/// Refused (as `Unsupported`, with the reason): a statutory pay type under a pay head type the
/// help does not offer it under; a rule-pack statutory type (PF, EPS, EDLI, admin charges, ESI,
/// professional tax) with anything but the statutory calculation, or income tax with anything
/// but the income-tax slab; NPS or an ordinary head on the statutory calculation; an employer
/// contribution or charge that affects net salary; slabs that are empty, end at or below their
/// start, or overlap; and a rounding limit that is not positive.
pub fn check_pay_head(head: &PayHead) -> Outcome<()> {
    let what = "Pay head";
    if head.affects_net && head.kind.net_effect().is_none() {
        return refuse(
            what,
            format!(
                "a pay head of type {} does not affect net salary",
                head.kind.label()
            ),
        );
    }
    if head.rounding.limit.get() <= 0 {
        return refuse(what, "the rounding limit must be more than zero");
    }
    match head.statutory {
        Some(ty) => {
            if !ty.allowed_under(head.kind) {
                return refuse(
                    what,
                    format!("{} is not offered under {}", ty.label(), head.kind.label()),
                );
            }
            if let Some(problem) = statutory_calculation_problem(ty, &head.calculation) {
                return refuse(what, problem);
            }
        }
        None => match &head.calculation {
            Calculation::Statutory { .. } => {
                return refuse(
                    what,
                    "only a statutory pay type takes its rates from the law; choose As Computed Value with slabs",
                );
            }
            Calculation::IncomeTaxSlab => {
                return refuse(
                    what,
                    "As Per Income Tax Slab is for a pay head with the statutory pay type Income Tax",
                );
            }
            Calculation::FlatRate
            | Calculation::UserDefined
            | Calculation::OnAttendance { .. }
            | Calculation::OnProduction { .. }
            | Calculation::Computed { .. } => {}
        },
    }
    if let Calculation::Computed { revisions, .. } = &head.calculation
        && let Some(problem) = revisions_problem(revisions)
    {
        return refuse(what, problem);
    }
    Outcome::Value(())
}

fn statutory_calculation_problem(ty: StatutoryType, calc: &Calculation) -> Option<String> {
    match (ty, calc) {
        (StatutoryType::IncomeTax, Calculation::IncomeTaxSlab)
        | (StatutoryType::NpsTier1 | StatutoryType::NpsTier2, Calculation::Computed { .. })
        | (
            StatutoryType::PfAccount
            | StatutoryType::EpsAccount
            | StatutoryType::EdliContribution
            | StatutoryType::AdminCharges
            | StatutoryType::EmployeeStateInsurance
            | StatutoryType::ProfessionalTax,
            Calculation::Statutory { .. },
        ) => None,
        (StatutoryType::IncomeTax, _) => {
            Some("the Income Tax pay head is calculated As Per Income Tax Slab".to_owned())
        }
        (StatutoryType::NpsTier1 | StatutoryType::NpsTier2, _) => Some(
            "no Act fixes an NPS contribution rate: compute it As Computed Value with your own slabs"
                .to_owned(),
        ),
        (
            StatutoryType::PfAccount
            | StatutoryType::EpsAccount
            | StatutoryType::EdliContribution
            | StatutoryType::AdminCharges
            | StatutoryType::EmployeeStateInsurance
            | StatutoryType::ProfessionalTax,
            _,
        ) => Some(format!(
            "{}: the rates, ceilings and rounding come from the law; choose the wages it is worked on, not slabs",
            ty.label()
        )),
    }
}

fn revisions_problem(revisions: &[SlabRevision]) -> Option<String> {
    if revisions.is_empty() {
        return Some("an As Computed Value pay head needs at least one slab".to_owned());
    }
    let mut dates = BTreeSet::new();
    for r in revisions {
        if !dates.insert(r.from) {
            return Some(format!("two slab revisions are effective from {}", r.from));
        }
        if r.slabs.is_empty() {
            return Some(format!(
                "the revision effective from {} has no slabs",
                r.from
            ));
        }
        let mut sorted: Vec<&Slab> = r.slabs.iter().collect();
        sorted.sort_by_key(|s| s.greater_than);
        let mut previous_end: Option<Option<Paise>> = None;
        for s in sorted {
            if s.greater_than.get() < 0 {
                return Some("a slab cannot start below zero".to_owned());
            }
            if let Some(up_to) = s.up_to
                && up_to <= s.greater_than
            {
                return Some(format!(
                    "a slab's Amount Up To ({}) must be above its Amount Greater Than ({})",
                    up_to.to_rupees(),
                    s.greater_than.to_rupees()
                ));
            }
            match previous_end {
                Some(None) => return Some("slabs overlap: one has no upper limit".to_owned()),
                Some(Some(end)) if s.greater_than < end => {
                    return Some(format!(
                        "slabs overlap between {} and {}",
                        s.greater_than.to_rupees(),
                        end.to_rupees()
                    ));
                }
                Some(Some(_)) | None => {}
            }
            previous_end = Some(s.up_to);
        }
    }
    None
}

/// Whether an employee master can be saved: a name, a resignation not before joining, and a PAN
/// in the shape of one (or one of the markers).
pub fn check_employee(employee: &Employee) -> Outcome<()> {
    let what = "Employee";
    if employee.name.trim().is_empty() {
        return refuse(what, "enter the employee's name");
    }
    if let Some(left) = employee.resigned
        && left < employee.joined
    {
        return refuse(
            what,
            format!(
                "the date of resignation ({left}) is before the date of joining ({})",
                employee.joined
            ),
        );
    }
    if let Some(relieved) = employee.pf.relieved
        && employee.pf.joined.is_some_and(|j| relieved < j)
    {
        return refuse(
            what,
            "the PF date of relieving is before the PF date of joining",
        );
    }
    if let Some(why) = employee.tax_claims.problem() {
        return refuse(what, why);
    }
    match &employee.pan {
        PanEntry::Pan(p) => {
            if Pan::parse(p).is_err() {
                return refuse(
                    what,
                    format!(
                        "'{p}' is not a PAN (five letters, four digits, a letter); use PANAPPLIED, PANINVALID or PANNOTAVBL when there is none"
                    ),
                );
            }
        }
        PanEntry::Applied | PanEntry::Invalid | PanEntry::NotAvailable => {}
    }
    Outcome::Value(())
}

/// Whether an attendance or production type can be saved: a name, and a unit exactly when it is
/// a production type.
pub fn check_attendance_type(ty: &AttendanceType) -> Outcome<()> {
    let what = "Attendance/Production type";
    if ty.name.trim().is_empty() {
        return refuse(what, "enter a name");
    }
    let has_unit = !ty.unit.trim().is_empty();
    match ty.kind {
        AttendanceKind::Production => {
            if !has_unit {
                return refuse(what, "a production type needs a unit");
            }
        }
        AttendanceKind::AttendanceWithPay
        | AttendanceKind::LeaveWithoutPay
        | AttendanceKind::UserDefinedCalendar => {
            if has_unit {
                return refuse(
                    what,
                    "only a production type has a unit; attendance is in days",
                );
            }
        }
    }
    Outcome::Value(())
}

/// The latest salary details of `owner` effective on or before `on`.
fn latest_for(owner: SalaryOwner, details: &[SalaryDetails], on: Date) -> Option<&SalaryDetails> {
    details
        .iter()
        .filter(|d| d.owner == owner && d.from <= on)
        .max_by_key(|d| d.from)
}

/// The salary details in force for `employee` on `on`: the employee's own latest revision on or
/// before the date, else the employee's group's, else that group's parent's, and so on.
pub fn salary_details_for<'a>(
    employee: &Employee,
    groups: &BTreeMap<EmployeeGroupId, EmployeeGroup>,
    details: &'a [SalaryDetails],
    on: Date,
) -> Option<&'a SalaryDetails> {
    if let Some(own) = latest_for(SalaryOwner::Employee(employee.id), details, on) {
        return Some(own);
    }
    let mut group = employee.group;
    let mut seen = BTreeSet::new();
    while let Some(g) = group {
        if !seen.insert(g) {
            return None;
        }
        if let Some(d) = latest_for(SalaryOwner::Group(g), details, on) {
            return Some(d);
        }
        group = groups.get(&g).and_then(|grp| grp.under);
    }
    None
}

/// Rounds an amount in rupees under a pay head's rounding.
///
/// # Errors
/// [`PayrollError::Money`] on overflow; [`PayrollError::Invalid`] for a limit that is not
/// positive.
pub fn round(rupees: Decimal, rounding: Rounding) -> Result<Paise, PayrollError> {
    if rounding.limit.get() <= 0 {
        return Err(PayrollError::invalid(
            "rounding limit",
            "the rounding limit must be more than zero",
        ));
    }
    let strategy = match rounding.method {
        RoundingMethod::NotApplicable => {
            return Ok(round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?);
        }
        RoundingMethod::Normal => RoundingStrategy::MidpointAwayFromZero,
        RoundingMethod::Upward => RoundingStrategy::AwayFromZero,
        RoundingMethod::Downward => RoundingStrategy::ToZero,
    };
    let limit = rounding.limit.to_rupees();
    let multiples = rupees
        .checked_div(limit)
        .ok_or(ledgerly_core::MoneyError::Overflow)?
        .round_dp_with_strategy(0, strategy);
    let rounded = multiples
        .checked_mul(limit)
        .ok_or(ledgerly_core::MoneyError::Overflow)?;
    Ok(round_rupees_to_paise(rounded, RoundingRule::HalfUpToPaise)?)
}
