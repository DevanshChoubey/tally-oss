//! Bill-wise allocation state and validation. **Card E7** implements this module.
//!
//! Frozen interface (plan card E7):
//!
//! ```text
//! pub struct OpenBill { pub ledger: LedgerId, pub name: String, pub date: Date, pub due: Option<Date>, pub open: SignedAmount }
//! pub fn open_bills(books: &Books, ledger: LedgerId, as_of: Date) -> Result<Vec<OpenBill>, EngineError>;
//! pub fn validate_bill_refs(v: &Voucher, books: &Books) -> Result<(), EngineError>;
//! ```
//!
//! # Model
//!
//! A bill is identified by `(ledger, name)`. Its open amount is the signed sum (Dr positive, Cr
//! negative) of the `New`, `Advance` and `Against` allocations carrying that name on that
//! ledger. `OnAccount` allocations are not linked to a bill and are ignored. A bill whose open
//! amount is zero is closed and is not listed.
//!
//! Decisions the model leaves open, and what this module does about each:
//!
//! - **Which vouchers count** (spec section 5, invariant 3): `Regular` vouchers, and `PostDated`
//!   ones on or before the as-of date. `Optional` and `Cancelled` never count. Memorandum and
//!   reversing journals never count. Order, note and stock kinds do not post to ledgers; one that
//!   carries bill allocations is an error, not silently ignored.
//! - **Bill date and due date**: the bill is dated by its `New` allocation's voucher (else by the
//!   earliest `Advance`). A credit period counts from that voucher date. When both a due date and
//!   credit days are given they must agree, otherwise the allocation is an error. The ledger's
//!   `default_credit_days` is an entry-time default and is *not* applied here, so editing the
//!   master never moves the due date of an existing bill.
//! - **Same name twice**: two `New` allocations with one name on one ledger are a
//!   [`EngineError::Duplicate`]. An `Advance` and a `New` of one name form a single bill.
//! - **Opening balances**: a bill-wise ledger's opening balance is projected from its opening
//!   bills ([`crate::opening_bills`], round s26), each a `New` reference dated by the bill and
//!   applied before any voucher. A bill-wise ledger with a non-zero opening balance and no
//!   opening bills cannot be projected, and `open_bills` returns an error instead of a list that
//!   omits it.
//! - **Order**: output is sorted by `(date, name)`; voucher application order is `(date, id)`.
//! - **A settlement dated before its bill** (round s110): the references of a voucher are checked
//!   when it is saved against every voucher whatever its date, so a receipt of 5 June can settle a
//!   bill of 10 June. As of 7 June the bill is not there yet and the receipt is: the reference
//!   then holds the receipt alone, on its own side, dated by it and with no due date, as an
//!   advance would. The open bills still add up to the ledger's balance on every date. Only the
//!   order of dates is forgiven: books whose references do not hold over all dates stay an error.
//! - **Bills in a foreign currency** (round s26, the currency FAQ
//!   <https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
//!   2026-11-30): a bill opened with an amount in a foreign currency is that currency's bill. It
//!   is settled by the foreign amount: an `Against` must give its amount in that currency, on the
//!   opposite side, and no more than is open in it. Its base amount moves by each allocation's
//!   own base value, so a bill settled in full at another rate keeps the difference (the FAQ's
//!   18,400 forex gain on $10,000 sold at 74.16 and received at 76) until a forex adjustment
//!   ([`ledgerly_model::ForexAmount::is_adjustment`]) moves it. A rupee bill takes no foreign
//!   amount, and an adjustment is made only against a bill in a foreign currency. On a bill
//!   settled in full in its currency an adjustment must be on the other side of what is left and
//!   no larger, so it cannot reopen the bill on the other side; on a bill still open in its
//!   currency (a revaluation) it may be either side.

mod index;

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{CurrencyId, Date, Decimal, LedgerId, Paise, Rate, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, Books, ForexAmount, ForexTarget, Voucher,
    VoucherError, VoucherStatus,
};

use crate::EngineError;

pub use index::BillIndex;

/// One open bill of a ledger as of a date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenBill {
    /// The party ledger the bill is on.
    pub ledger: LedgerId,
    /// Bill name (usually the invoice number).
    pub name: String,
    /// Bill date: the date of the voucher that opened it.
    pub date: Date,
    /// Due date, when the opening allocation gave a due date or credit days.
    pub due: Option<Date>,
    /// Amount still open, with its side. Never zero.
    pub open: SignedAmount,
}

/// A bill in a foreign currency as of a date (round s26), open in its currency or settled in
/// full there with something left in the company's currency (the forex gain or loss).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForexBill {
    /// The party ledger the bill is on.
    pub ledger: LedgerId,
    /// Bill name.
    pub name: String,
    /// Bill date: the date of the voucher that opened it.
    pub date: Date,
    /// The bill's currency.
    pub currency: CurrencyId,
    /// The rate the bill was opened at, when every opening allocation used one rate.
    pub rate: Option<Rate>,
    /// Amount open in the bill's currency, debit positive.
    pub forex_open: Decimal,
    /// Amount open in the company's currency, debit positive.
    pub base_open: Paise,
}

type BillKey = (LedgerId, String);

