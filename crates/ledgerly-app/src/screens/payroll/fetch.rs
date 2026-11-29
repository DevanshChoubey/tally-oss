//! What the payroll screen asks the engine, run on the worker. Every figure comes from
//! `ledgerly_api::Api`'s payroll calls; this module only gathers them, the names the screen shows
//! and the choices (period, group, employee, quarter) the reports are asked for.

use std::collections::BTreeMap;

use ledgerly_api::payroll::masters::{PayrollConfig, PayrollMasters};
use ledgerly_api::payroll::reports::{
    AttendanceSheet, EsiRow, Form16, PaySheet, PaySlip, PfRow, PtRow, TdsRow,
};
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::income_tax::TAX_YEAR;
use ledgerly_api::payroll::rules::masters::{
    Employee, EmployeeGroupId, EmployeeId, PayHeadType, StatutoryType,
};
use ledgerly_api::payroll::vouchers::{PayrollDraft, PayrollFill, PostedPayroll, in_group};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, LedgerId, Outcome, Paise, VoucherId};
use time::Month;

use crate::screens::tds::month_of;
use crate::screens::wire::unsupported_text;

/// What the reports are asked for. The screen keeps it; `resolve` gives the first one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    /// The month of the pay sheet, the pay slip, the attendance and the statutory statements.
    pub period: (Date, Date),
    /// The employee group of the pay sheet, attendance and statutory tabs; `None` is every
    /// employee.
    pub group: Option<EmployeeGroupId>,
    /// The employee of the pay slip.
    pub employee: Option<EmployeeId>,
    /// What the process tab processes for.
    pub process: Process,
    /// The month the process tab processes.
    pub process_period: (Date, Date),
    /// The group the process tab processes; `None` is every employee.
    pub process_group: Option<EmployeeGroupId>,
    /// The Form 24Q quarter, 1 to 4, of the tax year.
    pub quarter: u8,
    /// The employee of Form 16.
    pub form16: Option<EmployeeId>,
}

/// The column totals of the PF statement that the engine gives (see `statement_total`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PfTotals {
    /// The employee's shares.
    pub employee: Option<Paise>,
    /// The employer's EPS shares.
    pub eps: Option<Paise>,
    /// The employer's EPF shares.
    pub epf: Option<Paise>,
}

/// The column totals of the ESI statement that the engine gives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EsiTotals {
    /// The employees' contributions.
    pub employee: Option<Paise>,
    /// The employer's contributions.
    pub employer: Option<Paise>,
}

/// Everything the screen shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayrollData {
    /// The company's name.
    pub company: String,
    /// The payroll settings.
    pub config: PayrollConfig,
    /// What the reports below were asked for.
    pub selection: Selection,
    /// The employee groups, in id order.
    pub groups: Vec<(EmployeeGroupId, String)>,
    /// The employees, by id.
    pub employees: BTreeMap<EmployeeId, Employee>,
    /// Attendance and production type names.
    pub attendance_types: BTreeMap<ledgerly_api::payroll::rules::masters::AttendanceTypeId, String>,
    /// Ledger names (a pay head is named by its ledger).
    pub names: BTreeMap<LedgerId, String>,
    /// First days of the months with posted salary, oldest first.
    pub salary_months: Vec<Date>,
    /// The pay sheet.
    pub sheet: Outcome<PaySheet>,
    /// The pay slip of the selected employee for the period (`None` with no employee).
    pub slip: Option<Outcome<PaySlip>>,
    /// The same employee's slip from 1 April to the end of the period: its totals are the year
    /// to date.
    pub slip_year: Option<Outcome<PaySlip>>,
    /// The attendance sheet.
    pub attendance: AttendanceSheet,
    /// The PF monthly statement.
    pub pf: Outcome<Vec<PfRow>>,
    /// Its totals.
    pub pf_totals: PfTotals,
    /// The ESI monthly statement.
    pub esi: Outcome<Vec<EsiRow>>,
    /// Its totals.
    pub esi_totals: EsiTotals,
    /// The professional tax statement.
    pub pt: Outcome<Vec<PtRow>>,
    /// Its tax total.
    pub pt_total: Option<Paise>,
    /// Form 24Q rows of the quarter.
    pub form_24q: Outcome<Vec<TdsRow>>,
    /// The quarter's first and last day.
    pub quarter_dates: Option<(Date, Date)>,
    /// The tax deducted in the quarter.
    pub tax_total: Option<Paise>,
    /// Form 16 of the selected employee.
    pub form_16: Option<Outcome<Form16>>,
    /// The payroll ledger of the process tab: that of the newest posted voucher of the process.
    pub ledger: Option<LedgerId>,
    /// The voucher the engine fills for the process tab, not posted (`None` with no ledger).
    pub draft: Option<Outcome<PayrollDraft>>,
}

