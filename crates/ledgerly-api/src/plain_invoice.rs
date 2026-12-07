//! The accounting lines of an invoice of a company without GST (round s27).
//!
//! Source, read 2026-11-30: recording sales of goods and services
//! (<https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>): an
//! item invoice is the party, the sales ledger and the stock items with quantity and rate; an
//! accounting invoice is the party and the ledgers under Particulars with their amounts. No step
//! asks a tax ledger; GST belongs to a company with GST enabled. So a company without GST posts
//! the party for the value of the lines on one side and each sales or purchase ledger (or each
//! particular) for its own lines on the other, with no tax line, no round-off and no GST block.
//! A company with GST gets its invoice lines from the tax engine ([`Api::invoice_gst`]) instead.

use ledgerly_core::{LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_gst::GstError;
use ledgerly_model::{Books, LedgerLine, LineForex, Voucher, VoucherMode};

use crate::error::ApiError;
use crate::facade::Api;
use crate::voucher_gst::{PartyBill, item_accounts, line, party_bills, tax_side};

/// The accounting lines of an invoice without GST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainInvoice {
    /// The invoice value: the sum of the stock lines, or of the particulars.
    pub invoice_total: Paise,
    /// The value of each stock line (an item invoice) or particular (an accounting invoice), in
    /// the order typed: the figures the invoice's Amount column shows.
    pub line_values: Vec<Paise>,
    /// The accounting lines: the party first, then each sales or purchase ledger (an item
    /// invoice) or each particular (an accounting invoice). They balance.
    pub ledger_lines: Vec<LedgerLine>,
    /// The amounts in a foreign currency of the party line, its bill and the sales or purchase
    /// ledgers, when the stock lines are priced in one; empty otherwise.
    pub forex: Vec<LineForex>,
}

impl Api {
    /// The accounting lines of `v`, an item or accounting invoice of a company without GST, with
    /// the bill references typed for the party line (as [`Api::invoice_gst_with_bills`] takes
    /// them).
    ///
    /// `Unsupported` for a company with GST (its invoices are the tax engine's), an invoice
    /// entered as a voucher, one marked reverse charge, one without a party or a ledger on a
    /// stock line, a particular on the party's side, and bills that do not fit the party.
    ///
    /// # Errors
    /// [`ApiError`] when the books cannot be read or an amount overflows.
    pub fn plain_invoice_with_bills(
        &self,
        v: &Voucher,
        bills: &[PartyBill],
    ) -> Result<Outcome<PlainInvoice>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(plain_invoice(books, v, bills)?)
    }
}