/// Rank of an opening allocation; the lowest rank (then earliest date) dates the bill.
const RANK_NEW: u8 = 0;
const RANK_ADVANCE: u8 = 1;
/// A settlement standing for a bill that is dated later.
const RANK_EARLY: u8 = 2;

#[derive(Debug, Clone, Copy)]
struct Origin {
    rank: u8,
    date: Date,
    due: Option<Date>,
}

#[derive(Debug, Default)]
struct BillState {
    origin: Option<Origin>,
    has_new: bool,
    /// Signed open amount, Dr positive.
    open: Paise,
    /// For a bill in a foreign currency: the currency and the signed amount open in it.
    forex: Option<(CurrencyId, Decimal)>,
    /// The rate of the opening allocations in a foreign currency, while they agree.
    rate: OpeningRate,
}

/// The rate a bill in a foreign currency was opened at.
#[derive(Debug, Default, Clone, Copy)]
enum OpeningRate {
    /// No opening allocation in a foreign currency yet.
    #[default]
    None,
    /// Every opening allocation used this rate.
    One(Rate),
    /// The opening allocations used different rates.
    Several,
}

/// Which vouchers a projection includes.
#[derive(Debug, Clone, Copy)]
struct Horizon {
    /// Regular vouchers dated after this are left out; `None` includes all.
    regular_until: Option<Date>,
    /// Post-dated vouchers dated after this are left out.
    post_dated_until: Date,
}

struct Ctx<'a> {
    books: &'a Books,
    /// A voucher being altered: its stored allocations are left out.
    exclude: Option<VoucherId>,
    /// Only allocations on these ledgers are projected.
    ledgers: &'a BTreeSet<LedgerId>,
    /// The vouchers to read, when a [`BillIndex`] has picked those of the ledgers; `None` reads
    /// every voucher.
    among: Option<&'a [&'a Voucher]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KindEffect {
    /// Posts to ledgers and can carry bill allocations.
    Posts,
    /// Never in the books (spec section 5, invariant 3).
    Excluded,
    /// Does not post to ledgers; bill allocations make no sense.
    NoBills,
}

fn kind_effect(kind: BaseVoucherKind) -> KindEffect {
    match kind {
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote => KindEffect::Posts,
        BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal => KindEffect::Excluded,
        BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => KindEffect::NoBills,
    }
}

fn invalid(field: impl Into<String>, reason: impl Into<String>) -> EngineError {
    EngineError::Invalid {
        field: field.into(),
        reason: reason.into(),
    }
}

fn effect_of(books: &Books, v: &Voucher) -> Result<KindEffect, EngineError> {
    let vt = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .ok_or(VoucherError::UnknownVoucherType(v.type_id))?;
    let effect = kind_effect(vt.base);
    let has_bills = v.ledger_lines.iter().any(|l| !l.bills.is_empty());
    if effect == KindEffect::NoBills && has_bills {
        return Err(invalid(
            format!("voucher type {}", vt.name),
            "this voucher type does not post to ledgers, so bill allocations cannot be applied; \
             remove them",
        ));
    }
    Ok(effect)
}

fn voucher_counts(books: &Books, v: &Voucher, h: Horizon) -> Result<bool, EngineError> {
    let in_time = match v.status {
        VoucherStatus::Regular => h.regular_until.is_none_or(|d| v.date <= d),
        VoucherStatus::PostDated => v.date <= h.post_dated_until,
        VoucherStatus::Optional | VoucherStatus::Cancelled => return Ok(false),
    };
    if !in_time {
        return Ok(false);
    }
    Ok(effect_of(books, v)? == KindEffect::Posts)
}

fn signed_amount(a: &BillAllocation) -> Result<Paise, EngineError> {
    if a.amount.amount.is_negative() {
        return Err(invalid(
            format!("bill '{}'", a.name),
            "allocation amount is negative; give a positive amount with a Dr/Cr side",
        ));
    }
    if a.name.trim().is_empty() {
        return Err(invalid(
            "bill name",
            "a bill reference needs a name; use On Account for an unlinked amount",
        ));
    }
    Ok(a.amount.to_signed()?)
}

fn add_days(date: Date, days: u32, bill: &str) -> Result<Date, EngineError> {
    date.checked_add(time::Duration::days(i64::from(days)))
        .ok_or_else(|| {
            invalid(
                format!("bill '{bill}'"),
                format!("{days} credit days after {date} is outside the supported calendar"),
            )
        })
}

fn resolve_due(date: Date, a: &BillAllocation) -> Result<Option<Date>, EngineError> {
    match (a.due_date, a.credit_days) {
        (None, None) => Ok(None),
        (Some(due), None) => Ok(Some(due)),
        (None, Some(days)) => add_days(date, days, &a.name).map(Some),
        (Some(due), Some(days)) => {
            let computed = add_days(date, days, &a.name)?;
            if computed == due {
                Ok(Some(due))
            } else {
                Err(invalid(
                    format!("bill '{}'", a.name),
                    format!(
                        "due date {due} disagrees with {days} credit days from {date} ({computed}); \
                         keep one of them"
                    ),
                ))
            }
        }
    }
}

/// `ledger 'Name'`, as the user knows the ledger; its id only when the books do not hold it.
fn ledger_label(books: &Books, ledger: LedgerId) -> String {
    books.masters.ledgers.get(&ledger).map_or_else(
        || format!("ledger {}", ledger.0),
        |l| format!("ledger '{}'", l.name),
    )
}

