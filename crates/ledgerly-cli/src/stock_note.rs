//! `ledgerly stock note` (round s27): posts a delivery note, receipt note, rejection in or
//! rejection out, the same voucher the note screen posts. The engine checks everything again when
//! it posts (tracking numbers, the party's notes, the unit, negative stock) and its refusal is
//! the message shown; nothing is posted then.
//!
//! A line is `item=NAME,qty=Q,rate=R` with optional `godown=NAME` (needed when the company has
//! more than one godown), `batch=NAME` (an existing batch of the item), `tracking=NUMBER` and
//! `order=NUMBER`. A value with a comma in it goes in double quotes, `item="Drip kit, 1 acre"`, and
//! a quote inside the quotes is written twice. A delivery or receipt note line with no `tracking` takes the note's own number,
//! as the delivery note page says ("By default the invoice number will appear"); a rejection line
//! with none carries no tracking number (Not Applicable). The amount is the quantity times the
//! rate, refused when that is not a whole number of paise (the note screen's rule).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, ValueEnum};
use ledgerly_api::Command;
use ledgerly_core::{
    Date, Decimal, Gstin, LedgerId, Outcome, Paise, Qty, Rate, RoundingRule, VoucherId,
    VoucherTypeId, round_rupees_to_paise,
};
use ledgerly_model::{
    BaseVoucherKind, Books, DeliveryPurpose, GodownAllocation, InventoryLine, LineRefs, Voucher,
    VoucherMode, VoucherStatus,
};

use crate::gstins::parse_gstin;
use crate::{EXIT_COULD_NOT_RUN, open_company_for_changes, parse_date};

/// The kind of note.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum NoteFlag {
    /// Sends goods out to a customer.
    DeliveryNote,
    /// Brings goods in from a supplier.
    ReceiptNote,
    /// Brings back goods a customer returned.
    RejectionIn,
    /// Sends goods back to a supplier.
    RejectionOut,
}

impl NoteFlag {
    fn base(self) -> BaseVoucherKind {
        match self {
            NoteFlag::DeliveryNote => BaseVoucherKind::DeliveryNote,
            NoteFlag::ReceiptNote => BaseVoucherKind::ReceiptNote,
            NoteFlag::RejectionIn => BaseVoucherKind::RejectionIn,
            NoteFlag::RejectionOut => BaseVoucherKind::RejectionOut,
        }
    }

    /// `true` for a delivery or receipt note, whose lines default to the note's own number.
    fn is_note(self) -> bool {
        match self {
            NoteFlag::DeliveryNote | NoteFlag::ReceiptNote => true,
            NoteFlag::RejectionIn | NoteFlag::RejectionOut => false,
        }
    }
}

/// What the goods of a delivery note move for: the row of GSTR-1 Table 13 its challan is in.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum PurposeFlag {
    /// Goods sent for job work (row 9).
    JobWork,
    /// Goods sent on approval for sale or return (row 10).
    OnApproval,
    /// Liquid gas whose quantity is not known at removal (row 11).
    LiquidGas,
    /// A movement that is not by way of supply and none of the above (row 12).
    Other,
}

impl PurposeFlag {
    fn purpose(self) -> DeliveryPurpose {
        match self {
            PurposeFlag::JobWork => DeliveryPurpose::JobWork,
            PurposeFlag::OnApproval => DeliveryPurpose::SupplyOnApproval,
            PurposeFlag::LiquidGas => DeliveryPurpose::LiquidGas,
            PurposeFlag::Other => DeliveryPurpose::Other,
        }
    }
}

