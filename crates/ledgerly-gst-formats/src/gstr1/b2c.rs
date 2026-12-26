//! GSTR-1 table 5 (B2C large, B2CL) and table 7 (B2C small, B2CS) JSON.

use super::emit::{
    amt, date_str, dec, doc_number, field_err, items_json, kv, map_arr, obj, pos_str, positive,
    require_some, tax_fields, text,
};
use super::{B2clGroup, B2csKind, B2csRow};
use crate::FormatError;
use ledgerly_core::Gstin;

/// An e-commerce operator's GSTIN: its registration to collect tax at source, whose 14th
/// character is C (the pattern `etin` of GSTN's request schema). Its ordinary GSTIN is refused
/// by the portal ("The ETIN is invalid. Please enter a valid Ecommerce GSTIN", RET191152).
fn operator_json(path: &str, etin: &Gstin) -> Result<String, FormatError> {
    if etin.as_str().chars().nth(13) != Some('C') {
        return Err(field_err(
            path,
            &format!(
                "{etin} is not an e-commerce operator's registration to collect tax at source \
                 (the 14th character of one is C); enter that GSTIN of the operator"
            ),
        ));
    }
    text(etin.as_str())
}

pub(super) fn b2cl_json(list: &[B2clGroup]) -> Result<String, FormatError> {
    map_arr(list, |i, group| {
        let path = format!("b2cl[{i}]");
        require_some(&format!("{path}.inv"), &group.invoices)?;
        let invs = map_arr(&group.invoices, |j, inv| {
            let p = format!("{path}.inv[{j}]");
            Ok(obj(&[
                kv("inum", &doc_number(&format!("{p}.inum"), &inv.num)?),
                kv("idt", &date_str(inv.date)),
                kv("val", &positive(&format!("{p}.val"), inv.value)?),
                kv("itms", &items_json(&format!("{p}.itms"), &inv.items)?),
            ]))
        })?;
        Ok(obj(&[kv("pos", &pos_str(group.pos)), kv("inv", &invs)]))
    })
}

pub(super) fn b2cs_json(list: &[B2csRow]) -> Result<String, FormatError> {
    map_arr(list, |i, row| {
        let mut f = vec![
            kv(
                "sply_ty",
                if row.intra_state {
                    "\"INTRA\""
                } else {
                    "\"INTER\""
                },
            ),
            kv("rt", &dec(row.line.rate.0)),
        ];
        match &row.kind {
            B2csKind::Other => f.push(kv("typ", "\"OE\"")),
            B2csKind::Ecommerce { etin } => {
                f.push(kv("typ", "\"E\""));
                f.push(kv(
                    "etin",
                    &operator_json(&format!("b2cs[{i}].etin"), etin)?,
                ));
            }
        }
        f.push(kv("pos", &pos_str(row.pos)));
        f.push(kv("txval", &amt(row.line.taxable)));
        f.extend(tax_fields(row.line.tax));
        if !row.line.cess.is_zero() {
            f.push(kv("csamt", &amt(row.line.cess)));
        }
        Ok(obj(&f))
    })
}
