//! Purchases the books show as paid in full although no payment names the bill, and the debit notes
//! that lower a bill, for the 180-day rule (round s111).
//!
//! # Paid in full
//!
//! A payment on account, or a supplier's ledger that is not kept bill by bill, does not say which
//! invoice it pays, so the amount not paid is not known in general. It is known to be nil when
//! nothing at all is left to pay the supplier at the end of some day from the purchase to the 180th:
//! then this invoice is paid whichever bill each payment was for. That is arithmetic, not a rule of
//! appropriation; none is assumed, so a ledger that still has a balance stays undecided.
//!
//! [`settled_in_time`] adds up what is left. Only payment vouchers count as paying. Under a bill's
//! name payments are set against that bill alone, and one paid beyond its amount, or an advance no
//! bill has used, pays nothing else. A payment against a bill the books never opened is for the
//! opening balance. An opening balance on the debit side is not taken as a payment.
//!
//! The supplier's bill is also paid when the payments that name it cover it, whatever else was paid
//! on account.
//!
//! # Debit notes
//!
//! Rule 37(1) compares what was paid with "the value of such supply ... along with the tax payable
//! thereon". CGST Act s.34(1) has a credit note issued where the value or tax charged in the invoice
//! "is found to exceed the taxable value or tax payable in respect of such supply, or where the
//! goods supplied are returned" (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read
//! 2026-12-25), so after one the value and tax payable are the invoice's less the note's. The credit
//! GSTR-3B keeps on the purchase is less the note's too. [`notes_on`] finds the debit notes in the
//! books that record one: the note names the invoice, its GST lowers the credit as GSTR-3B works it
//! out, and its whole amount is set against the bill. A note with no such effect on the credit is a
//! commercial one: "value of supply shall not include any discount by way of issuance of credit
//! note(s)" of that kind (CBIC Circular 92/11/2019-GST para 2 D(v),
//! <https://cbic-gst.gov.in/pdf/circular-cgst-92.pdf>, read 2026-12-25), and whether the part it
//! waives is then "not paid" is not said, so it stays refused.

use std::collections::BTreeMap;

use ledgerly_core::{Date, DrCr, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, Voucher, VoucherStatus};
use time::Duration;

use crate::GstError;
use crate::gstr3b::{Gstr3bTaxAmounts, debit_note_credit};
use crate::itc_conditions::{RULE_37_DAYS, names_invoice};
use crate::pack::RulePack;
use crate::return_facts::ReturnFacts;

/// A debit note that lowers a purchase's value, tax and credit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditedNote {
    /// The debit note.
    pub voucher: VoucherId,
    /// Its date.
    pub date: Date,
    /// The value with tax it takes off the bill.
    pub value: Paise,
    /// The claimable credit it takes off.
    pub credit: Gstr3bTaxAmounts,
}

/// The debit notes among `others` that lower purchase `v` of `supplier` (module docs). A note that
/// names the invoice and is not among them leaves the amount not paid unknown.
///
/// # Errors
/// As [`crate::unpaid_bills::build_unpaid_bills`].
pub(crate) fn notes_on(
    books: &Books,
    pack: &RulePack,
    facts: &ReturnFacts,
    (v, supplier): (&Voucher, LedgerId),
    others: &[(BaseVoucherKind, &Voucher)],
) -> Result<Vec<CreditedNote>, GstError> {
    let mut out = Vec::new();
    let Some(bill) = bill_name(v, supplier) else {
        return Ok(out);
    };
    for (kind, note) in others {
        if *kind != BaseVoucherKind::DebitNote
            || !live(note)
            || note.rare.customer_debit_note
            || note.party != Some(supplier)
            || !names_invoice(note, v)
        {
            continue;
        }
        let Some(value) = set_against(note, supplier, bill)? else {
            continue;
        };
        if let Outcome::Value(credit) = debit_note_credit(books, pack, note, facts)?
            && credit != Gstr3bTaxAmounts::default()
        {
            out.push(CreditedNote {
                voucher: note.id,
                date: note.date,
                value,
                credit,
            });
        }
    }
    Ok(out)
}

/// The name of the one bill purchase `v` opens for `supplier`.
fn bill_name(v: &Voucher, supplier: LedgerId) -> Option<&str> {
    let mut bills = v
        .ledger_lines
        .iter()
        .filter(|l| l.ledger == supplier)
        .flat_map(|l| l.bills.iter());
    match (bills.next(), bills.next()) {
        (Some(one), None) => Some(one.name.as_str()),
        (None, _) | (Some(_), Some(_)) => None,
    }
}

/// The amount `note` debits `supplier` with, when all of it is set against the bill `name`.
fn set_against(note: &Voucher, supplier: LedgerId, name: &str) -> Result<Option<Paise>, GstError> {
    let mut total = Paise::ZERO;
    for line in note.ledger_lines.iter().filter(|l| l.ledger == supplier) {
        if line.bills.is_empty() {
            return Ok(None);
        }
        for bill in &line.bills {
            let against = bill.kind == BillRefKind::Against
                && bill.amount.side == DrCr::Dr
                && bill.name == name;
            if !against {
                return Ok(None);
            }
            total = total.checked_add(bill.amount.amount)?;
        }
    }
    Ok((!total.is_zero()).then_some(total))
}

fn live(v: &Voucher) -> bool {
    match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    }
}

