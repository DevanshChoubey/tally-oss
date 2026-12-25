//! What a receipt voucher (rule 50) and a refund voucher (rule 51) of the CGST Rules, 2017, say of
//! an advance (round s111).
//!
//! # Sources (read 2026-12-25)
//!
//! * Rules 50 and 51, <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>:
//!   both list the description of the goods or services, the amount (of the advance taken, of the
//!   refund made), the rate of tax and the amount of tax (charged; paid) by head; rule 50 adds the
//!   place of supply "in case of a supply in the course of inter-State trade or commerce", and rule
//!   51 "number and date of receipt voucher issued in accordance with the provisions of rule 50".
//!   Rule 50's proviso: where at the time of receipt "the rate of tax is not determinable, the tax
//!   shall be paid at the rate of eighteen per cent", which [`crate::advance_book`] reads from the
//!   rule pack; where "the nature of supply is not determinable, the same shall be treated as
//!   inter-State supply". A receipt always records its place of supply here, so the nature is known.
//! * CGST Act s.31(3)(e), <https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>: the refund
//!   voucher is for an advance on which "subsequently no supply is made and no tax invoice is issued
//!   in pursuance thereof". So an advance any invoice has been set against gets none here.
//! * The refund is entered as a payment set against the advance's reference, may be partial, and its
//!   amount "is inclusive of GST" (<https://help.tallysolutions.com/advances-received/>).
//!
//! The tax is the return's own: [`crate::advance_book`] works out both, and the tax of a refund is
//! its cumulative share of the tax of the advance, as the share of an invoice is, so that refunds of
//! the whole advance add up to the tax on it.

use std::collections::BTreeMap;

use ledgerly_core::{Decimal, DrCr, Gstin, LedgerId, Outcome, Paise, StateCode, VoucherId};
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, Voucher};

use crate::GstError;
use crate::advance::{
    ADVANCE_DESCRIPTION_KEY, ADVANCE_GOODS_RATE_KEY, ADVANCE_KEY, ADVANCE_PLACE_KEY, AdvanceDetails,
};
use crate::advance_book::{
    AdvanceTax, Received, Reference, collect_received, collect_references, heads_of, is_adjustment,
    share,
};
use crate::compute::{Slab, find_slab};
use crate::pack::RulePack;
use crate::registration::registration_books_checked;

/// Why the advance bears the tax the document shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceCharge {
    /// An advance for services: taxed on receipt.
    Taxed,
    /// An advance for goods: no tax on receipt (Notification No. 66/2017-Central Tax).
    Goods,
    /// The supply is exempt or not taxable: it has no rate and no tax.
    NotTaxable,
}

/// The rates of tax of the supply, in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdvanceRates {
    /// Integrated tax.
    pub integrated: Decimal,
    /// Central tax.
    pub central: Decimal,
    /// State or union territory tax.
    pub state_ut: Decimal,
}

/// What a receipt or refund voucher says of an advance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceDocument {
    /// The receipt that took the advance.
    pub receipt: VoucherId,
    /// The ledger of the person who paid it.
    pub party: LedgerId,
    /// The advance taken, or the refund made, tax included.
    pub amount: Paise,
    /// The description of the goods or services.
    pub description: String,
    /// The place of supply.
    pub place: StateCode,
    /// Whether the supply is inter-State.
    pub inter: bool,
    /// Whether tax is charged on the advance, and why not.
    pub charge: AdvanceCharge,
    /// The rates; `None` for a supply that is exempt or not taxable.
    pub rates: Option<AdvanceRates>,
    /// The tax on `amount`: charged on an advance taken, paid on one refunded.
    pub tax: AdvanceTax,
}

/// The facts of an advance that do not depend on its amount.
struct Particulars {
    description: String,
    place: StateCode,
    inter: bool,
    charge: AdvanceCharge,
    rates: Option<AdvanceRates>,
}

fn rates_of(slab: &Slab) -> AdvanceRates {
    AdvanceRates {
        integrated: slab.igst,
        central: slab.cgst,
        state_ut: slab.sgst,
    }
}

/// The rate of the goods and what is wrong with it, from the receipt `v`.
fn goods_rate(
    v: &Voucher,
    who: &str,
    pack: &RulePack,
) -> Result<Result<AdvanceRates, String>, GstError> {
    let Some(text) = v.rare.extra.get(ADVANCE_GOODS_RATE_KEY) else {
        return Ok(Err(format!(
            "{who}: the rate of tax of the goods is not recorded, and rule 50(g) of the CGST Rules \
             asks for it; open the receipt and enter it (Alt+J)"
        )));
    };
    let Ok(percent) = text.trim().parse::<Decimal>() else {
        return Ok(Err(format!(
            "{who}: the rate of tax of the goods, {text}, is not a number; enter it again (Alt+J)"
        )));
    };
    let rules = match pack.for_time_of_supply(v.date) {
        Outcome::Value(rules) => rules,
        Outcome::Unsupported(u) => return Ok(Err(format!("{who}: {}", u.reason))),
    };
    Ok(match find_slab(&rules, percent)? {
        Outcome::Value(slab) => Ok(rates_of(&slab)),
        Outcome::Unsupported(u) => Err(format!("{who}: {}", u.reason)),
    })
}

