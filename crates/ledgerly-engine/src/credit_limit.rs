//! Credit limits (round s110): what a party owes against its limit, and what a change to the
//! vouchers would do to it.
//!
//! Sources, all read 2026-12-21:
//! <https://help.tallysolutions.com/set-up-receivables-and-payables-tracking-in-tallyprime/> (a
//! limit on a customer or supplier ledger, with or without bill-wise tracking),
//! <https://help.tallysolutions.com/monitor-customer-credit-usage-in-tallyprime/> ("Credit usage
//! is the amount currently outstanding from that customer") and
//! <https://help.tallysolutions.com/docs/te9rel66/sales/sales-of-goods-services-tally.htm>
//! ("Post-dated transactions ... get converted to accounting transactions on the voucher date.
//! The credit limit will not be considered until the transaction is converted"; "transactions like
//! sales order, which do not affect your book of accounts can be passed"; and the warning for
//! "pending outstanding bills for a party during transactions").
//!
//! # What counts
//!
//! What a party owes is the debit balance of its ledger, the figure the ledger itself shows:
//!
//! - the **opening balance**, with its side;
//! - every **regular** voucher, whatever its date: a back-dated invoice raises what is owed now;
//! - a **post-dated** voucher from its date on, compared with `today`: a post-dated cheque in hand
//!   does not make room, and a post-dated invoice takes none until its date;
//! - except that a **post-dated receipt** counts at once for a party that has the choice for it
//!   ([`check_events_counting`]), which is off unless the user turns it on: "Enable Override
//!   credit limit using post-dated transactions, if required. This allows you to manage credit
//!   limit by recording post-dated receipt vouchers" (the first page above, read 2026-12-25). Only
//!   receipt vouchers are named there, so a post-dated invoice or journal still waits for its
//!   date;
//! - never an **optional** or **cancelled** voucher, a memorandum or a reversing journal; an order
//!   or a delivery note posts nothing, so it changes nothing here;
//! - **receipts** and **advances** reduce it as soon as they are saved, whether or not they are
//!   set against a bill: a customer who has paid ahead owes the difference;
//! - for a party billed in a **foreign currency**, each voucher counts at the value it was posted
//!   at in the company's currency, and the limit is in the company's currency. An exchange
//!   difference not yet adjusted is in that balance, as it is in the ledger.
//!
//! The limit is on what the party owes the company. What the company owes a supplier (a limit the
//! supplier gives) is a credit balance and is never compared with it.
//!
//! # When a change is questioned
//!
//! Only a change that raises what the party owes. An altered voucher is taken out as it was and
//! put back as it will be, so it is never counted twice: an alteration that leaves the party's
//! amount as it is, or lowers it, is never questioned, even with the party over its limit.
//! Cancelling or deleting a voucher is not questioned: it corrects a record. The balance may stand
//! at the limit; one paisa more passes it.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, DrCr, LedgerId, Outcome, Paise, SignedAmount, Unsupported, VoucherTypeId,
};
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, Books, CreditTerms, Ledger, MasterSnapshot, ReservedGroup,
    Voucher, VoucherStatus,
};
use ledgerly_store::Event;

use crate::EngineError;
use crate::bills::BillIndex;

/// A bill past its due date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverdueBill {
    /// The bill's name.
    pub name: String,
    /// The day it was due.
    pub due: Date,
    /// What is open on it, in the company's currency.
    pub open: Paise,
}

/// What a change would do to one party that has credit terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditExcess {
    /// The party's ledger.
    pub ledger: LedgerId,
    /// Its name.
    pub party: String,
    /// The balance without the vouchers being saved (an altered one is left out as it was).
    pub balance: SignedAmount,
    /// The post-dated receipts taken off that balance before their date, for a party that has the
    /// choice for it; zero for any other.
    pub post_dated: Paise,
    /// What the vouchers being saved add to the party's ledger.
    pub voucher: SignedAmount,
    /// The balance once they are saved.
    pub after: SignedAmount,
    /// The party's limit, when it has one.
    pub limit: Option<Paise>,
    /// How far `after` is above the limit; zero when only overdue bills are questioned.
    pub excess: Paise,
    /// The bills past their due date, oldest first, when the party's bills are to be checked;
    /// `Unsupported` when they cannot be read, which is never taken as none.
    pub overdue: Outcome<Vec<OverdueBill>>,
}

