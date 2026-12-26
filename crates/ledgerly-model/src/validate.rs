//! Store-free voucher invariants (spec 5, invariants 1, 2, 6). **Card M4** implements this module.
//!
//! Frozen interface:
//!
//! ```text
//! pub fn validate_voucher(v: &Voucher, masters: &Masters, company: &Company) -> Result<(), VoucherError>;
//! ```
//!
//! What is checked here needs only the voucher, the masters and the company:
//!
//! 1. the voucher type exists, and the date is on or after `books_begin` (invariant 6);
//! 2. every ledger the voucher names exists, and no line amount is negative;
//! 3. a stock journal's inventory lines each have a side, and no other voucher's do (round s25);
//! 4. the kinds that address a party (`Sales`, `Purchase`, `CreditNote`, `DebitNote`) have one;
//! 5. posting lines balance exactly in paise (invariant 1);
//! 6. on a bill-wise ledger the allocations sum to the line, on any other ledger there are none,
//!    and an `Against` reference does not name a bill that the same voucher opens on another
//!    ledger (invariant 2);
//! 6. cost-centre allocations name a centre of the category they are in, are not negative, and
//!    in each category add up to the line (round s25; the XML import's rule, `CostSumMismatch`).
//!    An item line's own allocations add up to the item line (round s47).
//!
//! What needs the store and belongs to the engine: an `Against` reference naming a bill of an
//! earlier voucher, that bill being open, and over-settlement.

use std::collections::BTreeMap;

use ledgerly_core::format::format_inr;
use ledgerly_core::{CostCategoryId, Paise, SignedAmount};

use crate::company::Company;
use crate::error::VoucherError;
use crate::ledger::Ledger;
use crate::masters::Masters;
use crate::voucher::{
    BillAllocation, BillRefKind, CostAllocation, LedgerLine, Voucher, VoucherStatus,
};
use crate::voucher_type::BaseVoucherKind;

/// Checks the invariants that need no store.
///
/// Checks run in a fixed order and the first failure is returned: voucher type, date, lines
/// present, ledgers and amounts, stock journal sides, party, balance, bill allocations. A `Cancelled` voucher keeps its
/// number but carries no amounts, so it is checked for type and date only and must have no lines.
///
/// # Errors
/// The [`VoucherError`] naming the first invariant the voucher breaks. Amount arithmetic that
/// overflows is [`VoucherError::Money`], never a wrapped total.
pub fn validate_voucher(
    v: &Voucher,
    masters: &Masters,
    company: &Company,
) -> Result<(), VoucherError> {
    let vtype = masters
        .voucher_types
        .get(&v.type_id)
        .ok_or(VoucherError::UnknownVoucherType(v.type_id))?;
    if v.date < company.books_begin {
        return Err(VoucherError::BeforeBooksBegin {
            date: v.date,
            books_begin: company.books_begin,
        });
    }
    match v.status {
        VoucherStatus::Cancelled => return check_cancelled(v),
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => {}
    }
    if v.ledger_lines.is_empty() && v.inventory_lines.is_empty() {
        return Err(VoucherError::Empty);
    }
    check_ledgers_and_amounts(v, masters)?;
    check_sides(v, vtype.base)?;
    crate::billed::check(v, vtype.base)?;
    check_customer_debit_note(v, vtype.base)?;
    check_acceptance_date(v, vtype.base)?;
    check_party(v, vtype.base, masters)?;
    check_balance(v)?;
    check_bills(v, masters)?;
    check_cost(v, masters)
}

fn check_cancelled(v: &Voucher) -> Result<(), VoucherError> {
    if v.ledger_lines.is_empty() && v.inventory_lines.is_empty() {
        Ok(())
    } else {
        Err(VoucherError::Invalid {
            field: "status".to_string(),
            reason: "a cancelled voucher keeps its number but carries no amounts; remove the \
                     lines or change the status"
                .to_string(),
        })
    }
}

fn check_ledgers_and_amounts(v: &Voucher, masters: &Masters) -> Result<(), VoucherError> {
    for (index, line) in v.ledger_lines.iter().enumerate() {
        if !masters.ledgers.contains_key(&line.ledger) {
            return Err(VoucherError::UnknownLedger(line.ledger));
        }
        let negative_bill = line.bills.iter().any(|b| b.amount.amount.is_negative());
        if line.amount.amount.is_negative() || negative_bill {
            return Err(VoucherError::NegativeAmount { line: index });
        }
    }
    for inv in &v.inventory_lines {
        if let Some(ledger) = inv.ledger
            && !masters.ledgers.contains_key(&ledger)
        {
            return Err(VoucherError::UnknownLedger(ledger));
        }
    }
    Ok(())
}