/// What is owed to a supplier, added up in date order.
#[derive(Default)]
struct Owed<'a> {
    /// By bill name: credited, and paid against it.
    bills: BTreeMap<&'a str, (Paise, Paise)>,
    /// Paid against bills that are not in the books (bills of the opening balance), by name.
    unknown: BTreeMap<&'a str, Paise>,
    /// Advances no bill has used yet, by name. They pay nothing until a bill of that name.
    advances: BTreeMap<&'a str, Paise>,
    /// The opening balance owed.
    opening: Paise,
    /// Credited with no bill or on account.
    loose_credit: Paise,
    /// Paid with no bill or on account.
    loose_paid: Paise,
}

impl<'a> Owed<'a> {
    fn add(&mut self, supplier: LedgerId, v: &'a Voucher, pays: bool) -> Result<(), GstError> {
        for line in v.ledger_lines.iter().filter(|l| l.ledger == supplier) {
            if line.bills.is_empty() {
                self.loose(line.amount.side, line.amount.amount, pays)?;
            }
            for b in &line.bills {
                if b.kind == BillRefKind::OnAccount {
                    self.loose(b.amount.side, b.amount.amount, pays)?;
                    continue;
                }
                match b.amount.side {
                    DrCr::Cr => self.credit(b.name.as_str(), b.amount.amount)?,
                    DrCr::Dr if pays => self.pay(b.name.as_str(), b.kind, b.amount.amount)?,
                    DrCr::Dr => {}
                }
            }
        }
        Ok(())
    }

    /// `amount` credited under a bill's name. A payment that named it earlier is set against it.
    fn credit(&mut self, name: &'a str, amount: Paise) -> Result<(), GstError> {
        let old = self.unknown.remove(name).unwrap_or(Paise::ZERO);
        let advance = self.advances.remove(name).unwrap_or(Paise::ZERO);
        let slot = self.bills.entry(name).or_insert((Paise::ZERO, Paise::ZERO));
        slot.0 = slot.0.checked_add(amount)?;
        slot.1 = slot.1.checked_add(old)?.checked_add(advance)?;
        Ok(())
    }

    /// `amount` paid under a bill's name.
    fn pay(&mut self, name: &'a str, kind: BillRefKind, amount: Paise) -> Result<(), GstError> {
        if let Some(slot) = self.bills.get_mut(name) {
            slot.1 = slot.1.checked_add(amount)?;
            return Ok(());
        }
        let ahead = match kind {
            BillRefKind::Against => &mut self.unknown,
            BillRefKind::New | BillRefKind::Advance | BillRefKind::OnAccount => &mut self.advances,
        };
        let slot = ahead.entry(name).or_insert(Paise::ZERO);
        *slot = slot.checked_add(amount)?;
        Ok(())
    }

    fn loose(&mut self, side: DrCr, amount: Paise, pays: bool) -> Result<(), GstError> {
        match side {
            DrCr::Cr => self.loose_credit = self.loose_credit.checked_add(amount)?,
            DrCr::Dr if pays => self.loose_paid = self.loose_paid.checked_add(amount)?,
            DrCr::Dr => {}
        }
        Ok(())
    }

    /// What is left of the bill `name`: `true` when the payments that name it cover it.
    fn paid_by_name(&self, name: &str) -> bool {
        self.bills
            .get(name)
            .is_some_and(|(credited, paid)| paid >= credited)
    }

    /// Whether nothing is left to pay the supplier.
    fn nothing_left(&self) -> Result<bool, GstError> {
        let above_zero = |credited: Paise, paid: Paise| -> Result<Paise, GstError> {
            let left = credited.checked_sub(paid)?;
            Ok(if left.is_negative() {
                Paise::ZERO
            } else {
                left
            })
        };
        let mut to_opening = Paise::ZERO;
        for paid in self.unknown.values() {
            to_opening = to_opening.checked_add(*paid)?;
        }
        let mut left = above_zero(self.opening, to_opening)?.checked_add(self.loose_credit)?;
        for (credited, paid) in self.bills.values() {
            left = left.checked_add(above_zero(*credited, *paid)?)?;
        }
        Ok(self.loose_paid >= left)
    }
}

/// Whether purchase `v` was certainly paid in full by its 180th day (or by `today` while they run):
/// see the module docs. `others` are the vouchers dated on or before `today`, the purchase among
/// them. `false` means it is not certain, not that a balance is unpaid.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub(crate) fn settled_in_time(
    books: &Books,
    (v, supplier): (&Voucher, LedgerId),
    others: &[(BaseVoucherKind, &Voucher)],
    today: Date,
) -> Result<bool, GstError> {
    let Some(end) = v
        .reference_date
        .and_then(|d| d.checked_add(Duration::days(RULE_37_DAYS)))
    else {
        return Ok(false);
    };
    let last = end.min(today);
    let mut owed = Owed::default();
    if let Some(opening) = books.masters.ledgers.get(&supplier).map(|l| l.opening)
        && opening.side == DrCr::Cr
    {
        owed.opening = opening.amount;
    }
    let mut dated: Vec<(BaseVoucherKind, &Voucher)> = others
        .iter()
        .copied()
        .filter(|(_, o)| live(o) && o.date <= last)
        .collect();
    dated.sort_by_key(|(_, o)| (o.date, o.id));
    let name = bill_name(v, supplier);
    let mut rest = dated.as_slice();
    while let Some((_, first)) = rest.first() {
        let day = first.date;
        let count = rest.iter().take_while(|(_, o)| o.date == day).count();
        let (of_day, later) = rest.split_at(count);
        for (kind, o) in of_day {
            owed.add(supplier, o, *kind == BaseVoucherKind::Payment)?;
        }
        rest = later;
        if day >= v.date && (name.is_some_and(|n| owed.paid_by_name(n)) || owed.nothing_left()?) {
            return Ok(true);
        }
    }
    Ok(false)
}
