//! Report dispatch (card W1): `ReportParams` to the report engines over the cached books.
//!
//! [`run`] names every `ReportKind` and every `AuditReportKind`, so a new kind fails to compile
//! until it is dispatched. The report engines do not value stock themselves; they take the
//! valuations as input. This module values each item with its own method (average cost, FIFO,
//! last purchase cost or standard cost) from `Books::stock_moves`, dated as each report needs.
//! When an item cannot be valued, the report is `Unsupported` and names the item.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Outcome, Period, PeriodError, StockItemId, Unsupported, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, Books, StockItem, StockMove, ValuationMethod, Voucher, VoucherStatus,
};
use ledgerly_reports::audit::{audit_report, integrity_certificate};
use ledgerly_reports::columns::{
    balance_sheet_columns, group_ledgers_columns, group_summary_columns, profit_loss_columns,
    trial_balance_columns_with_stock,
};
use ledgerly_reports::cost_centres::{cost_category_summary, cost_centre_breakup, ledger_breakup};
use ledgerly_reports::ledger::ledger_vouchers_with_stock;
use ledgerly_reports::outstanding::outstanding;
use ledgerly_reports::registers::{day_book, register};
use ledgerly_reports::stock_summary::{RefusedValuation, stock_summary_by_item};
use ledgerly_reports::valuation_columns::{
    balance_sheet_by_method, books_valued_by, profit_loss_by_method, stock_summary_by_method,
};
use ledgerly_reports::{
    AuditReportKind, ColumnSpec, Detail, Report, ReportKind, ReportParams, RowKind,
};
use ledgerly_stock::avg::{PoolAdjustment, average_cost_adjusted};
use ledgerly_stock::fifo::fifo;
use ledgerly_stock::other_methods::{
    last_purchase_cost, nothing_held, opening_valuation, standard_cost,
};
use ledgerly_stock::returns::{ItemReturns, PriceCut, value_with_returns};
use ledgerly_stock::{StockError, StockValuation};
use ledgerly_store::SqliteStore;
use ledgerly_store::check::verify_store;

use std::path::Path;

use crate::ApiError;
use crate::day_book_meta::annotate;
use crate::events::read_all;
use crate::facade::Api;