impl CreditExcess {
    /// Whether the limit is passed or a bill is overdue; `false` when all there is to say is that
    /// the overdue bills could not be read.
    #[must_use]
    pub fn breaks_terms(&self) -> bool {
        !self.excess.is_zero()
            || match &self.overdue {
                Outcome::Value(bills) => !bills.is_empty(),
                Outcome::Unsupported(_) => false,
            }
    }
}

/// Where one party stands against its credit terms on a date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditPosition {
    /// The terms.
    pub terms: CreditTerms,
    /// The party's name.
    pub party: String,
    /// Its balance on the date.
    pub balance: SignedAmount,
    /// The post-dated receipts dated after it, which count against the limit for a party that has
    /// the choice for it; zero for any other. They are not in `balance`.
    pub post_dated: Paise,
    /// How far the balance is above the limit; zero when it is not, or there is no limit.
    pub excess: Paise,
    /// The bills past their due date, oldest first; empty when they are not checked for this
    /// party.
    pub overdue: Outcome<Vec<OverdueBill>>,
}

fn invalid(field: impl Into<String>, reason: impl Into<String>) -> EngineError {
    EngineError::Invalid {
        field: field.into(),
        reason: reason.into(),
    }
}

/// Whether `ledger` sits under Sundry Debtors or Sundry Creditors ("You can set credit limits for
/// ledgers grouped under Sundry Debtors and Sundry Creditors", the sales page above).
#[must_use]
pub fn takes_credit_terms(books: &Books, ledger: &Ledger) -> bool {
    let mut current = ledger.group;
    // The hop bound stops a cyclic chart.
    for _ in 0..=books.masters.groups.len() {
        let Some(group) = current.and_then(|id| books.masters.groups.get(&id)) else {
            return false;
        };
        if matches!(
            group.reserved,
            Some(ReservedGroup::SundryDebtors | ReservedGroup::SundryCreditors)
        ) {
            return true;
        }
        current = group.parent;
    }
    false
}

/// Saves the credit terms of several party ledgers in one change. Terms with no limit and no check
/// for overdue bills remove what the ledger had.
///
/// # Errors
/// [`EngineError::NotFound`] for an unknown ledger; [`EngineError::Invalid`] for a ledger named
/// twice or not under Sundry Debtors or Sundry Creditors, a negative limit, or a check for overdue
/// bills on a ledger that keeps no bills or whose opening balance has no opening bills.
pub fn set_credit_terms(
    terms: &[CreditTerms],
    books: &Books,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    let mut seen = BTreeSet::new();
    let mut events = Vec::new();
    for new in terms {
        let ledger =
            books
                .masters
                .ledgers
                .get(&new.ledger)
                .ok_or_else(|| EngineError::NotFound {
                    what: format!("ledger id {}", new.ledger.0),
                })?;
        let field = format!("credit limit of '{}'", ledger.name);
        if !seen.insert(new.ledger) {
            return Err(invalid(field, "the ledger is listed twice"));
        }
        let before = books.masters.credit_terms.get(&new.ledger);
        if new.limit.is_none() && !new.check_overdue {
            events.extend(before.map(|b| Event::MasterDeleted(MasterSnapshot::CreditTerms(*b))));
            continue;
        }
        if before == Some(new) {
            continue;
        }
        if !takes_credit_terms(books, ledger) {
            return Err(invalid(
                field,
                "only a ledger under Sundry Debtors or Sundry Creditors has a credit limit",
            ));
        }
        if new.limit.is_some_and(Paise::is_negative) {
            return Err(invalid(
                field,
                "the limit is negative; leave it blank for no limit, or type 0 for no credit",
            ));
        }
        if new.check_overdue && ledger.bill_wise.is_none() {
            return Err(invalid(
                field,
                "overdue bills can be checked only for a ledger that keeps balances bill by bill; \
                 turn bill-wise on first",
            ));
        }
        if new.check_overdue && crate::opening_bills::opening_without_bills(books, ledger) {
            return Err(invalid(
                field,
                "the opening balance has no opening bills, so its overdue bills cannot be known; \
                 enter them first",
            ));
        }
        events.push(match before {
            None => Event::MasterCreated(MasterSnapshot::CreditTerms(*new)),
            Some(b) => Event::MasterAltered {
                before: MasterSnapshot::CreditTerms(*b),
                after: MasterSnapshot::CreditTerms(*new),
            },
        });
    }
    Ok(Outcome::Value(events))
}

