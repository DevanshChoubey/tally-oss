//! GSTR-1 exports (table 6), nil-rated (table 8), HSN summary (table 12) and documents
//! issued (table 13) JSON.

use super::emit::{
    amt, date_str, dec, doc_number, field_err, kv, map_arr, obj, positive, require_some, text,
};
use super::{DocIssue, DocType, ExpGroup, ExpInvoice, ExpItem, HsnRow, NilRow, NilSupplyKind};
use crate::FormatError;
use ledgerly_core::Decimal;
use rust_decimal::RoundingStrategy;

pub(super) fn exp_item_json(path: &str, item: &ExpItem) -> Result<String, FormatError> {
    let mut f = vec![
        kv("txval", &positive(&format!("{path}.txval"), item.taxable)?),
        kv("rt", &dec(item.rate.0)),
        kv("iamt", &positive(&format!("{path}.iamt"), item.igst)?),
    ];
    if !item.cess.is_zero() {
        f.push(kv("csamt", &positive(&format!("{path}.csamt"), item.cess)?));
    }
    Ok(obj(&f))
}

pub(super) fn exp_invoice_json(path: &str, inv: &ExpInvoice) -> Result<String, FormatError> {
    require_some(&format!("{path}.itms"), &inv.items)?;
    let mut f = vec![
        kv("inum", &doc_number(&format!("{path}.inum"), &inv.num)?),
        kv("idt", &date_str(inv.date)),
        kv("val", &positive(&format!("{path}.val"), inv.value)?),
    ];
    if let Some(port) = &inv.port_code {
        f.push(kv(
            "sbpcode",
            &text(port_code(&format!("{path}.sbpcode"), port)?)?,
        ));
    }
    if let Some((number, date)) = &inv.shipping_bill {
        f.push(kv(
            "sbnum",
            &text(shipping_bill(&format!("{path}.sbnum"), number)?)?,
        ));
        f.push(kv("sbdt", &date_str(*date)));
    }
    let items = map_arr(&inv.items, |i, item| {
        exp_item_json(&format!("{path}.itms[{i}]"), item)
    })?;
    f.push(kv("itms", &items));
    Ok(obj(&f))
}

/// The most characters a port code has: the GSTR-1 data capture page
/// (help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/,
/// read 2026-12-06) shows "the Port Code of 6 characters" and says the offline tool gives a
/// validation error for a longer one.
pub const PORT_CODE_MAX_CHARS: usize = 6;

/// A shipping bill number: 3 to 7 digits (`sbnum` of GSTN's request schema).
fn shipping_bill<'a>(path: &str, number: &'a str) -> Result<&'a str, FormatError> {
    if (3..=7).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(number);
    }
    Err(field_err(
        path,
        &format!("the shipping bill number {number} must be 3 to 7 digits"),
    ))
}

/// `port` when it has at most [`PORT_CODE_MAX_CHARS`] characters, letters and digits only
/// (`sbpcode` of GSTN's request schema).
fn port_code<'a>(path: &str, port: &'a str) -> Result<&'a str, FormatError> {
    let n = port.chars().count();
    if n > PORT_CODE_MAX_CHARS {
        return Err(field_err(
            path,
            &format!(
                "the port code {port} has {n} characters; at most {PORT_CODE_MAX_CHARS} (the \
                 offline tool refuses a longer one)"
            ),
        ));
    }
    if n == 0 || !port.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(field_err(
            path,
            &format!("the port code {port} must be letters and digits"),
        ));
    }
    Ok(port)
}

pub(super) fn exp_json(list: &[ExpGroup]) -> Result<String, FormatError> {
    map_arr(list, |i, group| {
        let path = format!("exp[{i}]");
        require_some(&format!("{path}.inv"), &group.invoices)?;
        let invs = map_arr(&group.invoices, |j, inv| {
            exp_invoice_json(&format!("{path}.inv[{j}]"), inv)
        })?;
        let ty = if group.with_payment {
            "\"WPAY\""
        } else {
            "\"WOPAY\""
        };
        Ok(obj(&[kv("exp_typ", ty), kv("inv", &invs)]))
    })
}

