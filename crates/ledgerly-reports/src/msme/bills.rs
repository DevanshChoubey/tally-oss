//! The bills of the suppliers with recorded facts, read from the books' bill references, and what
//! settled each.
//!
//! * A bill is a New Ref on the credit side of the supplier's ledger in a purchase or a journal.
//!   One opened by any other voucher, or an opening bill, is listed with its last day to pay
//!   refused: the books do not say what was supplied or when it was accepted.
//! * The day of acceptance is the one recorded on the bill
//!   ([`ledgerly_model::RareFields::acceptance_date`]), else the supplier's invoice date. With
//!   neither, or with a date of supply that differs from the invoice date, it is refused.
//! * A payment voucher's debit against the bill's name (or an advance of that name) pays it. A
//!   debit note reduces it. A debit in any other voucher settles it in a way the books do not
//!   call payment, so nothing is said about when it was paid.
//! * Debits and credits tied to no bill are kept apart ([`Account::loose`],
//!   [`Account::unbilled`]).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, DrCr, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_engine::opening_bills::opening_without_bills;
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, Books, Ledger, LedgerLine, MsmeHistory, Voucher,
    VoucherStatus,
};

use super::law::{Cover, cover, pay_by};
use super::{Figure, SupplierFacts};
use crate::ReportError;

/// How a debit settled a bill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum How {
    /// A payment voucher.
    Paid,
    /// A debit note.
    Reduced,
    /// Any other voucher.
    Unclear,
}

/// One debit against a bill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Settlement {
    pub(super) date: Date,
    pub(super) voucher: VoucherId,
    pub(super) amount: Paise,
    pub(super) how: How,
}

/// One bill of a supplier.
#[derive(Debug, Clone)]
pub(super) struct Bill<'a> {
    pub(super) name: String,
    /// The voucher that opened it; `None` for an opening bill.
    pub(super) voucher: Option<&'a Voucher>,
    /// The supplier's invoice date, else the voucher's.
    pub(super) date: Date,
    pub(super) amount: Paise,
    /// The day of acceptance, or why it is not known.
    pub(super) accepted: Result<Date, String>,
    /// Whether s.15 covers it, judged on the day of acceptance.
    pub(super) cover: Cover,
    /// The last day to pay, or why it is not known. Not meaningful while `cover` is `Not`.
    pub(super) pay_by: Result<Date, String>,
    /// What settled it, by date and voucher.
    pub(super) settled: Vec<Settlement>,
    /// Why the bill's own amount cannot be followed, if it cannot.
    pub(super) fault: Option<String>,
}

impl Bill<'_> {
    /// What the settlements dated on or before `day` leave unpaid.
    pub(super) fn unpaid_on(&self, day: Date) -> Result<Figure, ReportError> {
        if let Some(fault) = &self.fault {
            return Ok(Err(fault.clone()));
        }
        let mut left = self.amount;
        for s in self.settled.iter().filter(|s| s.date <= day) {
            left = left.checked_sub(s.amount)?;
        }
        Ok(if left.is_negative() {
            Err(format!(
                "bill {} is settled for more than its amount",
                self.name
            ))
        } else {
            Ok(left)
        })
    }
}

/// A supplier's account: its bills and what is tied to none.
#[derive(Debug, Clone)]
pub(super) struct Account<'a> {
    pub(super) ledger: &'a Ledger,
    pub(super) bills: Vec<Bill<'a>>,
    /// What debits the supplier without paying a bill in the books, as a reason names it, with
    /// its date: a payment on account, or an advance not yet set against a bill.
    pub(super) loose: Vec<(Date, String)>,
    /// Vouchers that credit the supplier without a bill, with the amount.
    pub(super) unbilled: Vec<(&'a Voucher, Paise)>,
    /// Why the account has no bills to follow, if it has none.
    pub(super) fault: Option<String>,
}

/// Whether vouchers of `base` post to ledgers and count in the actual books.
fn posts(base: BaseVoucherKind) -> bool {
    match base {
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote => true,
        BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => false,
    }
}

/// Whether a voucher of `base` can hold a supplier's bill.
fn opens_a_bill(base: BaseVoucherKind) -> bool {
    base == BaseVoucherKind::Purchase || base == BaseVoucherKind::Journal
}

fn how(base: BaseVoucherKind) -> How {
    if base == BaseVoucherKind::Payment {
        How::Paid
    } else if base == BaseVoucherKind::DebitNote {
        How::Reduced
    } else {
        How::Unclear
    }
}

