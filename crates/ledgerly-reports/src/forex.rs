//! Forex gain or loss (round s26): what bills and ledgers in a foreign currency have gained or
//! lost against the company's currency, and the journal that adjusts it.
//!
//! From the currency FAQ
//! (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
//! 2026-11-30):
//!
//! - realised: what is left on a bill settled in full in its currency, "the actual gain or loss
//!   incurred during bill setting off" ($100 bought at 77 and paid at 78: 100). It is shown under
//!   the bill's date, as the FAQ's Ledger Forex Gain/Loss Statement shows it under 1-Jun-2021;
//! - unrealised: what an open bill would gain or lose at the Forex Rate, "the expected Forex Gain or
//!   Loss incurred for unadjusted Bills" ($100 bought at 70 against a Forex Rate of 75: 500; $100
//!   bought at 75: NIL);
//! - the columns are Date, Particulars, Forex Amount, Rate of Exchange, Forex Rate and Forex
//!   Gain/Loss, and gain or loss is tracked ledger-wise.
//!
//! A ledger kept in a foreign currency has no bills; its balance is valued the same way.
//!
//! # Forex Gain/Loss column
//!
//! The figure is the entry the adjustment journal makes on the forex gain/loss ledger: book value
//! less the value at the Forex Rate. Dr is a loss and Cr a gain. The FAQ calls its realised
//! example (a purchase paid at a higher rate) a loss and its unrealised example (a purchase valued
//! at a higher rate) a gain, though both raise what is owed; this program follows the first and
//! shows both as Dr. This is recorded in PARITY-GAPS as DELIBERATE.
//!
//! # Forex Rate
//!
//! The currency FAQ's "Determining Rate of Exchange" order for the report's date: the Standard
//! Rate, then the buying voucher rate, the buying specified rate, the selling voucher rate and the
//! selling specified rate (rates of exchange,
//! <https://help.tallysolutions.com/set-up-forex-rates/>, read 2026-11-30: the Standard Rate "is
//! used to calculate variances from the actual transaction rates"). Neither page says which
//! voucher gives a voucher rate, so without a Standard Rate the specified rates are used only when
//! no voucher in the currency is dated on or before that day; otherwise the report is
//! `Unsupported`. Neither page says whether a rate entered for an earlier date applies, so only
//! that day's rates are read.
//!
//! # Adjustment journal
//!
//! [`forex_adjustment`] drafts the journal of
//! <https://help.tallysolutions.com/account-for-forex-gain-or-loss/> (read 2026-11-30): a forex
//! adjustment ([`ledgerly_model::ForexAmount::is_adjustment`]) against each bill and ledger with a
//! gain or loss, and the total on the forex gain/loss ledger. Once posted, the report shows nil.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    CurrencyId, Date, Decimal, LedgerId, Outcome, Paise, Rate, SignedAmount, VoucherId,
    VoucherTypeId,
};
use ledgerly_engine::EngineError;
use ledgerly_engine::bills::{BillIndex, ForexBill};
use ledgerly_engine::forex_vouchers::{ForexLedgerBalance, forex_ledger_balance};
use ledgerly_model::{
    BillAllocation, BillRefKind, Books, Currency, ForexAmount, ForexTarget, LedgerLine, LineForex,
    Scenario, Voucher, VoucherMode, VoucherStatus, base_value,
};

use crate::{
    Cell, ColumnHeader, ColumnSpec, DrillKey, ForexReport, Report, ReportError, ReportKind,
    ReportParams, ReportRow, RowKind,
};

/// Report name used in `Unsupported` messages.
const NAME: &str = "forex gain/loss";

/// Narration of the drafted adjustment journal.
const NARRATION: &str = "Forex gain/loss adjustment";

fn map_engine(error: &EngineError) -> ReportError {
    match error {
        EngineError::NotFound { what } => ReportError::NotFound { what: what.clone() },
        EngineError::Money(money) => ReportError::Money(money.clone()),
        other @ (EngineError::Voucher(_)
        | EngineError::ReservedGroup { .. }
        | EngineError::ReservedLedger { .. }
        | EngineError::InUse { .. }
        | EngineError::InUseByMaster { .. }
        | EngineError::GroupCycle
        | EngineError::Duplicate { .. }
        | EngineError::PeriodLocked { .. }
        | EngineError::SalesSeriesNoDelete
        | EngineError::OverSettled { .. }
        | EngineError::StoredBillReference { .. }
        | EngineError::NumberTooLong { .. }
        | EngineError::Invalid { .. }) => ReportError::Invalid {
            field: "forex".to_owned(),
            reason: other.to_string(),
        },
    }
}

