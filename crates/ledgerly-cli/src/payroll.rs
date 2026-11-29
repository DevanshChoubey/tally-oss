//! `ledgerly payroll ...`: payroll masters (round s26).
//!
//! Every figure comes from the API; this module only reads input and formats output. Masters are
//! given as JSON files in the shape `ledgerly payroll masters --json` prints, so every field the
//! product records can be set from the command line.

use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::payroll::masters::{PayrollConfig, PayrollMasters};
use ledgerly_api::payroll::rules::masters::{
    AttendanceType, Employee, EmployeeGroup, PayHead, SalaryDetails, SalaryOwner,
};
use ledgerly_core::{Decimal, Outcome, Rate};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes};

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
    }
}

/// Every master as one JSON document.
fn masters_json(m: &PayrollMasters) -> anyhow::Result<String> {
    let doc = serde_json::json!({
        "config": m.config,
        "groups": m.groups.values().collect::<Vec<_>>(),
        "employees": m.employees.values().collect::<Vec<_>>(),
        "attendance_types": m.attendance_types.values().collect::<Vec<_>>(),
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
    for h in m.pay_heads.values() {
        println!(
            "payroll.pay_head.{}\tpay head\t{}\t{}",
            h.ledger.0,
            h.kind.label(),
            h.statutory.map_or("", |s| s.label())
        );
    }
    for d in &m.salary {
        let owner = match d.owner {
            SalaryOwner::Employee(e) => format!("employee {}", e.0),
            SalaryOwner::Group(g) => format!("group {}", g.0),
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
    serde_json::from_str(&text)
        .map_err(|e| anyhow!("{} is not a valid master: {e}", path.display()))
}

fn put(a: &PutArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company_for_changes(&a.file)?;
    let out = match a.kind {
        KindFlag::Group => api.put_employee_group(&read_json::<EmployeeGroup>(&a.json)?)?,
        KindFlag::Employee => api.put_employee(&read_json::<Employee>(&a.json)?)?,
        KindFlag::AttendanceType => {
            api.put_attendance_type(&read_json::<AttendanceType>(&a.json)?)?
        }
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
    take!(api.set_payroll_config(&PayrollConfig {
        pf_rate: Rate(rate),
        pf_establishment: a.pf_establishment.clone(),
        esi_employer_code: a.esi_employer_code.clone(),
        pt_registration: a.pt_registration.clone(),
    })?);
    println!("payroll settings saved");
    Ok(ExitCode::SUCCESS)
}
