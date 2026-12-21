//! `ledgerly party-docs` (round s110): statements of account, payment reminders and balance
//! confirmations as PDFs in a folder, for the parties named or for every customer or supplier,
//! and the company's wording of each letter. The letters are `ledgerly_api`'s, the same ones the
//! screen makes; nothing is sent.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::{
    Api, PartyDocKind, PartyDocParty, PartyDocRequest, PartyDocWording, PartyDocsRun,
    PartyDocsStop, PartySide,
};
use ledgerly_core::{CancelToken, LedgerId, Outcome, Period};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// What to make.
#[derive(Debug, Subcommand)]
pub(crate) enum PartyDocsCmd {
    /// Statement of account for a period: opening balance, each voucher with the running balance,
    /// closing balance, as in the ledger report.
    Statement {
        /// The company file.
        file: PathBuf,
        /// First day of the period (YYYY-MM-DD).
        #[arg(long)]
        from: String,
        /// Last day of the period (YYYY-MM-DD).
        #[arg(long)]
        to: String,
        /// Who gets one, and where the PDFs go.
        #[command(flatten)]
        parties: PartyArgs,
    },
    /// Payment reminder: the bills due on or before a date and not paid, with days overdue and
    /// ageing, as in the bills receivable report. Customers only.
    Reminder {
        /// The company file.
        file: PathBuf,
        /// The date (YYYY-MM-DD).
        #[arg(long)]
        as_of: String,
        /// Who gets one, and where the PDFs go.
        #[command(flatten)]
        parties: PartyArgs,
    },
    /// Balance confirmation letter as at the end of a date.
    Confirmation {
        /// The company file.
        file: PathBuf,
        /// The date (YYYY-MM-DD).
        #[arg(long)]
        as_of: String,
        /// Who gets one, and where the PDFs go.
        #[command(flatten)]
        parties: PartyArgs,
    },
    /// The company's wording of a letter: the text above and under the figures.
    Wording {
        /// What to do.
        #[command(subcommand)]
        what: WordingCmd,
    },
}

/// Who gets a letter, and where the files go.
#[derive(Debug, Args)]
pub(crate) struct PartyArgs {
    /// A party's ledger name; may be given more than once.
    #[arg(long = "party", value_name = "NAME", required_unless_present_any = ["all_customers", "all_suppliers"])]
    parties: Vec<String>,
    /// Every ledger under Sundry Debtors.
    #[arg(long)]
    all_customers: bool,
    /// Every ledger under Sundry Creditors.
    #[arg(long)]
    all_suppliers: bool,
    /// The folder to write into; it must exist. No file already there is replaced.
    #[arg(long)]
    out_dir: PathBuf,
}

/// A letter, by the name the command line uses.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum LetterArg {
    /// Statement of account.
    Statement,
    /// Payment reminder.
    Reminder,
    /// Balance confirmation.
    Confirmation,
}

impl From<LetterArg> for PartyDocKind {
    fn from(letter: LetterArg) -> Self {
        match letter {
            LetterArg::Statement => Self::Statement,
            LetterArg::Reminder => Self::Reminder,
            LetterArg::Confirmation => Self::Confirmation,
        }
    }
}

/// What to do with a wording.
#[derive(Debug, Subcommand)]
pub(crate) enum WordingCmd {
    /// Print the wording in force as JSON, in the form `set` reads.
    Show {
        /// The company file.
        file: PathBuf,
        /// The letter.
        letter: LetterArg,
    },
    /// Store a wording from a JSON file with the texts `before` and `after`; `{party}`,
    /// `{company}` and the letter's other names in braces are filled in for each party.
    Set {
        /// The company file.
        file: PathBuf,
        /// The letter.
        letter: LetterArg,
        /// The JSON file, or `-` for standard input.
        #[arg(long)]
        from_file: PathBuf,
    },
    /// Go back to the built-in wording.
    Clear {
        /// The company file.
        file: PathBuf,
        /// The letter.
        letter: LetterArg,
    },
}

/// Runs `party-docs`.
pub(crate) fn run(cmd: &PartyDocsCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        PartyDocsCmd::Statement {
            file,
            from,
            to,
            parties,
        } => {
            let period = Period::new(parse_date("--from", from)?, parse_date("--to", to)?)
                .context("--from is after --to")?;
            write(file, &PartyDocRequest::Statement(period), parties)
        }
        PartyDocsCmd::Reminder {
            file,
            as_of,
            parties,
        } => {
            let on = parse_date("--as-of", as_of)?;
            write(file, &PartyDocRequest::Reminder(on), parties)
        }
        PartyDocsCmd::Confirmation {
            file,
            as_of,
            parties,
        } => {
            let on = parse_date("--as-of", as_of)?;
            write(file, &PartyDocRequest::Confirmation(on), parties)
        }
        PartyDocsCmd::Wording { what } => wording(what),
    }
}