/// A voucher as the user knows it: `Debit Note voucher 1 dated 2026-05-01`.
pub(crate) fn voucher_label(books: &Books, v: &Voucher) -> String {
    format!(
        "{} voucher {} dated {}",
        books
            .masters
            .voucher_types
            .get(&v.type_id)
            .map_or("", |t| t.name.as_str()),
        v.number.as_deref().unwrap_or("(no number)"),
        v.date
    )
}

/// The foreign currency of a bill's opening allocation, checked against the bill's earlier ones.
fn opening_forex(
    st: &BillState,
    fresh: bool,
    a: &BillAllocation,
    fx: Option<&ForexAmount>,
) -> Result<Option<(CurrencyId, Decimal)>, EngineError> {
    let this = match fx {
        Some(f) if f.is_adjustment() => {
            return Err(invalid(
                format!("bill '{}'", a.name),
                "a forex gain or loss adjustment settles a bill; it cannot open one",
            ));
        }
        Some(f) => Some((f.currency, f.signed(a.amount.side))),
        None => None,
    };
    if fresh {
        return Ok(this);
    }
    match (st.forex, this) {
        (None, None) => Ok(None),
        (Some((c, open)), Some((d, add))) if c == d => Ok(Some((c, open + add))),
        (Some(_) | None, Some(_) | None) => Err(invalid(
            format!("bill '{}'", a.name),
            "the bill was opened in another currency; open it again in one currency",
        )),
    }
}

fn open_bill(
    books: &Books,
    map: &mut BTreeMap<BillKey, BillState>,
    ledger: LedgerId,
    date: Date,
    a: &BillAllocation,
    rank: u8,
    fx: Option<&ForexAmount>,
) -> Result<(), EngineError> {
    let signed = signed_amount(a)?;
    let due = resolve_due(date, a)?;
    let key = (ledger, a.name.clone());
    let fresh = !map.contains_key(&key);
    let st = map.entry(key).or_default();
    st.forex = opening_forex(st, fresh, a, fx)?;
    if let Some(f) = fx {
        st.rate = match st.rate {
            OpeningRate::None => OpeningRate::One(f.rate),
            OpeningRate::One(r) if r == f.rate => OpeningRate::One(r),
            OpeningRate::One(_) | OpeningRate::Several => OpeningRate::Several,
        };
    }
    if a.kind == BillRefKind::New {
        if st.has_new {
            return Err(EngineError::Duplicate {
                what: format!("bill '{}' on {}", a.name, ledger_label(books, ledger)),
            });
        }
        st.has_new = true;
    }
    if st.origin.is_none_or(|o| (rank, date) < (o.rank, o.date)) {
        st.origin = Some(Origin { rank, date, due });
    }
    st.open = st.open.checked_add(signed)?;
    Ok(())
}

/// The error for an Against reference to a bill that is not on `ledger`.
fn missing_bill(ctx: &Ctx<'_>, ledger: LedgerId, name: &str) -> EngineError {
    let elsewhere = ctx
        .books
        .vouchers
        .values()
        .filter(|v| Some(v.id) != ctx.exclude)
        .flat_map(|v| &v.ledger_lines)
        .filter(|l| l.ledger != ledger)
        .flat_map(|l| &l.bills)
        .any(|b| b.name == name && matches!(b.kind, BillRefKind::New | BillRefKind::Advance));
    if elsewhere {
        VoucherError::BillOnWrongLedger {
            bill: name.to_string(),
            ledger,
        }
        .into()
    } else {
        EngineError::NotFound {
            what: format!("bill '{name}' on {}", ledger_label(ctx.books, ledger)),
        }
    }
}

/// Settles a bill in a foreign currency by `fx` (see the module note).
fn settle_forex(
    st: &mut BillState,
    currency: CurrencyId,
    open_fx: Decimal,
    a: &BillAllocation,
    signed: Paise,
    fx: Option<&ForexAmount>,
) -> Result<(), EngineError> {
    let field = format!("bill '{}'", a.name);
    let Some(f) = fx else {
        return Err(invalid(
            field,
            "the bill is in a foreign currency; give the amount settled in that currency",
        ));
    };
    if !f.is_adjustment() {
        if f.currency != currency {
            return Err(invalid(field, "the bill is in another foreign currency"));
        }
        let settling = f.signed(a.amount.side);
        if open_fx.is_zero() {
            return Err(invalid(
                field,
                "the bill is already settled in full in its currency",
            ));
        }
        if open_fx.is_sign_negative() == settling.is_sign_negative() {
            return Err(invalid(
                field,
                "an Against reference must be on the opposite side (Dr/Cr) of the bill it settles",
            ));
        }
        if settling.abs() > open_fx.abs() {
            return Err(invalid(
                field,
                format!(
                    "{} is settled but only {} is open in the bill's currency",
                    settling.abs(),
                    open_fx.abs()
                ),
            ));
        }
        st.forex = Some((currency, open_fx + settling));
    } else if open_fx.is_zero() {
        // Settled in full in its currency: what is left is the forex gain or loss, and an
        // adjustment can only move it towards nothing.
        if st.open.is_zero() || st.open.is_negative() == signed.is_negative() {
            return Err(invalid(
                field,
                "the bill is settled in its currency; an adjustment must be on the other side \
                 of what is left on it",
            ));
        }
        if signed.checked_abs()? > st.open.checked_abs()? {
            return Err(invalid(
                field,
                format!(
                    "the adjustment is more than the {} left on the bill",
                    st.open.checked_abs()?.to_rupees()
                ),
            ));
        }
    }
    st.open = st.open.checked_add(signed)?;
    Ok(())
}

