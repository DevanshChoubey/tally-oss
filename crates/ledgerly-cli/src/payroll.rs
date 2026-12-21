//! `ledgerly payroll ...`: payroll masters, attendance vouchers, payroll vouchers and payroll
//! reports (round s26).
//!
//! Every figure comes from the API; this module only reads input and formats output. Masters are
//! given as JSON files in the shape `ledgerly payroll masters --json` prints, so every field the
//! product records can be set from the command line. A date may be written `"YYYY-MM-DD"`.

use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use std::collections::BTreeMap;

use ledgerly_api::payroll::form138::{Form138Options, SalaryChallanDetails};
use ledgerly_api::payroll::masters::{PayrollConfig, PayrollMasters, PayrollRegistrations};
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    AttendanceType, AttendanceTypeId, Employee, EmployeeGroup, EmployeeGroupId, EmployeeId,
    PayHead, PayrollUnit, SalaryDetails, SalaryOwner,
};
use ledgerly_api::payroll::vouchers::{
    AttendanceFill, AttendanceVoucher, FillOrder, PayrollFill, PayrollRecord,
};
use ledgerly_api::security::{Action, ReportFacility};
use ledgerly_api::{Books, Command};
use ledgerly_core::{Clock, Decimal, Outcome, Rate, RoundingRule, round_rupees_to_paise};
use ledgerly_core::{DrCr, LedgerId, Paise, VoucherId};

use crate::tds::YesNo;
use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// The `payroll` subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum PayrollCmd {
    /// List the payroll masters (tab-separated), or print them all as JSON with `--json`.
    Masters(MastersArgs),
    /// Create or alter one master from a JSON file.
    Put(PutArgs),
    /// Remove one master by its key (as `masters` prints it).
    Remove(RemoveArgs),
    /// Set the company's payroll settings.
    Config(ConfigArgs),
    /// Save an attendance voucher from a JSON file, or by auto-fill for a group.
    Attendance(AttendanceArgs),
    /// Work a payroll voucher by auto-fill, print it, and post it with `--post`.
    Process(ProcessArgs),
    /// Print a payroll report as JSON.
    Report(ReportArgs),
    /// Post a payment depositing the salary tax pending on payroll vouchers of a period.
    SalaryTaxPay(SalaryTaxPayArgs),
    /// Enter the challan counterfoil on a salary tax payment.
    SalaryChallan(SalaryChallanArgs),
    /// List the salary tax payments with their challans.
    SalaryChallans(SalaryChallansArgs),
    /// Write the Form 138 (24Q) statement file for a quarter of 2026-27 (Q1 to Q3).
    Form138(Form138Args),
}

/// Arguments of `payroll salary-tax-pay`.
#[derive(Debug, Args)]
pub(crate) struct SalaryTaxPayArgs {
    /// The company file.
    file: PathBuf,
    /// First day of the payroll vouchers whose tax is paid (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day (YYYY-MM-DD).
    #[arg(long)]
    to: String,
    /// The bank ledger, by name.
    #[arg(long)]
    bank: String,
    /// The transaction type, number and date of a payment from a bank ledger.
    #[command(flatten)]
    instrument: crate::paid_from::InstrumentArgs,
    /// The payment date (YYYY-MM-DD).
    #[arg(long)]
    date: String,
}

/// Arguments of `payroll salary-challan`.
#[derive(Debug, Args)]
pub(crate) struct SalaryChallanArgs {
    /// The company file.
    file: PathBuf,
    /// The salary tax payment's voucher id.
    #[arg(long)]
    payment: u64,
    /// BSR code of the receiving branch (7 digits).
    #[arg(long)]
    bsr: String,
    /// Challan serial number (5 digits).
    #[arg(long)]
    challan: String,
    /// Challan date (YYYY-MM-DD).
    #[arg(long)]
    challan_date: String,
    /// Interest paid by the challan, in whole rupees, as the counterfoil shows it.
    #[arg(long)]
    interest: String,
    /// Fee paid by the challan, in whole rupees, as the counterfoil shows it.
    #[arg(long)]
    fee: String,
}

/// Arguments of `payroll salary-challans`.
#[derive(Debug, Args)]
pub(crate) struct SalaryChallansArgs {
    /// The company file.
    file: PathBuf,
}

