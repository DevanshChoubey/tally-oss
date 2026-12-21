//! `ledgerly stock ...`: the bills pending list of delivery and receipt notes, and the stock held
//! per godown and batch for a physical count, the order outstandings, and the listed price of an
//! item at a price level, and an item's bill of materials with the manufacturing journal's
//! amounts (round s25); pre-closing a row of the order outstandings (round s27).
//!
//! Every figure comes from the API; this module only formats it. Output is tab-separated text.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::anyhow;
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::security::{Action, ReportFacility};
use ledgerly_api::{AdditionalCost, BomLineKind, PrecloseRequest, PriceSource, TrackingSide};
use ledgerly_core::{Decimal, Outcome, Paise, Qty, Rate, round_rupees_to_paise};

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
    /// An item's bill of materials scaled to a quantity made; with a rate for each component, the
    /// manufacturing journal's Effective Cost and the amount and rate of each item made.
    Bom(BomArgs),
    /// Pre-close a row of the order outstandings: keep a Pre-Close Quantity and its reason on the
    /// order's line, closed on a date (round s27).
    Preclose(PrecloseArgs),
    /// What a voucher that would take stock below zero does: print it, or set it with --set.
    Policy(PolicyArgs),
    /// Post a delivery note, receipt note, rejection in or rejection out (round s27).
    Note(crate::stock_note::NoteArgs),
}

/// Arguments of `stock policy`.
#[derive(Debug, Args)]
pub(crate) struct PolicyArgs {
    /// The company file.
    file: PathBuf,
    /// The new choice.
    #[arg(long, value_enum)]
    set: Option<PolicyFlag>,
}

/// What a voucher that would take stock below zero does.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum PolicyFlag {
    /// A screen asks once and the voucher may be saved; this command saves it and warns.
    Ask,
    /// The voucher is not saved. An import still brings it in and names it.
    Refuse,
    /// The voucher is saved and nothing is said.
    Allow,
}

/// Runs `stock policy`.
fn policy(a: &PolicyArgs) -> anyhow::Result<ExitCode> {
    use ledgerly_model::NegativeStockPolicy::{Allow, Block, Warn};
    let mut api = if a.set.is_some() {
        crate::open_company_for_changes(&a.file)?
    } else {
        open_company(&a.file)?
    };
    if let Some(set) = a.set {
        api.set_stock_policy(match set {
            PolicyFlag::Ask => Warn,
            PolicyFlag::Refuse => Block,
            PolicyFlag::Allow => Allow,
        })?;
    }
    println!(
        "{}",
        match api.stock_policy()? {
            Warn => "ask",
            Block => "refuse",
            Allow => "allow",
        }
    );
    Ok(ExitCode::SUCCESS)
}

/// Arguments of `stock preclose`.
#[derive(Debug, Args)]
pub(crate) struct PrecloseArgs {
    /// The company file.
    file: PathBuf,
    /// The sales or the purchase side.
    #[arg(long, value_enum)]
    side: SideFlag,
    /// The Order No.
    #[arg(long)]
    order: String,
    /// The order's party ledger.
    #[arg(long)]
    party: String,
    /// The stock item.
    #[arg(long)]
    item: String,
    /// The Pre-Close Quantity, in the item's unit.
    #[arg(long)]
    qty: String,
    /// The Reason for Pre-Close.
    #[arg(long)]
    reason: String,
    /// The Closed on date (YYYY-MM-DD).
    #[arg(long)]
    on: String,
}

/// Arguments of `stock bom`.
#[derive(Debug, Args)]
pub(crate) struct BomArgs {
    /// The company file.
    file: PathBuf,
    /// The item made (the Name of Product).
    #[arg(long)]
    item: String,
    /// The Name of BOM.
    #[arg(long)]
    bom: String,
    /// The quantity made, in the item's unit.
    #[arg(long)]
    qty: String,
    /// A component's rate, as `ITEM=RATE`; give one per component to work out the journal.
    #[arg(long = "rate")]
    rates: Vec<String>,
    /// An additional cost, as `LEDGER=AMOUNT` (added to the Effective Cost, posted to no ledger).
    #[arg(long = "additional")]
    additional: Vec<String>,
    /// The godown the product is made into (needed when the company has several).
    #[arg(long)]
    godown: Option<String>,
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
        StockCmd::Bom(a) => bom(a),
        StockCmd::Preclose(a) => preclose(a),
        StockCmd::Policy(a) => policy(a),
        StockCmd::Note(a) => crate::stock_note::run(a),
    }
}