fn settle(
    ctx: &Ctx<'_>,
    map: &mut BTreeMap<BillKey, BillState>,
    ledger: LedgerId,
    a: &BillAllocation,
    fx: Option<&ForexAmount>,
) -> Result<(), EngineError> {
    let signed = signed_amount(a)?;
    let settling = a.amount.amount;
    if settling.is_zero() {
        return Err(invalid(
            format!("bill '{}'", a.name),
            "a settlement of zero changes nothing; remove it",
        ));
    }
    let Some(st) = map.get_mut(&(ledger, a.name.clone())) else {
        return Err(missing_bill(ctx, ledger, &a.name));
    };
    if let Some((currency, open_fx)) = st.forex {
        return settle_forex(st, currency, open_fx, a, signed, fx);
    }
    if fx.is_some() {
        return Err(invalid(
            format!("bill '{}'", a.name),
            "the bill is in the company's currency; settle it without a foreign amount",
        ));
    }
    if st.open.is_zero() {
        return Err(EngineError::OverSettled {
            bill: a.name.clone(),
            open: Paise::ZERO,
            settling,
        });
    }
    if st.open.is_negative() == signed.is_negative() {
        return Err(invalid(
            format!("bill '{}'", a.name),
            "an Against reference must be on the opposite side (Dr/Cr) of the bill it settles",
        ));
    }
    let open = st.open.checked_abs()?;
    if settling > open {
        return Err(EngineError::OverSettled {
            bill: a.name.clone(),
            open,
            settling,
        });
    }
    st.open = st.open.checked_add(signed)?;
    Ok(())
}

/// The foreign amount recorded on bill `j` of line `i` of `v`.
fn bill_forex(v: &Voucher, i: usize, j: usize) -> Result<Option<&ForexAmount>, EngineError> {
    let too_many = || {
        invalid(
            "voucher",
            "the voucher has too many lines or bills to number",
        )
    };
    let i = u32::try_from(i).map_err(|_| too_many())?;
    let j = u32::try_from(j).map_err(|_| too_many())?;
    Ok(v.forex_for(ForexTarget::Bill(i, j)))
}

fn apply_origins(
    ctx: &Ctx<'_>,
    map: &mut BTreeMap<BillKey, BillState>,
    v: &Voucher,
) -> Result<(), EngineError> {
    for (i, line) in v.ledger_lines.iter().enumerate() {
        if !ctx.ledgers.contains(&line.ledger) {
            continue;
        }
        for (j, a) in line.bills.iter().enumerate() {
            let fx = bill_forex(v, i, j)?;
            match a.kind {
                BillRefKind::New => {
                    open_bill(ctx.books, map, line.ledger, v.date, a, RANK_NEW, fx)?;
                }
                BillRefKind::Advance => {
                    open_bill(ctx.books, map, line.ledger, v.date, a, RANK_ADVANCE, fx)?;
                }
                BillRefKind::Against | BillRefKind::OnAccount => {}
            }
        }
    }
    Ok(())
}

fn apply_settlements(
    ctx: &Ctx<'_>,
    map: &mut BTreeMap<BillKey, BillState>,
    v: &Voucher,
    early: bool,
) -> Result<(), EngineError> {
    for (i, line) in v.ledger_lines.iter().enumerate() {
        if !ctx.ledgers.contains(&line.ledger) {
            continue;
        }
        for (j, a) in line.bills.iter().enumerate() {
            match a.kind {
                BillRefKind::Against if early => {
                    settle_early(map, (line.ledger, v.date), a, bill_forex(v, i, j)?)?;
                }
                BillRefKind::Against => settle(ctx, map, line.ledger, a, bill_forex(v, i, j)?)?,
                BillRefKind::New | BillRefKind::Advance | BillRefKind::OnAccount => {}
            }
        }
    }
    Ok(())
}

/// Opens the bills that the projected ledgers' opening balances are made of (round s26, see
/// [`crate::opening_bills`]), each as a `New` reference dated by the bill.
fn apply_opening_bills(
    ctx: &Ctx<'_>,
    map: &mut BTreeMap<BillKey, BillState>,
) -> Result<(), EngineError> {
    for ledger in ctx.ledgers {
        let Some(entry) = ctx.books.masters.opening_bills.get(ledger) else {
            continue;
        };
        for b in &entry.bills {
            let a = BillAllocation {
                kind: BillRefKind::New,
                name: b.name.clone(),
                due_date: b.due_date,
                credit_days: None,
                amount: b.amount,
            };
            open_bill(
                ctx.books,
                map,
                *ledger,
                b.date,
                &a,
                RANK_NEW,
                b.forex.as_ref(),
            )?;
        }
    }
    Ok(())
}

