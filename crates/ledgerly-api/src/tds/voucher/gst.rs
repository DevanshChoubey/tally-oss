//! An advance for services with GST in it (round s111).
//!
//! CBDT Circular 23/2017 of 19 July 2017: "Wherever in terms of the agreement or contract between
//! the payer and the payee, the component of 'GST on services' comprised in the amount payable to a
//! resident is indicated separately, tax shall be deducted at source ... on the amount paid or
//! payable without including such 'GST on services' component." GST there includes integrated,
//! central, State and Union territory tax. The words are ICAI's quotation, with its note that the
//! circular applies to any amount paid or payable to a resident on which tax is deductible under
//! Chapter XIX-B of the 2025 Act (<https://resource.cdn.icai.org/94601bos-aps5939-ch13.pdf>, 13.60,
//! 13.61 and 13.66, read 2026-12-25). The Board's own copy was not read: its site refused the page.
//!
//! "Paid or payable" takes in an advance, so its tax is on the amount without the GST the
//! agreement shows separately, which the user gives with the payment.
//!
//! The bill is set against the advance's reference by what was paid, GST included, and its own tax
//! is on its value before GST. So a use of the reference covers the same share of the advance's
//! value as it takes of what was paid. That is exact only where the bill bears GST in the
//! advance's proportion; any other bill is refused.
//!
//! Goods are not worked: CBDT Circular 13/2021, as ICAI gives it (13.67), taxes a payment made
//! before the credit on the whole amount, and nothing read says how much of a bill valued before
//! GST such a payment covers.

use std::collections::BTreeMap;

use ledgerly_core::{Outcome, Paise};
use ledgerly_model::{BillRefKind, Books, TaxLedgerKind, Voucher};

use super::advance::{stored_advance_gst, voucher_name};
use super::cover::{Advance, Use};
use super::{TdsShape, signed};
use crate::error::ApiError;

fn overflow() -> ApiError {
    ApiError::Tds(ledgerly_tds::TdsError::Invalid {
        field: "advance".to_owned(),
        reason: "the GST share of an advance is out of range".to_owned(),
    })
}

fn add(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    Ok(a.checked_add(b).map_err(ledgerly_tds::TdsError::from)?)
}

fn sub(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    Ok(a.checked_sub(b).map_err(ledgerly_tds::TdsError::from)?)
}

/// `paid`, the Advance references of `v`, without the GST the agreement shows separately.
pub(super) fn without_gst(
    v: &Voucher,
    party_index: usize,
    paid: Paise,
) -> Result<Outcome<Paise>, ApiError> {
    let Some(gst) = stored_advance_gst(v) else {
        return Ok(Outcome::Value(paid));
    };
    let what = format!("TDS on an advance that includes GST ({})", voucher_name(v));
    let references = v.ledger_lines.get(party_index).map_or(0, |l| {
        l.bills
            .iter()
            .filter(|b| b.kind == BillRefKind::Advance)
            .count()
    });
    if references != 1 {
        return Ok(Outcome::unsupported(
            what,
            "The payment has several Advance references, so which of them the GST belongs to is \
             not known. Enter one payment for each advance with GST in it.",
        ));
    }
    if gst.is_zero() || gst.is_negative() || gst >= paid {
        return Ok(Outcome::unsupported(
            what,
            "The GST in the advance must be more than nil and less than the advance. Correct it, \
             or say that the amount is without GST.",
        ));
    }
    Ok(Outcome::Value(sub(paid, gst)?))
}

/// The value before GST of `paid` out of the advance `rec`, rounded half up to the paisa: exactly
/// its whole value when all of it is used.
fn value_of(rec: &Advance, paid: Paise) -> Result<Paise, ApiError> {
    let gross = i128::from(add(rec.amount, rec.gst)?.get());
    let share = i128::from(rec.amount.get())
        .checked_mul(i128::from(paid.get()))
        .and_then(|n| n.checked_mul(2))
        .and_then(|n| n.checked_add(gross))
        .zip(gross.checked_mul(2))
        .and_then(|(n, d)| n.checked_div(d))
        .ok_or_else(overflow)?;
    i64::try_from(share).map(Paise::new).map_err(|_| overflow())
}

/// Puts every use of an advance with GST in it at its value before GST. The uses of one advance
/// are rounded on their running total, in the order of the vouchers, so together they never come to
/// more or less than the advance's value. A reference several advances share is left as it is: it
/// is refused where one of them has GST in it.
pub(super) fn take_out_gst(advances: &[Advance], uses: &mut [Use]) -> Result<(), ApiError> {
    let mut by_name: BTreeMap<&str, Vec<&Advance>> = BTreeMap::new();
    for a in advances {
        by_name.entry(a.name.as_str()).or_default().push(a);
    }
    for (name, group) in by_name {
        let [rec] = group[..] else { continue };
        if rec.gst.is_zero() {
            continue;
        }
        let mut own: Vec<&mut Use> = uses.iter_mut().filter(|u| u.name == name).collect();
        own.sort_by_key(|u| {
            let id = u.voucher.0;
            (u.date, if id == 0 { u64::MAX } else { id })
        });
        let mut paid = Paise::ZERO;
        let mut value = Paise::ZERO;
        for u in own {
            paid = add(paid, u.amount)?;
            let upto = value_of(rec, paid)?;
            u.amount = sub(upto, value)?;
            value = upto;
        }
    }
    Ok(())
}

/// The GST on `v` (integrated, central, State and Union territory tax); `None` when it bears
/// compensation cess, which the circular's words do not name.
pub(super) fn gst_on(books: &Books, v: &Voucher) -> Result<Option<Paise>, ApiError> {
    let mut total = Paise::ZERO;
    for line in &v.ledger_lines {
        let tax = books.masters.ledgers.get(&line.ledger).and_then(|l| l.tax);
        match tax.map(|t| t.kind) {
            Some(
                TaxLedgerKind::Cgst
                | TaxLedgerKind::Sgst
                | TaxLedgerKind::Utgst
                | TaxLedgerKind::Igst,
            ) => total = add(total, signed(line)?)?,
            Some(TaxLedgerKind::Cess) => return Ok(None),
            Some(TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other) | None => {}
        }
    }
    Ok(Some(total))
}

/// Whether the bill of `shape`, bearing `bill_gst`, has GST in the proportion advance `rec` has.
/// The GST worked from the advance's share may miss the bill's by two paise for the rounding of the
/// bill's two heads, and by a paisa for each time the bill is larger than the advance, whose own
/// GST is rounded to the paisa.
pub(super) fn same_share(
    rec: &Advance,
    shape: &TdsShape,
    bill_gst: Option<Paise>,
) -> Result<bool, ApiError> {
    let Some(bill_gst) = bill_gst else {
        return Ok(false);
    };
    let value = shape
        .parts
        .iter()
        .try_fold(Paise::ZERO, |t, (_, part)| add(t, *part))?;
    let (value, bill_gst) = (i128::from(value.get()), i128::from(bill_gst.get()));
    let (net, gst) = (i128::from(rec.amount.get()), i128::from(rec.gst.get()));
    // |bill_gst - value * gst / net| <= 2 + value / net, multiplied out by net.
    let allowed = net.checked_mul(2).and_then(|n| n.checked_add(value));
    let off = bill_gst
        .checked_mul(net)
        .zip(value.checked_mul(gst))
        .and_then(|(a, b)| a.checked_sub(b));
    match off.zip(allowed) {
        Some((off, allowed)) => Ok(off.unsigned_abs() <= allowed.unsigned_abs()),
        None => Err(overflow()),
    }
}