/// A quantity without trailing zeros.
fn qty(q: Qty) -> String {
    q.0.normalize().to_string()
}

fn pending(a: &PendingArgs) -> anyhow::Result<ExitCode> {
    let on = parse_date("--on", &a.on)?;
    let api = open_company(&a.file)?;
    api.allow_report(ReportFacility::StockSummary, Action::Print)?;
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
    api.allow_report(ReportFacility::StockSummary, Action::Print)?;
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
    api.allow_report(ReportFacility::StockSummary, Action::Print)?;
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
            "{}\t{party}\t{item}\t{}\t{due}\t{}\t{}\t{}\t{}\t{}",
            r.order,
            r.order_date,
            qty(r.ordered),
            qty(r.fulfilled),
            qty(r.pending),
            qty(r.preclosed),
            r.reasons.join("; ")
        ));
    }
    println!("side\t{label}");
    println!("as on\t{on}");
    println!("order\tparty\titem\tdate\tdue on\tordered\tdone\tpending\tpre-closed\treason");
    for l in &lines {
        println!("{l}");
    }
    Ok(ExitCode::SUCCESS)
}

fn preclose(a: &PrecloseArgs) -> anyhow::Result<ExitCode> {
    let on = parse_date("--on", &a.on)?;
    let units: Decimal = a
        .qty
        .parse()
        .map_err(|e| anyhow!("--qty {}: not a number ({e})", a.qty))?;
    let side = match a.side {
        SideFlag::Sales => TrackingSide::Sales,
        SideFlag::Purchase => TrackingSide::Purchase,
    };
    let mut api = open_company(&a.file)?;
    let books = match api.books()? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let party = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == a.party.trim())
        .map(|l| l.id)
        .ok_or_else(|| anyhow!("--party {}: no such ledger", a.party))?;
    let (item, item_name) = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name == a.item.trim())
        .map(|i| (i.id, i.name.clone()))
        .ok_or_else(|| anyhow!("--item {}: no such stock item", a.item))?;
    let pick = PrecloseRequest {
        order: a.order.trim().to_owned(),
        party,
        item,
        qty: Qty(units),
        reason: a.reason.clone(),
    };
    match api.preclose_orders(side, &[pick], on)? {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    }
    println!(
        "pre-closed\t{}\t{item_name}\t{}\t{on}",
        a.order.trim(),
        qty(Qty(units))
    );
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

/// `NAME=NUMBER`, split at the last `=`.
fn pair<'a>(flag: &str, text: &'a str) -> anyhow::Result<(&'a str, Decimal)> {
    let (name, value) = text
        .rsplit_once('=')
        .ok_or_else(|| anyhow!("{flag} {text}: write it as NAME=NUMBER"))?;
    let number: Decimal = value
        .trim()
        .parse()
        .map_err(|e| anyhow!("{flag} {text}: not a number ({e})"))?;
    Ok((name.trim(), number))
}

/// The line type as the BOM names it.
fn kind_label(kind: BomLineKind) -> (&'static str, String) {
    match kind {
        BomLineKind::Component => ("Component", String::new()),
        BomLineKind::CoProduct { cost_percent } => {
            ("Co-Product", cost_percent.0.normalize().to_string())
        }
        BomLineKind::ByProduct { cost_percent } => {
            ("By-Product", cost_percent.0.normalize().to_string())
        }
        BomLineKind::Scrap { cost_percent } => ("Scrap", cost_percent.0.normalize().to_string()),
    }
}