/// Projects the counted vouchers. When a settlement cannot be applied only because its bill, or
/// part of it, is dated after the horizon, each reference holds the sum of what is dated so far
/// (see the module note).
fn project(ctx: &Ctx<'_>, h: Horizon) -> Result<BTreeMap<BillKey, BillState>, EngineError> {
    let strict = project_with(ctx, h, false);
    let Err(EngineError::StoredBillReference { .. }) = &strict else {
        return strict;
    };
    let whole = Horizon {
        regular_until: None,
        post_dated_until: Date::MAX,
    };
    match project_with(ctx, whole, false) {
        Ok(_) => project_with(ctx, h, true),
        Err(_) => strict,
    }
}

/// Adds a settlement to its reference without asking for the bill it settles.
fn settle_early(
    map: &mut BTreeMap<BillKey, BillState>,
    (ledger, date): (LedgerId, Date),
    a: &BillAllocation,
    fx: Option<&ForexAmount>,
) -> Result<(), EngineError> {
    let signed = signed_amount(a)?;
    let st = map.entry((ledger, a.name.clone())).or_default();
    if st.origin.is_none() {
        st.origin = Some(Origin {
            rank: RANK_EARLY,
            date,
            due: None,
        });
    }
    if let Some(f) = fx.filter(|f| !f.is_adjustment()) {
        let open = st.forex.map_or(Decimal::ZERO, |(_, open)| open);
        st.forex = Some((f.currency, open + f.signed(a.amount.side)));
    }
    st.open = st.open.checked_add(signed)?;
    Ok(())
}

/// The vouchers `among` names, or every voucher of the books, in the order of their ids.
fn read_from<'a, 'b>(
    books: &'a Books,
    among: Option<&'b [&'a Voucher]>,
) -> impl Iterator<Item = &'a Voucher> + use<'a, 'b> {
    let all = among.is_none().then(|| books.vouchers.values());
    let own = among.unwrap_or_default().iter().copied();
    own.chain(all.into_iter().flatten())
}

/// Whether `v` has a line on one of `ledgers`.
fn touches(v: &Voucher, ledgers: &BTreeSet<LedgerId>) -> bool {
    v.ledger_lines.iter().any(|l| ledgers.contains(&l.ledger))
}

/// Projects every counted voucher: all origins first (so order of entry cannot matter), then
/// all settlements in `(date, id)` order; with `early`, each settlement by [`settle_early`].
fn project_with(
    ctx: &Ctx<'_>,
    h: Horizon,
    early: bool,
) -> Result<BTreeMap<BillKey, BillState>, EngineError> {
    let mut counted: Vec<&Voucher> = Vec::new();
    for v in read_from(ctx.books, ctx.among) {
        // The kind is asked of every voucher read; only those of the ledgers are kept.
        if Some(v.id) != ctx.exclude && voucher_counts(ctx.books, v, h)? && touches(v, ctx.ledgers)
        {
            counted.push(v);
        }
    }
    counted.sort_by_key(|v| (v.date, v.id));
    let mut map = BTreeMap::new();
    apply_opening_bills(ctx, &mut map)?;
    for v in &counted {
        apply_origins(ctx, &mut map, v)?;
    }
    for v in &counted {
        // The fault is in this stored voucher, not in the one being checked: name it.
        apply_settlements(ctx, &mut map, v, early).map_err(|e| {
            EngineError::StoredBillReference {
                voucher: voucher_label(ctx.books, v),
                source: Box::new(e),
            }
        })?;
    }
    Ok(map)
}

/// The bills of `ledger` with a non-zero open amount as of `as_of`, sorted by `(date, name)`.
///
/// A ledger without bill-wise tracking has no bills. Counted vouchers are listed in the module
/// documentation.
///
/// # Errors
/// - [`EngineError::NotFound`] when the ledger does not exist.
/// - [`EngineError::Invalid`] when a bill-wise ledger has an opening balance with no opening
///   bills, when a due date and credit days disagree, or on malformed
///   allocations.
/// - [`EngineError::Duplicate`] for two `New` allocations of one name.
/// - [`EngineError::StoredBillReference`] naming the voucher whose settlement cannot be applied: it
///   exceeds the bill, is on the bill's own side, or names no bill.
/// - [`EngineError::Money`] on overflow.
pub fn open_bills(
    books: &Books,
    ledger: LedgerId,
    as_of: Date,
) -> Result<Vec<OpenBill>, EngineError> {
    list_open(books, ledger, as_of, None, None)
}

/// As [`open_bills`], with the allocations of `voucher` left out: the bills as they stand for an
/// alteration of that voucher, so a bill it settled is listed with what it settled open again,
/// and a bill it opened is not listed (round s32).
///
/// # Errors
/// As [`open_bills`].
pub fn open_bills_without(
    books: &Books,
    ledger: LedgerId,
    as_of: Date,
    voucher: VoucherId,
) -> Result<Vec<OpenBill>, EngineError> {
    list_open(books, ledger, as_of, Some(voucher), None)
}

