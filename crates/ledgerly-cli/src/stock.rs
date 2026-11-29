//! `ledgerly stock ...`: the bills pending list of delivery and receipt notes, and the stock held
//! per godown and batch for a physical count, the order outstandings, and the listed price of an
//! item at a price level (round s25).
//!
//! Every figure comes from the API; this module only formats it. Output is tab-separated text.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::anyhow;
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::{PriceSource, TrackingSide};
use ledgerly_core::{Decimal, Outcome, Qty};

use crate::{EXIT_COULD_NOT_RUN, open_company, parse_date};

/// The `stock` subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum StockCmd {
    /// Tracking numbers of delivery or receipt notes not yet fully billed, as on a date.
    Pending(PendingArgs),
    /// The quantity held per item, godown and batch on a date: the book side of a physical count.
    Held(HeldArgs),
    /// Sales or purchase orders not yet fully delivered or billed, as on a date.
    Orders(PendingArgs),
    /// The selling rate and discount of an item on a date for a quantity: from the price list of
    /// the price level when it covers the line, otherwise the standard selling price.
    Price(PriceArgs),
}

/// Arguments of `stock price`.
#[derive(Debug, Args)]
pub(crate) struct PriceArgs {
    /// The company file.
    file: PathBuf,
    /// The stock item's name.
    #[arg(long)]
    item: String,
    /// The price level; without it, the standard selling price.
    #[arg(long)]
    level: Option<String>,
    /// The date (YYYY-MM-DD).
    #[arg(long)]
    on: String,
    /// The quantity, in the item's unit.
    #[arg(long)]
    qty: String,
}

/// Arguments of `stock held`.
#[derive(Debug, Args)]
pub(crate) struct HeldArgs {
    /// The company file.
    file: PathBuf,
    /// The date (YYYY-MM-DD).
    #[arg(long)]
    on: String,
}

/// The sales or purchase side of the list.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum SideFlag {
    /// Delivery notes, rejections in and sales invoices.
    Sales,
    /// Receipt notes, rejections out and purchase invoices.
    Purchase,
}

/// Arguments of `stock pending`.
#[derive(Debug, Args)]
pub(crate) struct PendingArgs {
    /// The company file.
    file: PathBuf,
    /// The sales or the purchase side.
    #[arg(long, value_enum)]
    side: SideFlag,
    /// The report date (YYYY-MM-DD).
    #[arg(long)]
    on: String,
}

/// Runs one `stock` subcommand.
pub(crate) fn run(cmd: &StockCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        StockCmd::Pending(a) => pending(a),
        StockCmd::Held(a) => held(a),
        StockCmd::Orders(a) => orders(a),
        StockCmd::Price(a) => price(a),
    }
}

/// A quantity without trailing zeros.
fn qty(q: Qty) -> String {
    q.0.normalize().to_string()
}

