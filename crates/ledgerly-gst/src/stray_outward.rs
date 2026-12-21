//! Vouchers that post a sale's figures although no return table reads their kind (round s110).
//!
//! GSTR-1 and GSTR-3B take outward supplies from sales, credit notes and the debit notes marked as
//! raised on a customer. An imported file can hold the same thing another way: a debit note without
//! that mark that debits a customer and credits sales and tax, or a journal that does. Such a
//! voucher is in no table, so the return must name it instead of leaving it out in silence
//! (rule A1). [`stray_outward`] gives the reason, or `None` for a voucher that has none.
//!
//! What decides is what the voucher posts, by the reserved group each ledger is under. The kind of
//! a tax ledger (CGST, SGST, UTGST, IGST, cess) does not say whether it is output or input tax, so
//! the other lines do:
//!
//! * a debit note is a purchase return when it posts to a purchase ledger and to no sales ledger,
//!   whoever its party is (a firm can be supplier and customer), or when its party is a creditor
//!   and it posts to no sales ledger (a price cut booked to a discount ledger). It is named when it
//!   posts to a sales ledger; when it posts to no purchase ledger and is on a debtor; and when it
//!   posts GST to no purchase or expense ledger and to no creditor;
//! * a journal, receipt, payment or contra is named when it posts GST and also posts to a sales
//!   ledger; when it posts GST and to a debtor (for a journal, on either side; otherwise only GST
//!   collected, that is credited); and when it credits an income ledger and, on balance, GST, with
//!   no creditor or purchase line. A set-off of tax, a payment of tax, input credit reversed by
//!   journal and a purchase kept in a journal post none of these.
//!
//! A journal that credits sales and posts no GST is not named: it can be a reclassification as well
//! as an exempt supply, and the books do not say which.

use ledgerly_core::{DrCr, GroupId, LedgerId, Paise};
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, Ledger, Masters, ReservedGroup, TaxLedgerKind, Voucher,
};

use crate::GstError;

/// `true` when `start` or a group above it is one of `wanted`. A parent that is not in the masters
/// or a loop ends the walk as "not under": the store keeps neither.
pub(crate) fn under_any(
    masters: &Masters,
    start: Option<GroupId>,
    wanted: &[ReservedGroup],
) -> bool {
    let mut next = start;
    // A chain without a loop is no longer than the number of groups.
    for _ in 0..=masters.groups.len() {
        let Some(group) = next.and_then(|id| masters.groups.get(&id)) else {
            return false;
        };
        if group.reserved.is_some_and(|r| wanted.contains(&r)) {
            return true;
        }
        next = group.parent;
    }
    false
}

/// `true` when `ledger` is a cash or bank ledger with no party details: money received, not a
/// person. A sale whose party is one is a cash sale. The books name no registered recipient for it,
/// so it is a supply to an unregistered person: GSTR-1 Table 7, or Table 5 when it is inter-State
/// and above the limit (GST Council flyer, chapter 33; the tables are quoted in [`crate::gstr1`]).
/// CGST Rules, rule 46(d) puts the recipient's GSTIN on the invoice "if registered", and 46(f) asks
/// for an unregistered recipient's name below fifty thousand rupees only on request
/// (<https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-21).
/// The product records it so: "Select Cash or Bank for cash sales and the party name for credit
/// sales" (<https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>,
/// page of 3 December 2026). A customer ledger with no details is still refused: it is a person
/// whose registration nobody has said.
pub(crate) fn is_money_ledger(masters: &Masters, ledger: &Ledger) -> bool {
    ledger.party.is_none()
        && under_any(
            masters,
            ledger.group,
            &[
                ReservedGroup::CashInHand,
                ReservedGroup::BankAccounts,
                ReservedGroup::BankOd,
            ],
        )
}

/// What to do about a purchase whose party is `ledger`, which says nothing of a registration: a
/// cash or bank ledger is no supplier and has none to set.
pub(crate) fn supplier_unknown(masters: &Masters, ledger: &Ledger) -> String {
    if is_money_ledger(masters, ledger) {
        format!(
            "its party is `{}`, which is no supplier; make the supplier's own ledger the party, \
             with its registration, and enter what was paid as a payment to it",
            ledger.name
        )
    } else {
        format!(
            "the registration and State of the supplier are not on the party ledger `{}`; add them",
            ledger.name
        )
    }
}

/// What the lines of a voucher post to, by group.
#[derive(Default)]
struct Posts<'a> {
    sales: Option<&'a str>,
    debtor: Option<&'a str>,
    income_credited: Option<&'a str>,
    purchase: bool,
    expense: bool,
    creditor: bool,
    /// A line on a GST tax ledger with an amount.
    gst: Option<&'a str>,
    /// GST credited less GST debited.
    gst_credited: Paise,
}

fn is_gst(kind: TaxLedgerKind) -> bool {
    match kind {
        TaxLedgerKind::Cgst
        | TaxLedgerKind::Sgst
        | TaxLedgerKind::Utgst
        | TaxLedgerKind::Igst
        | TaxLedgerKind::Cess => true,
        TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other => false,
    }
}