/// Runs `p` over `books`, the books `api` holds. The log is read only by the audit reports; the
/// day book reads the records about its own vouchers, and the cheque register and budgets the
/// journal `api` keeps.
///
/// # Errors
/// [`ApiError::Report`] when a report engine rejects `p`; [`ApiError::Store`] when the audit log
/// cannot be read for an audit report or the day book.
pub(crate) fn run(api: &Api, books: &Books, p: &ReportParams) -> Result<Outcome<Report>, ApiError> {
    let out = match &p.kind {
        ReportKind::TrialBalance => {
            trial_balance_columns_with_stock(books, p, &mut |day| valuations_at(books, day))?
        }
        ReportKind::BalanceSheet if p.columns == ColumnSpec::ValuationMethods => {
            balance_sheet_by_method(books, p, |method, day| {
                let valued = method.map(|m| books_valued_by(books, m));
                valuations_at(valued.as_ref().unwrap_or(books), day)
            })?
        }
        ReportKind::BalanceSheet => {
            balance_sheet_columns(books, p, |day| valuations_at(books, day))?
        }
        ReportKind::ProfitAndLoss if p.columns == ColumnSpec::ValuationMethods => {
            profit_loss_by_method(books, p, |method, period| {
                let valued = method.map(|m| books_valued_by(books, m));
                let at = valued.as_ref().unwrap_or(books);
                (
                    opening_valuations(at, period.from()),
                    valuations_at(at, period.to()),
                )
            })?
        }
        ReportKind::ProfitAndLoss => {
            // Monthly and Comparative run the report once per column (round s39). Columns that
            // touch share a valuation: one column's closing is the next one's opening.
            let mut last: Option<(Date, Outcome<Vec<StockValuation>>)> = None;
            profit_loss_columns(books, p, |period| {
                let opening = match (&last, period.from().previous_day()) {
                    (Some((date, value)), Some(day)) if *date == day => value.clone(),
                    _ => opening_valuations(books, period.from()),
                };
                let closing = valuations_at(books, period.to());
                last = Some((period.to(), closing.clone()));
                (opening, closing)
            })?
        }
        ReportKind::GroupSummary(group) => group_summary_columns(books, p, *group)?,
        ReportKind::GroupLedgers(group) => group_ledgers_columns(books, p, *group)?,
        ReportKind::LedgerVouchers(ledger) => {
            ledger_vouchers_with_stock(books, p, *ledger, &mut |day| valuations_at(books, day))?
        }
        ReportKind::DayBook => match day_book(books, p)? {
            Outcome::Value(report) if p.columns == ColumnSpec::Single => {
                let records = api.records_about(crate::day_book_meta::row_vouchers(&report))?;
                Outcome::Value(annotate(&records, books, report))
            }
            other @ (Outcome::Value(_) | Outcome::Unsupported(_)) => other,
        },
        ReportKind::Register(kind) => register(books, p, *kind)?,
        ReportKind::Outstanding { receivable } => outstanding(books, p, *receivable)?,
        ReportKind::StockSummary => stock_summary_run(books, p)?,
        ReportKind::GodownSummary => ledgerly_reports::stock_summary::godown_summary(
            books,
            p,
            &whole_valuations(books, p.period),
        )?,
        ReportKind::BatchSummary => ledgerly_reports::stock_summary::batch_summary(
            books,
            p,
            &whole_valuations(books, p.period),
        )?,
        ReportKind::CostCategorySummary => cost_category_summary(books, p)?,
        ReportKind::CostCentreBreakup(centre) => cost_centre_breakup(books, p, *centre)?,
        ReportKind::CostLedgerBreakup(ledger) => ledger_breakup(books, p, *ledger)?,
        ReportKind::ChequeRegister => {
            let ranges = crate::cheque_ranges::ranges_in(&api.journal()?)?;
            ledgerly_reports::cheque_register::cheque_register(books, p, &ranges)?
        }
        ReportKind::Analysis(kind) => crate::analysis::run(api, books, p, kind)?,
        ReportKind::Forex(_) => ledgerly_reports::forex::forex_gain_loss(books, p)?,
        ReportKind::Audit(kind) => audit(api.store(), books, kind, p)?,
    };
    Ok(out)
}

/// The stock summary; with Stock Valuation Methods (round s106) a column of closing values for
/// each method, from the same valuations the profit and loss and the balance sheet take under it.
fn stock_summary_run(books: &Books, p: &ReportParams) -> Result<Outcome<Report>, ApiError> {
    if p.columns == ColumnSpec::ValuationMethods {
        return Ok(stock_summary_by_method(books, p, |method, period| {
            let valued = method.map(|m| books_valued_by(books, m));
            stock_summary_valuations(valued.as_ref().unwrap_or(books), period)
        })?);
    }
    let (valued, refused) = stock_summary_valuations(books, p.period);
    Ok(stock_summary_by_item(books, p, &valued, &refused)?)
}

/// Audit reports (spec 6.6). The integrity certificate needs the chain verification; the others
/// need the audit records.
fn audit(
    store: &SqliteStore,
    books: &Books,
    kind: &AuditReportKind,
    p: &ReportParams,
) -> Result<Outcome<Report>, ApiError> {
    match kind {
        AuditReportKind::IntegrityCertificate => {
            let verify = verify_store(store)?;
            Ok(Outcome::Value(integrity_certificate(&verify)?))
        }
        AuditReportKind::ObjectHistory
        | AuditReportKind::EditLog
        | AuditReportKind::DeletedAltered
        | AuditReportKind::BackDated
        | AuditReportKind::EditsAfterLock => {
            let records = read_all(store)?;
            Ok(audit_report(&records, books, kind, p)?)
        }
    }
}