/// The place of supply of an advance that bears no tax on receipt.
fn untaxed_place(v: &Voucher, who: &str) -> Result<StateCode, String> {
    let code = v.rare.extra.get(ADVANCE_PLACE_KEY).ok_or_else(|| {
        format!(
            "{who}: the place of supply is not recorded, and rule 50(i) of the CGST Rules asks for \
             it; open the receipt and enter it (Alt+J)"
        )
    })?;
    code.trim()
        .parse::<u8>()
        .ok()
        .and_then(|c| StateCode::new(c).ok())
        .ok_or_else(|| format!("{who}: the place of supply, {code}, is not a state code"))
}

/// The particulars the receipt `v`, read as `r`, records, or the first one it lacks.
fn particulars(
    books: &Books,
    gstin: &Gstin,
    pack: &RulePack,
    v: &Voucher,
    r: &Received,
) -> Result<Result<Particulars, String>, GstError> {
    let taxed = match &r.taxed {
        Ok(taxed) => taxed,
        Err(why) => return Ok(Err(why.clone())),
    };
    let own = books
        .company
        .registrations
        .iter()
        .find(|own| own.gstin == *gstin);
    if own.is_some_and(|own| own.composition_on(v.date)) {
        return Ok(Err(format!(
            "{}: the company was under the composition levy on that date; what its receipt voucher \
             says of tax is not worked out",
            r.label
        )));
    }
    let description = v.rare.extra.get(ADVANCE_DESCRIPTION_KEY).map(|d| d.trim());
    let Some(description) = description.filter(|d| !d.is_empty()) else {
        return Ok(Err(format!(
            "{}: the description of the goods or services is not recorded, and rule 50(e) of the \
             CGST Rules asks for it; open the receipt and enter it (Alt+J)",
            r.label
        )));
    };
    let parsed = v
        .rare
        .extra
        .get(ADVANCE_KEY)
        .map(|text| AdvanceDetails::parse(text));
    let (charge, place, rates) = match (parsed, taxed) {
        (Some(Ok(AdvanceDetails::Services { place, .. })), Some(taxed)) => {
            (AdvanceCharge::Taxed, Ok(place), Some(rates_of(&taxed.slab)))
        }
        (Some(Ok(AdvanceDetails::Goods)), None) => match goods_rate(v, &r.label, pack)? {
            Ok(rates) => (
                AdvanceCharge::Goods,
                untaxed_place(v, &r.label),
                Some(rates),
            ),
            Err(why) => return Ok(Err(why)),
        },
        (Some(Ok(AdvanceDetails::NotTaxable)), None) => {
            (AdvanceCharge::NotTaxable, untaxed_place(v, &r.label), None)
        }
        // `taxed` was read from the same text, so the two cannot disagree.
        (Some(_) | None, _) => {
            return Ok(Err(format!(
                "{}: the GST details of the advance cannot be read; enter them again (Alt+J)",
                r.label
            )));
        }
    };
    let supplier = gstin.state();
    Ok(place.map(|place| Particulars {
        description: description.to_owned(),
        place,
        inter: supplier != Some(place),
        charge,
        rates,
    }))
}

fn document(r: &Received, amount: Paise, tax: AdvanceTax, p: Particulars) -> AdvanceDocument {
    AdvanceDocument {
        receipt: r.id,
        party: r.party,
        amount,
        description: p.description,
        place: p.place,
        inter: p.inter,
        charge: p.charge,
        rates: p.rates,
        tax,
    }
}

/// The receipt voucher of receipt `id`: the advance it took for the registration `gstin`.
///
/// `Unsupported`, naming the particular, when the receipt lacks one that rule 50 asks for, when it
/// takes no advance, and when the tax on the advance is not worked out (the reasons of
/// [`crate::advance_book`]).
///
/// # Errors
/// As [`crate::advance_book::AdvanceBook::build`].
pub fn receipt_document(
    books: &Books,
    gstin: &Gstin,
    pack: &RulePack,
    id: VoucherId,
) -> Result<Outcome<AdvanceDocument>, GstError> {
    const WHAT: &str = "receipt voucher";
    let view = registration_books_checked(books, gstin)?;
    let books = view.as_ref();
    let received = collect_received(books, gstin, pack)?;
    let found = received.iter().find(|r| r.id == id);
    let (Some(r), Some(v)) = (found, books.vouchers.get(&id)) else {
        return Ok(Outcome::unsupported(
            WHAT,
            "it is not a receipt with an Advance reference, so it takes no advance to give a \
             receipt voucher for",
        ));
    };
    let p = match particulars(books, gstin, pack, v, r)? {
        Ok(p) => p,
        Err(why) => return Ok(Outcome::unsupported(WHAT, why)),
    };
    let (mut amount, mut tax) = (Paise::ZERO, AdvanceTax::default());
    for gross in r.bills.values() {
        amount = amount.checked_add(*gross)?;
        if let Ok(Some(taxed)) = &r.taxed {
            tax = tax.plus(heads_of(*gross, taxed)?)?;
        }
    }
    Ok(Outcome::Value(document(r, amount, tax, p)))
}