/// What the screen has from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayrollFeed {
    /// The first answer has not come.
    Loading,
    /// The company has no payroll settings.
    NotSet {
        /// The company's name.
        company: String,
    },
    /// The figures.
    Ready(Box<PayrollData>),
    /// The call failed or the engine could not read the books; the words say why.
    Failed(String),
}

/// The first and last day of a Form 24Q quarter (1 to 4) of the tax year.
#[must_use]
pub fn quarter_dates(quarter: u8) -> Option<(Date, Date)> {
    let year = TAX_YEAR.0.year();
    let (year, month) = match quarter {
        1 => (year, Month::April),
        2 => (year, Month::July),
        3 => (year, Month::October),
        4 => (year + 1, Month::January),
        _ => return None,
    };
    let first = Date::from_calendar_date(year, month, 1).ok()?;
    let third = Date::from_calendar_date(year, month.next().next(), 1).ok()?;
    Some((first, month_of(third)?.1))
}

/// The month after the one `first` starts.
fn next_month(first: Date) -> Option<(Date, Date)> {
    month_of(month_of(first)?.1.next_day()?)
}

/// Whether a salary voucher of `month` (by first day) holds pay of an employee in `group`.
fn salary_for(
    m: &PayrollMasters,
    posted: &[PostedPayroll],
    month: Date,
    group: EmployeeGroupId,
) -> bool {
    posted
        .iter()
        .filter(|p| p.record.process == Process::Salary && p.record.from == month)
        .flat_map(|p| p.record.workings.iter())
        .any(|w| {
            m.employees
                .get(&w.employee)
                .is_some_and(|e| in_group(e, &m.groups, Some(group)))
        })
}

/// The first selection, picked from the posted payroll vouchers so that it is the same for the
/// same books:
/// * period: the month of the newest posted salary voucher; with none, the month of `today`;
/// * group: the first group, in id order, with salary posted for that month; with none, every
///   employee;
/// * employee: the first row of that pay sheet, else the first employee of the group;
/// * process: Salary, for the first group, in id order, with no salary voucher for the period;
///   when every group has one, the first group for the month after;
/// * quarter: the newest quarter of the tax year in which every month has a salary voucher;
///   with none, the quarter of the period (quarter 1 outside the tax year);
/// * Form 16 employee: the first employee in that quarter's Form 24Q rows, else the first
///   employee.
///
/// On the sample this is November 2026, the Factory, Ravi Patil, Salary for the Office in
/// November 2026, quarter 2 and Meera Shah.
fn resolve(
    api: &Api,
    m: &PayrollMasters,
    posted: &[PostedPayroll],
    today: Date,
) -> Result<Selection, String> {
    let newest = posted
        .iter()
        .rev()
        .find(|p| p.record.process == Process::Salary)
        .map_or(today, |p| p.record.from);
    let period = month_of(newest).ok_or_else(|| "no month holds that date".to_owned())?;
    let group = m
        .groups
        .keys()
        .copied()
        .find(|g| salary_for(m, posted, period.0, *g));
    let employee = match api
        .pay_sheet(period.0, period.1, group)
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(s) => s.rows.first().map(|r| r.employee),
        Outcome::Unsupported(_) => None,
    }
    .or_else(|| {
        m.employees
            .values()
            .find(|e| in_group(e, &m.groups, group))
            .map(|e| e.id)
    });
    let open = m
        .groups
        .keys()
        .copied()
        .find(|g| !salary_for(m, posted, period.0, *g));
    let (process_period, process_group) = match open {
        Some(g) => (period, Some(g)),
        None => (
            next_month(period.0).ok_or_else(|| "no month follows the period".to_owned())?,
            m.groups.keys().next().copied(),
        ),
    };
    let salary_months: Vec<Date> = posted
        .iter()
        .filter(|p| p.record.process == Process::Salary)
        .map(|p| p.record.from)
        .collect();
    let complete = (1..=4u8).rev().find(|q| {
        quarter_dates(*q).is_some_and(|(first, _)| {
            let mut month = Some(first);
            (0..3).all(|_| {
                let Some(at) = month else {
                    return false;
                };
                month = next_month(at).map(|n| n.0);
                salary_months.contains(&at)
            })
        })
    });
    let quarter = complete.unwrap_or_else(|| {
        (1..=4u8)
            .find(|q| quarter_dates(*q).is_some_and(|(a, b)| period.0 >= a && period.0 <= b))
            .unwrap_or(1)
    });
    let form16 = match api.form_24q(quarter).map_err(|e| e.to_string())? {
        Outcome::Value(rows) => rows.first().map(|r| r.employee),
        Outcome::Unsupported(_) => None,
    }
    .or_else(|| m.employees.keys().next().copied());
    Ok(Selection {
        period,
        group,
        employee,
        process: Process::Salary,
        process_period,
        process_group,
        quarter,
        form16,
    })
}