/// A stock journal line is on the Source or the Destination side; a line of any other voucher
/// has no side (round s25; <https://help.tallysolutions.com/stock-journal/>, read 2026-11-29).
fn check_sides(v: &Voucher, base: BaseVoucherKind) -> Result<(), VoucherError> {
    let journal = base == BaseVoucherKind::StockJournal;
    for (index, line) in v.inventory_lines.iter().enumerate() {
        let reason = match (journal, line.refs.side) {
            (true, None) => "a stock journal line goes on the Source or the Destination side",
            (false, Some(_)) => "only a stock journal line has a Source or Destination side",
            (true, Some(_)) | (false, None) => continue,
        };
        return Err(VoucherError::Invalid {
            field: format!("inventory line {}", index.saturating_add(1)),
            reason: reason.to_owned(),
        });
    }
    Ok(())
}

/// A debit note raised on a customer is a debit note voucher and nothing else, and a price
/// rise moves no stock (round s105): the product's page says "Do not specify Quantity and Rate"
/// (<https://help.tallysolutions.com/debit-note-post-sales-price-hike/>, read 2026-12-20).
fn check_customer_debit_note(v: &Voucher, base: BaseVoucherKind) -> Result<(), VoucherError> {
    if !v.rare.customer_debit_note {
        return Ok(());
    }
    if base != BaseVoucherKind::DebitNote {
        return Err(VoucherError::Invalid {
            field: "customer_debit_note".to_owned(),
            reason: "only a debit note can be raised on a customer's invoice".to_owned(),
        });
    }
    if v.inventory_lines.iter().any(|l| !l.qty.0.is_zero()) {
        return Err(VoucherError::Invalid {
            field: "inventory lines".to_owned(),
            reason: "a debit note raised on a customer's invoice moves no stock: leave the \
                     quantity and rate blank and enter the increase as the amount"
                .to_owned(),
        });
    }
    Ok(())
}

/// A day of acceptance belongs to a bill from a supplier: a purchase, or a journal that books one
/// (round s110; MSMED Act s.2(b), s.15).
fn check_acceptance_date(v: &Voucher, base: BaseVoucherKind) -> Result<(), VoucherError> {
    if v.rare.acceptance_date.is_none() {
        return Ok(());
    }
    match base {
        BaseVoucherKind::Purchase | BaseVoucherKind::Journal => Ok(()),
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Sales
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => Err(VoucherError::Invalid {
            field: "acceptance_date".to_owned(),
            reason: "only a supplier's bill, entered as a purchase or a journal, has a day its \
                     goods or services were accepted"
                .to_owned(),
        }),
    }
}

fn check_party(v: &Voucher, base: BaseVoucherKind, masters: &Masters) -> Result<(), VoucherError> {
    if let Some(party) = v.party
        && !masters.ledgers.contains_key(&party)
    {
        return Err(VoucherError::UnknownLedger(party));
    }
    let needs_party = match base {
        BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote => true,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => false,
    };
    if needs_party && v.party.is_none() {
        return Err(VoucherError::MissingParty);
    }
    Ok(())
}

/// The total of a delivery note's, receipt note's or rejection's lines (round s25), for the stock
/// note screen, which asks here instead of adding lines itself (rule C4).
///
/// # Errors
/// [`VoucherError::Money`] when the total overflows.
pub fn inventory_total(lines: &[crate::voucher::InventoryLine]) -> Result<Paise, VoucherError> {
    let mut total = Paise::ZERO;
    for line in lines {
        total = total.checked_add(line.amount)?;
    }
    Ok(total)
}

/// The Source and Destination totals of a stock journal's lines (round s25), for the stock
/// journal screen, which asks here instead of adding lines itself (rule C4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalTotals {
    /// Total of the Source (Consumption) lines.
    pub source: Paise,
    /// Total of the Destination (Production) lines.
    pub destination: Paise,
}