/// Arguments of `stock note`.
#[derive(Debug, Args)]
pub(crate) struct NoteArgs {
    /// The company file.
    file: PathBuf,
    /// The kind of note.
    #[arg(long, value_enum)]
    kind: NoteFlag,
    /// The party ledger.
    #[arg(long)]
    party: String,
    /// The date (YYYY-MM-DD).
    #[arg(long)]
    date: String,
    /// A line: `item=NAME,qty=Q,rate=R[,godown=NAME][,batch=NAME][,tracking=NO][,order=NO]`.
    /// Give one `--line` per line. Put a value that has a comma in double quotes, and the whole line
    /// in single quotes for the shell: `--line 'item="Drip kit, 1 acre",qty=2,rate=150'`. Inside
    /// the quotes, write a double quote twice.
    #[arg(long = "line", required = true)]
    lines: Vec<String>,
    /// The narration.
    #[arg(long, default_value = "")]
    narration: String,
    /// With `--kind delivery-note`: what the goods move for, which is the row of GSTR-1 Table 13
    /// the note is counted in. Left out, the note is named there as left out.
    #[arg(long, value_enum)]
    purpose: Option<PurposeFlag>,
    /// With `--kind delivery-note`, in a company with several GSTINs: the one that sends the
    /// goods. Its challan takes that GSTIN's next number.
    #[arg(long)]
    gstin: Option<String>,
}

/// Runs `stock note`.
pub(crate) fn run(a: &NoteArgs) -> anyhow::Result<ExitCode> {
    let date = parse_date("--date", &a.date)?;
    let mut api = open_company_for_changes(&a.file)?;
    let books = match api.books().context("cannot read the company file")? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(refuse(&u.what, &u.reason)),
    };
    let base = a.kind.base();
    if a.purpose.is_some() && base != BaseVoucherKind::DeliveryNote {
        return Ok(refuse(
            "Purpose",
            "only a delivery note says what its goods move for",
        ));
    }
    let gstin = match sender(a, &books)? {
        Ok(gstin) => gstin,
        Err(reason) => return Ok(refuse("GSTIN", &reason)),
    };
    let Some(vtype) = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base && t.active)
    else {
        return Ok(refuse(
            "Voucher type",
            "the company has no active type of this kind",
        ));
    };
    let Some(party) = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name.eq_ignore_ascii_case(a.party.trim()))
        .map(|l| l.id)
    else {
        return Ok(refuse(
            "Party",
            &format!("there is no ledger named {}", a.party),
        ));
    };
    let own_number = if a.kind.is_note() {
        match api.next_voucher_number_of(vtype.id, date, gstin.as_ref())? {
            Outcome::Value(n) => n,
            Outcome::Unsupported(u) => return Ok(refuse(&u.what, &u.reason)),
        }
    } else {
        None
    };
    let mut lines = Vec::with_capacity(a.lines.len());
    for (i, text) in a.lines.iter().enumerate() {
        match line(&books, text, own_number.as_deref()) {
            Ok(l) => lines.push(l),
            Err(reason) => {
                return Ok(refuse(&format!("Line {}", i.saturating_add(1)), &reason));
            }
        }
    }
    let mut draft = note_voucher(vtype.id, party, date, a.narration.trim(), lines);
    draft.rare.delivery_purpose = a.purpose.map(PurposeFlag::purpose);
    draft.rare.gst_registration = gstin;
    let result = match api.execute(Command::PostVoucher(draft))? {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(refuse(&u.what, &u.reason)),
    };
    let posted = result
        .posted
        .ok_or_else(|| anyhow!("the note was not posted"))?;
    println!(
        "posted\t{}\t{}",
        posted.id.0,
        posted.number.as_deref().unwrap_or("-")
    );
    Ok(ExitCode::SUCCESS)
}