impl<'a> Posts<'a> {
    fn read(v: &Voucher, masters: &'a Masters) -> Result<Posts<'a>, GstError> {
        let mut out = Posts::default();
        for line in v.ledger_lines.iter().filter(|l| !l.amount.amount.is_zero()) {
            out.add(line.ledger, Some(line.amount.side), masters)?;
            let ledger = masters.ledgers.get(&line.ledger);
            if ledger.and_then(|l| l.tax).is_some_and(|t| is_gst(t.kind)) {
                out.gst = out.gst.or(ledger.map(|l| l.name.as_str()));
                out.gst_credited = match line.amount.side {
                    DrCr::Cr => out.gst_credited.checked_add(line.amount.amount)?,
                    DrCr::Dr => out.gst_credited.checked_sub(line.amount.amount)?,
                };
            }
        }
        for line in &v.inventory_lines {
            if let Some(ledger) = line.ledger {
                out.add(ledger, None, masters)?;
            }
        }
        if let Some(party) = v.party {
            out.add(party, None, masters)?;
        }
        Ok(out)
    }

    /// Notes the group of `id`; `side` is the line's, `None` where the line has none.
    fn add(
        &mut self,
        id: LedgerId,
        side: Option<DrCr>,
        masters: &'a Masters,
    ) -> Result<(), GstError> {
        let ledger = masters.ledgers.get(&id).ok_or_else(|| GstError::NotFound {
            what: format!("ledger {}", id.0),
        })?;
        let under = |wanted: &[ReservedGroup]| under_any(masters, ledger.group, wanted);
        let name = Some(ledger.name.as_str());
        if under(&[ReservedGroup::SalesAccounts]) {
            self.sales = self.sales.or(name);
        } else if under(&[ReservedGroup::SundryDebtors]) {
            self.debtor = self.debtor.or(name);
        } else if under(&[ReservedGroup::DirectIncomes, ReservedGroup::IndirectIncomes]) {
            if side == Some(DrCr::Cr) {
                self.income_credited = self.income_credited.or(name);
            }
        } else if under(&[ReservedGroup::PurchaseAccounts]) {
            self.purchase = true;
        } else if under(&[
            ReservedGroup::DirectExpenses,
            ReservedGroup::IndirectExpenses,
        ]) {
            self.expense = true;
        } else if under(&[ReservedGroup::SundryCreditors]) {
            self.creditor = true;
        }
        Ok(())
    }
}

/// Why `v`, of a kind no outward table reads, posts what looks like an outward supply; `None` when
/// it does not (module docs). Sales, credit notes and debit notes marked as raised on a customer
/// are read by the tables, a purchase by the inward ones, and the stock and order vouchers and the
/// memoranda post no account, so they give `None`.
///
/// # Errors
/// [`GstError::NotFound`] when a ledger of the voucher is not in `masters`, and
/// [`GstError::Money`] when its tax lines overflow.
pub(crate) fn stray_outward(
    v: &Voucher,
    base: BaseVoucherKind,
    masters: &Masters,
) -> Result<Option<String>, GstError> {
    match base {
        BaseVoucherKind::DebitNote if !v.rare.customer_debit_note => {
            Ok(debit_note(&Posts::read(v, masters)?))
        }
        BaseVoucherKind::Journal
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Contra => Ok(accounts_voucher(v, base, &Posts::read(v, masters)?)),
        BaseVoucherKind::DebitNote
        | BaseVoucherKind::Sales
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => Ok(None),
    }
}

const MARK_IT: &str = "If it is raised on a customer's invoice, open it, set \"Raised on a customer\" to Yes and enter that invoice's number and date as its reference; if it is a purchase return, post it to a purchase ledger";

fn debit_note(p: &Posts<'_>) -> Option<String> {
    let why = if let Some(sales) = p.sales {
        format!("posts to the sales ledger `{sales}`")
    } else if p.purchase {
        return None;
    } else if let Some(customer) = p.debtor {
        format!("is on the customer `{customer}` and posts to no purchase ledger")
    } else if let (Some(tax), false, false) = (p.gst, p.creditor, p.expense) {
        format!("posts GST to `{tax}` with no supplier and no purchase ledger")
    } else {
        return None;
    };
    Some(format!(
        "this debit note {why}, but it is not marked as raised on a customer, so it is in no table. {MARK_IT}"
    ))
}

fn accounts_voucher(v: &Voucher, base: BaseVoucherKind, p: &Posts<'_>) -> Option<String> {
    let tax = p.gst?;
    let collected = p.gst_credited > Paise::ZERO;
    // An advance received is the subject of Tables 11A and 11B, which name what they cannot take.
    let advance = v
        .ledger_lines
        .iter()
        .any(|l| l.bills.iter().any(|b| b.kind == BillRefKind::Advance));
    let on_debtor = p
        .debtor
        .filter(|_| base == BaseVoucherKind::Journal || (collected && !advance));
    let on_income = p
        .income_credited
        .filter(|_| collected && !p.creditor && !p.purchase);
    let other = p.sales.or(on_debtor).or(on_income)?;
    Some(format!(
        "this {base:?} voucher posts GST to `{tax}` together with `{other}`, as a sale or a change to one does, but no return table reads a {base:?}. Enter it as a sales invoice, a credit note or a debit note raised on the customer; if `{tax}` holds no GST on a supply (GST deducted by the customer, for example), set that ledger's type of tax to Other"
    ))
}