fn currency_of(books: &Books, id: CurrencyId) -> Result<&Currency, ReportError> {
    books
        .masters
        .currencies
        .get(&id)
        .ok_or_else(|| ReportError::NotFound {
            what: format!("currency {}", id.0),
        })
}

/// The Forex Rate of `currency` for `date` (see the module note): the Standard Rate entered for
/// that date; without one, and only when no voucher in the currency is dated on or before
/// `date` (so no voucher rate can exist), the buying specified rate, then the selling specified
/// rate of that date.
#[must_use]
pub fn forex_rate(books: &Books, currency: CurrencyId, date: Date) -> Outcome<Rate> {
    let Some(c) = books.masters.currencies.get(&currency) else {
        return Outcome::unsupported(
            "forex rate",
            format!("currency {} does not exist", currency.0),
        );
    };
    let entered = c.rates.iter().find(|r| r.date == date);
    if let Some(rate) = entered.and_then(|r| r.standard) {
        return Outcome::Value(rate);
    }
    let voucher_in_currency = books
        .vouchers
        .values()
        .any(|v| v.date <= date && v.rare.forex.iter().any(|f| f.amount.currency == currency));
    if voucher_in_currency {
        return Outcome::unsupported(
            "forex rate",
            format!(
                "no Standard Rate is entered for {} on {date}; the currency FAQ (read 2026-11-30) \
                 then takes the buying voucher rate, and neither it nor set-up-forex-rates says \
                 which voucher gives that rate, so enter the Standard Rate for that date",
                c.formal_name
            ),
        );
    }
    match entered.and_then(|r| r.buying.or(r.selling)) {
        Some(rate) => Outcome::Value(rate),
        None => Outcome::unsupported(
            "forex rate",
            format!(
                "no Standard Rate, buying rate or selling rate is entered for {} on {date}; the \
                 help pages (set-up-forex-rates and the currency FAQ, read 2026-11-30) do not say \
                 whether an earlier date's rate applies, so enter the Standard Rate for that date",
                c.formal_name
            ),
        ),
    }
}