/// Arguments of `payroll form138`.
#[derive(Debug, Args)]
pub(crate) struct Form138Args {
    /// The company file.
    file: PathBuf,
    /// The quarter of 2026-27, 1 to 3.
    #[arg(long)]
    quarter: u8,
    /// Where to write the file.
    #[arg(long)]
    out: PathBuf,
    /// Whether a regular Form 138 statement was filed for an earlier period.
    #[arg(long, value_enum)]
    earlier_regular: YesNo,
    /// The 15-digit token number of the immediately previous regular statement.
    #[arg(long)]
    previous_token: Option<String>,
    /// File sequence number.
    #[arg(long, default_value_t = 1)]
    sequence: u32,
    /// The day the file is made (YYYY-MM-DD; today when not given).
    #[arg(long)]
    date: Option<String>,
}

/// What a payroll voucher processes.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum ProcessFlag {
    /// Salary.
    Salary,
    /// The employer's PF contributions and admin charges.
    Pf,
    /// The employer's ESI contribution.
    Esi,
    /// The employer's NPS contribution.
    Nps,
}

impl ProcessFlag {
    fn process(self) -> Process {
        match self {
            ProcessFlag::Salary => Process::Salary,
            ProcessFlag::Pf => Process::PfContribution,
            ProcessFlag::Esi => Process::EsiContribution,
            ProcessFlag::Nps => Process::NpsContribution,
        }
    }
}

/// Arguments of `payroll attendance`.
#[derive(Debug, Args)]
pub(crate) struct AttendanceArgs {
    /// The company file.
    file: PathBuf,
    /// A JSON file holding the whole voucher (number, date, narration, entries).
    #[arg(long, conflicts_with_all = ["date", "attendance_type", "value", "group"])]
    json: Option<PathBuf>,
    /// Auto-fill: the voucher date.
    #[arg(long)]
    date: Option<String>,
    /// Auto-fill: the attendance or production type's id.
    #[arg(long = "type")]
    attendance_type: Option<u64>,
    /// Auto-fill: the value to fill for every employee.
    #[arg(long)]
    value: Option<String>,
    /// Auto-fill: the employee group's id (every employee when left out).
    #[arg(long)]
    group: Option<u64>,
}

/// Arguments of `payroll process`.
#[derive(Debug, Args)]
pub(crate) struct ProcessArgs {
    /// The company file.
    file: PathBuf,
    /// What to process for.
    #[arg(long, value_enum)]
    process: ProcessFlag,
    /// First day of the month (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the month (YYYY-MM-DD).
    #[arg(long)]
    to: String,
    /// The payroll ledger credited, by name.
    #[arg(long)]
    ledger: String,
    /// The voucher date (the last day of the month when left out).
    #[arg(long)]
    date: Option<String>,
    /// The employee group's id (every employee when left out).
    #[arg(long)]
    group: Option<u64>,
    /// A JSON file of typed values: `{"<employee id>": {"<pay head ledger id>": paise}}`.
    #[arg(long)]
    values: Option<PathBuf>,
    /// Post the voucher.
    #[arg(long)]
    post: bool,
}

/// A kind of payroll master.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum KindFlag {
    /// An employee group.
    Group,
    /// An employee.
    Employee,
    /// An attendance or production type.
    AttendanceType,
    /// A unit of work, which production types count in.
    Unit,
    /// A pay head (the payroll settings of a ledger).
    PayHead,
    /// Salary details effective from a date.
    Salary,
}

/// Arguments of `payroll masters`.
#[derive(Debug, Args)]
pub(crate) struct MastersArgs {
    /// The company file.
    file: PathBuf,
    /// Print every master as JSON instead of the list.
    #[arg(long)]
    json: bool,
}

/// Arguments of `payroll put`.
#[derive(Debug, Args)]
pub(crate) struct PutArgs {
    /// The company file.
    file: PathBuf,
    /// The kind of master.
    #[arg(long, value_enum)]
    kind: KindFlag,
    /// A JSON file holding the master.
    #[arg(long)]
    json: PathBuf,
}

/// Arguments of `payroll remove`.
#[derive(Debug, Args)]
pub(crate) struct RemoveArgs {
    /// The company file.
    file: PathBuf,
    /// The master's key, such as `payroll.employee.3`.
    #[arg(long)]
    key: String,
}

