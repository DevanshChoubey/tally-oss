//! The books as one GST registration of the company sees them (round s110).
//!
//! CGST Act s.25(4): a person with more than one registration is, for each of them, a distinct
//! person (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21). So a
//! return of one GSTIN reads the vouchers of that registration only, and its input credit is its
//! own. The builders of the returns do not filter: they are given [`registration_books`], which
//! holds nothing of another registration. For a company with one GSTIN that is the books
//! themselves, not a copy, so none of its figures can change.
//!
//! What cannot be told apart is refused by name, never shared out:
//! - a voucher that carries GST and records no registration ([`needs_registration`]), whatever its
//!   date, as the 180-day rule, notes and annual figures read other periods;
//! - a bill used by the GST vouchers of two registrations: a payment of it belongs to neither;
//! - a supply between two of the company's own registrations (Schedule I para 2) that is not
//!   settled: see [`crate::own_supply`], which also says which are worked out.
//!
//! A stock journal or godown transfer between two States is also such a supply, but a godown does
//! not say which registration it is under, so it is not recognised here.

use std::borrow::Cow;
use std::collections::BTreeMap;

use ledgerly_core::{Gstin, LedgerId, Outcome};
use ledgerly_model::voucher_registration::voucher_name;
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, Books, Company, Masters, TaxLedgerKind, Voucher, VoucherStatus,
    registration_address, registration_for,
};

use crate::GstError;
use crate::itc_adjustment::ITC_ADJUSTMENT_KEY;
use crate::own_supply::own_supply_refusal;

const WHAT: &str = "GST figures of one registration of a company with several GSTINs";

/// Whether a voucher must record the registration it belongs to before a company with several
/// GSTINs can have a return: a document of a supply, a line on a GST tax ledger, an input credit
/// adjustment, or a receipt of an advance (its tax falls due on receipt). An optional voucher is
/// not in the books and needs none; a cancelled document keeps its number and needs one.
///
/// # Errors
/// [`GstError::NotFound`] when the voucher type is not in the masters.
pub fn needs_registration(v: &Voucher, masters: &Masters) -> Result<bool, GstError> {
    if v.status == VoucherStatus::Optional {
        return Ok(false);
    }
    let base = masters
        .voucher_types
        .get(&v.type_id)
        .ok_or_else(|| GstError::NotFound {
            what: format!("voucher type {}", v.type_id.0),
        })?
        .base;
    let taxed = v.rare.extra.as_map().contains_key(ITC_ADJUSTMENT_KEY)
        || v.ledger_lines.iter().any(|l| {
            masters
                .ledgers
                .get(&l.ledger)
                .and_then(|ledger| ledger.tax.as_ref())
                .is_some_and(|tax| is_gst_head(tax.kind))
        });
    Ok(match base {
        BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::DeliveryNote => true,
        BaseVoucherKind::Receipt => {
            taxed
                || v.ledger_lines
                    .iter()
                    .any(|l| l.bills.iter().any(|b| b.kind == BillRefKind::Advance))
        }
        BaseVoucherKind::Contra | BaseVoucherKind::Payment | BaseVoucherKind::Journal => taxed,
        BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => false,
    })
}

fn is_gst_head(kind: TaxLedgerKind) -> bool {
    match kind {
        TaxLedgerKind::Cgst
        | TaxLedgerKind::Sgst
        | TaxLedgerKind::Utgst
        | TaxLedgerKind::Igst
        | TaxLedgerKind::Cess => true,
        TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other => false,
    }
}

/// The company's own GSTIN that the voucher's party holds, on the date of the document or of the
/// supply it is about: the voucher is then a supply between two registrations of the company, or
/// of a registration to itself.
#[must_use]
pub fn own_registration_party<'a>(
    v: &Voucher,
    masters: &Masters,
    company: &'a Company,
) -> Option<&'a Gstin> {
    if company.registrations.len() < 2 {
        return None;
    }
    let on_document = masters.party_of_document(v)?.gstin.clone();
    let of_supply = masters.party_of_supply(v)?.gstin.clone();
    company.registrations.iter().map(|r| &r.gstin).find(|own| {
        let own = Some(*own);
        own == on_document.as_ref() || own == of_supply.as_ref()
    })
}