/// Book value less the value of `forex` at the Forex Rate for `as_of` (see the module note).
/// Nothing open in the currency needs no rate.
fn gain_loss(
    books: &Books,
    currency: CurrencyId,
    forex: Decimal,
    base: Paise,
    as_of: Date,
) -> Result<Outcome<(Option<Rate>, Paise)>, ReportError> {
    if forex.is_zero() {
        return Ok(Outcome::Value((None, base)));
    }
    let rate = match forex_rate(books, currency, as_of) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let value = match base_value(forex.abs(), rate) {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let value = if forex.is_sign_negative() {
        value.checked_neg()?
    } else {
        value
    };
    Ok(Outcome::Value((Some(rate), base.checked_sub(value)?)))
}

/// One bill's or ledger's forex gain or loss.
struct Entry {
    /// The ledger.
    ledger: LedgerId,
    /// The bill, for a bill-wise ledger.
    bill: Option<ForexBill>,
    /// Its currency.
    currency: CurrencyId,
    /// Amount open in the currency, debit positive.
    forex: Decimal,
    /// The rate it was taken in at, when one.
    rate: Option<Rate>,
    /// The Forex Rate used, when anything is open in the currency.
    forex_rate: Option<Rate>,
    /// The entry on the forex gain/loss ledger, debit (a loss) positive.
    gain_loss: Paise,
}

/// Every bill and ledger in a foreign currency with anything open, for `only` or every ledger,
/// in ledger-name order.
fn entries(
    books: &Books,
    only: Option<LedgerId>,
    as_of: Date,
) -> Result<Outcome<Vec<Entry>>, ReportError> {
    let mut ledgers: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter(|l| only.is_none_or(|id| id == l.id))
        .collect();
    if let Some(id) = only
        && ledgers.is_empty()
    {
        return Err(ReportError::NotFound {
            what: format!("ledger {}", id.0),
        });
    }
    ledgers.sort_by(|a, b| (&a.name, a.id).cmp(&(&b.name, b.id)));
    let mut out = Vec::new();
    // The vouchers of every bill-wise ledger, read once: the Balance Sheet of a company with a
    // currency asks this of each of its parties (round s111).
    let by_bill = ledgers.iter().filter(|l| l.bill_wise.is_some());
    let read = BillIndex::of(books, &by_bill.map(|l| l.id).collect());
    for l in ledgers {
        for b in read.forex_bills(l.id, as_of).map_err(|e| map_engine(&e))? {
            let (forex_rate, gl) =
                match gain_loss(books, b.currency, b.forex_open, b.base_open, as_of)? {
                    Outcome::Value(v) => v,
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                };
            out.push(Entry {
                ledger: l.id,
                currency: b.currency,
                forex: b.forex_open,
                rate: b.rate,
                forex_rate,
                gain_loss: gl,
                bill: Some(b),
            });
        }
        let Some(ForexLedgerBalance {
            currency,
            forex,
            base,
            ..
        }) = forex_ledger_balance(books, l.id, as_of).map_err(|e| map_engine(&e))?
        else {
            continue;
        };
        if forex.is_zero() && base.is_zero() {
            continue;
        }
        let (forex_rate, gl) = match gain_loss(books, currency, forex, base, as_of)? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        out.push(Entry {
            ledger: l.id,
            bill: None,
            currency,
            forex,
            rate: None,
            forex_rate,
            gain_loss: gl,
        });
    }
    Ok(Outcome::Value(out))
}

/// `$ 100.00 Cr`: the amount in its currency, as the currency master formats it, with its side.
fn forex_text(c: &Currency, amount: Decimal) -> String {
    let mut figure = amount.abs();
    figure.rescale(u32::from(c.decimal_places));
    let space = if c.space_between { " " } else { "" };
    let shown = if c.suffix_symbol {
        format!("{figure}{space}{}", c.symbol)
    } else {
        format!("{}{space}{figure}", c.symbol)
    };
    let side = if amount.is_sign_negative() && !amount.is_zero() {
        "Cr"
    } else {
        "Dr"
    };
    format!("{shown} {side}")
}

fn rate_cell(rate: Option<Rate>) -> Cell {
    rate.map_or(Cell::Empty, |r| Cell::Text(r.0.normalize().to_string()))
}

fn amount_cell(p: Paise) -> Result<Cell, ReportError> {
    Ok(Cell::Amount(SignedAmount::from_signed(p)?))
}

fn unsupported_params(params: &ReportParams) -> Option<Outcome<Report>> {
    let reason = if params.columns != ColumnSpec::Single {
        "comparative and monthly columns are not built for this report"
    } else if params.filter != crate::ReportFilter::default() {
        "filters are not built for this report"
    } else if params.scenario != Scenario::Actual {
        "scenarios are not built for this report"
    } else if params.exceptions_only {
        "exceptions only is not built for this report"
    } else {
        return None;
    };
    Some(Outcome::unsupported(NAME, reason))
}

fn ledger_name(books: &Books, id: LedgerId) -> String {
    books
        .masters
        .ledgers
        .get(&id)
        .map_or_else(|| format!("ledger {}", id.0), |l| l.name.clone())
}

/// The forex gain or loss report: [`ForexReport::Unadjusted`] for every ledger, or the Ledger
/// Forex Gain/Loss Statement of one ledger, as of `params.as_of` (see the module note).
///
/// Columns: Date, Forex Amount, Rate of Exchange, Forex Rate, Forex Gain/Loss; the row label is
/// the Particulars. Each ledger with anything open in a foreign currency has a `Ledger` row (its
/// total, or for a ledger kept in a foreign currency its balance), followed by a `Bill` row per
/// bill. The total is the Forex Gain/Loss of every row.
///
/// # Errors
/// - [`ReportError::Invalid`] when `params.kind` is not a forex report, or the bills cannot be
///   projected.
/// - [`ReportError::NotFound`] for an unknown ledger or currency.
/// - [`ReportError::Money`] on overflow.
#[expect(
    clippy::too_many_lines,
    reason = "one report built row by row; split, the row order would be harder to follow"
)]
pub fn forex_gain_loss(
    books: &Books,
    params: &ReportParams,
) -> Result<Outcome<Report>, ReportError> {
    let ReportKind::Forex(kind) = params.kind else {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: "the forex gain/loss engine runs only forex reports".to_owned(),
        });
    };
    if let Some(u) = unsupported_params(params) {
        return Ok(u);
    }
    let (only, title) = match kind {
        ForexReport::Unadjusted => (None, "Forex Gain/Loss".to_owned()),
        ForexReport::Ledger(id) => (
            Some(id),
            format!(
                "Ledger Forex Gain/Loss Statement: {}",
                ledger_name(books, id)
            ),
        ),
        ForexReport::LedgerVouchers(id) => return ledger_vouchers_forex(books, params, id),
        ForexReport::Outstanding { receivable } => {
            return forex_outstanding(books, params, receivable);
        }
    };
    let list = match entries(books, only, params.as_of)? {
        Outcome::Value(list) => list,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut rows = Vec::new();
    let mut total = Paise::ZERO;
    let mut rest = list.as_slice();
    while let Some(first) = rest.first() {
        let ledger = first.ledger;
        let n = rest.iter().take_while(|e| e.ledger == ledger).count();
        let (group, tail) = rest.split_at(n);
        rest = tail;
        let mut subtotal = Paise::ZERO;
        for e in group {
            subtotal = subtotal.checked_add(e.gain_loss)?;
        }
        total = total.checked_add(subtotal)?;
        rows.push(ledger_row(books, ledger, group, subtotal)?);
        for e in group {
            if let Some(b) = &e.bill {
                rows.push(ReportRow {
                    key: Some(DrillKey::Bill {
                        ledger,
                        name: b.name.clone(),
                    }),
                    label: b.name.clone(),
                    depth: 1,
                    kind: RowKind::Bill,
                    cells: vec![
                        Cell::Date(b.date),
                        Cell::Text(forex_text(currency_of(books, e.currency)?, e.forex)),
                        rate_cell(e.rate),
                        rate_cell(e.forex_rate),
                        amount_cell(e.gain_loss)?,
                    ],
                });
            }
        }
    }
    let column = |label: &str| ColumnHeader {
        label: label.to_owned(),
        period: None,
    };
    Ok(Outcome::Value(Report {
        title,
        params: params.clone(),
        columns: vec![
            column("Date"),
            column("Forex Amount"),
            column("Rate of Exchange"),
            column("Forex Rate"),
            column("Forex Gain/Loss"),
        ],
        rows,
        totals: vec![
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            amount_cell(total)?,
        ],
        notes: vec![
            "Forex Gain/Loss is the entry on the forex gain/loss ledger: Dr is a loss, Cr a gain."
                .to_owned(),
            "Bills and ledgers open in a foreign currency are valued at the Forex Rate of the \
             report's date."
                .to_owned(),
        ],
    }))
}

