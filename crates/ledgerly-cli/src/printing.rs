//! `ledgerly invoice-printing` and `ledgerly print-voucher` (round s110): what the company prints on its invoices besides the
//! figures, kept in the company file, and a voucher's print as a PDF. Nothing prints until it is
//! set.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand};
use ledgerly_api::{Api, CopyLabel, PrintSetup, copy_choices};
use ledgerly_core::Outcome;
use ledgerly_model::{Books, Voucher};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, write_atomic};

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
    /// Set the logo printed at the head of a document, or take it away.
    Logo {
        /// The company file.
        file: PathBuf,
        /// A PNG file of at most 100 KB and 2000 by 2000 pixels; it is copied into the company
        /// file.
        #[arg(long, required_unless_present = "clear", conflicts_with = "clear")]
        set: Option<PathBuf>,
        /// Take the logo away.
        #[arg(long)]
        clear: bool,
    },
}

/// The fields `invoice-printing set` changes.
#[derive(Debug, Args)]
#[group(required = true, multiple = true, id = "change")]
pub(crate) struct ChangeArgs {
    /// The terms or declaration at the foot of a tax invoice and a proforma invoice; "" prints
    /// none.
    #[arg(long)]
    terms: Option<String>,
    /// The bank ledger, by name, whose account number and IFSC print on a tax invoice and a
    /// proforma invoice; "" prints none.
    #[arg(long)]
    bank: Option<String>,
    /// The words under the space for a signature, such as a name; "" prints "Authorised
    /// signatory" on an invoice, a note and a challan.
    #[arg(long)]
    signatory: Option<String>,
    /// Whether every tax invoice that is no e-invoice prints the declaration of rule 46(s) of the
    /// CGST Rules, "true" or "false": for a company above the e-invoicing turnover that need not
    /// issue e-invoices. A sale e-invoicing does not cover prints it by itself once the date
    /// e-invoicing applies from is set.
    #[arg(long)]
    declaration: Option<bool>,
}