fn list_open(
    books: &Books,
    ledger: LedgerId,
    as_of: Date,
    exclude: Option<VoucherId>,
    among: Option<&[&Voucher]>,
) -> Result<Vec<OpenBill>, EngineError> {
    let mut out = Vec::new();
    for ((_, name), st) in ledger_bills(books, ledger, as_of, exclude, among)? {
        let forex_open = st.forex.is_some_and(|(_, f)| !f.is_zero());
        if st.open.is_zero() && forex_open {
            return Err(invalid(
                format!("bill '{name}'"),
                "the bill is open in its foreign currency with nothing open in the company's \
                 currency; listing it would need a value the help pages do not give",
            ));
        }
        if st.open.is_zero() {
            continue;
        }
        let origin = st
            .origin
            .ok_or_else(|| invalid(format!("bill '{name}'"), "bill has no opening allocation"))?;
        out.push(OpenBill {
            ledger,
            name,
            date: origin.date,
            due: origin.due,
            open: SignedAmount::from_signed(st.open)?,
        });
    }
    out.sort_by(|a, b| (a.date, &a.name).cmp(&(b.date, &b.name)));
    Ok(out)
}

/// Every bill of a bill-wise `ledger` as of `as_of`; none for a ledger without bill-wise
/// tracking.
fn ledger_bills(
    books: &Books,
    ledger: LedgerId,
    as_of: Date,
    exclude: Option<VoucherId>,
    among: Option<&[&Voucher]>,
) -> Result<BTreeMap<BillKey, BillState>, EngineError> {
    let master = books
        .masters
        .ledgers
        .get(&ledger)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("ledger {}", ledger.0),
        })?;
    if master.bill_wise.is_none() {
        return Ok(BTreeMap::new());
    }
    if crate::opening_bills::opening_without_bills(books, master) {
        return Err(invalid(
            format!("ledger '{}' opening balance", master.name),
            "the opening balance has no bill-by-bill breakup, so open bills would omit it; \
             enter its opening bills first",
        ));
    }
    let ledgers = BTreeSet::from([ledger]);
    let ctx = Ctx {
        books,
        exclude,
        ledgers: &ledgers,
        among,
    };
    let horizon = Horizon {
        regular_until: Some(as_of),
        post_dated_until: as_of,
    };
    project(&ctx, horizon)
}

/// One amount added to or taken off a bill, or put on a ledger without a bill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BillMove {
    /// The voucher's date, or the opening bill's own.
    pub date: Date,
    /// The amount in the company's currency, Dr positive.
    pub amount: Paise,
    /// Whether it opens the bill (a new reference, an advance or an opening bill) rather than
    /// settles it; `true` for an amount without a bill.
    pub opens: bool,
}

/// A bill and everything that made it up to a date, settled in full or not (round s111).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillHistory {
    /// Bill name.
    pub name: String,
    /// Bill date, as in [`OpenBill`].
    pub date: Date,
    /// Due date, as in [`OpenBill`].
    pub due: Option<Date>,
    /// Whether it is a bill in a foreign currency.
    pub in_forex: bool,
    /// Its amounts by date; those of one voucher in the voucher's order.
    pub moves: Vec<BillMove>,
}

/// The bills of a ledger with their amounts, and what is on the ledger without a bill.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LedgerBills {
    /// The bills, sorted by `(date, name)`.
    pub bills: Vec<BillHistory>,
    /// The amounts set against no bill, by date.
    pub on_account: Vec<BillMove>,
}

/// Every bill of `ledger` with the amounts dated up to `as_of`, those settled in full included,
/// and the amounts set against no bill (round s111). The bills and the amounts without one add up
/// to the ledger's balance on every date.
///
/// # Errors
/// As [`open_bills`].
pub fn bill_histories(
    books: &Books,
    ledger: LedgerId,
    as_of: Date,
) -> Result<LedgerBills, EngineError> {
    histories(books, ledger, as_of, None)
}

fn histories(
    books: &Books,
    ledger: LedgerId,
    as_of: Date,
    among: Option<&[&Voucher]>,
) -> Result<LedgerBills, EngineError> {
    let states = ledger_bills(books, ledger, as_of, None, among)?;
    let mut moves: BTreeMap<&str, Vec<BillMove>> = BTreeMap::new();
    let mut on_account = Vec::new();
    let opening = books.masters.opening_bills.get(&ledger);
    for b in opening.iter().flat_map(|entry| &entry.bills) {
        moves.entry(&b.name).or_default().push(BillMove {
            date: b.date,
            amount: b.amount.to_signed()?,
            opens: true,
        });
    }
    let horizon = Horizon {
        regular_until: Some(as_of),
        post_dated_until: as_of,
    };
    for v in read_from(books, among) {
        // The kind is asked only of a voucher that touches the ledger.
        if !v.ledger_lines.iter().any(|l| l.ledger == ledger) || !voucher_counts(books, v, horizon)?
        {
            continue;
        }
        for line in v.ledger_lines.iter().filter(|l| l.ledger == ledger) {
            let mut without = line.amount.to_signed()?;
            for a in &line.bills {
                let opens = match a.kind {
                    BillRefKind::OnAccount => continue,
                    BillRefKind::New | BillRefKind::Advance => true,
                    BillRefKind::Against => false,
                };
                let amount = signed_amount(a)?;
                without = without.checked_sub(amount)?;
                moves.entry(&a.name).or_default().push(BillMove {
                    date: v.date,
                    amount,
                    opens,
                });
            }
            if !without.is_zero() {
                on_account.push(BillMove {
                    date: v.date,
                    amount: without,
                    opens: true,
                });
            }
        }
    }
    let mut bills = Vec::new();
    for ((_, name), state) in states {
        let origin = state
            .origin
            .ok_or_else(|| invalid(format!("bill '{name}'"), "bill has no opening allocation"))?;
        let mut moves = moves.remove(name.as_str()).unwrap_or_default();
        moves.sort_by_key(|m| m.date);
        bills.push(BillHistory {
            name,
            date: origin.date,
            due: origin.due,
            in_forex: state.forex.is_some(),
            moves,
        });
    }
    bills.sort_by(|a, b| (a.date, &a.name).cmp(&(b.date, &b.name)));
    on_account.sort_by_key(|m| m.date);
    Ok(LedgerBills { bills, on_account })
}

