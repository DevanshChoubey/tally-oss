//! `ledgerly post` (round s111): groups, ledgers and vouchers written as JSON, saved together or
//! not at all by the engine and checks the app saves with (`Api::save_entries`).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::Args;
use ledgerly_api::{ENTRY_FORM, EntryFile};
use ledgerly_core::Outcome;

use crate::{EXIT_CHECK_FAILED, open_company_for_changes};

/// Arguments of `post`.
#[derive(Debug, Args)]
pub(crate) struct PostArgs {
    /// The company file.
    #[arg(required_unless_present = "format")]
    file: Option<PathBuf>,
    /// The entries, as JSON; `-` reads them from standard input, after the lines any password
    /// flag reads.
    #[arg(long, required_unless_present = "format")]
    json: Option<PathBuf>,
    /// Post a voucher that looks the same as one already in the books: it is another one. Without
    /// this such a file is refused, so that running it twice does not double the books.
    #[arg(long)]
    again: bool,
    /// Print the form of the JSON, with an example of every field, and do nothing else.
    #[arg(long)]
    format: bool,
}

/// Runs `post`.
pub(crate) fn run(args: &PostArgs) -> anyhow::Result<ExitCode> {
    if args.format {
        print!("{ENTRY_FORM}");
        return Ok(ExitCode::SUCCESS);
    }
    let (Some(file), Some(json)) = (&args.file, &args.json) else {
        bail!("give the company file and --json");
    };
    // The entries are read before the company file is opened.
    let text = if json == Path::new("-") {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .context("cannot read standard input")?;
        text
    } else {
        std::fs::read_to_string(json).with_context(|| format!("cannot read {}", json.display()))?
    };
    let entries = EntryFile::parse(&text).map_err(|why| {
        anyhow!(
            "{} is not a file of entries: {why}. `ledgerly post --format` shows the form",
            json.display()
        )
    })?;
    let mut api = open_company_for_changes(file)?;
    let saved = match api
        .save_entries(&entries, args.again)
        .context("nothing was saved")?
    {
        Outcome::Value(saved) => saved,
        Outcome::Unsupported(u) => {
            eprintln!("ledgerly: nothing was saved: {}", u.reason);
            if !args.again && u.reason.contains("it looks the same as") {
                eprintln!("ledgerly: when it is another voucher, give --again");
            }
            return Ok(ExitCode::from(EXIT_CHECK_FAILED));
        }
    };
    for name in &saved.groups {
        println!("group\t{name}");
    }
    for name in &saved.ledgers {
        println!("ledger\t{name}");
    }
    for voucher in &saved.vouchers {
        let shown = match api.saved_voucher(voucher.id) {
            Ok(Outcome::Value(shown)) => shown.type_name,
            // The voucher is saved; only its type's name cannot be shown.
            Ok(Outcome::Unsupported(_)) | Err(_) => format!("type {}", voucher.type_id.0),
        };
        println!(
            "voucher\t{shown}\t{}\t{}\tid {}",
            voucher.number.as_deref().unwrap_or("(no number)"),
            voucher.date,
            voucher.id.0
        );
    }
    for note in &saved.notes {
        eprintln!("warning: {note}");
    }
    Ok(ExitCode::SUCCESS)
}