/// The valuations of the items that can be valued at one date, and why each other cannot (round
/// s96).
pub(crate) struct ItemValuations {
    /// The items with a value.
    pub(crate) valued: Vec<StockValuation>,
    /// The items without one, in item order, with the reason.
    pub(crate) refused: Vec<(StockItemId, Unsupported)>,
}

/// Valuations of every stock item at the end of `as_of`'s day (the balance sheet's closing
/// stock). `Unsupported` names the first item that cannot be valued.
pub(crate) fn valuations_at(books: &Books, as_of: Date) -> Outcome<Vec<StockValuation>> {
    valuations_by_item(books, as_of).and_then(|all| match all.refused.into_iter().next() {
        Some((_, why)) => Outcome::Unsupported(why),
        None => Outcome::Value(all.valued),
    })
}

/// As [`valuations_at`], but an item that cannot be valued does not stop the others: it is listed
/// with its reason. `Unsupported` only when no item can be valued at that date (a date before the
/// books, or tracking numbers that cannot be read).
pub(crate) fn valuations_by_item(books: &Books, as_of: Date) -> Outcome<ItemValuations> {
    let period = match valuation_period(books.company.books_begin, as_of) {
        Ok(period) => period,
        Err(e) => {
            return Outcome::unsupported(format!("stock valuation at {as_of}"), e.to_string());
        }
    };
    // Stock journal transfers are left out and some stock journals leave an item without a
    // value (round s25, ledgerly_stock::journal).
    let journal = ledgerly_stock::journal::valuation_moves(books, as_of);
    // Receipt note tracking numbers: bill differences and rejections out change an average cost
    // item's pool (round s25, ledgerly_stock::tracking_value).
    let tracking = match ledgerly_stock::tracking_value::tracking_valuation(books, as_of) {
        Ok(t) => t,
        Err(e) => {
            return Outcome::unsupported(format!("stock valuation at {as_of}"), e.to_string());
        }
    };
    // Each item's movements apart: looking through all of them for every item makes a report over
    // many items and vouchers slow.
    let mut moves: BTreeMap<StockItemId, Vec<StockMove>> = BTreeMap::new();
    for m in journal.moves {
        if !tracking.off_moves.contains(&(m.voucher, m.item)) {
            moves.entry(m.item).or_default().push(m);
        }
    }
    let with_returns = has_debit_note_items(books);
    let purchases = if with_returns {
        purchase_vouchers(books)
    } else {
        BTreeSet::new()
    };
    let returns = if with_returns {
        returns_by_item(books, as_of, &purchases)
    } else {
        BTreeMap::new()
    };
    let mut out = ItemValuations {
        valued: Vec::with_capacity(books.masters.stock_items.len()),
        refused: Vec::new(),
    };
    for item in books.masters.stock_items.values() {
        let adjustments = tracking
            .adjustments
            .get(&item.id)
            .map_or(&[][..], Vec::as_slice);
        let valued = match journal
            .refused
            .get(&item.id)
            .or_else(|| tracking.refused.get(&item.id))
        {
            Some(reason) => Err(reason.clone()),
            None if as_of < books.company.books_begin => {
                opening_valuation(item, as_of, books.company.books_begin)
                    .map_err(|e| refusal_words(&e))
            }
            None => value_one(
                item,
                moves.get(&item.id).map_or(&[][..], Vec::as_slice),
                adjustments,
                returns.get(&item.id),
                period,
            )
            .map_err(|e| refusal_words(&e)),
        };
        match valued {
            Ok(valuation) => out.valued.push(valuation),
            Err(reason) => out.refused.push((
                item.id,
                Unsupported {
                    what: format!("stock item '{}'", item.name),
                    reason,
                },
            )),
        }
    }
    Outcome::Value(out)
}