/// The one pay head of statutory type `ty` on the employer's side (`employer`) or the
/// employee's, or `None` when there is none or more than one.
fn head_of(m: &PayrollMasters, ty: StatutoryType, employer: bool) -> Option<LedgerId> {
    let mut found = m.pay_heads.values().filter(|h| {
        let is_employer = match h.kind {
            PayHeadType::EmployerStatutoryContributions | PayHeadType::EmployerOtherCharges => true,
            PayHeadType::Earnings
            | PayHeadType::Reimbursements
            | PayHeadType::Deductions
            | PayHeadType::LoansAndAdvances
            | PayHeadType::EmployeeStatutoryDeductions
            | PayHeadType::Gratuity
            | PayHeadType::NotApplicable => false,
        };
        h.statutory == Some(ty) && is_employer == employer
    });
    let first = found.next()?;
    found.next().is_none().then_some(first.ledger)
}

/// A statutory column's total: the engine's payroll statement total of the column's pay head
/// for the same period and group. A statement column holds exactly the amounts of one statutory
/// pay head, so when the company has one pay head of that type and side, the statement of that
/// head is the column's total. `None` (nothing shown) when the head is not single, a row of the
/// column has no amount (`complete` false), or the engine refuses the statement.
fn statement_total(
    api: &Api,
    m: &PayrollMasters,
    (ty, employer): (StatutoryType, bool),
    (from, to): (Date, Date),
    group: Option<EmployeeGroupId>,
    complete: bool,
) -> Result<Option<Paise>, String> {
    let Some(head) = head_of(m, ty, employer).filter(|_| complete) else {
        return Ok(None);
    };
    match api
        .payroll_statement(head, from, to, group)
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(s) => Ok(Some(s.total)),
        Outcome::Unsupported(_) => Ok(None),
    }
}

/// Reads everything the screen shows for `selection`, or for the first selection ([`resolve`])
/// when none is given.
pub(super) fn fetch(api: &Api, today: Date, selection: Option<Selection>) -> PayrollFeed {
    match gather(api, today, selection) {
        Ok(feed) => feed,
        Err(text) => PayrollFeed::Failed(text),
    }
}

/// The payroll ledger the process tab fills with: that of the newest posted voucher of
/// `process`.
fn ledger_for(posted: &[PostedPayroll], process: Process) -> Option<LedgerId> {
    posted
        .iter()
        .rev()
        .find(|p| p.record.process == process)
        .map(|p| p.record.ledger)
}

/// The auto-fill of the process tab for `s`, with the voucher id `id`.
fn fill_for(s: &Selection, ledger: LedgerId, id: VoucherId) -> PayrollFill {
    PayrollFill {
        process: s.process,
        from: s.process_period.0,
        to: s.process_period.1,
        group: s.process_group,
        ledger,
        date: s.process_period.1,
        id,
        user_values: BTreeMap::new(),
    }
}

/// The first day of the tax year `on` is in.
fn year_start(on: Date) -> Option<Date> {
    let year = if u8::from(on.month()) >= 4 {
        on.year()
    } else {
        on.year() - 1
    };
    Date::from_calendar_date(year, Month::April, 1).ok()
}