/// The `Ledger` row of one ledger's entries: its total, and for a ledger kept in a foreign
/// currency its balance there and the Forex Rate.
fn ledger_row(
    books: &Books,
    ledger: LedgerId,
    group: &[Entry],
    subtotal: Paise,
) -> Result<ReportRow, ReportError> {
    let cells = match group.iter().find(|e| e.bill.is_none()) {
        Some(e) => vec![
            Cell::Empty,
            Cell::Text(forex_text(currency_of(books, e.currency)?, e.forex)),
            Cell::Empty,
            rate_cell(e.forex_rate),
            amount_cell(subtotal)?,
        ],
        None => vec![
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            amount_cell(subtotal)?,
        ],
    };
    Ok(ReportRow {
        key: Some(DrillKey::Ledger(ledger)),
        label: ledger_name(books, ledger),
        depth: 0,
        kind: RowKind::Ledger,
        cells,
    })
}

/// Label of the Balance Sheet line for the forex gain or loss not yet adjusted.
pub(crate) const SHEET_LABEL: &str = "Unadjusted Forex Gain/Loss";

/// The Balance Sheet's forex line (round s26): "such differences appear as Unadjusted Forex
/// Gain/Loss in the Balance Sheet", and "the adjusted amount will not be displayed in the Balance
/// sheet as it gets transferred to Profit and Loss Account"
/// (<https://help.tallysolutions.com/account-for-forex-gain-or-loss/>, read 2026-11-30).
///
/// Each ledger's balance in `balances` becomes its value at the Forex Rate (book value less its
/// Forex Gain/Loss), and the returned total, debit positive, is the line, so the sheet still
/// balances. Books without a currency are left as they are. Where on the sheet the line stands
/// is not documented; the caller puts it on the side of its balance.
///
/// # Errors
/// As [`forex_gain_loss`].
pub(crate) fn unadjusted_on_sheet(
    books: &Books,
    params: &ReportParams,
    balances: &mut BTreeMap<LedgerId, Paise>,
) -> Result<Outcome<Paise>, ReportError> {
    if books.masters.currencies.is_empty() {
        return Ok(Outcome::Value(Paise::ZERO));
    }
    let list = match entries(books, None, params.as_of)? {
        Outcome::Value(list) => list,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    if list.iter().all(|e| e.gain_loss.is_zero()) {
        return Ok(Outcome::Value(Paise::ZERO));
    }
    if params.scenario != Scenario::Actual {
        return Ok(Outcome::unsupported(
            "balance sheet: forex gain/loss",
            "bills in a foreign currency are worked out from the books' own vouchers only; a \
             scenario with other vouchers is not built for them",
        ));
    }
    let mut total = Paise::ZERO;
    for e in list {
        let balance = balances.entry(e.ledger).or_insert(Paise::ZERO);
        *balance = balance.checked_sub(e.gain_loss)?;
        total = total.checked_add(e.gain_loss)?;
    }
    Ok(Outcome::Value(total))
}

fn adjustment(currency: CurrencyId) -> ForexAmount {
    ForexAmount {
        currency,
        amount: Decimal::ZERO,
        rate: Rate(Decimal::ZERO),
    }
}

fn index(i: usize) -> Result<u32, ReportError> {
    u32::try_from(i).map_err(|_| ReportError::Invalid {
        field: "forex adjustment".to_owned(),
        reason: "too many lines to number".to_owned(),
    })
}

/// One line of the drafted journal on a party or foreign-currency ledger.
struct Draft {
    ledger: LedgerId,
    currency: CurrencyId,
    /// Bills adjusted and the amount on each, debit positive; empty for a ledger kept in a
    /// currency.
    bills: Vec<(String, Paise)>,
    /// The line's amount, debit positive.
    amount: Paise,
}

fn drafts(list: Vec<Entry>) -> Result<Vec<Draft>, ReportError> {
    let mut by_line: BTreeMap<(LedgerId, CurrencyId), Draft> = BTreeMap::new();
    for e in list {
        if e.gain_loss.is_zero() {
            continue;
        }
        // The party side is the opposite of the forex gain/loss ledger's.
        let amount = e.gain_loss.checked_neg()?;
        let d = by_line
            .entry((e.ledger, e.currency))
            .or_insert_with(|| Draft {
                ledger: e.ledger,
                currency: e.currency,
                bills: Vec::new(),
                amount: Paise::ZERO,
            });
        d.amount = d.amount.checked_add(amount)?;
        if let Some(b) = e.bill {
            d.bills.push((b.name, amount));
        }
    }
    Ok(by_line.into_values().collect())
}

/// Drafts the forex adjustment journal as of `as_of` (see the module note): numbered `id`, of
/// voucher type `voucher_type`, with the total on `forex_ledger`. `None` when nothing has a gain
/// or loss. The draft is not posted; posting it goes through the engine's checks like any
/// voucher.
///
/// # Errors
/// As [`forex_gain_loss`].
pub fn forex_adjustment(
    books: &Books,
    as_of: Date,
    id: VoucherId,
    voucher_type: VoucherTypeId,
    forex_ledger: LedgerId,
) -> Result<Outcome<Option<Voucher>>, ReportError> {
    forex_adjustment_of(books, as_of, id, voucher_type, forex_ledger, None)
}

/// As [`forex_adjustment`], restricted to the ledgers in `only` when it is given: a journal of a
/// class for forex gain/loss adjustments adjusts the ledgers the user selects among those with a
/// gain or loss (<https://help.tallysolutions.com/account-for-forex-gain-or-loss/>, read
/// 2026-11-30). Each selected ledger's line and bills are the same as in the whole draft, and the
/// forex ledger takes the selected lines' total. `None` when no selected ledger has a gain or
/// loss.
///
/// # Errors
/// As [`forex_gain_loss`].
pub fn forex_adjustment_of(
    books: &Books,
    as_of: Date,
    id: VoucherId,
    voucher_type: VoucherTypeId,
    forex_ledger: LedgerId,
    only: Option<&BTreeSet<LedgerId>>,
) -> Result<Outcome<Option<Voucher>>, ReportError> {
    let list = match entries(books, None, as_of)? {
        Outcome::Value(list) => list,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut lines = Vec::new();
    let mut forex = Vec::new();
    let mut total = Paise::ZERO;
    for d in drafts(list)? {
        if only.is_some_and(|set| !set.contains(&d.ledger)) {
            continue;
        }
        if d.amount.is_zero() {
            return Ok(Outcome::unsupported(
                "forex adjustment",
                format!(
                    "the gains and losses on the bills of '{}' add up to nil, and a journal line \
                     cannot be nil; adjust those bills in separate journals",
                    ledger_name(books, d.ledger)
                ),
            ));
        }
        total = total.checked_sub(d.amount)?;
        let i = index(lines.len())?;
        forex.push(LineForex {
            target: ForexTarget::Line(i),
            amount: adjustment(d.currency),
        });
        let mut bills = Vec::new();
        for (j, (name, amount)) in d.bills.into_iter().enumerate() {
            forex.push(LineForex {
                target: ForexTarget::Bill(i, index(j)?),
                amount: adjustment(d.currency),
            });
            bills.push(BillAllocation {
                kind: BillRefKind::Against,
                name,
                due_date: None,
                credit_days: None,
                amount: SignedAmount::from_signed(amount)?,
            });
        }
        lines.push(line(d.ledger, SignedAmount::from_signed(d.amount)?, bills));
    }
    if lines.is_empty() {
        return Ok(Outcome::Value(None));
    }
    if !total.is_zero() {
        lines.push(line(
            forex_ledger,
            SignedAmount::from_signed(total)?,
            Vec::new(),
        ));
    }
    Ok(Outcome::Value(Some(Voucher {
        id,
        type_id: voucher_type,
        number: None,
        rare: ledgerly_model::RareFields {
            forex: forex.into(),
            ..ledgerly_model::RareFields::EMPTY
        }
        .into(),
        date: as_of,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: NARRATION.to_owned().into(),
        ledger_lines: lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    })))
}

fn line(ledger: LedgerId, amount: SignedAmount, bills: Vec<BillAllocation>) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
    }
}