impl JournalTotals {
    /// Totals the lines per side.
    ///
    /// # Errors
    /// [`VoucherError::Invalid`] for a line with no side; [`VoucherError::Money`] when a total
    /// overflows.
    pub fn of(lines: &[crate::voucher::InventoryLine]) -> Result<JournalTotals, VoucherError> {
        let mut source = Paise::ZERO;
        let mut destination = Paise::ZERO;
        for (i, line) in lines.iter().enumerate() {
            match line.refs.side {
                Some(crate::voucher::JournalSide::Source) => {
                    source = source.checked_add(line.amount)?;
                }
                Some(crate::voucher::JournalSide::Destination) => {
                    destination = destination.checked_add(line.amount)?;
                }
                None => {
                    return Err(VoucherError::Invalid {
                        field: format!("inventory line {}", i.saturating_add(1)),
                        reason: "a stock journal line goes on the Source or the Destination side"
                            .to_owned(),
                    });
                }
            }
        }
        Ok(JournalTotals {
            source,
            destination,
        })
    }
}

/// The debit and credit totals of a set of ledger lines.
///
/// The same sums `validate_voucher` checks for balance (spec 5 invariant 1); a screen that shows
/// a voucher's totals asks here instead of adding lines itself (rule C4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineTotals {
    /// Total of the debit lines.
    pub debit: Paise,
    /// Total of the credit lines.
    pub credit: Paise,
}

impl LineTotals {
    /// Totals the lines per side.
    ///
    /// # Errors
    /// [`VoucherError::Money`] when a total overflows; never a wrapped figure.
    pub fn of(lines: &[LedgerLine]) -> Result<LineTotals, VoucherError> {
        Self::of_amounts(lines.iter().map(|line| line.amount))
    }

    /// Totals `amounts` per side: the lines of a voucher still being typed, which are not ledger
    /// lines yet.
    ///
    /// # Errors
    /// [`VoucherError::Money`] when a total overflows; never a wrapped figure.
    pub fn of_amounts(
        amounts: impl IntoIterator<Item = SignedAmount>,
    ) -> Result<LineTotals, VoucherError> {
        let mut debit = Paise::ZERO;
        let mut credit = Paise::ZERO;
        for SignedAmount { amount, side } in amounts {
            match side {
                ledgerly_core::DrCr::Dr => debit = debit.checked_add(amount)?,
                ledgerly_core::DrCr::Cr => credit = credit.checked_add(amount)?,
            }
        }
        Ok(LineTotals { debit, credit })
    }

    /// How far the sides are apart: the amount and the side that has more. `None` when they are
    /// equal.
    ///
    /// # Errors
    /// [`VoucherError::Money`] from the checked subtraction.
    pub fn difference(&self) -> Result<Option<SignedAmount>, VoucherError> {
        Ok(match self.debit.cmp(&self.credit) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(SignedAmount {
                amount: self.debit.checked_sub(self.credit)?,
                side: ledgerly_core::DrCr::Dr,
            }),
            std::cmp::Ordering::Less => Some(SignedAmount {
                amount: self.credit.checked_sub(self.debit)?,
                side: ledgerly_core::DrCr::Cr,
            }),
        })
    }
}

fn check_balance(v: &Voucher) -> Result<(), VoucherError> {
    let totals = LineTotals::of(&v.ledger_lines)?;
    if totals.debit == totals.credit {
        Ok(())
    } else {
        Err(VoucherError::Unbalanced {
            dr: totals.debit,
            cr: totals.credit,
        })
    }
}

fn check_bills(v: &Voucher, masters: &Masters) -> Result<(), VoucherError> {
    for (index, line) in v.ledger_lines.iter().enumerate() {
        let ledger = masters
            .ledgers
            .get(&line.ledger)
            .ok_or(VoucherError::UnknownLedger(line.ledger))?;
        check_line_bills(index, line, ledger)?;
    }
    check_against_ledgers(v)
}

/// Bill-wise ledgers: allocations sum to the line (signed, debit positive). Other ledgers: none.
fn check_line_bills(index: usize, line: &LedgerLine, ledger: &Ledger) -> Result<(), VoucherError> {
    if ledger.bill_wise.is_none() {
        if line.bills.is_empty() {
            return Ok(());
        }
        return Err(VoucherError::Invalid {
            // People count lines from 1.
            field: format!("line {}", index.saturating_add(1)),
            reason: "bill allocations are only allowed on bill-wise ledgers; remove them or \
                     turn on bill-wise tracking for the ledger"
                .to_string(),
        });
    }
    let expected = line.amount.to_signed()?;
    let allocated = sum_signed(&line.bills)?;
    if expected == allocated {
        Ok(())
    } else {
        Err(VoucherError::BillAllocationMismatch {
            line: index,
            expected,
            allocated,
        })
    }
}

