//! `ledgerly rcm ...`: the recipient's invoice and the payment vouchers of a reverse-charge
//! purchase (round s89), the same as the voucher screen's card offers.
//!
//! Vouchers are named by their number. Every command opens an existing company file. `status` only
//! reads; `invoice`, `payment` and `withdraw` write one audited setting each, and the two that
//! issue write the document as a PDF to `--out`.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use clap::{Args, Subcommand};
use ledgerly_api::{Api, PrintSetup, RcmDocStatus, RcmWithdrawn};
use ledgerly_core::{Date, Outcome, VoucherId};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date, write_atomic};

/// The `rcm` subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum RcmCmd {
    /// Show the documents of a reverse-charge purchase: what was issued, withdrawn or is due.
    Status(StatusArgs),
    /// Issue the recipient's invoice of a purchase and write it as a PDF.
    Invoice(InvoiceArgs),
    /// Issue the payment voucher of one payment of a purchase and write it as a PDF.
    Payment(PaymentArgs),
    /// Withdraw a document issued by mistake. It is kept, and its number is never used again.
    Withdraw(WithdrawArgs),
}

/// The purchase a command is about.
#[derive(Debug, Args)]
pub(crate) struct PurchaseArgs {
    /// The company file.
    file: PathBuf,
    /// The purchase voucher's number.
    #[arg(long)]
    purchase: String,
}

/// Arguments of `rcm status`.
#[derive(Debug, Args)]
pub(crate) struct StatusArgs {
    #[command(flatten)]
    target: PurchaseArgs,
}

/// Arguments of `rcm invoice`.
#[derive(Debug, Args)]
pub(crate) struct InvoiceArgs {
    #[command(flatten)]
    target: PurchaseArgs,
    /// The serial number (at most 16 characters: letters, digits, - and /).
    #[arg(long)]
    serial: String,
    /// The date of issue (YYYY-MM-DD).
    #[arg(long)]
    date: String,
    /// The day the supply was received (YYYY-MM-DD).
    #[arg(long)]
    received: String,
    /// Where to write the PDF.
    #[arg(long)]
    out: PathBuf,
}

/// Arguments of `rcm payment`.
#[derive(Debug, Args)]
pub(crate) struct PaymentArgs {
    #[command(flatten)]
    target: PurchaseArgs,
    /// The payment voucher's number.
    #[arg(long)]
    payment: String,
    /// The serial number (at most 16 characters: letters, digits, - and /).
    #[arg(long)]
    serial: String,
    /// Where to write the PDF.
    #[arg(long)]
    out: PathBuf,
}