/// Whether a voucher of this type, status and date is in a party's balance. `regular_until` cuts
/// regular vouchers for a balance on a date; the check of a change passes `None`.
pub(crate) fn counts(
    books: &Books,
    type_id: VoucherTypeId,
    status: VoucherStatus,
    date: Date,
    regular_until: Option<Date>,
    today: Date,
) -> Result<bool, EngineError> {
    let in_time = match status {
        VoucherStatus::Regular => regular_until.is_none_or(|until| date <= until),
        VoucherStatus::PostDated => date <= today,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    };
    if !in_time {
        return Ok(false);
    }
    let kind = books
        .masters
        .voucher_types
        .get(&type_id)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("voucher type {}", type_id.0),
        })?;
    Ok(match kind.base {
        BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal => false,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => true,
    })
}

/// The balances, Dr positive, of `wanted`: opening balances and every voucher that counts.
fn balances(
    books: &Books,
    wanted: &BTreeSet<LedgerId>,
    regular_until: Option<Date>,
    today: Date,
) -> Result<BTreeMap<LedgerId, Paise>, EngineError> {
    let mut out = BTreeMap::new();
    for id in wanted {
        let ledger = books
            .masters
            .ledgers
            .get(id)
            .ok_or_else(|| EngineError::NotFound {
                what: format!("ledger id {}", id.0),
            })?;
        out.insert(*id, ledger.opening.to_signed()?);
    }
    for posting in &books.postings {
        let Some(sum) = out.get_mut(&posting.ledger) else {
            continue;
        };
        if counts(
            books,
            posting.type_id,
            posting.status,
            posting.date,
            regular_until,
            today,
        )? {
            *sum = sum.checked_add(posting.amount.to_signed()?)?;
        }
    }
    Ok(out)
}

/// The credits of post-dated receipts dated after `today` on each ledger of `early`, the parties
/// whose limit counts them at once; never negative. A ledger with none is left out.
fn early_receipts(
    books: &Books,
    early: &BTreeSet<LedgerId>,
    today: Date,
) -> Result<BTreeMap<LedgerId, Paise>, EngineError> {
    let mut out: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    if early.is_empty() {
        return Ok(out);
    }
    // The postings are in date order: those up to `today` are passed over without reading them.
    let later = books.postings.partition_point(|p| p.date <= today);
    for p in books.postings.iter_from(later) {
        if early.contains(&p.ledger)
            && p.amount.side == DrCr::Cr
            && is_early_receipt(books, p.type_id, p.status, p.date, today)?
        {
            let sum = out.entry(p.ledger).or_insert(Paise::ZERO);
            *sum = sum.checked_add(p.amount.amount)?;
        }
    }
    Ok(out)
}

/// Whether a voucher is a post-dated receipt whose date has not come.
fn is_early_receipt(
    books: &Books,
    type_id: VoucherTypeId,
    status: VoucherStatus,
    date: Date,
    today: Date,
) -> Result<bool, EngineError> {
    if status != VoucherStatus::PostDated || date <= today {
        return Ok(false);
    }
    let kind = books
        .masters
        .voucher_types
        .get(&type_id)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("voucher type {}", type_id.0),
        })?;
    Ok(kind.base == BaseVoucherKind::Receipt)
}

/// What `voucher` puts on each ledger that has credit terms, Dr positive; nothing for a voucher
/// that does not count today.
fn effect(
    books: &Books,
    voucher: &Voucher,
    today: Date,
    early: &BTreeSet<LedgerId>,
) -> Result<BTreeMap<LedgerId, Paise>, EngineError> {
    let mut out: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    let (type_id, status, date) = (voucher.type_id, voucher.status, voucher.date);
    let now = counts(books, type_id, status, date, None, today)?;
    let receipt = !early.is_empty() && is_early_receipt(books, type_id, status, date, today)?;
    if !now && !receipt {
        return Ok(out);
    }
    for line in &voucher.ledger_lines {
        let taken = now || (early.contains(&line.ledger) && line.amount.side == DrCr::Cr);
        if taken && books.masters.credit_terms.contains_key(&line.ledger) {
            let sum = out.entry(line.ledger).or_insert(Paise::ZERO);
            *sum = sum.checked_add(line.amount.to_signed()?)?;
        }
    }
    Ok(out)
}

/// What the vouchers of one change put on a party: as they were, and as they will be.
#[derive(Debug, Default, Clone, Copy)]
struct Moved {
    was: Paise,
    will_be: Paise,
}