/// The refusal of a voucher between two of the company's registrations that no invoice settles: `v`
/// is with `own`.
#[must_use]
pub fn own_supply_reason(v: &Voucher, own: &Gstin) -> String {
    format!(
        "{} is with {own}, another registration of the company; a supply between a company's own \
         registrations (CGST Act Schedule I para 2) is worked out from a tax invoice, not from this \
         voucher",
        voucher_name(v)
    )
}

/// The books the registration `gstin` sees: its own vouchers, those that carry no GST, and a
/// company that holds only it. The books themselves when the company holds at most one GSTIN, and
/// when it does not hold `gstin` or has no GST, which the reader refuses in its own words.
///
/// # Errors
/// [`GstError::NotFound`] when a voucher type is not in the masters.
pub fn registration_books<'a>(
    books: &'a Books,
    gstin: &Gstin,
) -> Result<Outcome<Cow<'a, Books>>, GstError> {
    let company = &books.company;
    let held = company.registrations.iter().find(|r| r.gstin == *gstin);
    let (Some(registration), true, [_, _, ..]) =
        (held, company.features.gst, company.registrations.as_slice())
    else {
        return Ok(Outcome::Value(Cow::Borrowed(books)));
    };
    let mut others = Vec::new();
    let mut bills: BTreeMap<(LedgerId, &str), (&Gstin, &Voucher)> = BTreeMap::new();
    for v in books.vouchers.values() {
        if !needs_registration(v, &books.masters)? {
            continue;
        }
        let own = match registration_for(company, v) {
            Ok(r) => &r.gstin,
            Err(e) => return Ok(Outcome::unsupported(WHAT, e.to_string())),
        };
        if let Some(reason) = own_supply_refusal(v, &books.masters, company) {
            return Ok(Outcome::unsupported(WHAT, reason));
        }
        if let Some(reason) = shared_bill(v, own, &mut bills) {
            return Ok(Outcome::unsupported(WHAT, reason));
        }
        if own != gstin {
            others.push(v.id);
        }
    }
    let mut view = books.clone();
    view.company.state = registration.state;
    // The company of the view holds only this registration, so its address is this one's.
    view.company.address = registration_address(company, registration)
        .cloned()
        .unwrap_or_default();
    view.company.registrations = vec![registration.clone()];
    for id in others {
        view.vouchers.remove(&id);
    }
    Ok(Outcome::Value(Cow::Owned(view)))
}

/// Notes the bills `v` uses for the registration `own`, or says why one of them is used by the
/// voucher of another.
fn shared_bill<'a>(
    v: &'a Voucher,
    own: &'a Gstin,
    bills: &mut BTreeMap<(LedgerId, &'a str), (&'a Gstin, &'a Voucher)>,
) -> Option<String> {
    for line in &v.ledger_lines {
        for bill in &line.bills {
            match bill.kind {
                BillRefKind::New | BillRefKind::Advance | BillRefKind::Against => {}
                BillRefKind::OnAccount => continue,
            }
            let (held, first) = *bills
                .entry((line.ledger, bill.name.as_str()))
                .or_insert((own, v));
            if held != own {
                return Some(format!(
                    "bill '{}' is used by {} of GSTIN {held} and by {} of GSTIN {own}, so which \
                     registration its payments belong to cannot be told; give each registration \
                     its own bill",
                    bill.name,
                    voucher_name(first),
                    voucher_name(v)
                ));
            }
        }
    }
    None
}

/// [`registration_books`] for a reader that has no `Unsupported` to give: the refusal is an error.
pub(crate) fn registration_books_checked<'a>(
    books: &'a Books,
    gstin: &Gstin,
) -> Result<Cow<'a, Books>, GstError> {
    match registration_books(books, gstin)? {
        Outcome::Value(view) => Ok(view),
        Outcome::Unsupported(u) => Err(GstError::Invalid {
            field: "GSTIN".to_owned(),
            reason: u.reason,
        }),
    }
}

/// The refusal of a figure that is not kept apart for each registration, for a company with
/// several GSTINs; `None` for any other.
#[must_use]
pub fn several_gstins(company: &Company, why: &str) -> Option<String> {
    (company.registrations.len() > 1).then(|| format!("the company has several GSTINs, and {why}"))
}
