//! What the payroll screen asks the engine, run on the worker. Every figure comes from
//! `ledgerly_api::Api`'s payroll calls; this module only gathers them, the names the screen shows
//! and the choices (period, group, employee, quarter) the reports are asked for.

use std::collections::BTreeMap;

use ledgerly_api::payroll::form138::{PendingSalaryTax, SalaryTaxPayment};
use ledgerly_api::payroll::masters::{PayrollConfig, PayrollFeatures, PayrollMasters};
use ledgerly_api::payroll::reports::{
    AttendanceSheet, EsiRow, EsiTotals, Form16, PaySheet, PaySlip, PfRow, PfTotals, PtRow,
    PtTotals, TdsRow, TdsTotals, esi_totals, pf_totals, pt_totals, tds_totals,
};
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::income_tax::TAX_YEAR;
use ledgerly_api::payroll::rules::masters::{Employee, EmployeeGroupId, EmployeeId};
use ledgerly_api::payroll::vouchers::{
    AttendanceVoucher, PayrollDraft, PayrollFill, PostedPayroll, in_group,
};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::DeductorDetails;
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, LedgerId, Outcome, VoucherId};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{ReservedGroup, Voucher};
use time::Month;

use super::pay_head_form::PayHeadBooks;
use crate::screens::tds::month_of;
use crate::screens::wire::unsupported_text;
use crate::shell::stand::draft_on_newest;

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
    /// The voucher date typed on the process tab; `None` is the last day of its month.
    pub process_date: Option<Date>,
    /// The narration typed on the process tab; empty keeps the engine's.
    pub process_narration: String,
    /// The group the process tab processes; `None` is every employee.
    pub process_group: Option<EmployeeGroupId>,
    /// The payroll ledger picked on the process tab; `None` is that of the newest posted voucher
    /// of the process.
    pub process_ledger: Option<LedgerId>,
    /// The amounts typed on the process tab for pay heads As User Defined Value.
    pub user_values: super::process_typed::Amounts,
    /// The Form 24Q quarter, 1 to 4, of the tax year.
    pub quarter: u8,
    /// The employee of Form 16.
    pub form16: Option<EmployeeId>,
}

/// Everything the screen shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayrollData {
    /// The company's name.
    pub company: String,
    /// The payroll settings; `None` while payroll statutory is off and none are recorded.
    pub config: Option<PayrollConfig>,
    /// The company features of payroll (F11).
    pub features: PayrollFeatures,
    /// What the reports below were asked for.
    pub selection: Selection,
    /// The employee groups, in id order.
    pub groups: Vec<(EmployeeGroupId, String)>,
    /// The employees, by id.
    pub employees: BTreeMap<EmployeeId, Employee>,
    /// Attendance and production type names.
    pub attendance_types: BTreeMap<ledgerly_api::payroll::rules::masters::AttendanceTypeId, String>,
    /// Every payroll master, for the Masters tab.
    pub masters: PayrollMasters,
    /// The company's TDS details, which the payroll settings show (income tax).
    pub deductor: Option<DeductorDetails>,
    /// Ledger names (a pay head is named by its ledger).
    pub names: BTreeMap<LedgerId, String>,
    /// The ledgers' names and groups and the account groups, for the pay head form.
    pub pay_head_books: PayHeadBooks,
    /// First days of the months with posted salary, oldest first.
    pub salary_months: Vec<Date>,
    /// The first day of each month with a posted salary voucher or an attendance voucher,
    /// newest first, and whether salary is posted in it (the Alt+F2 list).
    pub months: Vec<(Date, bool)>,
    /// The pay sheet.
    pub sheet: Outcome<PaySheet>,
    /// The pay slip of the selected employee for the period (`None` with no employee).
    pub slip: Option<Outcome<PaySlip>>,
    /// The same employee's slip from 1 April to the end of the period: its totals are the year
    /// to date.
    pub slip_year: Option<Outcome<PaySlip>>,
    /// The attendance sheet.
    pub attendance: AttendanceSheet,
    /// Every attendance voucher, by number (the attendance tab lists those of the period).
    pub attendance_vouchers: Vec<AttendanceVoucher>,
    /// The number a new attendance voucher would take, from the API; the save takes it again.
    pub next_attendance: u64,
    /// The PF monthly statement.
    pub pf: Outcome<Vec<PfRow>>,
    /// Its totals (`None` when the statement is refused).
    pub pf_totals: Option<PfTotals>,
    /// The ESI monthly statement.
    pub esi: Outcome<Vec<EsiRow>>,
    /// Its totals (`None` when the statement is refused).
    pub esi_totals: Option<EsiTotals>,
    /// The professional tax statement.
    pub pt: Outcome<Vec<PtRow>>,
    /// Its totals (`None` when the statement is refused).
    pub pt_totals: Option<PtTotals>,
    /// Form 24Q rows of the quarter.
    pub form_24q: Outcome<Vec<TdsRow>>,
    /// The quarter's first and last day.
    pub quarter_dates: Option<(Date, Date)>,
    /// The quarter's totals (`None` when the rows are refused).
    pub tax_totals: Option<TdsTotals>,
    /// Form 16 of the selected employee.
    pub form_16: Option<Outcome<Form16>>,
    /// Every posted salary tax payment with its challan (the tab shows the quarter's).
    pub salary_tax_payments: Outcome<Vec<SalaryTaxPayment>>,
    /// The salary tax deducted and not yet paid (the tab shows the quarter's).
    pub pending_salary_tax: Outcome<Vec<PendingSalaryTax>>,
    /// The ledgers a salary tax payment can be made from: bank accounts, by name.
    pub banks: Vec<(LedgerId, String)>,
    /// The payroll ledger of the process tab: the one picked, else that of the newest posted
    /// voucher of the process.
    pub ledger: Option<LedgerId>,
    /// The ledgers a payroll voucher can credit, by name.
    pub payroll_ledgers: Vec<(LedgerId, String)>,
    /// The employees and pay heads the process tab takes a typed amount for.
    pub typed_heads: Vec<(EmployeeId, LedgerId)>,
    /// The voucher the engine fills for the process tab, not posted (`None` with no ledger).
    pub draft: Option<Outcome<PayrollDraft>>,
}