/// Whether the voucher is of the base kind `kind`.
fn is_kind(books: &Books, voucher: &Voucher, kind: BaseVoucherKind) -> bool {
    books
        .masters
        .voucher_types
        .get(&voucher.type_id)
        .is_some_and(|t| t.base == kind)
}

/// Whether a voucher counts in the books at all: regular or post-dated.
fn is_live(voucher: &Voucher) -> bool {
    match voucher.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    }
}

/// Whether the books hold a debit note with item lines, the only voucher that needs the purchases.
fn has_debit_note_items(books: &Books) -> bool {
    books.vouchers.values().any(|v| {
        is_live(v)
            && !v.inventory_lines.is_empty()
            && !v.rare.customer_debit_note
            && is_kind(books, v, BaseVoucherKind::DebitNote)
    })
}

/// The purchase and receipt note vouchers of the books: the places returned goods came from.
fn purchase_vouchers(books: &Books) -> BTreeSet<VoucherId> {
    books
        .vouchers
        .values()
        .filter(|v| {
            is_live(v)
                && (is_kind(books, v, BaseVoucherKind::Purchase)
                    || is_kind(books, v, BaseVoucherKind::ReceiptNote))
        })
        .map(|v| v.id)
        .collect()
}

/// The debit notes of each item dated on or before `as_of`: those with a quantity (purchase
/// returns) and those with an amount only (price cuts), over the shared `purchases` (round s96,
/// `ledgerly_stock::returns`). Optional and cancelled vouchers do not count.
fn returns_by_item<'a>(
    books: &Books,
    as_of: Date,
    purchases: &'a BTreeSet<VoucherId>,
) -> BTreeMap<StockItemId, ItemReturns<'a>> {
    let mut found: BTreeMap<StockItemId, ItemReturns<'a>> = BTreeMap::new();
    for voucher in books.vouchers.values() {
        if !is_live(voucher)
            || voucher.date > as_of
            // A debit note raised on a customer is no price cut of a purchase (round s105).
            || voucher.rare.customer_debit_note
            || !is_kind(books, voucher, BaseVoucherKind::DebitNote)
        {
            continue;
        }
        let name = voucher.number.as_deref().map_or_else(
            || "the debit note without a number".to_owned(),
            |number| format!("debit note {number}"),
        );
        for line in &voucher.inventory_lines {
            // Against a tracking number the rejection out sent the goods back (round s111).
            if !line.moves_stock(BaseVoucherKind::DebitNote) {
                continue;
            }
            let entry = found
                .entry(line.item)
                .or_insert_with(|| ItemReturns::new(purchases, as_of));
            if line.qty.0.is_zero() {
                entry.cuts.push(PriceCut {
                    name: name.clone(),
                    amount: line.amount,
                });
            } else {
                entry.notes.insert(voucher.id, name.clone());
            }
        }
    }
    found
}

/// Values one item from its own movements (FIFO takes no other): with its debit notes when it has
/// any, else with its method alone.
fn value_one(
    item: &StockItem,
    own: &[StockMove],
    adjustments: &[PoolAdjustment],
    held: Option<&ItemReturns<'_>>,
    period: Period,
) -> Result<StockValuation, StockError> {
    match held {
        Some(returns) => value_with_returns(item, own, returns, |shown, shown_moves, extra| {
            let all: Vec<PoolAdjustment> = adjustments.iter().chain(extra).copied().collect();
            value_item(shown, shown_moves, &all, period)
        }),
        None => value_item(item, own, adjustments, period),
    }
}

/// The words of a valuation error: a refusal about a return is already a sentence naming the
/// note, so it is given as it is.
fn refusal_words(e: &StockError) -> String {
    match e {
        StockError::Invalid { field, reason }
            if field == ledgerly_stock::returns::REFUSED_FIELD =>
        {
            reason.clone()
        }
        StockError::Invalid { .. }
        | StockError::Money(_)
        | StockError::Unit { .. }
        | StockError::NoStandardCost { .. }
        | StockError::NegativeStockBlocked { .. } => e.to_string(),
    }
}