#[allow(
    clippy::too_many_lines,
    reason = "one call per report the screen shows, in the order of the tabs"
)]
fn gather(api: &Api, today: Date, selection: Option<Selection>) -> Result<PayrollFeed, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let company = books.company.name.clone();
    let m = api.payroll_masters().map_err(|e| e.to_string())?;
    let Some(config) = m.config.clone() else {
        return Ok(PayrollFeed::NotSet { company });
    };
    let posted = match api.payroll_vouchers().map_err(|e| e.to_string())? {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let s = match selection {
        Some(s) => s,
        None => resolve(api, &m, &posted, today)?,
    };
    let names: BTreeMap<LedgerId, String> = books
        .masters
        .ledgers
        .values()
        .map(|l| (l.id, l.name.clone()))
        .collect();
    let mut salary_months: Vec<Date> = posted
        .iter()
        .filter(|p| p.record.process == Process::Salary)
        .map(|p| p.record.from)
        .collect();
    salary_months.sort();
    salary_months.dedup();
    let (from, to) = s.period;
    let e = |e: ledgerly_api::ApiError| e.to_string();
    let slips = match s.employee {
        Some(emp) => {
            let start =
                year_start(from).ok_or_else(|| "no tax year holds the period".to_owned())?;
            (
                Some(api.pay_slip(emp, from, to).map_err(e)?),
                Some(api.pay_slip(emp, start, to).map_err(e)?),
            )
        }
        None => (None, None),
    };
    let pf = api.pf_statement(from, to, s.group).map_err(e)?;
    let esi = api.esi_statement(from, to, s.group).map_err(e)?;
    let pt = api.pt_statement(from, to, s.group).map_err(e)?;
    let pf_totals = match &pf {
        Outcome::Value(rows) => PfTotals {
            employee: statement_total(
                api,
                &m,
                (StatutoryType::PfAccount, false),
                s.period,
                s.group,
                true,
            )?,
            eps: statement_total(
                api,
                &m,
                (StatutoryType::EpsAccount, true),
                s.period,
                s.group,
                rows.iter().all(|r| r.eps.is_some()),
            )?,
            epf: statement_total(
                api,
                &m,
                (StatutoryType::PfAccount, true),
                s.period,
                s.group,
                rows.iter().all(|r| r.epf.is_some()),
            )?,
        },
        Outcome::Unsupported(_) => PfTotals::default(),
    };
    let esi_ty = StatutoryType::EmployeeStateInsurance;
    let esi_totals = match &esi {
        Outcome::Value(rows) => EsiTotals {
            employee: statement_total(api, &m, (esi_ty, false), s.period, s.group, true)?,
            employer: statement_total(
                api,
                &m,
                (esi_ty, true),
                s.period,
                s.group,
                rows.iter().all(|r| r.employer_share.is_some()),
            )?,
        },
        Outcome::Unsupported(_) => EsiTotals::default(),
    };
    let pt_total = match &pt {
        Outcome::Value(_) => statement_total(
            api,
            &m,
            (StatutoryType::ProfessionalTax, false),
            s.period,
            s.group,
            true,
        )?,
        Outcome::Unsupported(_) => None,
    };
    let quarter = quarter_dates(s.quarter);
    let form_24q = api.form_24q(s.quarter).map_err(e)?;
    let tax_total = match (&form_24q, quarter) {
        (Outcome::Value(_), Some(q)) => {
            statement_total(api, &m, (StatutoryType::IncomeTax, false), q, None, true)?
        }
        (Outcome::Value(_) | Outcome::Unsupported(_), _) => None,
    };
    let form_16 = match s.form16 {
        Some(emp) => Some(api.form_16(emp).map_err(e)?),
        None => None,
    };
    let ledger = ledger_for(&posted, s.process);
    let draft = match ledger {
        Some(l) => Some(
            api.payroll_draft(&fill_for(&s, l, VoucherId(0)))
                .map_err(e)?,
        ),
        None => None,
    };
    Ok(PayrollFeed::Ready(Box::new(PayrollData {
        company,
        config,
        groups: m.groups.values().map(|g| (g.id, g.name.clone())).collect(),
        employees: m.employees.clone(),
        attendance_types: m
            .attendance_types
            .values()
            .map(|t| (t.id, t.name.clone()))
            .collect(),
        names,
        salary_months,
        sheet: api.pay_sheet(from, to, s.group).map_err(e)?,
        slip: slips.0,
        slip_year: slips.1,
        attendance: api.attendance_sheet(from, to, s.group).map_err(e)?,
        pf,
        pf_totals,
        esi,
        esi_totals,
        pt,
        pt_total,
        form_24q,
        quarter_dates: quarter,
        tax_total,
        form_16,
        ledger,
        draft,
        selection: s,
    })))
}

/// Posts the voucher the process tab shows for `selection`, drafted again with the next free
/// voucher id. Returns the posted voucher's number, or why nothing was posted.
pub(super) fn post(api: &mut Api, selection: &Selection) -> Result<String, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let posted = match api.payroll_vouchers().map_err(|e| e.to_string())? {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let ledger = ledger_for(&posted, selection.process)
        .ok_or_else(|| crate::i18n::current().t("payroll.process.no_ledger"))?;
    // The engine keeps the id a voucher is posted with, so the voucher takes the next free one.
    let next = books
        .vouchers
        .keys()
        .next_back()
        .map_or(Some(1), |id| id.0.checked_add(1))
        .ok_or_else(|| "no free voucher id is left".to_owned())?;
    let draft = match api
        .payroll_draft(&fill_for(selection, ledger, VoucherId(next)))
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(d) => d,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let result = match api
        .execute(Command::PostVoucher(draft.voucher))
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    crate::shell::submit::note_changed();
    let posted = result
        .posted
        .ok_or_else(|| "the engine did not return the posted voucher".to_owned())?;
    Ok(posted.number.unwrap_or_else(|| posted.id.0.to_string()))
}
