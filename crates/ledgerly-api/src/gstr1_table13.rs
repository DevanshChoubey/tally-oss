//! The documents GSTR-1 Table 13 does not list, named so the user can add them on the portal
//! (round s90), and the delivery challans it does (round s94).
//!
//! Table 13 has a row for every kind of document the company issues in the period. The books
//! fill the rows they can tell apart: invoices (1), the recipient's invoices (2), credit notes (5)
//! and payment vouchers (7). Two kinds of voucher stand for rows the books cannot always tell:
//!
//! * a delivery note is a delivery challan (rows 9 to 12: job work, supply on approval, liquid
//!   gas, other). A note that records what the goods move for (`RareFields::delivery_purpose`)
//!   is counted in its row, a cancelled one as cancelled, with the first and last number of each
//!   run of consecutive numbers as for invoices. A note that records nothing is not put in a
//!   row and is named, so no row is guessed. A note later invoiced still counts: the challan was
//!   issued, and no source read takes it out of the table (the form lists documents "issued
//!   and/or cancelled" in the period, GST Flyer chapter 33, read 2026-12-20). When the numbers of
//!   one row are mixed with those of notes of another row, or of notes with no purpose, no source
//!   read says how the first and last number of the row are given, so that row is not counted
//!   and its notes are named;
//! * a debit note voucher stated to be raised on a customer is row 4 (counted by
//!   `ledgerly_gst::gstr1`); any other is the purchase-side document (the party is the supplier),
//!   and is not counted.
//!
//! Each kind found in the period is named in one sentence. Nothing is guessed.

use std::collections::BTreeMap;

use ledgerly_core::{Date, Period};
use ledgerly_gst::gstr1::{IssuedDocument, IssuedKind};
use ledgerly_model::{BaseVoucherKind, Books, DeliveryPurpose, VoucherStatus};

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
        // A debit note raised on a customer is in Table 13 as a debit note, not named here.
        if kind != Some(base) || !live || !period.contains(v.date) || v.rare.customer_debit_note {
            continue;
        }
        let number = v.number.as_deref().map_or_default(str::trim);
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

/// One delivery note of the period.
struct Challan {
    /// Its number, trimmed; empty when it has none.
    number: String,
    /// What the goods move for, when the note says.
    purpose: Option<DeliveryPurpose>,
    /// Whether the note is cancelled (its number is kept).
    cancelled: bool,
    /// Its date.
    date: Date,
}

/// The delivery notes dated in `period`, an optional one left out (it was never issued), in the
/// order of their numbers.
fn challans_of(books: &Books, period: Period) -> Vec<Challan> {
    let mut out: Vec<Challan> = Vec::new();
    for voucher in books.vouchers.values() {
        let kind = books
            .masters
            .voucher_types
            .get(&voucher.type_id)
            .map(|t| t.base);
        let cancelled = match voucher.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => false,
            VoucherStatus::Cancelled => true,
            VoucherStatus::Optional => continue,
        };
        if kind != Some(BaseVoucherKind::DeliveryNote) || !period.contains(voucher.date) {
            continue;
        }
        out.push(Challan {
            number: voucher
                .number
                .as_deref()
                .map_or_default(str::trim)
                .to_owned(),
            purpose: voucher.rare.delivery_purpose,
            cancelled,
            date: voucher.date,
        });
    }
    out.sort_by(|first, second| first.number.cmp(&second.number));
    out
}

/// A number split into its prefix and the number its trailing digits spell.
fn split_tail(text: &str) -> Option<(&str, u64)> {
    let prefix_len = text.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let prefix = text.get(..prefix_len)?;
    let digits = text.get(prefix_len..)?;
    if digits.is_empty() || digits.len() > 18 {
        return None;
    }
    digits.parse::<u64>().ok().map(|n| (prefix, n))
}

/// The first and last number of `purpose`'s notes, for each prefix.
fn spans_of(notes: &[Challan], purpose: DeliveryPurpose) -> BTreeMap<&str, (u64, u64)> {
    let mut spans: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    for note in notes.iter().filter(|note| note.purpose == Some(purpose)) {
        if let Some((prefix, tail)) = split_tail(&note.number) {
            let span = spans.entry(prefix).or_insert((tail, tail));
            span.0 = span.0.min(tail);
            span.1 = span.1.max(tail);
        }
    }
    spans
}