/// The bills of `ledger` in a foreign currency as of `as_of` with anything open in either
/// currency, sorted by `(date, name)` (round s26).
///
/// # Errors
/// As [`open_bills`].
pub fn forex_bills(
    books: &Books,
    ledger: LedgerId,
    as_of: Date,
) -> Result<Vec<ForexBill>, EngineError> {
    list_forex(books, ledger, as_of, None)
}

fn list_forex(
    books: &Books,
    ledger: LedgerId,
    as_of: Date,
    among: Option<&[&Voucher]>,
) -> Result<Vec<ForexBill>, EngineError> {
    let mut out = Vec::new();
    for ((_, name), st) in ledger_bills(books, ledger, as_of, None, among)? {
        let Some((currency, forex_open)) = st.forex else {
            continue;
        };
        if st.open.is_zero() && forex_open.is_zero() {
            continue;
        }
        let origin = st
            .origin
            .ok_or_else(|| invalid(format!("bill '{name}'"), "bill has no opening allocation"))?;
        let rate = match st.rate {
            OpeningRate::One(r) => Some(r),
            OpeningRate::None | OpeningRate::Several => None,
        };
        out.push(ForexBill {
            ledger,
            name,
            date: origin.date,
            currency,
            rate,
            forex_open,
            base_open: st.open,
        });
    }
    out.sort_by(|a, b| (a.date, &a.name).cmp(&(b.date, &b.name)));
    Ok(out)
}

/// Whether `v` counts in the books as of `as_of`: the vouchers bills are projected from (see the
/// module documentation).
///
/// # Errors
/// [`EngineError::Voucher`] for an unknown voucher type; [`EngineError::Invalid`] for bill
/// allocations on a voucher type that does not post to ledgers.
pub fn counts_as_of(books: &Books, v: &Voucher, as_of: Date) -> Result<bool, EngineError> {
    voucher_counts(
        books,
        v,
        Horizon {
            regular_until: Some(as_of),
            post_dated_until: as_of,
        },
    )
}

/// Checks the bill references on `v` against the bills already in `books` (spec section 5,
/// invariant 2): every `Against` must name an existing bill on the same ledger, on the opposite
/// side, and must not settle more than is open. Settlements are checked cumulatively, so two
/// lines of one voucher cannot together over-settle. If `v` is already stored in `books`
/// (an alteration), its stored allocations are ignored. Settlements are checked against every
/// counted voucher regardless of date, so a back-dated entry cannot over-settle a bill that a
/// later voucher already settled.
///
/// That allocations add up to their line is checked by model validation, not here. A cancelled
/// voucher carries no amounts and is accepted.
///
/// # Errors
/// - [`EngineError::OverSettled`] when a settlement exceeds the open amount (including a closed
///   bill, open amount zero).
/// - [`EngineError::Voucher`] with [`VoucherError::BillOnWrongLedger`],
///   [`VoucherError::UnknownLedger`] or [`VoucherError::UnknownVoucherType`].
/// - [`EngineError::NotFound`] when the named bill does not exist anywhere.
/// - [`EngineError::Duplicate`] for a `New` whose name is already a bill on the ledger.
/// - [`EngineError::Invalid`] for allocations on a ledger that is not bill-wise, an `Against` on
///   the same side as the bill, a zero or negative amount, or a due date that contradicts the
///   credit days.
/// - [`EngineError::StoredBillReference`] when a voucher already in the books, not `v`, has a
///   reference that cannot be applied.
pub fn validate_bill_refs(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    match v.status {
        VoucherStatus::Cancelled => return Ok(()),
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => {}
    }
    let mut touched = BTreeSet::new();
    for line in v.ledger_lines.iter().filter(|l| !l.bills.is_empty()) {
        let master = books
            .masters
            .ledgers
            .get(&line.ledger)
            .ok_or(VoucherError::UnknownLedger(line.ledger))?;
        if master.bill_wise.is_none() {
            return Err(invalid(
                format!("ledger '{}'", master.name),
                "bill references need a bill-wise ledger; enable bill-wise tracking on it first",
            ));
        }
        touched.insert(line.ledger);
    }
    if touched.is_empty() {
        return Ok(());
    }
    effect_of(books, v)?;
    let ctx = Ctx {
        books,
        exclude: Some(v.id),
        ledgers: &touched,
        among: None,
    };
    let horizon = Horizon {
        regular_until: None,
        post_dated_until: v.date,
    };
    let mut map = project(&ctx, horizon)?;
    apply_origins(&ctx, &mut map, v)?;
    apply_settlements(&ctx, &mut map, v, false)
}

/// A bill reference in the books that cannot be applied (round s110).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillProblem {
    /// The voucher at fault, by type, number and date, or the ledger when it is its opening
    /// balance.
    pub object: String,
    /// The party ledger whose bills cannot be worked out.
    pub ledger: String,
    /// What is wrong.
    pub reason: String,
}

