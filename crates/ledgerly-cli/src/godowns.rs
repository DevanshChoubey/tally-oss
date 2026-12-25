//! `ledgerly godown` (round s111): the godowns of a company and which of its GSTINs the stock in
//! each is under.
//!
//! Each registration is a distinct person (CGST Act s.25(4),
//! <https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-25), so goods moved
//! between godowns of two GSTINs are a supply. The returns read what is recorded here.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Outcome, StateCode};
use ledgerly_model::{Books, Godown, GodownPlace};

use crate::gstins::{parse_gstin, refuse};
use crate::{open_company, open_company_for_changes};

/// What to do with the company's godowns.
#[derive(Debug, Subcommand)]
pub(crate) enum GodownCmd {
    /// Print each godown, tab-separated: name, and the GSTIN its stock is under, the State it is in
    /// without a GSTIN, `third party`, or `not said`.
    List {
        /// The company file.
        file: PathBuf,
    },
    /// Record which GSTIN of the company the stock in a godown is under.
    Set(SetArgs),
}

/// Arguments of `godown set`.
#[derive(Debug, Args)]
pub(crate) struct SetArgs {
    /// The company file.
    file: PathBuf,
    /// The godown's name.
    #[arg(long)]
    name: String,
    /// What to record.
    #[command(flatten)]
    place: PlaceArgs,
}

/// Exactly one answer.
#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
struct PlaceArgs {
    /// The stock is under this GSTIN of the company.
    #[arg(long)]
    gstin: Option<String>,
    /// The company's own place in the State of this code (01 to 38, or 97), where it holds no
    /// GSTIN.
    #[arg(long)]
    state_without_gstin: Option<u8>,
    /// The place of a third party, such as a job worker.
    #[arg(long)]
    third_party: bool,
    /// Take the answer back.
    #[arg(long)]
    clear: bool,
}

impl PlaceArgs {
    fn place(&self) -> anyhow::Result<Option<GodownPlace>> {
        if let Some(gstin) = &self.gstin {
            return Ok(Some(GodownPlace::Registration(parse_gstin(gstin)?)));
        }
        if let Some(code) = self.state_without_gstin {
            let state = StateCode::new(code).context("--state-without-gstin")?;
            return Ok(Some(GodownPlace::Unregistered(state)));
        }
        Ok(self.third_party.then_some(GodownPlace::ThirdParty))
    }
}

/// Runs `godown`.
pub(crate) fn run(cmd: &GodownCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        GodownCmd::List { file } => list(file),
        GodownCmd::Set(args) => set(args),
    }
}

/// Reads the books, or says why they cannot be read.
fn books(api: &Api) -> anyhow::Result<Books> {
    match api.books().context("cannot read the books")? {
        Outcome::Value(books) => Ok(books),
        Outcome::Unsupported(u) => Err(anyhow!("{}: {}", u.what, u.reason)),
    }
}

fn list(file: &Path) -> anyhow::Result<ExitCode> {
    for g in books(&open_company(file)?)?.masters.godowns.values() {
        println!("{}\t{}", g.name, place_text(g));
    }
    Ok(ExitCode::SUCCESS)
}

fn place_text(g: &Godown) -> String {
    match &g.gst_place {
        None => "not said".to_owned(),
        Some(GodownPlace::Registration(gstin)) => gstin.to_string(),
        Some(GodownPlace::Unregistered(state)) => format!("{} without a GSTIN", state.name()),
        Some(GodownPlace::ThirdParty) => "third party".to_owned(),
    }
}

fn set(args: &SetArgs) -> anyhow::Result<ExitCode> {
    let place = args.place.place()?;
    let mut api = open_company_for_changes(&args.file)?;
    let held = books(&api)?;
    let name = args.name.trim();
    let mut godown = held
        .masters
        .godowns
        .values()
        .find(|g| g.name.eq_ignore_ascii_case(name))
        .cloned()
        .ok_or_else(|| anyhow!("no godown is named '{name}'"))?;
    godown.gst_place = place;
    let said = format!("{}\t{}", godown.name, place_text(&godown));
    match api.execute(Command::AlterGodown(godown))? {
        Outcome::Value(_) => {
            println!("{said}");
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => Ok(refuse(&u.what, &u.reason)),
    }
}