fn plain_invoice(
    books: &Books,
    v: &Voucher,
    bills: &[PartyBill],
) -> Result<Outcome<PlainInvoice>, GstError> {
    if books.company.features.gst {
        return Ok(Outcome::unsupported(
            "an invoice without tax",
            "GST is enabled for this company; its invoices take their lines from the GST engine",
        ));
    }
    if v.reverse_charge {
        return Ok(Outcome::unsupported(
            "reverse charge on an invoice",
            "reverse charge is a GST rule, and GST is not enabled for this company",
        ));
    }
    let Some(side) = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .and_then(|t| tax_side(t.base))
    else {
        return Ok(Outcome::unsupported(
            "accounting lines for this voucher",
            "only sales, purchase, credit-note and debit-note invoices get their lines here",
        ));
    };
    let Some(party) = v.party else {
        return Ok(Outcome::unsupported(
            "accounting lines for an invoice without a party",
            "set the party first",
        ));
    };
    let (accounts, line_values) = match accounts(books, v, party, side)? {
        Outcome::Value(found) => found,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut invoice_total = Paise::ZERO;
    for (_, amount) in &accounts {
        invoice_total = invoice_total.checked_add(*amount)?;
    }
    let party_bills = match party_bills(books, party, invoice_total, side.opposite(), bills)? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut party_line = line(
        party,
        SignedAmount {
            amount: invoice_total,
            side: side.opposite(),
        },
    );
    party_line.bills = party_bills.into();
    let mut lines = vec![party_line];
    for (index, (ledger, amount)) in accounts.iter().enumerate() {
        let mut account = line(
            *ledger,
            SignedAmount {
                amount: *amount,
                side,
            },
        );
        match crate::voucher_gst::account_cost(books, v, index, *ledger, *amount)? {
            Outcome::Value(cost) => account.cost = cost.into(),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
        lines.push(account);
    }
    Ok(
        forex(v, &lines, &accounts, bills)?.map(|forex| PlainInvoice {
            invoice_total,
            line_values,
            ledger_lines: lines,
            forex,
        }),
    )
}

/// The accounts of an invoice's lines with the value each takes.
type Accounts = Vec<(LedgerId, Paise)>;

/// The accounts the lines go to with their values, and the value of each line as the screen
/// lists it: the inventory lines of an item invoice, the particulars of an accounting invoice.
fn accounts(
    books: &Books,
    v: &Voucher,
    party: LedgerId,
    side: ledgerly_core::DrCr,
) -> Result<Outcome<(Accounts, Vec<Paise>)>, GstError> {
    let (accounts, line_values) = match v.mode {
        VoucherMode::ItemInvoice if v.ledger_lines.is_empty() => (
            item_accounts(v)?,
            v.inventory_lines.iter().map(|l| l.amount).collect(),
        ),
        // As voucher (round s27): the party typed with the ledgers under Cr on a sale (Dr on a
        // purchase). With no GST there is no tax ledger to fill, so it has the lines of an
        // accounting invoice.
        VoucherMode::AccountingInvoice | VoucherMode::AsVoucher if v.inventory_lines.is_empty() => {
            (
                particulars(books, v, party, side),
                v.ledger_lines.iter().map(|l| l.amount.amount).collect(),
            )
        }
        VoucherMode::ItemInvoice | VoucherMode::AccountingInvoice | VoucherMode::AsVoucher => {
            return Ok(Outcome::unsupported(
                "accounting lines for this voucher",
                "an item invoice takes stock items only, and an accounting invoice or an as-voucher entry ledgers only",
            ));
        }
    };
    Ok(accounts.map(|accounts| (accounts, line_values)))
}

/// The foreign amounts of the party line, its bills and the accounts of an item invoice priced in
/// a foreign currency; an accounting invoice takes its bills in rupees only.
fn forex(
    v: &Voucher,
    lines: &[LedgerLine],
    accounts: &[(LedgerId, Paise)],
    bills: &[PartyBill],
) -> Result<Outcome<Vec<LineForex>>, GstError> {
    match v.mode {
        VoucherMode::ItemInvoice => crate::invoice_forex::party_forex(v, lines, accounts, bills),
        VoucherMode::AccountingInvoice | VoucherMode::AsVoucher => {
            if bills.iter().any(|b| b.forex.is_some()) {
                return Ok(Outcome::unsupported(
                    "a bill in a foreign currency",
                    "only an item invoice priced in a foreign currency takes bills in that \
                     currency here; type the bill amounts in rupees",
                ));
            }
            Ok(Outcome::Value(Vec::new()))
        }
    }
}

/// The particulars of an accounting invoice, as typed, in order: each on a ledger that exists,
/// not the party, with an amount, and on the invoice's side (credit on a sale, debit on a purchase).
fn particulars(
    books: &Books,
    v: &Voucher,
    party: LedgerId,
    side: ledgerly_core::DrCr,
) -> Outcome<Vec<(LedgerId, Paise)>> {
    let refuse = |reason: String| {
        Outcome::unsupported("accounting lines for this accounting invoice", reason)
    };
    if v.ledger_lines.is_empty() {
        return refuse("type at least one ledger under Particulars".to_owned());
    }
    let mut out = Vec::with_capacity(v.ledger_lines.len());
    for l in &v.ledger_lines {
        let Some(ledger) = books.masters.ledgers.get(&l.ledger) else {
            return refuse(format!("ledger {} does not exist", l.ledger.0));
        };
        if l.ledger == party {
            return refuse(format!(
                "'{}' is the party; it is not a particular",
                ledger.name
            ));
        }
        if l.amount.amount.is_zero() || l.amount.amount.is_negative() {
            return refuse(format!("'{}' has no amount; type one", ledger.name));
        }
        if l.amount.side != side {
            return refuse(format!(
                "'{}' is on the {:?} side; this kind of invoice posts its particulars on the {side:?} side",
                ledger.name, l.amount.side
            ));
        }
        out.push((l.ledger, l.amount.amount));
    }
    Outcome::Value(out)
}