fn unsupported(u: &ledgerly_core::Unsupported) -> ExitCode {
    eprintln!("unsupported: {}: {}", u.what, u.reason);
    ExitCode::from(EXIT_COULD_NOT_RUN)
}

#[allow(
    clippy::too_many_lines,
    reason = "reads the flags, prints the fill, then the worked-out journal, in output order"
)]
fn bom(a: &BomArgs) -> anyhow::Result<ExitCode> {
    let units: Decimal = a
        .qty
        .parse()
        .map_err(|e| anyhow!("--qty {}: not a number ({e})", a.qty))?;
    let api = open_company(&a.file)?;
    let books = match api.books()? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(unsupported(&u)),
    };
    let item_named = |name: &str| {
        books
            .masters
            .stock_items
            .values()
            .find(|i| i.name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| anyhow!("no stock item is named '{}'", name.trim()))
    };
    let item = item_named(&a.item)?;
    let fills = match api.bom_fill(item.id, &a.bom, Qty(units))? {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => return Ok(unsupported(&u)),
    };
    let name_of = |id| {
        books
            .masters
            .stock_items
            .get(&id)
            .map_or_else(String::new, |i| i.name.clone())
    };
    println!("item\t{}", item.name);
    println!("bom\t{}", a.bom.trim());
    println!("quantity\t{}", qty(Qty(units)));
    println!("line\titem\tgodown\ttype\tquantity\trate %");
    for (i, f) in fills.iter().enumerate() {
        let godown = books
            .masters
            .godowns
            .get(&f.godown)
            .map_or_else(String::new, |g| g.name.clone());
        let (label, percent) = kind_label(f.kind);
        println!(
            "{}\t{}\t{godown}\t{label}\t{}\t{percent}",
            i.saturating_add(1),
            name_of(f.item),
            qty(f.qty)
        );
    }
    if a.rates.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let mut rates = std::collections::BTreeMap::new();
    for r in &a.rates {
        let (name, rate) = pair("--rate", r)?;
        rates.insert(item_named(name)?.id, Rate(rate));
    }
    let mut additional = Vec::new();
    for x in &a.additional {
        let (name, rupees) = pair("--additional", x)?;
        let ledger = books
            .masters
            .ledgers
            .values()
            .find(|l| l.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| anyhow!("no ledger is named '{name}'"))?;
        if rupees.normalize().scale() > 2 {
            return Err(anyhow!("--additional {x}: more than two decimal places"));
        }
        let amount: Paise =
            round_rupees_to_paise(rupees, ledgerly_core::RoundingRule::HalfUpToPaise)
                .map_err(|e| anyhow!("--additional {x}: {e}"))?;
        additional.push(AdditionalCost {
            ledger: ledger.id,
            amount,
        });
    }
    let godown = match &a.godown {
        None => None,
        Some(name) => Some(
            books
                .masters
                .godowns
                .values()
                .find(|g| g.name.eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| anyhow!("no godown is named '{}'", name.trim()))?
                .id,
        ),
    };
    // The date does not enter the amounts worked out here; nothing is posted.
    let date = books.company.books_begin;
    let journal =
        match api.bom_journal(item.id, &a.bom, Qty(units), godown, rates, additional, date)? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(unsupported(&u)),
        };
    let made = match api.manufacture(&journal)? {
        Outcome::Value(m) => m,
        Outcome::Unsupported(u) => return Ok(unsupported(&u)),
    };
    println!(
        "cost of components\t{}",
        made.cost_of_components.to_rupees()
    );
    println!("additional cost\t{}", made.additional_cost.to_rupees());
    println!("effective cost\t{}", made.effective_cost.to_rupees());
    println!("made\titem\tquantity\trate\tamount");
    for l in made
        .voucher
        .inventory_lines
        .iter()
        .filter(|l| l.refs.side == Some(ledgerly_api::JournalSide::Destination))
    {
        println!(
            "{}\t{}\t{}\t{}",
            name_of(l.item),
            qty(l.qty),
            l.rate.0.normalize(),
            l.amount.to_rupees()
        );
    }
    Ok(ExitCode::SUCCESS)
}