fn pending(a: &PendingArgs) -> anyhow::Result<ExitCode> {
    let on = parse_date("--on", &a.on)?;
    let api = open_company(&a.file)?;
    let (side, label) = match a.side {
        SideFlag::Sales => (TrackingSide::Sales, "sales"),
        SideFlag::Purchase => (TrackingSide::Purchase, "purchase"),
    };
    let books = match api.books()? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let rows = match api.tracking_pending(side, on)? {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let mut lines = Vec::with_capacity(rows.len());
    for r in &rows {
        let party = books
            .masters
            .ledgers
            .get(&r.party)
            .map(|l| l.name.as_str())
            .ok_or_else(|| anyhow!("ledger id {} is not in the masters", r.party.0))?;
        let item = books
            .masters
            .stock_items
            .get(&r.item)
            .map(|i| i.name.as_str())
            .ok_or_else(|| anyhow!("stock item id {} is not in the masters", r.item.0))?;
        lines.push(format!(
            "{}\t{party}\t{item}\t{}\t{}\t{}\t{}",
            r.tracking,
            r.first_date,
            qty(r.noted),
            qty(r.billed),
            qty(r.pending)
        ));
    }
    println!("side\t{label}");
    println!("as on\t{on}");
    println!("tracking\tparty\titem\tfirst date\tnoted\tbilled\tpending");
    for l in &lines {
        println!("{l}");
    }
    Ok(ExitCode::SUCCESS)
}

fn held(a: &HeldArgs) -> anyhow::Result<ExitCode> {
    let on = parse_date("--on", &a.on)?;
    let api = open_company(&a.file)?;
    let books = match api.books()? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let rows = match api.stock_positions(on)? {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let m = &books.masters;
    let mut lines = Vec::with_capacity(rows.len());
    for r in &rows {
        let item = m
            .stock_items
            .get(&r.item)
            .map(|i| i.name.as_str())
            .ok_or_else(|| anyhow!("stock item id {} is not in the masters", r.item.0))?;
        let godown = m
            .godowns
            .get(&r.godown)
            .map(|g| g.name.as_str())
            .ok_or_else(|| anyhow!("godown id {} is not in the masters", r.godown.0))?;
        let batch = match r.batch {
            None => "",
            Some(b) => m
                .batches
                .get(&b)
                .map(|x| x.name.as_str())
                .ok_or_else(|| anyhow!("batch id {} is not in the masters", b.0))?,
        };
        lines.push(format!("{item}\t{godown}\t{batch}\t{}", qty(r.qty)));
    }
    println!("as on\t{on}");
    println!("item\tgodown\tbatch\tbook");
    for l in &lines {
        println!("{l}");
    }
    Ok(ExitCode::SUCCESS)
}

fn orders(a: &PendingArgs) -> anyhow::Result<ExitCode> {
    let on = parse_date("--on", &a.on)?;
    let api = open_company(&a.file)?;
    let (side, label) = match a.side {
        SideFlag::Sales => (TrackingSide::Sales, "sales"),
        SideFlag::Purchase => (TrackingSide::Purchase, "purchase"),
    };
    let books = match api.books()? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let rows = match api.order_outstanding(side, on)? {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let mut lines = Vec::with_capacity(rows.len());
    for r in &rows {
        let party = books
            .masters
            .ledgers
            .get(&r.party)
            .map(|l| l.name.as_str())
            .ok_or_else(|| anyhow!("ledger id {} is not in the masters", r.party.0))?;
        let item = books
            .masters
            .stock_items
            .get(&r.item)
            .map(|i| i.name.as_str())
            .ok_or_else(|| anyhow!("stock item id {} is not in the masters", r.item.0))?;
        let due = r.due.map_or_else(String::new, |d| d.to_string());
        lines.push(format!(
            "{}\t{party}\t{item}\t{}\t{due}\t{}\t{}\t{}",
            r.order,
            r.order_date,
            qty(r.ordered),
            qty(r.fulfilled),
            qty(r.pending)
        ));
    }
    println!("side\t{label}");
    println!("as on\t{on}");
    println!("order\tparty\titem\tdate\tdue on\tordered\tdone\tpending");
    for l in &lines {
        println!("{l}");
    }
    Ok(ExitCode::SUCCESS)
}

fn price(a: &PriceArgs) -> anyhow::Result<ExitCode> {
    let on = parse_date("--on", &a.on)?;
    let units: Decimal = a
        .qty
        .parse()
        .map_err(|e| anyhow!("--qty {}: not a number ({e})", a.qty))?;
    let api = open_company(&a.file)?;
    let books = match api.books()? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let wanted = a.item.trim();
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| anyhow!("no stock item is named '{wanted}'"))?;
    let level = a.level.as_deref().map(str::trim);
    let listed = match api.price_for(item.id, level, on, Qty(units))? {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let Some(p) = listed else {
        eprintln!(
            "no listed price for {} at level '{}' on {on} for quantity {}, and no standard \
             selling price",
            item.name,
            level.unwrap_or(""),
            qty(Qty(units))
        );
        return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
    };
    println!("item\t{}", item.name);
    println!("level\t{}", level.unwrap_or(""));
    println!("as on\t{on}");
    println!("quantity\t{}", qty(Qty(units)));
    println!("rate\t{}", p.rate.0.normalize());
    println!(
        "discount %\t{}",
        p.discount_percent
            .map_or_else(String::new, |d| d.0.normalize().to_string())
    );
    match p.source {
        PriceSource::PriceList => println!("list from\t{}", p.applicable_from),
        PriceSource::StandardPrice => println!("standard price from\t{}", p.applicable_from),
    }
    Ok(ExitCode::SUCCESS)
}
