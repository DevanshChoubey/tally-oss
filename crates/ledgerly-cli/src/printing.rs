//! `ledgerly invoice-printing` (round s110): what the company prints on its invoices besides the
//! figures, kept in the company file. Nothing prints until it is set.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use clap::{Args, Subcommand};
use ledgerly_api::Api;
use ledgerly_core::Outcome;

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes};

/// What to do with what the company prints.
#[derive(Debug, Subcommand)]
pub(crate) enum InvoicePrintingCmd {
    /// Show what the company prints on its invoices.
    Show {
        /// The company file.
        file: PathBuf,
    },
    /// Change what the company prints on its invoices; an option left out stays as it is.
    Set(SetArgs),
}

/// Arguments of `invoice-printing set`.
#[derive(Debug, Args)]
#[group(required = true, multiple = true, id = "change")]
pub(crate) struct ChangeArgs {
    /// The terms or declaration at the foot of a tax invoice and a proforma invoice; "" prints
    /// none.
    #[arg(long)]
    terms: Option<String>,
}

/// Arguments of `invoice-printing set`.
#[derive(Debug, Args)]
pub(crate) struct SetArgs {
    /// The company file.
    file: PathBuf,
    #[command(flatten)]
    change: ChangeArgs,
}

fn finish(out: Outcome<()>) -> ExitCode {
    match out {
        Outcome::Value(()) => ExitCode::SUCCESS,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            ExitCode::from(EXIT_COULD_NOT_RUN)
        }
    }
}

/// Prints what is set, one field after another.
fn show(api: &Api) -> anyhow::Result<()> {
    let s = api
        .invoice_settings()
        .context("cannot read what the company prints")?;
    if s.terms.is_empty() {
        println!("Terms: none");
    } else {
        println!("Terms:\n{}", s.terms);
    }
    Ok(())
}

/// Runs `invoice-printing`.
pub(crate) fn run_settings(cmd: &InvoicePrintingCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        InvoicePrintingCmd::Show { file } => {
            show(&open_company(file)?)?;
            Ok(ExitCode::SUCCESS)
        }
        InvoicePrintingCmd::Set(args) => {
            let mut api = open_company_for_changes(&args.file)?;
            let mut new = api
                .invoice_settings()
                .context("cannot read what the company prints")?;
            if let Some(terms) = &args.change.terms {
                new.terms.clone_from(terms);
            }
            let out = api
                .set_invoice_settings(&new)
                .context("cannot store what the company prints")?;
            Ok(finish(out))
        }
    }
}