pub(super) fn nil_code(k: NilSupplyKind) -> &'static str {
    match k {
        NilSupplyKind::InterB2b => "INTRB2B",
        NilSupplyKind::InterB2c => "INTRB2C",
        NilSupplyKind::IntraB2b => "INTRAB2B",
        NilSupplyKind::IntraB2c => "INTRAB2C",
    }
}

pub(super) fn nil_json(list: &[NilRow]) -> Result<String, FormatError> {
    let rows = map_arr(list, |_, r| {
        Ok(obj(&[
            kv("sply_ty", &text(nil_code(r.kind))?),
            kv("expt_amt", &amt(r.exempt)),
            kv("nil_amt", &amt(r.nil_rated)),
            kv("ngsup_amt", &amt(r.non_gst)),
        ]))
    })?;
    Ok(obj(&[kv("inv", &rows)]))
}

pub(super) fn hsn_json(list: &[HsnRow]) -> Result<String, FormatError> {
    Ok(obj(&[kv("data", &hsn_rows(list, "hsn.data")?)]))
}

/// A Table 12 quantity: at most two decimals (`hsnqty` of GSTN's request schema is a multiple of
/// 0.01), so the total of the period's lines is rounded half away from zero to two.
fn quantity(d: Decimal) -> String {
    dec(d.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero))
}

/// The Table 12 entries of `list` as a JSON array, numbered from 1; `path` names the list in a
/// field error (`hsn.data`, `hsn.hsn_b2b`, `hsn.hsn_b2c`).
///
/// The total value is not written: in GSTN's request schema an entry that has a rate takes no
/// `val` but 0, and the sample request has none.
pub(super) fn hsn_rows(list: &[HsnRow], path: &str) -> Result<String, FormatError> {
    map_arr(list, |i, r| {
        if r.uqc.trim().is_empty() {
            return Err(field_err(
                &format!("{path}[{i}].uqc"),
                "a unit quantity code is required (use NA for services)",
            ));
        }
        Ok(obj(&[
            kv("num", &i.saturating_add(1).to_string()),
            kv("hsn_sc", &text(r.hsn.as_str())?),
            kv("desc", &text(&r.description)?),
            kv("uqc", &text(&r.uqc)?),
            kv("qty", &quantity(r.qty.0)),
            kv("txval", &amt(r.taxable)),
            kv("iamt", &amt(r.igst)),
            kv("camt", &amt(r.cgst)),
            kv("samt", &amt(r.sgst)),
            kv("csamt", &amt(r.cess)),
            kv("rt", &dec(r.rate.0)),
        ]))
    })
}

pub(super) fn doc_type_number(t: DocType) -> u8 {
    match t {
        DocType::OutwardInvoice => 1,
        DocType::InwardFromUnregistered => 2,
        DocType::RevisedInvoice => 3,
        DocType::DebitNote => 4,
        DocType::CreditNote => 5,
        DocType::ReceiptVoucher => 6,
        DocType::PaymentVoucher => 7,
        DocType::RefundVoucher => 8,
        DocType::ChallanJobWork => 9,
        DocType::ChallanOnApproval => 10,
        DocType::ChallanLiquidGas => 11,
        DocType::ChallanOther => 12,
    }
}

pub(super) fn doc_issue_json(list: &[DocIssue]) -> Result<String, FormatError> {
    let det = map_arr(list, |i, d| {
        let path = format!("doc_issue.doc_det[{i}]");
        require_some(&format!("{path}.docs"), &d.ranges)?;
        let docs = map_arr(&d.ranges, |j, r| {
            let net = r.total.checked_sub(r.cancelled).ok_or_else(|| {
                field_err(
                    &format!("{path}.docs[{j}].cancel"),
                    "cancelled documents exceed the total issued",
                )
            })?;
            Ok(obj(&[
                kv("num", &j.saturating_add(1).to_string()),
                kv(
                    "from",
                    &doc_number(&format!("{path}.docs[{j}].from"), &r.from)?,
                ),
                kv("to", &doc_number(&format!("{path}.docs[{j}].to"), &r.to)?),
                kv("totnum", &r.total.to_string()),
                kv("cancel", &r.cancelled.to_string()),
                kv("net_issue", &net.to_string()),
            ]))
        })?;
        Ok(obj(&[
            kv("doc_num", &doc_type_number(d.doc_type).to_string()),
            kv("docs", &docs),
        ]))
    })?;
    Ok(obj(&[kv("doc_det", &det)]))
}
