//! The documents GSTR-1 Table 13 does not list, named so the user can add them on the portal
//! (round s90).
//!
//! Table 13 has a row for every kind of document the company issues in the period. The books
//! fill the rows they can tell apart: invoices (1), the recipient's invoices (2), credit notes (5)
//! and payment vouchers (7). Two kinds of voucher stand for rows the books cannot tell:
//!
//! * a delivery note is a delivery challan (rows 9 to 12: job work, supply on approval, liquid
//!   gas, other), but nothing in the books records what the goods moved for, so the note is not
//!   put in a row;
//! * a debit note voucher is the purchase-side document here (the party is the supplier), so it
//!   is not a debit note issued to a customer (row 4), and none is counted.
//!
//! Each kind found in the period is named in one sentence. Nothing is guessed and no number is
//! added to the return.

use ledgerly_core::Period;
use ledgerly_model::{BaseVoucherKind, Books, VoucherStatus};

/// The numbers of the vouchers of `base` dated in `period`, sorted. An optional voucher is a
/// memorandum and was never issued, so it is left out.
fn numbers_of(books: &Books, period: Period, base: BaseVoucherKind) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in books.vouchers.values() {
        let kind = books.masters.voucher_types.get(&v.type_id).map(|t| t.base);
        let live = match v.status {
            VoucherStatus::Regular | VoucherStatus::PostDated | VoucherStatus::Cancelled => true,
            VoucherStatus::Optional => false,
        };
        if kind != Some(base) || !live || !period.contains(v.date) {
            continue;
        }
        let number = v.number.as_deref().map(str::trim).unwrap_or_default();
        out.push(if number.is_empty() {
            "(no number)".to_owned()
        } else {
            number.to_owned()
        });
    }
    out.sort();
    out
}

/// How many numbers a sentence lists before it says how many more there are.
const LISTED: usize = 5;

/// "1 delivery note (DL/0001) is" or "7 debit notes (A, B, C, D, E and 2 more) are".
fn counted(numbers: &[String], one: &str, many: &str) -> String {
    let shown: Vec<&str> = numbers.iter().take(LISTED).map(String::as_str).collect();
    let more = match numbers.len().saturating_sub(LISTED) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    let (kind, verb) = if numbers.len() == 1 {
        (one, "is")
    } else {
        (many, "are")
    };
    format!(
        "{} {kind} ({}{more}) {verb}",
        numbers.len(),
        shown.join(", ")
    )
}

/// One sentence for each kind of voucher in `period` that Table 13 does not list, or none.
pub(crate) fn left_out_notes(books: &Books, period: Period) -> Vec<String> {
    let mut notes = Vec::new();
    let delivery = numbers_of(books, period, BaseVoucherKind::DeliveryNote);
    if !delivery.is_empty() {
        notes.push(format!(
            "{} not in Table 13, as the books do not say what each was for. Add them on the portal under the right delivery challan row.",
            counted(&delivery, "delivery note", "delivery notes")
        ));
    }
    let debit = numbers_of(books, period, BaseVoucherKind::DebitNote);
    if !debit.is_empty() {
        notes.push(format!(
            "{} not in Table 13, as the books keep them as notes to suppliers. If one was issued to a customer, add it on the portal under Debit Note.",
            counted(&debit, "debit note", "debit notes")
        ));
    }
    notes
}