/// Adds one voucher's change to `moved`, leaving out a party it leaves as it was (a voucher that
/// only changes number stands in the same commit as the one being saved).
fn note(
    moved: &mut BTreeMap<LedgerId, Moved>,
    was: &BTreeMap<LedgerId, Paise>,
    will_be: &BTreeMap<LedgerId, Paise>,
) -> Result<(), EngineError> {
    for id in was.keys().chain(will_be.keys()).collect::<BTreeSet<_>>() {
        let old = was.get(id).copied().unwrap_or(Paise::ZERO);
        let new = will_be.get(id).copied().unwrap_or(Paise::ZERO);
        if old == new {
            continue;
        }
        let sum = moved.entry(*id).or_default();
        sum.was = sum.was.checked_add(old)?;
        sum.will_be = sum.will_be.checked_add(new)?;
    }
    Ok(())
}

/// The bills the vouchers open: they are the change's own and are not held against it.
fn opened(vouchers: &[&Voucher]) -> BTreeSet<(LedgerId, String)> {
    vouchers
        .iter()
        .flat_map(|v| &v.ledger_lines)
        .flat_map(|line| line.bills.iter().map(|bill| (line.ledger, bill)))
        .filter(|(_, bill)| match bill.kind {
            BillRefKind::New | BillRefKind::Advance => true,
            BillRefKind::Against | BillRefKind::OnAccount => false,
        })
        .map(|(ledger, bill)| (ledger, bill.name.clone()))
        .collect()
}

/// The bills of `ledger` the party has not paid that were due before `today`, oldest first,
/// leaving out `own`. A bill in a foreign currency that is settled in full there, with only an
/// exchange difference left on it, is not owed.
fn overdue_bills(
    read: &BillIndex<'_>,
    ledger: &Ledger,
    today: Date,
    own: &BTreeSet<(LedgerId, String)>,
) -> Outcome<Vec<OverdueBill>> {
    let unread = |reason: String| {
        Outcome::Unsupported(Unsupported {
            what: format!("the overdue bills of '{}'", ledger.name),
            reason,
        })
    };
    if ledger.bill_wise.is_none() {
        return unread("the ledger no longer keeps balances bill by bill".to_owned());
    }
    let bills = read
        .open_bills(ledger.id, today)
        .and_then(|bills| Ok((bills, read.forex_bills(ledger.id, today)?)));
    let (bills, forex) = match bills {
        Ok(read) => read,
        Err(e) => return unread(e.to_string()),
    };
    let settled: BTreeSet<&str> = forex
        .iter()
        .filter(|b| b.forex_open.is_zero())
        .map(|b| b.name.as_str())
        .collect();
    let mut out: Vec<OverdueBill> = bills
        .into_iter()
        .filter(|b| b.open.side == DrCr::Dr)
        .filter(|b| !settled.contains(b.name.as_str()))
        .filter(|b| !own.contains(&(ledger.id, b.name.clone())))
        .filter_map(|b| {
            let due = b.due.filter(|due| *due < today)?;
            Some(OverdueBill {
                name: b.name,
                due,
                open: b.open.amount,
            })
        })
        .collect();
    out.sort_by(|a, b| (a.due, &a.name).cmp(&(b.due, &b.name)));
    Outcome::Value(out)
}

/// The vouchers of the parties in `ledgers` whose overdue bills are checked, read once for all of
/// them.
fn read_bills(books: &Books, ledgers: impl Iterator<Item = LedgerId>) -> BillIndex<'_> {
    let checked = |id: &LedgerId| {
        let terms = books.masters.credit_terms.get(id);
        terms.is_some_and(|t| t.check_overdue)
    };
    let ledgers: BTreeSet<LedgerId> = ledgers.filter(checked).collect();
    BillIndex::of(books, &ledgers)
}

/// How far `owed` (Dr positive) is above `limit`.
fn above(owed: Paise, limit: Option<Paise>) -> Result<Paise, EngineError> {
    match limit {
        Some(limit) if owed > limit => Ok(owed.checked_sub(limit)?),
        Some(_) | None => Ok(Paise::ZERO),
    }
}

/// The parties whose credit terms the vouchers `events` post or alter would break, or whose
/// overdue bills cannot be read, by ledger; empty when there is nothing to question. `books` are
/// the books before the events. See the module note for what counts.
///
/// # Errors
/// [`EngineError::NotFound`] when a ledger or a voucher type is missing; [`EngineError::Money`] on
/// overflow.
pub fn check_events(
    events: &[Event],
    books: &Books,
    today: Date,
) -> Result<Vec<CreditExcess>, EngineError> {
    check_events_counting(events, books, today, &BTreeSet::new())
}