/// The GSTIN to record on the note, or why there is not one: a delivery note of a company with
/// several belongs to the one named with `--gstin`; a company with one records none.
fn sender(a: &NoteArgs, books: &Books) -> anyhow::Result<Result<Option<Gstin>, String>> {
    let given = a.gstin.as_deref().map(parse_gstin).transpose()?;
    let company = &books.company;
    let delivery = a.kind.base() == BaseVoucherKind::DeliveryNote;
    Ok(match given {
        Some(_) if !delivery => Err(
            "only a delivery note belongs to a GSTIN; the other notes are in no return".to_owned(),
        ),
        Some(gstin) if !company.registrations.iter().any(|r| r.gstin == gstin) => {
            Err(format!("{gstin} is not a GSTIN of the company"))
        }
        Some(gstin) => Ok((company.registrations.len() > 1).then_some(gstin)),
        None if delivery && company.features.gst && company.registrations.len() > 1 => Err(
            "the company has several GSTINs; give the one that sends the goods with --gstin"
                .to_owned(),
        ),
        None => Ok(None),
    })
}

/// The note to post: id 0 and no number, so the engine gives the next number of the series.
fn note_voucher(
    type_id: VoucherTypeId,
    party: LedgerId,
    date: Date,
    narration: &str,
    inventory_lines: Vec<InventoryLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(party),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: narration.to_owned().into(),
        ledger_lines: Vec::new().into(),
        inventory_lines: inventory_lines.into(),
        gst: None,
        tally: None,
    }
}

fn refuse(what: &str, reason: &str) -> ExitCode {
    eprintln!("unsupported: {what}: {reason}");
    ExitCode::from(EXIT_COULD_NOT_RUN)
}

/// A value in double quotes at the start of `text`, and what follows it: a comma is part of the
/// value and two quotes in a row are one. `None` when `text` does not start with a quote, or when
/// the quotes do not close just before a comma or the end; it is then read as it is, up to the
/// next comma, so a name such as `"A" grade pipe` needs no quoting.
fn quoted(text: &str) -> Option<(String, &str)> {
    let mut rest = text.trim_start().strip_prefix('"')?;
    let mut value = String::new();
    loop {
        let (part, after) = rest.split_once('"')?;
        value.push_str(part);
        if let Some(more) = after.strip_prefix('"') {
            value.push('"');
            rest = more;
            continue;
        }
        let after = after.trim_start();
        return (after.is_empty() || after.starts_with(',')).then_some((value, after));
    }
}

/// The `key=value` fields of a line, each key once. A value may be in double quotes
/// ([`quoted`]).
fn fields(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let mut rest = Some(text);
    while let Some(text) = rest {
        let to_comma = text.split_once(',').map_or(text, |(part, _)| part);
        let (key, value) = to_comma.split_once('=').ok_or_else(|| {
            format!(
                "'{to_comma}' is not key=value; put a value with a comma in double quotes: \
                 item=\"Drip kit, 1 acre\""
            )
        })?;
        let key = key.trim().to_ascii_lowercase();
        match key.as_str() {
            "item" | "qty" | "rate" | "godown" | "batch" | "tracking" | "order" => {}
            other => return Err(format!("unknown field '{other}'")),
        }
        let after_key = text.split_once('=').map_or("", |(_, after)| after);
        let (value, after) = quoted(after_key).unwrap_or_else(|| {
            let after = after_key.get(value.len()..).unwrap_or("");
            (value.trim().to_owned(), after)
        });
        rest = after.strip_prefix(',');
        if out.insert(key.clone(), value).is_some() {
            return Err(format!("'{key}' is given twice"));
        }
    }
    Ok(out)
}

fn decimal(name: &str, text: Option<&String>) -> Result<Decimal, String> {
    let text = text.ok_or_else(|| format!("give {name}="))?;
    let d: Decimal = text
        .parse()
        .map_err(|_| format!("{name} '{text}' is not a number"))?;
    if d.is_sign_negative() {
        return Err(format!("{name} must not be below zero"));
    }
    Ok(d)
}