/// Arguments of `rcm withdraw`.
#[derive(Debug, Args)]
pub(crate) struct WithdrawArgs {
    #[command(flatten)]
    target: PurchaseArgs,
    /// The payment voucher's number, to withdraw that payment's voucher; without it the
    /// recipient's invoice is withdrawn.
    #[arg(long)]
    payment: Option<String>,
    /// Why it is withdrawn.
    #[arg(long)]
    reason: String,
    /// The day it is withdrawn (YYYY-MM-DD).
    #[arg(long)]
    date: String,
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

fn purchase_id(api: &Api, number: &str) -> anyhow::Result<Outcome<VoucherId>> {
    api.rcm_voucher_by_number(true, number)
        .context("cannot read the vouchers")
}

fn payment_id(api: &Api, number: &str) -> anyhow::Result<Outcome<VoucherId>> {
    api.rcm_voucher_by_number(false, number)
        .context("cannot read the vouchers")
}

fn day(d: Date) -> String {
    format!("{:02}-{:02}-{}", d.day(), u8::from(d.month()), d.year())
}

/// What one document stands at, in words.
fn print_doc(label: &str, doc: &RcmDocStatus) {
    for gone in &doc.withdrawn {
        println!("{label}: withdrawn {}", withdrawn_text(gone));
    }
    if let Some(issued) = &doc.issued {
        println!(
            "{label}: issued {} dated {}",
            issued.serial,
            day(issued.issued_on)
        );
        if let Some(why) = &doc.altered {
            println!("{label}: not shown, {why}");
        }
    } else if let Some(why) = &doc.refusal {
        println!("{label}: cannot be issued, {why}");
    } else {
        match &doc.next_serial {
            Some(next) => println!("{label}: due; the next number is {next}"),
            None => println!("{label}: due"),
        }
    }
}

fn withdrawn_text(w: &RcmWithdrawn) -> String {
    format!(
        "{} dated {} on {}: {}",
        w.serial,
        day(w.issued_on),
        day(w.withdrawn_on),
        w.reason
    )
}

fn status(a: &StatusArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&a.target.file)?;
    let id = take!(purchase_id(&api, &a.target.purchase)?);
    let card = api
        .rcm_card_status(id)
        .context("cannot read the documents")?;
    print_doc("Recipient's invoice", &card.self_invoice);
    for p in &card.payments {
        let number = p.number.clone().unwrap_or_else(|| p.payment.0.to_string());
        let paid = p
            .part
            .map(|amount| {
                format!(
                    ", {} toward this purchase",
                    ledgerly_core::format::format_inr(amount)
                )
            })
            .unwrap_or_default();
        let label = format!(
            "Payment voucher of payment {number} ({}){paid}",
            day(p.date)
        );
        print_doc(&label, &p.status);
    }
    if let Some(why) = &card.no_payment {
        println!("Payment voucher: {why}");
    }
    Ok(ExitCode::SUCCESS)
}

fn invoice(a: &InvoiceArgs) -> anyhow::Result<ExitCode> {
    let issued_on = parse_date("--date", &a.date)?;
    let received = parse_date("--received", &a.received)?;
    let mut api = open_company_for_changes(&a.target.file)?;
    let id = take!(purchase_id(&api, &a.target.purchase)?);
    let doc = take!(api.issue_rcm_self_invoice(
        id,
        &a.serial,
        issued_on,
        received,
        &PrintSetup::default()
    )?);
    write_atomic(&a.out, &doc.pdf)?;
    println!("Issued the recipient's invoice {}.", a.serial);
    Ok(ExitCode::SUCCESS)
}

fn payment(a: &PaymentArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company_for_changes(&a.target.file)?;
    let purchase = take!(purchase_id(&api, &a.target.purchase)?);
    let paid = take!(payment_id(&api, &a.payment)?);
    let doc =
        take!(api.issue_rcm_payment_voucher(purchase, paid, &a.serial, &PrintSetup::default())?);
    write_atomic(&a.out, &doc.pdf)?;
    println!("Issued the payment voucher {}.", a.serial);
    Ok(ExitCode::SUCCESS)
}

fn withdraw(a: &WithdrawArgs) -> anyhow::Result<ExitCode> {
    let on = parse_date("--date", &a.date)?;
    let mut api = open_company_for_changes(&a.target.file)?;
    let purchase = take!(purchase_id(&api, &a.target.purchase)?);
    let gone = match &a.payment {
        None => take!(api.withdraw_rcm_self_invoice(purchase, &a.reason, on)?),
        Some(number) => {
            let paid = take!(payment_id(&api, number)?);
            take!(api.withdraw_rcm_payment_voucher(purchase, paid, &a.reason, on)?)
        }
    };
    println!("Withdrew {}; its number is never used again.", gone.serial);
    Ok(ExitCode::SUCCESS)
}

/// Runs one `rcm` command.
///
/// # Errors
/// Any failure that stops the command from running.
pub(crate) fn run(cmd: &RcmCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        RcmCmd::Status(a) => status(a),
        RcmCmd::Invoice(a) => invoice(a),
        RcmCmd::Payment(a) => payment(a),
        RcmCmd::Withdraw(a) => withdraw(a),
    }
}