/// Valuations at the day before `from` (the opening stock of a period starting on `from`).
pub(crate) fn opening_valuations(books: &Books, from: Date) -> Outcome<Vec<StockValuation>> {
    match from.previous_day() {
        Some(day) => valuations_at(books, day),
        None => Outcome::unsupported(
            "opening stock",
            "the period starts on the first date the calendar holds, so there is no day before it",
        ),
    }
}

/// The valuations the stock summary takes: the opening (day before the period) and the closing
/// (the period end) values together, told apart by their dates, and the items with no value at
/// either date (round s96). `Unsupported` only when no item can be valued at a date.
fn stock_summary_valuations(
    books: &Books,
    period: Period,
) -> (Outcome<Vec<StockValuation>>, Vec<RefusedValuation>) {
    let Some(day_before) = period.from().previous_day() else {
        return (
            Outcome::unsupported(
                "opening stock",
                "the period starts on the first date the calendar holds, so there is no day before it",
            ),
            Vec::new(),
        );
    };
    let mut valued = Vec::new();
    let mut refused = Vec::new();
    for day in [day_before, period.to()] {
        match valuations_by_item(books, day) {
            Outcome::Value(mut all) => {
                valued.append(&mut all.valued);
                refused.extend(all.refused.into_iter().map(|(item, why)| RefusedValuation {
                    item,
                    as_of: day,
                    why,
                }));
            }
            Outcome::Unsupported(u) => return (Outcome::Unsupported(u), Vec::new()),
        }
    }
    (Outcome::Value(valued), refused)
}

/// The valuations the godown and batch summaries take: every item must be valued, as for the
/// balance sheet, so the first item without a value refuses the report.
fn whole_valuations(books: &Books, period: Period) -> Outcome<Vec<StockValuation>> {
    let (valued, refused) = stock_summary_valuations(books, period);
    match refused.into_iter().next() {
        Some(first) => Outcome::Unsupported(first.why),
        None => valued,
    }
}

/// The period a valuation is computed over. Movements start at the books' first day, so the
/// period starts there, and average cost and FIFO close each financial year of it in turn
/// (`ledgerly_stock::avg`, "Year ends"); a date before the books (the opening of a period that starts on the
/// first day) is a single-day period, which holds no movements.
fn valuation_period(books_begin: Date, as_of: Date) -> Result<Period, PeriodError> {
    if as_of >= books_begin {
        Period::new(books_begin, as_of)
    } else {
        Period::new(as_of, as_of)
    }
}

/// Values one item with its valuation method.
fn value_item(
    item: &StockItem,
    moves: &[StockMove],
    adjustments: &[PoolAdjustment],
    period: Period,
) -> Result<StockValuation, StockError> {
    if !adjustments.is_empty() && item.valuation != ValuationMethod::AverageCost {
        // tracking_valuation gives adjustments for average cost items only; any other method
        // would drop them, so no figure.
        return Err(StockError::Invalid {
            field: "adjustments".to_owned(),
            reason: "pool adjustments are defined for average cost only".to_owned(),
        });
    }
    match item.valuation {
        ValuationMethod::AverageCost => average_cost_adjusted(item, moves, adjustments, period),
        ValuationMethod::Fifo => fifo(item, moves, period),
        ValuationMethod::LastPurchaseCost => last_purchase_cost(item, moves, period),
        ValuationMethod::StandardCost => match standard_cost(item, moves, period) {
            // Nothing held is worth nothing at any cost, so an item not yet in stock does not
            // stop the statements for want of one.
            Err(e @ StockError::NoStandardCost { .. }) => {
                nothing_held(item, moves, period.to())?.ok_or(e)
            }
            other => other,
        },
    }
}