/// One `--line` as an inventory line.
fn line(books: &Books, text: &str, own_number: Option<&str>) -> Result<InventoryLine, String> {
    let f = fields(text)?;
    let name = f.get("item").ok_or_else(|| "give item=".to_owned())?;
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("there is no stock item named {name}"))?;
    let qty = decimal("qty", f.get("qty"))?;
    if qty.is_zero() {
        return Err("qty must be more than zero".to_owned());
    }
    let rate = decimal("rate", f.get("rate"))?;
    let exact = qty
        .checked_mul(rate)
        .ok_or_else(|| "the amount is too large".to_owned())?;
    if exact.normalize().scale() > 2 {
        return Err("qty times rate is not a whole number of paise".to_owned());
    }
    let amount: Paise =
        round_rupees_to_paise(exact, RoundingRule::HalfUpToPaise).map_err(|e| e.to_string())?;
    let godown = if let Some(g) = f.get("godown") {
        books
            .masters
            .godowns
            .values()
            .find(|d| d.name.eq_ignore_ascii_case(g))
            .map(|d| d.id)
            .ok_or_else(|| format!("there is no godown named {g}"))?
    } else {
        let mut all = books.masters.godowns.keys();
        match (all.next(), all.next()) {
            (Some(only), None) => *only,
            (Some(_), Some(_)) => {
                return Err("the company has several godowns: give godown=".to_owned());
            }
            (None, _) => return Err("the company has no godown".to_owned()),
        }
    };
    let batch = match f.get("batch") {
        Some(b) => Some(
            books
                .masters
                .batches
                .values()
                .find(|x| x.item == item.id && x.name.eq_ignore_ascii_case(b))
                .map(|x| x.id)
                .ok_or_else(|| format!("'{}' has no batch named {b}", item.name))?,
        ),
        None if item.batches_enabled => {
            return Err(format!("'{}' is kept in batches: give batch=", item.name));
        }
        None => None,
    };
    let tracking = match f.get("tracking") {
        Some(t) => Some(t.clone()),
        None => own_number.map(str::to_owned),
    };
    Ok(InventoryLine {
        refs: LineRefs {
            side: None,
            tracking,
            order: f.get("order").cloned(),
            ..LineRefs::default()
        },
        item: item.id,
        qty: Qty(qty),
        unit: item.unit,
        rate: Rate(rate),
        discount_percent: None,
        amount,
        ledger: None,
        godowns: vec![GodownAllocation {
            godown,
            batch,
            qty: Qty(qty),
            amount,
        }],
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

    use super::fields;

    fn value(text: &str, key: &str) -> String {
        fields(text).unwrap().remove(key).unwrap()
    }

    // provenance: derived from the rule in the help text of `--line`.
    #[test]
    fn a_quoted_value_keeps_its_commas_and_quotes() {
        let line = r#"item="Drip kit, 1 acre" , qty=2,rate=150"#;
        assert_eq!(value(line, "item"), "Drip kit, 1 acre");
        assert_eq!(value(line, "qty"), "2");
        assert_eq!(value(line, "rate"), "150");
        assert_eq!(
            value(r#"item="Pipe, 2"" bore""#, "item"),
            r#"Pipe, 2" bore"#
        );
        assert_eq!(value("qty=1,godown=\"\"", "godown"), "");
    }

    #[test]
    fn values_without_quoting_read_as_before() {
        let line = r#"ITEM = Pipe 2" x 6 m ,qty=1,order=SO=1"#;
        assert_eq!(value(line, "item"), r#"Pipe 2" x 6 m"#);
        assert_eq!(value(line, "order"), "SO=1");
        assert_eq!(
            value(r#"item="A" grade pipe,qty=1"#, "item"),
            r#""A" grade pipe"#
        );
    }

    #[test]
    fn a_line_that_cannot_be_read_says_why() {
        let why = fields("item=Drip kit, 1 acre,qty=2").unwrap_err();
        assert!(
            why.contains("' 1 acre'") && why.contains("double quotes"),
            "{why}"
        );
        assert!(fields("item=A,item=B").unwrap_err().contains("twice"));
        assert!(fields("colour=red").unwrap_err().contains("colour"));
        assert!(fields("item=A,").is_err());
    }
}