fn unsupported(what: &str, reason: &str) -> ExitCode {
    eprintln!("unsupported: {what}: {reason}");
    ExitCode::from(EXIT_COULD_NOT_RUN)
}

/// The ledgers `args` names, those named one by one first.
fn chosen(all: &[PartyDocParty], args: &PartyArgs) -> anyhow::Result<Vec<LedgerId>> {
    let mut out = Vec::new();
    for name in &args.parties {
        let Some(party) = all.iter().find(|p| p.name.eq_ignore_ascii_case(name)) else {
            bail!("there is no customer or supplier named {name}");
        };
        out.push(party.ledger);
    }
    out.extend(
        all.iter()
            .filter(|p| match p.side {
                PartySide::Customer => args.all_customers,
                PartySide::Supplier => args.all_suppliers,
            })
            .map(|p| p.ledger),
    );
    Ok(out)
}

fn write(file: &Path, request: &PartyDocRequest, args: &PartyArgs) -> anyhow::Result<ExitCode> {
    let api: Api = open_company(file)?;
    let all = match api.party_doc_parties().context("cannot read the parties")? {
        Outcome::Value(all) => all,
        Outcome::Unsupported(u) => return Ok(unsupported(&u.what, &u.reason)),
    };
    let parties = chosen(&all, args)?;
    let run = api
        .write_party_docs(
            &parties,
            request,
            &args.out_dir,
            &CancelToken::new(),
            &mut |_, _| {},
        )
        .context("cannot make the letters")?;
    match run {
        Outcome::Value(run) => Ok(print_run(&run)),
        Outcome::Unsupported(u) => Ok(unsupported(&u.what, &u.reason)),
    }
}

/// Prints one line a party (tab-separated: `written` or `skipped`, the party, the file or the
/// reason) and the counts.
fn print_run(run: &PartyDocsRun) -> ExitCode {
    for w in &run.written {
        println!("written\t{}\t{}", w.party, w.path.display());
    }
    for s in &run.skipped {
        println!("skipped\t{}\t{}", s.party, s.reason);
    }
    println!(
        "{} written, {} skipped",
        run.written.len(),
        run.skipped.len()
    );
    match &run.stopped {
        None => ExitCode::SUCCESS,
        Some(PartyDocsStop::Cancelled { left }) => {
            eprintln!("cancelled; {left} not done");
            ExitCode::from(EXIT_COULD_NOT_RUN)
        }
        Some(PartyDocsStop::WriteFailed {
            party,
            reason,
            left,
        }) => {
            eprintln!("cannot write the PDF for {party}: {reason}; {left} not done");
            ExitCode::from(EXIT_COULD_NOT_RUN)
        }
    }
}

fn wording(cmd: &WordingCmd) -> anyhow::Result<ExitCode> {
    let (mut api, kind, new) = match cmd {
        WordingCmd::Show { file, letter } => {
            let shown = open_company(file)?
                .party_doc_wording((*letter).into())
                .context("cannot read the wording")?;
            println!(
                "{}",
                serde_json::to_string_pretty(&shown).context("cannot print the wording")?
            );
            return Ok(ExitCode::SUCCESS);
        }
        WordingCmd::Set {
            file,
            letter,
            from_file,
        } => {
            let new = read_wording(from_file)?;
            (
                open_company_for_changes(file)?,
                PartyDocKind::from(*letter),
                Some(new),
            )
        }
        WordingCmd::Clear { file, letter } => (
            open_company_for_changes(file)?,
            PartyDocKind::from(*letter),
            None,
        ),
    };
    match api
        .set_party_doc_wording(kind, new.as_ref())
        .context("cannot store the wording")?
    {
        Outcome::Value(()) => Ok(ExitCode::SUCCESS),
        Outcome::Unsupported(u) => Ok(unsupported(&u.what, &u.reason)),
    }
}

fn read_wording(path: &Path) -> anyhow::Result<PartyDocWording> {
    let text = if path == Path::new("-") {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .context("cannot read standard input")?;
        text
    } else {
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?
    };
    serde_json::from_str(&text).map_err(|e| anyhow!("{} is not a wording: {e}", path.display()))
}