/// What the screen has from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayrollFeed {
    /// The first answer has not come.
    Loading,
    /// "Maintain Payroll" is off (F11): nothing is worked out; every master is kept.
    NotMaintained {
        /// The company's name.
        company: String,
        /// The company features, for the F11 form.
        features: PayrollFeatures,
    },
    /// The company has no payroll settings while payroll statutory is on.
    NotSet {
        /// The company's name.
        company: String,
        /// The company's TDS details, which the settings form shows (income tax); boxed, as
        /// they are far larger than the other variants.
        deductor: Option<Box<DeductorDetails>>,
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
        process_date: None,
        process_narration: String::new(),
        process_group,
        process_ledger: None,
        user_values: BTreeMap::new(),
        quarter,
        form16,
    })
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

/// The auto-fill of the process tab for `s`, with voucher id 0 (the engine numbers it when it is
/// posted).
fn fill_for(s: &Selection, ledger: LedgerId) -> PayrollFill {
    PayrollFill {
        process: s.process,
        from: s.process_period.0,
        to: s.process_period.1,
        group: s.process_group,
        ledger,
        date: s.process_date.unwrap_or(s.process_period.1),
        id: VoucherId(0),
        user_values: s.user_values.clone(),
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
    let features = api.payroll_features().map_err(|e| e.to_string())?;
    if !features.maintain {
        return Ok(PayrollFeed::NotMaintained { company, features });
    }
    let m = api.payroll_masters().map_err(|e| e.to_string())?;
    let deductor = api
        .deductor_details(TaxKind::Tds)
        .map_err(|e| e.to_string())?;
    let config = m.config.clone();
    if config.is_none() && features.statutory_on() {
        return Ok(PayrollFeed::NotSet {
            company,
            deductor: deductor.map(Box::new),
        });
    }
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
    let bank_groups: Vec<_> = reserved_groups()
        .into_iter()
        .filter(|g| g.reserved == Some(ReservedGroup::BankAccounts))
        .map(|g| g.id)
        .collect();
    let banks = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.bank.is_some() || l.group.is_some_and(|g| bank_groups.contains(&g)))
        .map(|l| (l.id, l.name.clone()))
        .collect();
    let mut groups: Vec<(ledgerly_core::GroupId, String)> = books
        .masters
        .groups
        .values()
        .map(|g| (g.id, g.name.clone()))
        .collect();
    groups.sort_by_key(|(id, name)| (name.to_lowercase(), *id));
    let pay_head_books = PayHeadBooks {
        names: names.clone(),
        ledger_groups: books
            .masters
            .ledgers
            .values()
            .filter_map(|l| l.group.map(|g| (l.id, g)))
            .collect(),
        groups,
        statutory_off: !features.statutory_on(),
    };
    let mut salary_months: Vec<Date> = posted
        .iter()
        .filter(|p| p.record.process == Process::Salary)
        .map(|p| p.record.from)
        .collect();
    salary_months.sort();
    salary_months.dedup();
    let attendance_vouchers = api.attendance_vouchers().map_err(|e| e.to_string())?;
    let months = months(&salary_months, &attendance_vouchers);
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
    let totals = |e: ledgerly_api::ApiError| e.to_string();
    let provident = match &pf {
        Outcome::Value(rows) => Some(pf_totals(rows).map_err(totals)?),
        Outcome::Unsupported(_) => None,
    };
    let insurance = match &esi {
        Outcome::Value(rows) => Some(esi_totals(rows).map_err(totals)?),
        Outcome::Unsupported(_) => None,
    };
    let professional = match &pt {
        Outcome::Value(rows) => Some(pt_totals(rows).map_err(totals)?),
        Outcome::Unsupported(_) => None,
    };
    let quarter = quarter_dates(s.quarter);
    let form_24q = api.form_24q(s.quarter).map_err(e)?;
    let quarterly = match &form_24q {
        Outcome::Value(rows) => Some(tds_totals(rows).map_err(totals)?),
        Outcome::Unsupported(_) => None,
    };
    let form_16 = match s.form16 {
        Some(emp) => Some(api.form_16(emp).map_err(e)?),
        None => None,
    };
    let ledger = s.process_ledger.or_else(|| ledger_for(&posted, s.process));
    let payroll_ledgers = match api.payroll_ledgers().map_err(e)? {
        Outcome::Value(l) => l,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let typed_heads = match api
        .payroll_typed_heads(s.process, s.process_period, s.process_group)
        .map_err(e)?
    {
        Outcome::Value(h) => h,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let draft = match ledger {
        Some(l) => Some(
            api.payroll_draft(&fill_for(&s, l))
                .map_err(e)?
                .map(|d| PayrollDraft {
                    voucher: narrated(d.voucher, &s),
                    ..d
                }),
        ),
        None => None,
    };
    Ok(PayrollFeed::Ready(Box::new(PayrollData {
        company,
        config,
        features,
        groups: m.groups.values().map(|g| (g.id, g.name.clone())).collect(),
        employees: m.employees.clone(),
        attendance_types: m
            .attendance_types
            .values()
            .map(|t| (t.id, t.name.clone()))
            .collect(),
        masters: m.clone(),
        deductor,
        names,
        pay_head_books,
        salary_months,
        months,
        sheet: api.pay_sheet(from, to, s.group).map_err(e)?,
        slip: slips.0,
        slip_year: slips.1,
        attendance: api.attendance_sheet(from, to, s.group).map_err(e)?,
        attendance_vouchers,
        next_attendance: api.next_attendance_number().map_err(e)?,
        pf,
        pf_totals: provident,
        esi,
        esi_totals: insurance,
        pt,
        pt_totals: professional,
        form_24q,
        quarter_dates: quarter,
        tax_totals: quarterly,
        form_16,
        salary_tax_payments: api.salary_tax_payments().map_err(e)?,
        pending_salary_tax: api.pending_salary_tax().map_err(e)?,
        banks,
        ledger,
        payroll_ledgers,
        typed_heads,
        draft,
        selection: s,
    })))
}

/// Posts the voucher the process tab shows for `selection`, drafted again on the newest books;
/// nothing is posted when it is not the one `shown` any more (round s110). Returns the posted
/// voucher's number, or why nothing was posted.
pub(super) fn post(
    api: &mut Api,
    selection: &Selection,
    shown: Option<&Voucher>,
) -> Result<String, String> {
    let draft = draft_on_newest(api, shown, |api| drafted(api, selection))?;
    let result = match api
        .execute(Command::PostVoucher(draft))
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    crate::shell::submit::note_changed();
    let posted = result
        .posted
        .ok_or_else(|| "the engine did not return the posted voucher".to_owned())?;
    Ok(posted
        .number
        .map_or_else(crate::ui::format::no_number, String::from))
}

/// The voucher with the narration typed for it, when there is one.
fn narrated(mut voucher: Voucher, s: &Selection) -> Voucher {
    if !s.process_narration.is_empty() {
        voucher.narration = s.process_narration.as_str().into();
    }
    voucher
}

/// The voucher the engine fills for `selection`. Its id is 0, so the engine numbers it when it is
/// posted: only the engine knows which deleted voucher's id is still taken (round s110).
fn drafted(api: &Api, selection: &Selection) -> Result<Voucher, String> {
    let posted = match api.payroll_vouchers().map_err(|e| e.to_string())? {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let ledger = selection
        .process_ledger
        .or_else(|| ledger_for(&posted, selection.process))
        .ok_or_else(|| crate::i18n::current().t("payroll.process.no_ledger"))?;
    match api
        .payroll_draft(&fill_for(selection, ledger))
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(d) => Ok(narrated(d.voucher, selection)),
        Outcome::Unsupported(u) => Err(unsupported_text(&u)),
    }
}

/// The months of the Alt+F2 list: each month with a posted salary voucher (`salary`, first
/// days) or an attendance voucher, newest first, and whether salary is posted in it.
fn months(salary: &[Date], vouchers: &[AttendanceVoucher]) -> Vec<(Date, bool)> {
    let mut out: BTreeMap<Date, bool> = salary.iter().map(|m| (*m, true)).collect();
    for v in vouchers {
        if let Ok(first) = v.date.replace_day(1) {
            out.entry(first).or_insert(false);
        }
    }
    out.into_iter().rev().collect()
}