/// A ledger's vouchers with "Show Forex details" (the currency FAQ, read 2026-11-30): the
/// [`crate::ledger::ledger_vouchers`] report with two more columns, Forex Amount and Rate of
/// Exchange, from each voucher's amount in a foreign currency on its line on the ledger. For a
/// ledger kept in a foreign currency the opening and closing rows give its balance in that
/// currency.
fn ledger_vouchers_forex(
    books: &Books,
    params: &ReportParams,
    ledger: LedgerId,
) -> Result<Outcome<Report>, ReportError> {
    let inner = ReportParams {
        kind: ReportKind::LedgerVouchers(ledger),
        ..params.clone()
    };
    let mut report = match crate::ledger::ledger_vouchers(books, &inner, ledger)? {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let kept = books.masters.ledger_currencies.contains_key(&ledger);
    let from = params.period.from();
    // An income or expense ledger starts each year at nil (`crate::year_start`).
    let closed_on = crate::year_start::YearStart::of(
        books,
        &ReportParams {
            as_of: params.period.to(),
            ..params.clone()
        },
    )?
    .closed_on(ledger);
    let opening = match from.previous_day() {
        Some(day) if kept => kept_balance(books, ledger, day, closed_on)?,
        Some(_) | None => None,
    };
    let closing = if kept {
        kept_balance(books, ledger, params.period.to(), closed_on)?
    } else {
        None
    };
    for row in &mut report.rows {
        let extra = if let (Some(DrillKey::Voucher(id)), RowKind::Voucher) = (&row.key, row.kind) {
            voucher_forex(books, *id, ledger)?
        } else if row.key.is_none() && row.label == "Opening Balance" {
            [opening.clone().map_or(Cell::Empty, Cell::Text), Cell::Empty]
        } else if row.key.is_none() && row.label == "Closing Balance" {
            [closing.clone().map_or(Cell::Empty, Cell::Text), Cell::Empty]
        } else {
            [Cell::Empty, Cell::Empty]
        };
        row.cells.extend(extra);
    }
    for label in ["Forex Amount", "Rate of Exchange"] {
        report.columns.push(ColumnHeader {
            label: label.to_owned(),
            period: None,
        });
        report.totals.push(Cell::Empty);
    }
    report.title = format!("{} (forex details)", report.title);
    report.params = params.clone();
    Ok(Outcome::Value(report))
}

/// The balance of a ledger kept in a foreign currency as of `as_of`, as text, less what it stood at
/// on `closed_on`, the last day whose balance went to the Profit & Loss A/c.
fn kept_balance(
    books: &Books,
    ledger: LedgerId,
    as_of: Date,
    closed_on: Option<Date>,
) -> Result<Option<String>, ReportError> {
    let Some(b) = forex_ledger_balance(books, ledger, as_of).map_err(|e| map_engine(&e))? else {
        return Ok(None);
    };
    let before = match closed_on {
        Some(day) => forex_ledger_balance(books, ledger, day).map_err(|e| map_engine(&e))?,
        None => None,
    };
    let forex = match before {
        Some(before) => b
            .forex
            .checked_sub(before.forex)
            .ok_or_else(|| ReportError::Invalid {
                field: "opening".to_owned(),
                reason: "the balance in the foreign currency is too large".to_owned(),
            })?,
        None => b.forex,
    };
    Ok(Some(forex_text(currency_of(books, b.currency)?, forex)))
}

/// The Forex Amount and Rate of Exchange cells of voucher `id` on `ledger`.
fn voucher_forex(books: &Books, id: VoucherId, ledger: LedgerId) -> Result<[Cell; 2], ReportError> {
    let Some(v) = books.vouchers.get(&id) else {
        return Ok([Cell::Empty, Cell::Empty]);
    };
    let mut found = Vec::new();
    for (i, line) in v.ledger_lines.iter().enumerate() {
        if line.ledger == ledger {
            found.push((line.amount.side, v.forex_for(ForexTarget::Line(index(i)?))));
        }
    }
    match found.as_slice() {
        [] | [(_, None)] => Ok([Cell::Empty, Cell::Empty]),
        [(_, Some(f))] if f.is_adjustment() => Ok([
            Cell::Text("forex gain/loss adjustment".to_owned()),
            Cell::Empty,
        ]),
        [(side, Some(f))] => Ok([
            Cell::Text(forex_text(currency_of(books, f.currency)?, f.signed(*side))),
            rate_cell(Some(f.rate)),
        ]),
        [_, _, ..] => {
            let u = ledgerly_core::Unsupported {
                what: "forex details".to_owned(),
                reason: "the voucher has more than one line on this ledger, and the ledger \
                         report shows them as rows that cannot be told apart here"
                    .to_owned(),
            };
            Ok([Cell::Unsupported(u.clone()), Cell::Unsupported(u)])
        }
    }
}

/// The parties under Sundry Debtors (`receivable`) or Sundry Creditors with a bill in a foreign
/// currency, with all their bills ("in Party Outstanding, Rs. 18,400 will appear on account of
/// Forex Gain/Loss", the currency FAQ, read 2026-11-30).
///
/// Columns: Date, Particulars, Forex Amount, Rate of Exchange, Pending. A `Ledger` row per party
/// carries its total pending; a `Bill` row per bill follows. A bill settled in full in its
/// currency shows what is left with the Particulars `Forex Gain/Loss`; a bill in the company's
/// currency has no forex cells. A party with every bill settled in both currencies is not listed.
/// What is on account follows the bills (round s111), a row for each currency it was entered in and
/// one for what was entered in the company's currency: it is nobody's bill, so it is not set
/// against one, and with it a party's Pending is its ledger's balance.
#[expect(
    clippy::too_many_lines,
    reason = "one report built row by row; split, the row order would be harder to follow"
)]
fn forex_outstanding(
    books: &Books,
    params: &ReportParams,
    receivable: bool,
) -> Result<Outcome<Report>, ReportError> {
    let reserved = if receivable {
        ledgerly_model::ReservedGroup::SundryDebtors
    } else {
        ledgerly_model::ReservedGroup::SundryCreditors
    };
    let mut parties: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.bill_wise.is_some() && under_reserved(books, l.group, reserved))
        .collect();
    let read = BillIndex::of(books, &parties.iter().map(|l| l.id).collect());
    parties.retain(|l| read.has_forex_bills(l.id));
    parties.sort_by(|a, b| (&a.name, a.id).cmp(&(&b.name, b.id)));
    let mut rows = Vec::new();
    let mut total = Paise::ZERO;
    for party in parties {
        let fx = read
            .forex_bills(party.id, params.as_of)
            .map_err(|e| map_engine(&e))?;
        let mut bills = Vec::new();
        for b in &fx {
            let note = if b.forex_open.is_zero() {
                Cell::Text("Forex Gain/Loss".to_owned())
            } else {
                Cell::Empty
            };
            bills.push((
                b.name.clone(),
                vec![
                    Cell::Date(b.date),
                    note,
                    Cell::Text(forex_text(currency_of(books, b.currency)?, b.forex_open)),
                    rate_cell(b.rate),
                ],
                b.date,
                b.base_open,
            ));
        }
        let open = read
            .open_bills(party.id, params.as_of)
            .map_err(|e| map_engine(&e))?;
        for b in open.iter().filter(|o| !fx.iter().any(|f| f.name == o.name)) {
            bills.push((
                b.name.clone(),
                vec![Cell::Date(b.date), Cell::Empty, Cell::Empty, Cell::Empty],
                b.date,
                b.open.to_signed()?,
            ));
        }
        let on_account = on_account(books, &read, party.id, params.as_of)?;
        if bills.is_empty() && on_account.is_empty() {
            // Every bill is settled in both currencies: the party owes and is owed nothing.
            continue;
        }
        bills.sort_by(|a, b| (a.2, &a.0).cmp(&(b.2, &b.0)));
        let mut pending = Paise::ZERO;
        for b in &bills {
            pending = pending.checked_add(b.3)?;
        }
        for (_, base) in on_account.values() {
            pending = pending.checked_add(*base)?;
        }
        total = total.checked_add(pending)?;
        rows.push(ReportRow {
            key: Some(DrillKey::Ledger(party.id)),
            label: party.name.clone(),
            depth: 0,
            kind: RowKind::Ledger,
            cells: vec![
                Cell::Empty,
                Cell::Empty,
                Cell::Empty,
                Cell::Empty,
                amount_cell(pending)?,
            ],
        });
        for (name, mut cells, _, open) in bills {
            cells.push(amount_cell(open)?);
            rows.push(ReportRow {
                key: Some(DrillKey::Bill {
                    ledger: party.id,
                    name: name.clone(),
                }),
                label: name,
                depth: 1,
                kind: RowKind::Bill,
                cells,
            });
        }
        for (currency, (forex, base)) in on_account {
            let forex = match currency {
                Some(id) => Cell::Text(forex_text(currency_of(books, id)?, forex)),
                None => Cell::Empty,
            };
            rows.push(ReportRow {
                key: None,
                label: "On account".to_owned(),
                depth: 1,
                kind: RowKind::Text,
                cells: vec![
                    Cell::Empty,
                    Cell::Empty,
                    forex,
                    Cell::Empty,
                    amount_cell(base)?,
                ],
            });
        }
    }
    let column = |label: &str| ColumnHeader {
        label: label.to_owned(),
        period: None,
    };
    let title = if receivable {
        "Receivables in a foreign currency"
    } else {
        "Payables in a foreign currency"
    };
    Ok(Outcome::Value(Report {
        title: title.to_owned(),
        params: params.clone(),
        columns: vec![
            column("Date"),
            column("Particulars"),
            column("Forex Amount"),
            column("Rate of Exchange"),
            column("Pending"),
        ],
        rows,
        totals: vec![
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            amount_cell(total)?,
        ],
        notes: vec![
            "Parties with a bill in a foreign currency; Pending is in the company's currency."
                .to_owned(),
        ],
    }))
}