fn sum_signed(bills: &[BillAllocation]) -> Result<Paise, VoucherError> {
    let mut total = Paise::ZERO;
    for bill in bills {
        let signed = SignedAmount::to_signed(bill.amount)?;
        total = total.checked_add(signed)?;
    }
    Ok(total)
}

/// An `Against` reference must not name a bill this voucher opens on a different ledger.
fn check_against_ledgers(v: &Voucher) -> Result<(), VoucherError> {
    for line in &v.ledger_lines {
        for bill in &line.bills {
            match bill.kind {
                BillRefKind::Against => {}
                BillRefKind::New | BillRefKind::Advance | BillRefKind::OnAccount => continue,
            }
            let mut opened_elsewhere = false;
            let mut opened_here = false;
            for other in &v.ledger_lines {
                for ob in &other.bills {
                    let opens = match ob.kind {
                        BillRefKind::New | BillRefKind::Advance => true,
                        BillRefKind::Against | BillRefKind::OnAccount => false,
                    };
                    if opens && ob.name == bill.name {
                        if other.ledger == line.ledger {
                            opened_here = true;
                        } else {
                            opened_elsewhere = true;
                        }
                    }
                }
            }
            if opened_elsewhere && !opened_here {
                return Err(VoucherError::BillOnWrongLedger {
                    bill: bill.name.clone(),
                    ledger: line.ledger,
                });
            }
        }
    }
    Ok(())
}

/// The cost-centre allocations of each line: every centre exists and belongs to the category the
/// allocation names, no amount is negative, and within each category the allocations add up to
/// the line exactly. An item line's own allocations (round s47, `LineRefs::cost`) are checked
/// against the item line's amount the same way.
fn check_cost(v: &Voucher, masters: &Masters) -> Result<(), VoucherError> {
    for (index, line) in v.ledger_lines.iter().enumerate() {
        check_parts(
            &format!("line {} cost centres", index.saturating_add(1)),
            &line.cost,
            line.amount.amount,
            masters,
        )?;
    }
    for (index, line) in v.inventory_lines.iter().enumerate() {
        check_parts(
            &format!("inventory line {} cost centres", index.saturating_add(1)),
            &line.refs.cost,
            line.amount,
            masters,
        )?;
    }
    Ok(())
}

/// The cost allocations `cost` of a line of `amount`, refused under `field`.
fn check_parts(
    field: &str,
    cost: &[CostAllocation],
    amount: Paise,
    masters: &Masters,
) -> Result<(), VoucherError> {
    if cost.is_empty() {
        return Ok(());
    }
    let refuse = |reason: String| VoucherError::Invalid {
        field: field.to_owned(),
        reason,
    };
    let mut totals: BTreeMap<CostCategoryId, Paise> = BTreeMap::new();
    for a in cost {
        let category = masters
            .cost_categories
            .get(&a.category)
            .ok_or_else(|| refuse(format!("no cost category has id {}", a.category.0)))?;
        let centre = masters
            .cost_centres
            .get(&a.centre)
            .ok_or_else(|| refuse(format!("no cost centre has id {}", a.centre.0)))?;
        if centre.category != a.category {
            return Err(refuse(format!(
                "cost centre '{}' is not in the cost category '{}'; allocate it in its own \
                 category",
                centre.name, category.name
            )));
        }
        if a.amount.is_negative() {
            return Err(refuse(format!(
                "the allocation to '{}' is negative",
                centre.name
            )));
        }
        let total = totals.entry(a.category).or_insert(Paise::ZERO);
        *total = total.checked_add(a.amount)?;
    }
    for (id, allocated) in totals {
        if allocated != amount {
            let name = masters
                .cost_categories
                .get(&id)
                .map_or_else(String::new, |c| c.name.clone());
            return Err(refuse(format!(
                "the allocations in '{name}' total {}, the line is {}; allocate the whole \
                 amount",
                format_inr(allocated),
                format_inr(amount)
            )));
        }
    }
    Ok(())
}