/// The counted vouchers dated on or before `until`, by date and id, with their base kind.
pub(super) fn counted(
    books: &Books,
    until: Date,
) -> Result<Vec<(BaseVoucherKind, &Voucher)>, ReportError> {
    let mut out = Vec::new();
    for v in books.vouchers.values().filter(|v| v.date <= until) {
        match v.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => {}
            VoucherStatus::Optional | VoucherStatus::Cancelled => continue,
        }
        let base = books
            .masters
            .voucher_types
            .get(&v.type_id)
            .ok_or_else(|| ReportError::NotFound {
                what: format!("voucher type {}", v.type_id.0),
            })?
            .base;
        if posts(base) {
            out.push((base, v));
        }
    }
    out.sort_by_key(|(_, v)| (v.date, v.id));
    Ok(out)
}

/// The accounts of the suppliers in `facts` that s.15 may cover on some day, by name, from the
/// vouchers dated on or before `until`.
pub(super) fn accounts<'a>(
    books: &'a Books,
    facts: &SupplierFacts,
    until: Date,
) -> Result<Vec<Account<'a>>, ReportError> {
    let vouchers = counted(books, until)?;
    // Each supplier's lines apart, read once: a report over many suppliers that looked through
    // every voucher for each was slow.
    let mut own: BTreeMap<LedgerId, Vec<Line<'_>>> =
        facts.keys().map(|id| (*id, Vec::new())).collect();
    for (base, v) in &vouchers {
        for line in &v.ledger_lines {
            if let Some(lines) = own.get_mut(&line.ledger) {
                lines.push((*base, *v, line));
            }
        }
    }
    let mut out = Vec::new();
    for (id, history) in facts {
        let Some(ledger) = books.masters.ledgers.get(id) else {
            continue;
        };
        if never_covered(history) {
            continue;
        }
        let lines = own.remove(id).unwrap_or_default();
        out.push(account(books, ledger, history, lines)?);
    }
    out.sort_by(|a, b| {
        (a.ledger.name.as_str(), a.ledger.id).cmp(&(b.ledger.name.as_str(), b.ledger.id))
    });
    Ok(out)
}

/// Whether every entry says the supplier is outside s.15, from before any bill could be known to
/// be older: a day before the first entry is unknown, so it is judged by the entries alone.
fn never_covered(history: &MsmeHistory) -> bool {
    history
        .facts()
        .iter()
        .all(|f| cover(history, f.from) == Cover::Not)
}

/// A line on a supplier's ledger, its voucher and the voucher's base kind.
type Line<'a> = (BaseVoucherKind, &'a Voucher, &'a LedgerLine);

fn account<'a>(
    books: &'a Books,
    ledger: &'a Ledger,
    history: &MsmeHistory,
    lines: Vec<Line<'a>>,
) -> Result<Account<'a>, ReportError> {
    let mut acc = Account {
        ledger,
        bills: Vec::new(),
        loose: Vec::new(),
        unbilled: Vec::new(),
        fault: None,
    };
    if ledger.bill_wise.is_none() {
        if !lines.is_empty() || !ledger.opening.amount.is_zero() {
            acc.fault = Some(format!(
                "{} is not kept bill by bill, so no payment can be tied to a bill; turn on \
                 \"Maintain balances bill by bill\" for it",
                ledger.name
            ));
        }
        return Ok(acc);
    }
    if opening_without_bills(books, ledger) {
        acc.fault = Some(format!(
            "the opening balance of {} is not broken up into bills",
            ledger.name
        ));
        return Ok(acc);
    }
    opening(books, &mut acc);
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    for (at, bill) in acc.bills.iter().enumerate() {
        index.insert(bill.name.clone(), at);
    }
    // Bills first: an advance or a payment may carry an earlier date than its bill.
    for (base, v, line) in &lines {
        for r in line.bills.iter().filter(|r| is_new_credit(r)) {
            if let Some(first) = index.get(&r.name).and_then(|at| acc.bills.get_mut(*at)) {
                first.fault = Some(format!("bill name {} is used twice", r.name));
                continue;
            }
            index.insert(r.name.clone(), acc.bills.len());
            acc.bills.push(new_bill(*base, v, r, history));
        }
    }
    let mut advances = Advances::new();
    opening_advances(books, ledger.id, &mut advances)?;
    for (base, v, line) in lines {
        // What no reference covers: the whole of a line entered before bill by bill was on.
        let mut without = line.amount.to_signed()?;
        for r in &line.bills {
            without = without.checked_sub(r.amount.to_signed()?)?;
        }
        if !without.is_zero() {
            let rest = ledgerly_core::SignedAmount::from_signed(without)?;
            unlinked(&mut acc, v, rest.side, rest.amount);
        }
        for r in line.bills.iter().filter(|r| !is_new_credit(r)) {
            settle(&mut acc, &index, &mut advances, base, v, r)?;
        }
    }
    for a in advances.into_values() {
        // Set off in full: an advance taken by the bill it was paid for.
        if a.net.is_zero() {
            continue;
        }
        if a.net.is_negative() {
            acc.unbilled.extend(a.credits);
        } else {
            acc.loose.extend(a.debits);
        }
    }
    // A credit of a day the supplier was outside s.15 is no bill of this report.
    acc.unbilled
        .retain(|(v, _)| cover(history, v.date) != Cover::Not);
    acc.loose.sort();
    acc.unbilled.sort_by_key(|(v, _)| (v.date, v.id));
    for bill in &mut acc.bills {
        bill.settled.sort_by_key(|s| (s.date, s.voucher));
    }
    acc.bills
        .sort_by(|a, b| (a.date, a.name.as_str()).cmp(&(b.date, b.name.as_str())));
    Ok(acc)
}