/// Every bill reference that stops the bills of its ledger from being worked out: the checks of
/// [`open_bills`] over the whole of `books`, going on after each fault instead of stopping at it.
/// Vouchers written without those checks (an import) are looked at with this.
///
/// A ledger whose opening balance has no bills of its own is one problem, however many references
/// to its older bills there are: entering the opening bills answers them all.
#[must_use]
pub fn bill_problems(books: &Books) -> Vec<BillProblem> {
    let (unopened, ledgers): (BTreeSet<LedgerId>, BTreeSet<LedgerId>) = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.bill_wise.is_some())
        .map(|l| l.id)
        .partition(|id| {
            let master = books.masters.ledgers.get(id);
            master.is_some_and(|l| crate::opening_bills::opening_without_bills(books, l))
        });
    let ctx = Ctx {
        books,
        exclude: None,
        ledgers: &ledgers,
        among: None,
    };
    let everything = Horizon {
        regular_until: None,
        post_dated_until: Date::MAX,
    };
    let mut out = Vec::new();
    let mut counted: Vec<&Voucher> = books
        .vouchers
        .values()
        .filter(|v| voucher_counts(books, v, everything).unwrap_or(false))
        .collect();
    counted.sort_by_key(|v| (v.date, v.id));
    for id in &unopened {
        let named = counted.iter().any(|v| {
            v.ledger_lines
                .iter()
                .any(|l| l.ledger == *id && l.bills.iter().any(|b| b.kind == BillRefKind::Against))
        });
        if named {
            out.push(BillProblem {
                object: ledger_label(books, *id),
                ledger: ledger_label(books, *id),
                reason: "its opening balance has no bills of its own, and vouchers settle bills \
                         on it; enter its opening bills"
                    .to_owned(),
            });
        }
    }
    let mut map = BTreeMap::new();
    if let Err(e) = apply_opening_bills(&ctx, &mut map) {
        out.push(BillProblem {
            object: "opening bills".to_owned(),
            ledger: "a party".to_owned(),
            reason: e.to_string(),
        });
    }
    for opening in [true, false] {
        for v in &counted {
            for (ledger, e) in reference_faults(&ctx, &mut map, v, opening) {
                out.push(BillProblem {
                    object: voucher_label(books, v),
                    ledger: ledger_label(books, ledger),
                    reason: e.to_string(),
                });
            }
        }
    }
    out
}

/// Applies the references of `v` that open bills (`opening`) or settle them, one by one, and
/// gives those that cannot be applied.
fn reference_faults(
    ctx: &Ctx<'_>,
    map: &mut BTreeMap<BillKey, BillState>,
    v: &Voucher,
    opening: bool,
) -> Vec<(LedgerId, EngineError)> {
    let mut out = Vec::new();
    for (i, line) in v.ledger_lines.iter().enumerate() {
        if !ctx.ledgers.contains(&line.ledger) {
            continue;
        }
        for (j, a) in line.bills.iter().enumerate() {
            let rank = match a.kind {
                BillRefKind::New if opening => Some(RANK_NEW),
                BillRefKind::Advance if opening => Some(RANK_ADVANCE),
                BillRefKind::Against if !opening => None,
                BillRefKind::New
                | BillRefKind::Advance
                | BillRefKind::Against
                | BillRefKind::OnAccount => continue,
            };
            let done = bill_forex(v, i, j).and_then(|fx| match rank {
                Some(rank) => open_bill(ctx.books, map, line.ledger, v.date, a, rank, fx),
                // Looked up here: `missing_bill` reads every voucher for each bill not found.
                None if !map.contains_key(&(line.ledger, a.name.clone())) => {
                    Err(EngineError::NotFound {
                        what: format!(
                            "bill '{}' on {}",
                            a.name,
                            ledger_label(ctx.books, line.ledger)
                        ),
                    })
                }
                None => settle(ctx, map, line.ledger, a, fx),
            });
            if let Err(e) = done {
                out.push((line.ledger, e));
            }
        }
    }
    out
}

/// Whether any voucher records a bill allocation on `ledger` with an amount in a foreign
/// currency (round s26). Reports that show bills only in the company's currency use this to say
/// they cannot show such a ledger, instead of listing a forex difference as an ordinary bill.
#[must_use]
pub fn has_forex_bills(books: &Books, ledger: LedgerId) -> bool {
    forex_among(books, ledger, books.vouchers.values())
}

/// [`has_forex_bills`] with the vouchers of the ledger given.
fn forex_among<'a>(
    books: &Books,
    ledger: LedgerId,
    mut vouchers: impl Iterator<Item = &'a Voucher>,
) -> bool {
    let opening = books
        .masters
        .opening_bills
        .get(&ledger)
        .is_some_and(|o| o.bills.iter().any(|b| b.forex.is_some()));
    opening
        || vouchers.any(|v| {
            v.rare.forex.iter().any(|f| match f.target {
                ForexTarget::Bill(i, _) => v
                    .ledger_lines
                    .get(i as usize)
                    .is_some_and(|l| l.ledger == ledger),
                ForexTarget::Line(_) | ForexTarget::Item(_) => false,
            })
        })
}