/// Arguments of `payroll config`.
#[derive(Debug, Args)]
pub(crate) struct ConfigArgs {
    /// The company file.
    file: PathBuf,
    /// The PF rate in per cent: 10, or 12 for notified establishments.
    #[arg(long)]
    pf_rate: String,
    /// PF establishment code.
    #[arg(long, default_value = "")]
    pf_establishment: String,
    /// ESI employer code.
    #[arg(long, default_value = "")]
    esi_employer_code: String,
    /// Professional tax registration number.
    #[arg(long, default_value = "")]
    pt_registration: String,
}

/// Prints an unsupported outcome and returns exit code 2, or passes the value on.
fn value<T>(out: Outcome<T>) -> Result<T, ExitCode> {
    match out {
        Outcome::Value(v) => Ok(v),
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Err(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

macro_rules! take {
    ($e:expr) => {
        match value($e) {
            Ok(v) => v,
            Err(code) => return Ok(code),
        }
    };
}

/// Runs one `payroll` subcommand.
pub(crate) fn run(cmd: &PayrollCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        PayrollCmd::Masters(a) => masters(a),
        PayrollCmd::Put(a) => put(a),
        PayrollCmd::Remove(a) => remove(a),
        PayrollCmd::Config(a) => config(a),
        PayrollCmd::Attendance(a) => attendance(a),
        PayrollCmd::Process(a) => process(a),
        PayrollCmd::Report(a) => report(a),
        PayrollCmd::SalaryTaxPay(a) => salary_tax_pay(a),
        PayrollCmd::SalaryChallan(a) => salary_challan(a),
        PayrollCmd::SalaryChallans(a) => salary_challans(a),
        PayrollCmd::Form138(a) => form138(a),
    }
}

/// Rupees with at most two places, as paise; never negative.
fn parse_rupees(flag: &str, text: &str) -> anyhow::Result<Paise> {
    let value = Decimal::from_str(text.trim())
        .map_err(|e| anyhow!("{flag} must be a number in rupees ({e})"))?;
    if value.is_sign_negative() {
        return Err(anyhow!("{flag} must not be negative"));
    }
    if value.round_dp(2) != value {
        return Err(anyhow!("{flag} has more than two places"));
    }
    round_rupees_to_paise(value, RoundingRule::Truncate).map_err(|_| anyhow!("{flag} is too large"))
}

fn salary_tax_pay(a: &SalaryTaxPayArgs) -> anyhow::Result<ExitCode> {
    let from = parse_date("--from", &a.from)?;
    let to = parse_date("--to", &a.to)?;
    let date = parse_date("--date", &a.date)?;
    let mut api = open_company_for_changes(&a.file)?;
    let books = take!(api.books().context("cannot read the company file")?);
    let Some(bank) = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == a.bank)
        .map(|l| l.id)
    else {
        eprintln!("unsupported: Bank: no ledger is named {}", a.bank);
        return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
    };
    // Voucher ids are not assigned by the engine: the next one after the largest in use.
    let Some(next) = books
        .vouchers
        .keys()
        .map(|id| id.0)
        .max()
        .unwrap_or(0)
        .checked_add(1)
    else {
        eprintln!("unsupported: Salary tax: the company file has no free voucher id left");
        return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
    };
    let paid_from = a.instrument.paid_from(bank)?;
    let draft = take!(api.salary_tax_payment_draft(from, to, &paid_from, date, VoucherId(next))?);
    let result = take!(api.execute(Command::PostVoucher(draft))?);
    let Some(posted) = result.posted else {
        return Err(anyhow!("the payment was not posted"));
    };
    match posted.ledger_lines.iter().find(|l| l.ledger == bank) {
        Some(line) => println!("posted\t{}\t{}", posted.id.0, rupees(line.amount.amount)),
        None => println!("posted\t{}", posted.id.0),
    }
    Ok(ExitCode::SUCCESS)
}

fn salary_challan(a: &SalaryChallanArgs) -> anyhow::Result<ExitCode> {
    let details = SalaryChallanDetails {
        bsr_code: a.bsr.clone(),
        challan_number: a.challan.clone(),
        challan_date: parse_date("--challan-date", &a.challan_date)?,
        interest: parse_rupees("--interest", &a.interest)?,
        fee: parse_rupees("--fee", &a.fee)?,
    };
    let mut api = open_company_for_changes(&a.file)?;
    take!(api.set_salary_challan(VoucherId(a.payment), &details)?);
    println!("challan details saved on voucher {}", a.payment);
    Ok(ExitCode::SUCCESS)
}

fn salary_challans(a: &SalaryChallansArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&a.file)?;
    let payments = take!(api.salary_tax_payments()?);
    println!("payment\tdate\ttax\tinterest\tfee\tBSR code\tchallan\tchallan date");
    for p in &payments {
        let c = &p.challan;
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            p.payment.0,
            p.date,
            rupees(p.amount),
            rupees(c.interest),
            rupees(c.fee),
            c.bsr_code.as_deref().unwrap_or("-"),
            c.challan_number.as_deref().unwrap_or("-"),
            c.challan_date
                .map_or_else(|| "-".to_owned(), |d| d.to_string()),
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn form138(a: &Form138Args) -> anyhow::Result<ExitCode> {
    let mut api = open_company(&a.file)?;
    if let Some(d) = &a.date {
        let day = parse_date("--date", d)?;
        api.set_clock(Clock::Fixed(day.midnight().assume_utc()));
    }
    let options = Form138Options {
        sequence: a.sequence,
        earlier_regular: a.earlier_regular.yes(),
        previous_token: a.previous_token.clone(),
    };
    let f = take!(api.form_138_file(a.quarter, &options)?);
    std::fs::write(&a.out, f.text.as_bytes())
        .with_context(|| format!("cannot write {}", a.out.display()))?;
    println!("form\tForm 138");
    println!("file\t{}", a.out.display());
    println!("suggested name\t{}", f.file_name);
    for name in &f.left_out {
        println!("left out\t{name}");
    }
    Ok(ExitCode::SUCCESS)
}

/// Every master as one JSON document.
fn masters_json(m: &PayrollMasters) -> anyhow::Result<String> {
    let doc = serde_json::json!({
        "config": m.config,
        "groups": m.groups.values().collect::<Vec<_>>(),
        "employees": m.employees.values().collect::<Vec<_>>(),
        "attendance_types": m.attendance_types.values().collect::<Vec<_>>(),
        "units": m.units.values().collect::<Vec<_>>(),
        "pay_heads": m.pay_heads.values().collect::<Vec<_>>(),
        "salary": m.salary,
    });
    serde_json::to_string_pretty(&doc).context("cannot write the masters as JSON")
}

fn masters(a: &MastersArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&a.file)?;
    let m = api.payroll_masters()?;
    if a.json {
        println!("{}", masters_json(&m)?);
        return Ok(ExitCode::SUCCESS);
    }
    match &m.config {
        None => println!("config\tnot set"),
        Some(c) => println!("config\tPF rate {}%", c.pf_rate.0.normalize()),
    }
    for g in m.groups.values() {
        println!("payroll.group.{}\tgroup\t{}", g.id.0, g.name);
    }
    for e in m.employees.values() {
        println!(
            "payroll.employee.{}\temployee\t{}\t{}\tjoined {}",
            e.id.0, e.number, e.name, e.joined
        );
    }
    for t in m.attendance_types.values() {
        println!(
            "payroll.attendance_type.{}\tattendance type\t{}",
            t.id.0, t.name
        );
    }
    for u in m.units.values() {
        match &u.compound {
            None => println!(
                "payroll.unit.{}\tunit (work)\t{}\t{}\t{} decimal places",
                u.id.0, u.symbol, u.formal_name, u.decimal_places
            ),
            Some(c) => {
                let symbol = |id: ledgerly_api::payroll::rules::masters::PayrollUnitId| {
                    m.units
                        .get(&id)
                        .map_or_else(|| format!("unit {}", id.0), |p| p.symbol.clone())
                };
                println!(
                    "payroll.unit.{}\tunit (work)\tcompound\tfirst {}\tconversion {}\tsecond {}",
                    u.id.0,
                    symbol(c.first),
                    c.conversion.normalize(),
                    symbol(c.second)
                );
            }
        }
    }
    let books = take!(api.books().context("cannot read the company file")?);
    for h in m.pay_heads.values() {
        println!(
            "payroll.pay_head.{}\tpay head\t{}\t{}\t{}",
            h.ledger.0,
            ledger_name(&books, h.ledger),
            h.kind.label(),
            h.statutory.map_or("", |s| s.label())
        );
    }
    for d in &m.salary {
        let owner = match d.owner {
            SalaryOwner::Employee(e) => format!(
                "employee {} {}",
                e.0,
                m.employees.get(&e).map_or("", |x| x.name.as_str())
            ),
            SalaryOwner::Group(g) => format!(
                "group {} {}",
                g.0,
                m.groups.get(&g).map_or("", |x| x.name.as_str())
            ),
        };
        println!(
            "salary\t{owner}\tfrom {}\t{} pay heads",
            d.from,
            d.lines.len()
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn read_json<T: for<'de> serde::Deserialize<'de>>(path: &PathBuf) -> anyhow::Result<T> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut doc: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| anyhow!("{} is not valid JSON: {e}", path.display()))?;
    iso_dates(&mut doc).with_context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_value(doc)
        .map_err(|e| anyhow!("{} is not a valid master: {e}", path.display()))
}

/// The fields of the payroll masters and attendance vouchers that hold a date.
const DATE_FIELDS: [&str; 7] = [
    "date",
    "date_of_birth",
    "eps_joined",
    "from",
    "joined",
    "relieved",
    "resigned",
];

/// Turns each date written as `"YYYY-MM-DD"` into the `[year, day of the year]` the masters are
/// stored with, which stays accepted. Only the fields that hold a date are looked at.
fn iso_dates(value: &mut serde_json::Value) -> anyhow::Result<()> {
    match value {
        serde_json::Value::Array(items) => items.iter_mut().try_for_each(iso_dates),
        serde_json::Value::Object(fields) => {
            for (name, field) in fields.iter_mut() {
                let day = field
                    .as_str()
                    .filter(|_| DATE_FIELDS.contains(&name.as_str()))
                    .map(|text| parse_date(name, text))
                    .transpose()?;
                match day {
                    Some(day) => *field = serde_json::json!([day.year(), day.ordinal()]),
                    None => iso_dates(field)?,
                }
            }
            Ok(())
        }
        serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::String(_) => Ok(()),
    }
}

fn put(a: &PutArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company_for_changes(&a.file)?;
    let out = match a.kind {
        KindFlag::Group => api.put_employee_group(&read_json::<EmployeeGroup>(&a.json)?)?,
        KindFlag::Employee => api.put_employee(&read_json::<Employee>(&a.json)?)?,
        KindFlag::AttendanceType => {
            api.put_attendance_type(&read_json::<AttendanceType>(&a.json)?)?
        }
        KindFlag::Unit => api.put_payroll_unit(&read_json::<PayrollUnit>(&a.json)?)?,
        KindFlag::PayHead => api.put_pay_head(&read_json::<PayHead>(&a.json)?)?,
        KindFlag::Salary => api.put_salary_details(&read_json::<SalaryDetails>(&a.json)?)?,
    };
    take!(out);
    println!("saved");
    Ok(ExitCode::SUCCESS)
}

fn remove(a: &RemoveArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company_for_changes(&a.file)?;
    take!(api.remove_payroll_master(&a.key)?);
    println!("removed {}", a.key);
    Ok(ExitCode::SUCCESS)
}

fn config(a: &ConfigArgs) -> anyhow::Result<ExitCode> {
    let rate =
        Decimal::from_str(&a.pf_rate).map_err(|e| anyhow!("--pf-rate must be a number ({e})"))?;
    let mut api = open_company_for_changes(&a.file)?;
    // The other registrations are not flags: the ones recorded (in the app) are kept.
    let registrations = api
        .payroll_masters()?
        .config
        .map_or_else(PayrollRegistrations::default, |c| c.registrations);
    take!(api.set_payroll_config(&PayrollConfig {
        pf_rate: Rate(rate),
        pf_establishment: a.pf_establishment.clone(),
        esi_employer_code: a.esi_employer_code.clone(),
        pt_registration: a.pt_registration.clone(),
        registrations,
    })?);
    println!("payroll settings saved");
    Ok(ExitCode::SUCCESS)
}

fn attendance(a: &AttendanceArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company_for_changes(&a.file)?;
    let voucher = if let Some(path) = &a.json {
        read_json::<AttendanceVoucher>(path)?
    } else {
        let (Some(date), Some(ty), Some(v)) = (&a.date, a.attendance_type, &a.value) else {
            return Err(anyhow!(
                "give --json, or --date, --type and --value for the auto-fill"
            ));
        };
        let date = parse_date("--date", date)?;
        let value = Decimal::from_str(v).map_err(|e| anyhow!("--value must be a number ({e})"))?;
        let entries = take!(api.attendance_autofill(&AttendanceFill {
            date,
            group: a.group.map(EmployeeGroupId),
            attendance_type: AttendanceTypeId(ty),
            value,
            order: FillOrder::EmployeeName,
        })?);
        AttendanceVoucher {
            number: api.next_attendance_number()?,
            date,
            narration: String::new(),
            entries,
        }
    };
    take!(api.put_attendance_voucher(&voucher)?);
    println!(
        "attendance voucher {} saved\t{} entries",
        voucher.number,
        voucher.entries.len()
    );
    Ok(ExitCode::SUCCESS)
}

fn rupees(p: Paise) -> String {
    format!("{:.2}", p.to_rupees())
}

fn ledger_name(books: &Books, id: LedgerId) -> String {
    books
        .masters
        .ledgers
        .get(&id)
        .map_or_else(|| format!("ledger {}", id.0), |l| l.name.clone())
}

/// Typed values from a JSON file: `{"<employee id>": {"<pay head ledger id>": paise}}`.
fn read_values(
    values: Option<&PathBuf>,
) -> anyhow::Result<BTreeMap<EmployeeId, BTreeMap<LedgerId, Paise>>> {
    Ok(match values {
        None => BTreeMap::new(),
        Some(path) => read_json::<BTreeMap<u64, BTreeMap<u64, i64>>>(path)?
            .into_iter()
            .map(|(e, m)| {
                (
                    EmployeeId(e),
                    m.into_iter()
                        .map(|(l, p)| (LedgerId(l), Paise::new(p)))
                        .collect(),
                )
            })
            .collect(),
    })
}

/// Prints what each employee is paid, or what a contribution is for each.
fn print_workings(record: &PayrollRecord, m: &PayrollMasters, books: &Books) {
    for w in &record.workings {
        let name = m.employees.get(&w.employee).map_or("", |e| e.name.as_str());
        if record.process != Process::Salary {
            // A contribution has no net pay: each of its pay heads, with what it is worked on.
            for l in w.lines.iter().filter(|l| l.included) {
                println!(
                    "employee\t{name}\t{}\t{}\t{}",
                    ledger_name(books, l.pay_head),
                    rupees(l.amount),
                    l.working
                );
            }
            continue;
        }
        println!(
            "employee\t{name}\tearnings {}\tdeductions {}\tnet {}",
            rupees(w.earnings),
            rupees(w.deductions),
            rupees(w.net)
        );
    }
}

fn process(a: &ProcessArgs) -> anyhow::Result<ExitCode> {
    let from = parse_date("--from", &a.from)?;
    let to = parse_date("--to", &a.to)?;
    let date = a
        .date
        .as_deref()
        .map(|d| parse_date("--date", d))
        .transpose()?
        .unwrap_or(to);
    let user_values = read_values(a.values.as_ref())?;
    let mut api = open_company_for_changes(&a.file)?;
    let books = take!(api.books().context("cannot read the company file")?);
    let Some(ledger) = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == a.ledger)
        .map(|l| l.id)
    else {
        return Err(anyhow!("no ledger is named {}", a.ledger));
    };
    // Voucher ids are not assigned by the engine: the next one after the largest in use.
    let next = books
        .vouchers
        .keys()
        .map(|id| id.0)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| anyhow!("the company file has no free voucher id left"))?;
    let draft = take!(api.payroll_draft(&PayrollFill {
        process: a.process.process(),
        from,
        to,
        group: a.group.map(EmployeeGroupId),
        ledger,
        date,
        id: VoucherId(next),
        user_values,
    })?);
    let m = api.payroll_masters()?;
    print_workings(&draft.record, &m, &books);
    for e in &draft.without_salary_details {
        let name = m.employees.get(e).map_or("", |e| e.name.as_str());
        println!("left out\t{name}\tno salary details in force");
    }
    for l in &draft.voucher.ledger_lines {
        let side = match l.amount.side {
            DrCr::Dr => "Dr",
            DrCr::Cr => "Cr",
        };
        println!(
            "{side}\t{}\t{}",
            ledger_name(&books, l.ledger),
            rupees(l.amount.amount)
        );
    }
    if a.post {
        let result = take!(api.execute(Command::PostVoucher(draft.voucher))?);
        let Some(posted) = result.posted else {
            return Err(anyhow!("the payroll voucher was not posted"));
        };
        println!("posted\t{}", posted.id.0);
    }
    Ok(ExitCode::SUCCESS)
}