/// Arguments of `print-voucher`.
#[derive(Debug, Args)]
pub(crate) struct PrintVoucherArgs {
    /// The company file.
    file: PathBuf,
    /// The voucher, by its number.
    #[arg(long)]
    voucher: String,
    /// The voucher type, by name, when vouchers of several types have the number.
    #[arg(long = "type")]
    voucher_type: Option<String>,
    /// Mark a copy for each of these: recipient, transporter and supplier for a tax invoice
    /// (recipient and supplier when it is for services only); consignee, transporter and consigner
    /// for a delivery challan, which has all three when this is left out. Without this a tax invoice that has no IRN
    /// marks its first copy as the original, and a second and a third as the rule names them.
    /// Comma-separated; "none" prints without a mark.
    #[arg(long, value_delimiter = ',')]
    copies_for: Vec<String>,
    /// How many times the file holds the document.
    #[arg(long, default_value_t = 1)]
    copies: u8,
    /// Print a receipt that takes an advance as a receipt voucher (CGST Rules, rule 50), and a
    /// payment set against an advance as a refund voucher (rule 51).
    #[arg(long)]
    advance_voucher: bool,
    /// The PDF to write. Written whole or not at all.
    #[arg(long)]
    out: PathBuf,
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

/// The books, or why they cannot be read.
fn books(api: &Api) -> anyhow::Result<Books> {
    match api.books().context("cannot read the books")? {
        Outcome::Value(b) => Ok(b),
        Outcome::Unsupported(u) => Err(anyhow!("{}: {}", u.what, u.reason)),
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
    let bank = match s.bank {
        None => "none".to_owned(),
        Some(id) => books(api)?
            .masters
            .ledgers
            .get(&id)
            .map_or_else(|| "not in the books".to_owned(), |l| l.name.clone()),
    };
    println!("Bank account: {bank}");
    println!(
        "Signatory: {}",
        if s.signatory.is_empty() {
            "Authorised signatory"
        } else {
            &s.signatory
        }
    );
    println!(
        "Declaration of rule 46(s) on every tax invoice: {}",
        if s.declaration { "yes" } else { "no" }
    );
    match api.invoice_logo().context("cannot read the logo")? {
        Outcome::Value(None) => println!("Logo: none"),
        Outcome::Value(Some(l)) => println!("Logo: {} by {} pixels", l.width(), l.height()),
        Outcome::Unsupported(u) => println!("Logo: {}", u.reason),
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
            if let Some(name) = &args.change.bank {
                new.bank = if name.is_empty() {
                    None
                } else {
                    let id = books(&api)?
                        .masters
                        .ledgers
                        .values()
                        .find(|l| l.name.eq_ignore_ascii_case(name))
                        .map(|l| l.id);
                    Some(id.ok_or_else(|| anyhow!("there is no ledger named {name}"))?)
                };
            }
            if let Some(signatory) = &args.change.signatory {
                new.signatory.clone_from(signatory);
            }
            if let Some(declaration) = args.change.declaration {
                new.declaration = declaration;
            }
            let out = api
                .set_invoice_settings(&new)
                .context("cannot store what the company prints")?;
            Ok(finish(out))
        }
        InvoicePrintingCmd::Logo { file, set, .. } => {
            let mut api = open_company_for_changes(file)?;
            let out = match set {
                Some(path) => api.set_invoice_logo_file(path),
                None => api.set_invoice_logo(None),
            };
            Ok(finish(out.context("cannot store the logo")?))
        }
    }
}

/// The voucher `args` names.
fn voucher_named<'a>(books: &'a Books, args: &PrintVoucherArgs) -> anyhow::Result<&'a Voucher> {
    let of_type = |v: &Voucher| {
        args.voucher_type.as_deref().is_none_or(|name| {
            books
                .masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.name.eq_ignore_ascii_case(name))
        })
    };
    let mut found = books
        .vouchers
        .values()
        .filter(|v| v.number.as_deref() == Some(args.voucher.as_str()) && of_type(v));
    let first = found
        .next()
        .ok_or_else(|| anyhow!("there is no voucher numbered {}", args.voucher))?;
    if found.next().is_some() {
        return Err(anyhow!(
            "several vouchers are numbered {}; name the type with --type",
            args.voucher
        ));
    }
    Ok(first)
}

/// The copies `asked` for: `None` when nothing was asked, no mark for "none".
fn copy_labels(
    asked: &[String],
    choices: &[(CopyLabel, bool)],
) -> anyhow::Result<Option<Vec<CopyLabel>>> {
    if asked.is_empty() {
        return Ok(None);
    }
    if asked.iter().all(|a| a == "none") {
        return Ok(Some(Vec::new()));
    }
    asked
        .iter()
        .map(|word| {
            let label = choices.iter().find(|(l, _)| l.whose() == word.trim());
            label.map(|(l, _)| *l).ok_or_else(|| {
                let have: Vec<&str> = choices.iter().map(|(l, _)| l.whose()).collect();
                if have.is_empty() {
                    anyhow!("--copies-for: this voucher has no marked copies")
                } else {
                    anyhow!(
                        "--copies-for: this voucher has no copy for {word}; it has {}",
                        have.join(", ")
                    )
                }
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()
        .map(Some)
}

/// Runs `print-voucher`.
pub(crate) fn run_print(args: &PrintVoucherArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&args.file)?;
    let books = books(&api)?;
    let voucher = voucher_named(&books, args)?;
    let setup = PrintSetup {
        copies: args.copies,
        advance_voucher: args.advance_voucher,
        copy_labels: copy_labels(&args.copies_for, &copy_choices(&books, voucher))?,
        ..PrintSetup::default()
    };
    match api
        .print_voucher_document_with(voucher.id, &setup)
        .context("cannot print the voucher")?
    {
        Outcome::Value(doc) => {
            write_atomic(&args.out, &doc.pdf)?;
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}