fn is_new_credit(r: &BillAllocation) -> bool {
    r.kind == BillRefKind::New && r.amount.side == DrCr::Cr
}

/// The references that name no bill of the supplier, by name: an advance and what took it.
type Advances<'a> = BTreeMap<String, Advance<'a>>;

#[derive(Debug, Clone, Default)]
struct Advance<'a> {
    /// Debit positive.
    net: Paise,
    debits: Vec<(Date, String)>,
    credits: Vec<(&'a Voucher, Paise)>,
}

/// The opening bills on the debit side: advances the supplier held when the books began.
fn opening_advances(
    books: &Books,
    ledger: LedgerId,
    advances: &mut Advances<'_>,
) -> Result<(), ReportError> {
    let Some(stored) = books.masters.opening_bills.get(&ledger) else {
        return Ok(());
    };
    for b in stored.bills.iter().filter(|b| b.amount.side == DrCr::Dr) {
        let entry = advances.entry(b.name.clone()).or_default();
        entry.net = entry.net.checked_add(b.amount.amount)?;
        entry
            .debits
            .push((b.date, format!("opening bill {}", b.name)));
    }
    Ok(())
}

/// The opening bills owed to the supplier.
fn opening(books: &Books, acc: &mut Account<'_>) {
    let Some(stored) = books.masters.opening_bills.get(&acc.ledger.id) else {
        return;
    };
    for b in &stored.bills {
        let reason = format!(
            "{} is an opening bill, and the books do not hold the day it was accepted",
            b.name
        );
        match b.amount.side {
            DrCr::Dr => {}
            DrCr::Cr => acc.bills.push(Bill {
                name: b.name.clone(),
                voucher: None,
                date: b.date,
                amount: b.amount.amount,
                accepted: Err(reason.clone()),
                cover: Cover::Unknown(reason.clone()),
                pay_by: Err(reason),
                settled: Vec::new(),
                fault: b.forex.as_ref().map(|_| foreign(&b.name)),
            }),
        }
    }
}

fn foreign(name: &str) -> String {
    format!("bill {name} is in a foreign currency, whose settlement is not followed here")
}

fn new_bill<'a>(
    base: BaseVoucherKind,
    v: &'a Voucher,
    r: &BillAllocation,
    history: &MsmeHistory,
) -> Bill<'a> {
    let accepted = if opens_a_bill(base) {
        accepted_on(v)
    } else {
        Err(format!(
            "bill {} is opened by a {base:?} voucher, not a purchase or a journal, so what it is \
             for is not known",
            r.name
        ))
    };
    let covered = match &accepted {
        Ok(day) => cover(history, *day),
        Err(reason) => Cover::Unknown(reason.clone()),
    };
    let last = match (&accepted, &covered) {
        (Ok(day), Cover::Covered(agreed)) => match pay_by(*day, *agreed) {
            Outcome::Value(d) => Ok(d),
            Outcome::Unsupported(u) => Err(u.reason),
        },
        (Ok(_), Cover::Not) => Err("section 15 does not cover the supplier".to_owned()),
        (Ok(_) | Err(_), Cover::Unknown(reason))
        | (Err(reason), Cover::Covered(_) | Cover::Not) => Err(reason.clone()),
    };
    Bill {
        name: r.name.clone(),
        voucher: Some(v),
        date: v.reference_date.unwrap_or(v.date),
        amount: r.amount.amount,
        accepted,
        cover: covered,
        pay_by: last,
        settled: Vec::new(),
        fault: (!v.rare.forex.is_empty()).then(|| foreign(&r.name)),
    }
}