/// A payroll report.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum ReportFlag {
    /// One employee's pay slip, with the year to date (`--employee`).
    Slip,
    /// Employees by pay heads.
    Sheet,
    /// Employees by attendance and production types.
    Attendance,
    /// One pay head by employee (`--pay-head`).
    Statement,
    /// The PF monthly statement.
    Pf,
    /// The ESI monthly statement.
    Esi,
    /// The professional tax statement.
    Pt,
    /// Form 24Q (Form 138) data for a quarter of 2026-27 (`--quarter`).
    Form24q,
    /// Form 16 (Form 130) data for an employee and 2026-27 (`--employee`).
    Form16,
}

/// Arguments of `payroll report`.
#[derive(Debug, Args)]
pub(crate) struct ReportArgs {
    /// The company file.
    file: PathBuf,
    /// Which report.
    #[arg(long, value_enum)]
    kind: ReportFlag,
    /// First day of the period (YYYY-MM-DD).
    #[arg(long)]
    from: Option<String>,
    /// Last day of the period (YYYY-MM-DD).
    #[arg(long)]
    to: Option<String>,
    /// The employee's id.
    #[arg(long)]
    employee: Option<u64>,
    /// The employee group's id (every employee when left out).
    #[arg(long)]
    group: Option<u64>,
    /// The pay head, by ledger name.
    #[arg(long)]
    pay_head: Option<String>,
    /// The quarter, 1 to 4.
    #[arg(long)]
    quarter: Option<u8>,
}