/// [`check_events`], with the post-dated receipts of the parties in `early` counted as soon as they
/// are saved.
///
/// # Errors
/// As [`check_events`].
pub fn check_events_counting(
    events: &[Event],
    books: &Books,
    today: Date,
    early: &BTreeSet<LedgerId>,
) -> Result<Vec<CreditExcess>, EngineError> {
    if books.masters.credit_terms.is_empty() {
        return Ok(Vec::new());
    }
    let mut moved = BTreeMap::new();
    let mut vouchers: Vec<&Voucher> = Vec::new();
    for event in events {
        if let Event::VoucherPosted(v) = event {
            note(
                &mut moved,
                &BTreeMap::new(),
                &effect(books, v, today, early)?,
            )?;
            vouchers.push(v);
        } else if let Event::VoucherAltered { before, after } = event {
            let (was, will_be) = (
                effect(books, before, today, early)?,
                effect(books, after, today, early)?,
            );
            note(&mut moved, &was, &will_be)?;
            vouchers.extend([before, after]);
        }
    }
    moved.retain(|_, m| m.will_be > m.was);
    if moved.is_empty() {
        return Ok(Vec::new());
    }
    let own = opened(&vouchers);
    let standing = balances(books, &moved.keys().copied().collect(), None, today)?;
    let receipts = early_receipts(books, early, today)?;
    let read = read_bills(books, moved.keys().copied());
    let mut out = Vec::new();
    for (id, m) in moved {
        let (Some(terms), Some(ledger), Some(now)) = (
            books.masters.credit_terms.get(&id),
            books.masters.ledgers.get(&id),
            standing.get(&id),
        ) else {
            continue;
        };
        let post_dated = receipts.get(&id).copied().unwrap_or(Paise::ZERO);
        let without = now.checked_sub(post_dated)?.checked_sub(m.was)?;
        let after = without.checked_add(m.will_be)?;
        let excess = CreditExcess {
            ledger: id,
            party: ledger.name.clone(),
            balance: SignedAmount::from_signed(without)?,
            post_dated,
            voucher: SignedAmount::from_signed(m.will_be)?,
            after: SignedAmount::from_signed(after)?,
            limit: terms.limit,
            excess: above(after, terms.limit)?,
            overdue: if terms.check_overdue {
                overdue_bills(&read, ledger, today, &own)
            } else {
                Outcome::Value(Vec::new())
            },
        };
        if excess.breaks_terms() || matches!(excess.overdue, Outcome::Unsupported(_)) {
            out.push(excess);
        }
    }
    Ok(out)
}

/// Every party with credit terms and where it stands at the end of `as_of`, by name: vouchers
/// dated up to that day count, as in the ledger.
///
/// # Errors
/// As [`check_events`].
pub fn positions(books: &Books, as_of: Date) -> Result<Vec<CreditPosition>, EngineError> {
    positions_counting(books, as_of, &BTreeSet::new())
}

/// [`positions`], with the post-dated receipts of the parties in `early` that are dated after
/// `as_of` counted against their limits.
///
/// # Errors
/// As [`check_events`].
pub fn positions_counting(
    books: &Books,
    as_of: Date,
    early: &BTreeSet<LedgerId>,
) -> Result<Vec<CreditPosition>, EngineError> {
    let wanted = books.masters.credit_terms.keys().copied().collect();
    let standing = balances(books, &wanted, Some(as_of), as_of)?;
    let receipts = early_receipts(books, early, as_of)?;
    let read = read_bills(books, standing.keys().copied());
    let mut out = Vec::new();
    for (id, owed) in standing {
        let (Some(terms), Some(ledger)) = (
            books.masters.credit_terms.get(&id),
            books.masters.ledgers.get(&id),
        ) else {
            continue;
        };
        let post_dated = receipts.get(&id).copied().unwrap_or(Paise::ZERO);
        out.push(CreditPosition {
            terms: *terms,
            party: ledger.name.clone(),
            balance: SignedAmount::from_signed(owed)?,
            post_dated,
            excess: above(owed.checked_sub(post_dated)?, terms.limit)?,
            overdue: if terms.check_overdue {
                overdue_bills(&read, ledger, as_of, &BTreeSet::new())
            } else {
                Outcome::Value(Vec::new())
            },
        });
    }
    out.sort_by(|a, b| (&a.party, a.terms.ledger).cmp(&(&b.party, b.terms.ledger)));
    Ok(out)
}