/// Whether `rf` is a payment's debit set against the advance: a refund of it.
fn is_refund(rf: &Reference) -> bool {
    rf.kind == BillRefKind::Against && rf.base == BaseVoucherKind::Payment && rf.side == DrCr::Dr
}

/// What payment `id` refunds of one advance bill of `whole`, and what was refunded before it.
fn refunded(
    r: &Received,
    whole: Paise,
    id: VoucherId,
    list: &[Reference],
) -> Result<Result<(Paise, Paise), String>, GstError> {
    if let Some(other) = list.iter().find(|rf| !is_refund(rf)) {
        return Ok(Err(if is_adjustment(other) {
            format!(
                "{}: set against the advance of {}. Section 31(3)(e) of the CGST Act gives a refund \
                 voucher only for an advance on which no supply is made and no tax invoice is issued",
                other.label, r.label
            )
        } else {
            format!(
                "{}: also set against the advance of {}, so what is refunded of it is not known",
                other.label, r.label
            )
        }));
    }
    let Some(date) = list.iter().find(|rf| rf.voucher == id).map(|rf| rf.date) else {
        return Ok(Ok((Paise::ZERO, Paise::ZERO)));
    };
    if date < r.date {
        return Ok(Err(format!(
            "the refund is dated before the advance of {}",
            r.label
        )));
    }
    let (mut now, mut before) = (Paise::ZERO, Paise::ZERO);
    for rf in list {
        if rf.voucher == id {
            now = now.checked_add(rf.amount)?;
        } else if (rf.date, rf.voucher) < (date, id) {
            before = before.checked_add(rf.amount)?;
        }
    }
    Ok(if now.checked_add(before)? > whole {
        Err(format!(
            "the refunds of the advance of {} come to more than it",
            r.label
        ))
    } else {
        Ok((now, before))
    })
}

/// The bills of `received` that payment `id` is set against, with the receipt that opened each.
fn bills_refunded<'a>(
    received: &'a [Received],
    refs: &'a BTreeMap<(LedgerId, String), Vec<Reference>>,
    id: VoucherId,
) -> Vec<(&'a Received, Paise, &'a [Reference])> {
    let mut out = Vec::new();
    for r in received {
        for (name, whole) in &r.bills {
            let list = refs.get(&(r.party, name.clone()));
            let list = list.map_or(&[][..], Vec::as_slice);
            if list.iter().any(|rf| rf.voucher == id && is_refund(rf)) {
                out.push((r, *whole, list));
            }
        }
    }
    out
}

/// The refund voucher of payment `id`: what it gives back of an advance received by the
/// registration `gstin`. The receipt's number and date are those of [`AdvanceDocument::receipt`].
///
/// `Unsupported`, with the reason, when the payment is not set against an advance or against more
/// than one receipt's, when an invoice or another entry is set against that advance too, when the
/// refunds come to more than it, and as [`receipt_document`] for a particular the receipt lacks.
///
/// # Errors
/// As [`crate::advance_book::AdvanceBook::build`].
pub fn refund_document(
    books: &Books,
    gstin: &Gstin,
    pack: &RulePack,
    id: VoucherId,
) -> Result<Outcome<AdvanceDocument>, GstError> {
    let refuse = |why: String| Ok(Outcome::unsupported("refund voucher", why));
    let view = registration_books_checked(books, gstin)?;
    let books = view.as_ref();
    let received = collect_received(books, gstin, pack)?;
    let refs = collect_references(books, &received)?;
    let bills = bills_refunded(&received, &refs, id);
    let Some((r, _, _)) = bills.first() else {
        return refuse(
            "it is not a payment set against an advance (Agst Ref), so it refunds none".to_owned(),
        );
    };
    if bills.iter().any(|(other, _, _)| other.id != r.id) {
        return refuse(
            "it is set against the advances of more than one receipt, and rule 51(e) of the CGST \
             Rules asks for the number and date of the receipt voucher; enter a payment for each, \
             and give each advance its own name"
                .to_owned(),
        );
    }
    let Some(receipt) = books.vouchers.get(&r.id) else {
        return refuse(format!("{} is not in the books", r.label));
    };
    let p = match particulars(books, gstin, pack, receipt, r)? {
        Ok(p) => p,
        Err(why) => return refuse(why),
    };
    let (mut amount, mut tax) = (Paise::ZERO, AdvanceTax::default());
    for (_, whole, list) in &bills {
        let (now, before) = match refunded(r, *whole, id, list)? {
            Ok(parts) => parts,
            Err(why) => return refuse(why),
        };
        amount = amount.checked_add(now)?;
        if let Ok(Some(taxed)) = &r.taxed {
            let total = heads_of(*whole, taxed)?;
            let upto = share(total, before.checked_add(now)?, *whole)?;
            tax = tax.plus(upto.minus(share(total, before, *whole)?)?)?;
        }
    }
    Ok(Outcome::Value(document(r, amount, tax, p)))
}