/// The file formats the app exports a report to (the mock's Export, index.html:1624, offers
/// PDF, XLSX or CSV).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// Comma-separated text (`ledgerly_reports::export::to_csv`).
    Csv,
    /// An Excel workbook with one sheet (`ledgerly_reports::export::to_xlsx`).
    Xlsx,
    /// The printed report (round s32): the same PDF printing writes, for the reports that have a
    /// print layout; any other report is `Unsupported`.
    Pdf,
}

impl ExportFormat {
    /// The format a file name asks for, from its extension in any case; `None` for any other.
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "csv" => Some(Self::Csv),
            "xlsx" => Some(Self::Xlsx),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    /// The file extension, without the dot.
    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
            Self::Pdf => "pdf",
        }
    }
}

/// Runs `p` over `books` and writes the report to `path` in `format`, atomically.
///
/// # Errors
/// The errors of [`run`], and [`ApiError::Report`] when the file cannot be written.
pub(crate) fn export(
    api: &Api,
    books: &Books,
    p: &ReportParams,
    format: ExportFormat,
    path: &Path,
) -> Result<Outcome<Vec<Unsupported>>, ApiError> {
    if format == ExportFormat::Pdf
        && let Some(refused) = crate::print::without_print_layout(&p.kind)
    {
        return Ok(Outcome::Unsupported(refused));
    }
    let report = match run(api, books, p)? {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    Ok(write_report(api, &report, p, format, path)?.map(|()| without_figure(&report)))
}

/// Why each figure `report` could not work out is missing, each reason once.
fn without_figure(report: &Report) -> Vec<Unsupported> {
    let cells = report.rows.iter().flat_map(|row| &row.cells);
    let mut out: Vec<Unsupported> = Vec::new();
    for cell in cells.chain(&report.totals) {
        if let ledgerly_reports::Cell::Unsupported(why) = cell
            && !out.contains(why)
        {
            out.push(why.clone());
        }
    }
    out
}

/// Writes `report`, the answer to `p`, to `path` in `format`, atomically.
fn write_report(
    api: &Api,
    report: &Report,
    p: &ReportParams,
    format: ExportFormat,
    path: &Path,
) -> Result<Outcome<()>, ApiError> {
    match format {
        ExportFormat::Csv => ledgerly_reports::export::to_csv_file(report, path)?,
        ExportFormat::Xlsx => ledgerly_reports::export::to_xlsx(report, path)?,
        ExportFormat::Pdf => {
            let doc = match api.printed_report(
                report,
                p,
                &ledgerly_print::setup::PrintSetup::default(),
            )? {
                Outcome::Value(doc) => doc,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            ledgerly_reports::export::write_file(path, &doc.pdf)?;
        }
    }
    Ok(Outcome::Value(()))
}

/// Runs the balance sheet in its detailed form, keeps the rows down to the first sub-group level
/// with the ledgers left out (the screen's default view), and writes the result to `path`. Any
/// other report kind is `Unsupported`.
///
/// # Errors
/// The errors of [`run`], and [`ApiError::Report`] when the file cannot be written.
pub(crate) fn export_by_group(
    api: &Api,
    books: &Books,
    p: &ReportParams,
    format: ExportFormat,
    path: &Path,
) -> Result<Outcome<()>, ApiError> {
    if p.kind != ReportKind::BalanceSheet {
        return Ok(Outcome::Unsupported(Unsupported {
            what: "export by group".to_owned(),
            reason: "only the balance sheet has a group and sub-group view".to_owned(),
        }));
    }
    let detailed = ReportParams {
        detail: Detail::Detailed,
        ..p.clone()
    };
    let mut report = match run(api, books, &detailed)? {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    report
        .rows
        .retain(|row| row.depth <= 1 && row.kind != RowKind::Ledger);
    write_report(api, &report, &detailed, format, path)
}