/// Whether the numbers of `purpose`'s notes are mixed with those of other notes: another note
/// (of another purpose, or with none) has a number between its first and last of one prefix, or
/// the same number as one of them.
fn is_mixed(notes: &[Challan], purpose: DeliveryPurpose) -> bool {
    let spans = spans_of(notes, purpose);
    let others = notes
        .iter()
        .filter(|note| note.purpose != Some(purpose) && !note.number.is_empty());
    for other in others {
        let inside = split_tail(&other.number).is_some_and(|(prefix, tail)| {
            spans
                .get(prefix)
                .is_some_and(|(first, last)| (*first..=*last).contains(&tail))
        });
        let same = notes
            .iter()
            .any(|note| note.purpose == Some(purpose) && note.number == other.number);
        if inside || same {
            return true;
        }
    }
    let own: Vec<&str> = notes
        .iter()
        .filter(|note| note.purpose == Some(purpose) && !note.number.is_empty())
        .map(|note| note.number.as_str())
        .collect();
    own.iter().enumerate().any(|(at, number)| {
        own.iter()
            .skip(at.saturating_add(1))
            .any(|later| later == number)
    })
}

/// What a purpose is called in a sentence.
const fn purpose_words(purpose: DeliveryPurpose) -> &'static str {
    match purpose {
        DeliveryPurpose::JobWork => "job work",
        DeliveryPurpose::SupplyOnApproval => "supply on approval",
        DeliveryPurpose::LiquidGas => "liquid gas",
        DeliveryPurpose::Other => "other cases",
    }
}

/// The kind of Table 13 document a purpose is counted as.
const fn issued_kind(purpose: DeliveryPurpose) -> IssuedKind {
    match purpose {
        DeliveryPurpose::JobWork => IssuedKind::ChallanJobWork,
        DeliveryPurpose::SupplyOnApproval => IssuedKind::ChallanOnApproval,
        DeliveryPurpose::LiquidGas => IssuedKind::ChallanLiquidGas,
        DeliveryPurpose::Other => IssuedKind::ChallanOther,
    }
}

/// The delivery notes of `period` for Table 13: those counted in a row, and the sentences for
/// those that are not.
fn delivery_challans(books: &Books, period: Period) -> (Vec<IssuedDocument>, Vec<String>) {
    let notes = challans_of(books, period);
    let mut counted_notes = Vec::new();
    let mut sentences = Vec::new();
    let unplaced: Vec<String> = notes
        .iter()
        .filter(|note| note.purpose.is_none())
        .map(|note| shown_number(&note.number))
        .collect();
    if !unplaced.is_empty() {
        sentences.push(format!(
            "{} not in Table 13, as the note does not say what the goods moved for. If it is a delivery challan for job work, on approval, for liquid gas or not for a supply, pick that on the note.",
            counted(&unplaced, "delivery note", "delivery notes")
        ));
    }
    for purpose in DeliveryPurpose::ALL {
        let of_row: Vec<&Challan> = notes
            .iter()
            .filter(|note| note.purpose == Some(purpose))
            .collect();
        if of_row.is_empty() {
            continue;
        }
        let unnumbered = of_row.iter().any(|note| note.number.is_empty());
        if unnumbered || is_mixed(&notes, purpose) {
            let names: Vec<String> = of_row
                .iter()
                .map(|note| shown_number(&note.number))
                .collect();
            sentences.push(format!(
                "{} marked for {} and not in Table 13, as their numbers are missing or mixed with those of other delivery notes, so the first and last number cannot be given. Give each kind of delivery challan its own series, or add them on the portal.",
                counted(&names, "delivery note", "delivery notes"),
                purpose_words(purpose)
            ));
            continue;
        }
        for note in of_row {
            counted_notes.push(IssuedDocument {
                kind: issued_kind(purpose),
                number: note.number.clone(),
                issued_on: note.date,
                withdrawn: note.cancelled,
            });
        }
    }
    (counted_notes, sentences)
}

/// A number as a sentence shows it.
fn shown_number(number: &str) -> String {
    if number.is_empty() {
        "(no number)".to_owned()
    } else {
        number.to_owned()
    }
}

/// What Table 13 takes from the delivery notes and names of the other vouchers (round s94).
pub(crate) struct Table13 {
    /// The delivery challans to count, by row.
    pub(crate) challans: Vec<IssuedDocument>,
    /// One sentence for each kind of document the table does not list.
    pub(crate) notes: Vec<String>,
}

/// The delivery challans Table 13 counts for `period`, and one sentence for each kind of voucher
/// in it that Table 13 does not list, or none.
pub(crate) fn table13(books: &Books, period: Period) -> Table13 {
    let (challans, mut notes) = delivery_challans(books, period);
    let debit = numbers_of(books, period, BaseVoucherKind::DebitNote);
    if !debit.is_empty() {
        notes.push(format!(
            "{} not in Table 13, as the books keep them as notes to suppliers. If one was issued to a customer, add it on the portal under Debit Note.",
            counted(&debit, "debit note", "debit notes")
        ));
    }
    Table13 { challans, notes }
}