/// The day the goods or services of the bill in `v` were accepted, or why it is not known.
fn accepted_on(v: &Voucher) -> Result<Date, String> {
    if let Some(day) = v.rare.acceptance_date {
        return Ok(day);
    }
    let Some(invoice) = v.reference_date else {
        return Err(
            "neither the supplier's invoice date nor the day of acceptance is entered".to_owned(),
        );
    };
    match v.rare.supply_date {
        Some(supply) if supply != invoice => Err(format!(
            "the date of supply, {supply}, is not the invoice date, {invoice}, and the day of \
             acceptance is not entered"
        )),
        Some(_) | None => Ok(invoice),
    }
}

fn unlinked<'a>(acc: &mut Account<'a>, v: &'a Voucher, side: DrCr, amount: Paise) {
    match side {
        DrCr::Dr => acc.loose.push((v.date, label(v))),
        DrCr::Cr => acc.unbilled.push((v, amount)),
    }
}

/// Applies a reference that is not a new credit bill.
fn settle<'a>(
    acc: &mut Account<'a>,
    index: &BTreeMap<String, usize>,
    advances: &mut Advances<'a>,
    base: BaseVoucherKind,
    v: &'a Voucher,
    r: &BillAllocation,
) -> Result<(), ReportError> {
    if r.kind == BillRefKind::OnAccount {
        unlinked(acc, v, r.amount.side, r.amount.amount);
        return Ok(());
    }
    let Some(bill) = index.get(&r.name).and_then(|at| acc.bills.get_mut(*at)) else {
        let entry = advances.entry(r.name.clone()).or_default();
        entry.net = entry.net.checked_add(r.amount.to_signed()?)?;
        match r.amount.side {
            DrCr::Dr => entry.debits.push((v.date, label(v))),
            DrCr::Cr => entry.credits.push((v, r.amount.amount)),
        }
        return Ok(());
    };
    let settles = match (r.kind, r.amount.side) {
        (BillRefKind::Against | BillRefKind::Advance, DrCr::Dr) => true,
        (BillRefKind::Against | BillRefKind::Advance, DrCr::Cr)
        | (BillRefKind::New | BillRefKind::OnAccount, DrCr::Dr | DrCr::Cr) => false,
    };
    if settles {
        bill.settled.push(Settlement {
            date: v.date,
            voucher: v.id,
            amount: r.amount.amount,
            how: how(base),
        });
    } else {
        bill.fault = Some(format!(
            "voucher {} changes the amount of bill {}",
            label(v),
            r.name
        ));
    }
    Ok(())
}

/// How a reason names a voucher: its number and date, or its id while it has none.
pub(super) fn label(v: &Voucher) -> String {
    match &v.number {
        Some(n) => format!("{n} of {}", v.date),
        None => format!("{} of {}", v.id.0, v.date),
    }
}

/// The parties under Sundry Creditors with no facts recorded that `take` picks, by name.
pub(super) fn without_facts<'a>(
    books: &'a Books,
    facts: &SupplierFacts,
    mut take: impl FnMut(&Ledger) -> Result<bool, ReportError>,
) -> Result<Vec<&'a Ledger>, ReportError> {
    let mut out = Vec::new();
    for ledger in books.masters.ledgers.values() {
        if !facts.contains_key(&ledger.id)
            && crate::cash_flow::under(
                books,
                ledger.group,
                &[ledgerly_model::ReservedGroup::SundryCreditors],
            )
            && take(ledger)?
        {
            out.push(ledger);
        }
    }
    out.sort_by(|a, b| (a.name.as_str(), a.id).cmp(&(b.name.as_str(), b.id)));
    Ok(out)
}

/// The ledgers `vouchers` have a line on, on the side `side`, on a day `within` holds.
pub(super) fn moved(
    vouchers: &[(BaseVoucherKind, &Voucher)],
    side: DrCr,
    within: impl Fn(Date) -> bool,
) -> BTreeSet<LedgerId> {
    vouchers
        .iter()
        .filter(|(_, v)| within(v.date))
        .flat_map(|(_, v)| &v.ledger_lines)
        .filter(|l| l.amount.side == side)
        .map(|l| l.ledger)
        .collect()
}
