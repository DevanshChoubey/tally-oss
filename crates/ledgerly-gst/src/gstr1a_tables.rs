//! GSTR-1A: what the books now differ by from the GSTR-1 of the same period (round s111).
//!
//! CGST Rule 59(1), proviso: after furnishing GSTR-1 of a tax period "but before filing of return in
//! FORM GSTR-3B for the said tax period", a person may "amend or furnish additional details of
//! outward supplies" in FORM GSTR-1A. Notification 12/2024-Central Tax, which adds the proviso and
//! the form with its instructions
//! (<https://gstcouncil.gov.in/sites/default/files/2024-09/central-tax-12-2024-11072024.pdf>, read
//! 2026-12-25):
//!
//! * Tables 4A, 4B, 5, 6 and 9B take documents "other than those already declared in FORM GSTR-1":
//!   the documents left out ([`crate::gstr1_amend::Amendments::late`]);
//! * Tables 9A and 9C amend the documents of the period; a place with a rate "already" "declared in
//!   FORM GSTR-1" in Table 7 or 11 is amended in Table 10 or 11(II), any other is added in Table 7
//!   or 11;
//! * Table 8 takes "additional details", so more than was filed can be added and less cannot;
//! * instruction 4: "Amendment of a document which is related to change of Recipient's GSTIN shall
//!   not be allowed in GSTR-1A".
//!
//! The portal's FAQ (<https://tutorial.gst.gov.in/downloads/news/creative_faqs_on_gstr1a_fo_cr25785.pdf>,
//! read 2026-12-25): the form opens on the due date of GSTR-1 or the day it was filed, whichever is
//! later, until GSTR-3B is filed; it "can be filed only once"; it is filed online, so there is no
//! file. Its example is the return of August 2024; a period before that is refused, as when the
//! portal first opened the form was not read.
//!
//! GSTR-3B of the period needs nothing added: it is worked out from the books as they are, and is
//! filled from GSTR-1 together with GSTR-1A (instruction 3).

use ledgerly_core::{Date, Outcome};
use ledgerly_model::Books;

use crate::GstError;
use crate::gstr1::filed::FixedRow;
use crate::gstr1_amend::{
    AmendmentIssue, AmendmentTables, FiledGstr1, LastFiled, NIL_DIFFERS, compare, period_tables,
};
use crate::pack::RulePack;

/// The first period of the portal's own example.
const FROM: Date = time::macros::date!(2024 - 08 - 01);

/// The tables of a GSTR-1A for the period of `filed`: `amendments.documents` for 9A and 9C,
/// `amendments.rows` for 10 and 11(II) (a row with nothing as filed is an addition to Table 7), and
/// `amendments.late` for the ordinary tables. `gstr3b_filed` is the day GSTR-3B of the period was
/// filed, when it is recorded: after it no GSTR-1A can be filed.
///
/// # Errors
/// As [`crate::gstr1::build_gstr1`].
pub fn gstr1a_tables(
    books: &Books,
    pack: &RulePack,
    filed: &FiledGstr1,
    gstr3b_filed: Option<Date>,
) -> Result<Outcome<AmendmentTables>, GstError> {
    let period = filed.period;
    if let Some(day) = gstr3b_filed {
        return Ok(Outcome::unsupported(
            "GSTR-1A",
            format!(
                "GSTR-3B of {} to {} is recorded as filed on {day}, and GSTR-1A is filed before it (CGST Rule 59(1)); report the difference in the next GSTR-1",
                period.from(),
                period.to()
            ),
        ));
    }
    if period.from() < FROM {
        return Ok(Outcome::unsupported(
            "GSTR-1A",
            "for a period before August 2024 whether the portal took the form was not read",
        ));
    }
    let last = LastFiled::of(filed, &[]);
    let found = compare(books, pack, &filed.gstin, period, &last)?;
    let mut out = AmendmentTables {
        amendments: found.amendments,
        issues: found.issues,
        compared: vec![period],
        notes: vec![
            "GSTR-1A can be filed once for a period, on the portal only, before its GSTR-3B. After filing it, withdraw the record of this GSTR-1 and record it again, so that later returns are compared with both.".to_owned(),
        ],
    };
    let (same, other): (Vec<_>, Vec<_>) = std::mem::take(&mut out.amendments.documents)
        .into_iter()
        .partition(|d| d.filed.recipient == d.amended.recipient);
    out.amendments.documents = same;
    out.issues.extend(other.into_iter().map(|d| AmendmentIssue {
        period,
        voucher: Some(d.amended.voucher),
        reason: format!(
            "document {} names another recipient, which GSTR-1A does not take; amend it in a later GSTR-1",
            d.filed.number
        ),
    }));
    let nil_differs = |i: &AmendmentIssue| i.reason == NIL_DIFFERS;
    if out.issues.iter().any(nil_differs) && more_in_table_8(books, pack, filed)? {
        out.issues.retain(|i| !nil_differs(i));
        out.notes.push(
            "Table 8 has more than was filed: add the difference between Table 8 of the GSTR-1 screen and the one filed.".to_owned(),
        );
    }
    if out.amendments.rows.iter().any(|r| r.filed.is_empty()) {
        out.notes.push(
            "A row with no figures as filed is a place that was not declared: add it in Table 7, not in Table 10.".to_owned(),
        );
    }
    Ok(Outcome::Value(out))
}

/// Whether no cell of Table 8 is lower now than in the return as filed.
fn more_in_table_8(books: &Books, pack: &RulePack, filed: &FiledGstr1) -> Result<bool, GstError> {
    let Outcome::Value(now) = period_tables(books, &filed.gstin, filed.period, pack)? else {
        return Ok(false);
    };
    // The rows below zero are credit notes with no settled table: any change in one is no addition.
    let notes = |rows: &[FixedRow]| -> Vec<FixedRow> {
        let below = rows
            .iter()
            .filter(|r| r.amounts.iter().any(|p| p.is_negative()));
        below.cloned().collect()
    };
    if notes(&now.nil) != notes(&filed.tables.nil) {
        return Ok(false);
    }
    Ok(filed.tables.nil.iter().all(|before| {
        now.nil
            .iter()
            .find(|r| r.row == before.row)
            .is_some_and(|r| {
                r.amounts.len() == before.amounts.len()
                    && r.amounts.iter().zip(&before.amounts).all(|(n, b)| n >= b)
            })
    }))
}