/// What `ledger` has on account by `as_of`, by the currency it was entered in (`None` for the
/// company's): the amount in that currency and its value in the company's, debit positive. A sum
/// that comes to nothing in both is left out.
fn on_account(
    books: &Books,
    read: &BillIndex<'_>,
    ledger: LedgerId,
    as_of: Date,
) -> Result<BTreeMap<Option<CurrencyId>, (Decimal, Paise)>, ReportError> {
    let mut out: BTreeMap<Option<CurrencyId>, (Decimal, Paise)> = BTreeMap::new();
    for v in read.vouchers(ledger) {
        // The vouchers that open and settle bills: a voucher that is not in the books puts
        // nothing on account.
        if !ledgerly_engine::bills::counts_as_of(books, v, as_of).map_err(|e| map_engine(&e))? {
            continue;
        }
        for (i, line) in v.ledger_lines.iter().enumerate() {
            if line.ledger != ledger {
                continue;
            }
            let i = index(i)?;
            // A line entered without bill references is on account as a whole.
            let mut parts = Vec::new();
            if line.bills.is_empty() {
                parts.push((line.amount, v.forex_for(ForexTarget::Line(i))));
            }
            for (j, bill) in line.bills.iter().enumerate() {
                if bill.kind == BillRefKind::OnAccount {
                    parts.push((bill.amount, v.forex_for(ForexTarget::Bill(i, index(j)?))));
                }
            }
            for (amount, forex) in parts {
                let sum = out
                    .entry(forex.map(|f| f.currency))
                    .or_insert((Decimal::ZERO, Paise::ZERO));
                if let Some(f) = forex {
                    sum.0 = sum.0.checked_add(f.signed(amount.side)).ok_or_else(|| {
                        ReportError::Invalid {
                            field: "on account".to_owned(),
                            reason: "the amount in the foreign currency is too large".to_owned(),
                        }
                    })?;
                }
                sum.1 = sum.1.checked_add(amount.to_signed()?)?;
            }
        }
    }
    out.retain(|_, (forex, base)| !forex.is_zero() || !base.is_zero());
    Ok(out)
}

/// Whether `group` is the reserved group `reserved` or sits under it.
fn under_reserved(
    books: &Books,
    group: Option<ledgerly_core::GroupId>,
    reserved: ledgerly_model::ReservedGroup,
) -> bool {
    let mut current = group;
    for _ in 0..=books.masters.groups.len() {
        let Some(g) = current.and_then(|id| books.masters.groups.get(&id)) else {
            return false;
        };
        if g.reserved == Some(reserved) {
            return true;
        }
        current = g.parent;
    }
    false
}
