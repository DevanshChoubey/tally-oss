//! `ledgerly create-company` (round s111): a new company file, made as the setup screen makes it
//! (`ledgerly_api::NewCompany`, `Api::create_company`).

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::{Args, ValueEnum};
use ledgerly_api::{Api, GstFiling, NewCompany};
use ledgerly_core::{Clock, FinancialYear, Outcome, StateCode};
use ledgerly_model::{EntityKind, Features};

use crate::{EXIT_COULD_NOT_RUN, parse_date};

/// The company's type.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Kind {
    Company,
    Llp,
    Partnership,
    Proprietorship,
    Other,
}

/// How often the company files GSTR-1 and GSTR-3B.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Filing {
    Monthly,
    Quarterly,
}

/// Arguments of `create-company`.
#[derive(Debug, Args)]
pub(crate) struct CreateCompanyArgs {
    /// The new company file. It must not exist.
    file: PathBuf,
    /// The company's name.
    #[arg(long)]
    name: String,
    /// The GST code of the company's state (27 for Maharashtra).
    #[arg(long)]
    state: u8,
    /// The day the books begin (YYYY-MM-DD). The financial year is the one, from 1 April, that
    /// holds it.
    #[arg(long)]
    books_begin: String,
    /// The company's type.
    #[arg(long, value_enum, default_value = "proprietorship")]
    kind: Kind,
    /// The city, the first line of the address.
    #[arg(long, default_value = "")]
    city: String,
    /// The GSTIN of a regular taxpayer; it must begin with the state's code. A composition taxpayer
    /// is set up in the app, or with `ledgerly gst-type`.
    #[arg(long, default_value = "")]
    gstin: String,
    /// How often the company files its GST returns.
    #[arg(long, value_enum, default_value = "monthly")]
    gst_filing: Filing,
    /// Do not keep stock items.
    #[arg(long)]
    no_inventory: bool,
    /// Do not keep balances bill by bill.
    #[arg(long)]
    no_bill_wise: bool,
    /// Keep cost centres.
    #[arg(long)]
    cost_centres: bool,
}

/// Runs `create-company`.
pub(crate) fn run(args: &CreateCompanyArgs) -> anyhow::Result<ExitCode> {
    if args.file.exists() {
        bail!(
            "{} already exists; give a new file name",
            args.file.display()
        );
    }
    let state = StateCode::new(args.state).map_err(|e| anyhow!("--state: {e}"))?;
    let books_begin = parse_date("--books-begin", &args.books_begin)?;
    let year = FinancialYear::containing(books_begin)
        .map_err(|e| anyhow!("--books-begin is not in a financial year ({e})"))?;
    // The features the setup screen starts with.
    let features = Features {
        inventory: !args.no_inventory,
        bill_wise: !args.no_bill_wise,
        cost_centres: args.cost_centres,
        gst: true,
        bank_reconciliation: true,
        ..Features::default()
    };
    let company = NewCompany {
        name: &args.name,
        kind: match args.kind {
            Kind::Company => EntityKind::Company,
            Kind::Llp => EntityKind::Llp,
            Kind::Partnership => EntityKind::Partnership,
            Kind::Proprietorship => EntityKind::Proprietorship,
            Kind::Other => EntityKind::Other,
        },
        city: &args.city,
        gstin: &args.gstin,
        state,
        fy_start: year.start,
        books_begin,
        features,
    }
    .build()?;
    let made = Api::create_company(&args.file, &company, Clock::System)
        .with_context(|| format!("cannot create {}", args.file.display()))?;
    let mut api = match made {
        Outcome::Value(api) => api,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    println!("Created {}: {}", args.file.display(), company.name);
    println!("Books begin {books_begin}, financial year {}", year.label());
    let filing = match args.gst_filing {
        Filing::Monthly => GstFiling::Monthly,
        Filing::Quarterly => GstFiling::Quarterly,
    };
    // The company is made: what follows is a setting of it, and says so when it is not kept.
    let kept = api
        .set_gst_filing(filing)
        .context("the company was created, but its GST filing frequency was not saved")?;
    if let Outcome::Unsupported(u) = kept {
        eprintln!(
            "ledgerly: the company was created, but its GST filing frequency was not saved: {}: {}",
            u.what, u.reason
        );
        return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
    }
    Ok(ExitCode::SUCCESS)
}