fn print_json<T: serde::Serialize>(value: &T) -> anyhow::Result<ExitCode> {
    println!(
        "{}",
        serde_json::to_string_pretty(value).context("cannot write the report as JSON")?
    );
    Ok(ExitCode::SUCCESS)
}

fn report_period(a: &ReportArgs) -> anyhow::Result<(ledgerly_core::Date, ledgerly_core::Date)> {
    let from = a.from.as_deref().ok_or_else(|| anyhow!("give --from"))?;
    let to = a.to.as_deref().ok_or_else(|| anyhow!("give --to"))?;
    Ok((parse_date("--from", from)?, parse_date("--to", to)?))
}

fn report_employee(a: &ReportArgs) -> anyhow::Result<EmployeeId> {
    a.employee
        .map(EmployeeId)
        .ok_or_else(|| anyhow!("give --employee"))
}

fn report(a: &ReportArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&a.file)?;
    api.allow_report(ReportFacility::Payroll, Action::Print)?;
    let group = a.group.map(EmployeeGroupId);
    match a.kind {
        ReportFlag::Slip => {
            let (from, to) = report_period(a)?;
            print_json(&take!(api.pay_slip(report_employee(a)?, from, to)?))
        }
        ReportFlag::Sheet => {
            let (from, to) = report_period(a)?;
            print_json(&take!(api.pay_sheet(from, to, group)?))
        }
        ReportFlag::Attendance => {
            let (from, to) = report_period(a)?;
            print_json(&api.attendance_sheet(from, to, group)?)
        }
        ReportFlag::Statement => {
            let (from, to) = report_period(a)?;
            let name = a
                .pay_head
                .as_deref()
                .ok_or_else(|| anyhow!("give --pay-head"))?;
            let books = take!(api.books().context("cannot read the company file")?);
            let Some(ledger) = books
                .masters
                .ledgers
                .values()
                .find(|l| l.name == name)
                .map(|l| l.id)
            else {
                return Err(anyhow!("no ledger is named {name}"));
            };
            print_json(&take!(api.payroll_statement(ledger, from, to, group)?))
        }
        ReportFlag::Pf => {
            let (from, to) = report_period(a)?;
            print_json(&take!(api.pf_statement(from, to, group)?))
        }
        ReportFlag::Esi => {
            let (from, to) = report_period(a)?;
            print_json(&take!(api.esi_statement(from, to, group)?))
        }
        ReportFlag::Pt => {
            let (from, to) = report_period(a)?;
            print_json(&take!(api.pt_statement(from, to, group)?))
        }
        ReportFlag::Form24q => {
            let quarter = a.quarter.ok_or_else(|| anyhow!("give --quarter"))?;
            print_json(&take!(api.form_24q(quarter)?))
        }
        ReportFlag::Form16 => print_json(&take!(api.form_16(report_employee(a)?)?)),
    }
}
