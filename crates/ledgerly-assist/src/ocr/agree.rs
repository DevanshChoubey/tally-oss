//! Whether the figures read agree with each other, as the bill's own figures must.
//!
//! A misread figure can look right (`2,020.00` for `12,020.00`). Where the law or the bill's own
//! arithmetic ties figures together, a set that does not agree holds a wrong one, and nothing says
//! which. The reader says so and corrects nothing: figures from OCR are then left out, and
//! figures from a text layer, whose characters are certain, wait for the person. The sums made here are
//! compared and thrown away; none reaches a draft. Figures that do agree bear each other out, so a
//! figure from a text layer that its place alone named keeps its confidence.
//!
//! Nothing on a bill ties down its number, its date or its supplier's name, so a misread one of
//! those is caught by the person alone.

use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, Gstin, Paise};
use ledgerly_model::TaxLedgerKind;

use super::RejectedField;
use super::fields::HeadRead;
use super::item::Cell;
use super::place::state_of;
use super::values::GST_BEGAN;
use crate::review::NEEDS_REVIEW_PERMILLE;

/// The figures of a bill's totals and what else is checked, as read.
pub(super) struct Read<'a> {
    pub date: &'a mut Option<Cell<Date>>,
    pub gstin: &'a Option<Cell<String>>,
    pub place: &'a mut Option<Cell<String>>,
    pub taxable: &'a mut Option<Cell<Paise>>,
    pub heads: &'a mut Vec<HeadRead>,
    pub tax: &'a mut Option<Cell<Paise>>,
    pub round_off: &'a mut Option<Cell<Paise>>,
    pub total: &'a mut Option<Cell<Paise>>,
    /// The largest amount of an item row whose quantity and rate make it.
    pub largest_row: Option<Paise>,
}

/// Two figures each rounded to a paisa may differ by this much.
const ROUNDED: i64 = 2;
/// A bill's total is rounded by less than a rupee.
const RUPEE: i64 = 100;

fn doubt<T>(cell: &mut Option<Cell<T>>) {
    match cell {
        Some(c) if c.place.confidence == NEEDS_REVIEW_PERMILLE => *cell = None,
        Some(c) => c.place.confidence = NEEDS_REVIEW_PERMILLE,
        None => {}
    }
}

fn doubt_heads(heads: &mut Vec<HeadRead>, which: impl Fn(TaxLedgerKind) -> bool) {
    heads.retain(|h| !which(h.kind) || h.amount.place.confidence != NEEDS_REVIEW_PERMILLE);
    for head in heads.iter_mut().filter(|h| which(h.kind)) {
        head.amount.place.confidence = NEEDS_REVIEW_PERMILLE;
    }
}

fn say(rejected: &mut Vec<RejectedField>, field: &str, text: String, reason: &str) {
    rejected.push(RejectedField {
        field: field.to_owned(),
        text,
        reason: reason.to_owned(),
    });
}

fn is_central(kind: TaxLedgerKind) -> bool {
    kind == TaxLedgerKind::Cgst
}

fn is_state(kind: TaxLedgerKind) -> bool {
    matches!(kind, TaxLedgerKind::Sgst | TaxLedgerKind::Utgst)
}

/// Checks everything that can be checked, and takes back what does not agree.
pub(super) fn check(read: &mut Read<'_>, rejected: &mut Vec<RejectedField>) {
    check_date(read, rejected);
    check_place(read, rejected);
    check_halves(read, rejected);
    check_tax(read, rejected);
    check_total(read, rejected);
    check_against_rows(read, rejected);
    settle(read);
}

/// What was given its meaning by its place alone, and borne out by nothing, waits for the person.
/// Six designs the reader had not met showed why: of 55 values read from their text layers four
/// were wrong, each a true text taken for the wrong thing.
fn settle(read: &mut Read<'_>) {
    let figures = [
        &mut *read.taxable,
        &mut *read.tax,
        &mut *read.round_off,
        &mut *read.total,
    ];
    for cell in figures.into_iter().flatten() {
        cell.place.settle();
    }
    for head in read.heads.iter_mut() {
        head.amount.place.settle();
    }
    if let Some(date) = read.date.as_mut() {
        date.place.settle();
    }
    if let Some(place) = read.place.as_mut() {
        place.place.settle();
    }
}

/// A bill that prints a GSTIN is not older than the tax: the CGST Act's charging section came into
/// force on 1 July 2017 (Notification 9/2017-Central Tax).
fn check_date(read: &mut Read<'_>, rejected: &mut Vec<RejectedField>) {
    let Some(day) = read.date.as_ref().map(|d| d.value) else {
        return;
    };
    if read.gstin.is_some() && day < GST_BEGAN {
        *read.date = None;
        say(
            rejected,
            "date",
            day.to_string(),
            "the bill prints a GSTIN and this date is before GST began",
        );
    }
}

/// Central and State tax are charged where the supplier and the place of supply are in one State
/// (IGST Act section 8, CGST Act section 9). A head printed as nil charges nothing.
fn check_place(read: &mut Read<'_>, rejected: &mut Vec<RejectedField>) {
    let supplier = read
        .gstin
        .as_ref()
        .and_then(|g| Gstin::parse(&g.value).ok())
        .and_then(|g| g.state());
    let printed = read.place.as_ref().map(|p| p.value.clone());
    let place = printed.as_deref().and_then(state_of);
    let within = read
        .heads
        .iter()
        .any(|h| is_central(h.kind) && !h.amount.value.is_zero());
    if let (true, Some(supplier), Some(place)) = (within, supplier, place)
        && supplier != place
    {
        doubt(read.place);
        say(
            rejected,
            "place_of_supply",
            printed.unwrap_or_default(),
            "CGST is charged, so the place of supply should be in the supplier's own State",
        );
    }
}

/// The State half of the tax is charged at the central half's rate on the same value, so the two
/// amounts are the same.
fn check_halves(read: &mut Read<'_>, rejected: &mut Vec<RejectedField>) {
    let of = |which: fn(TaxLedgerKind) -> bool| {
        read.heads
            .iter()
            .find(|h| which(h.kind))
            .map(|h| h.amount.value)
    };
    if let (Some(central), Some(state)) = (of(is_central), of(is_state))
        && central.get().abs_diff(state.get()) > ROUNDED.unsigned_abs()
    {
        doubt_heads(read.heads, |k| is_central(k) || is_state(k));
        say(
            rejected,
            "cgst",
            format!("{} and {}", format_inr(central), format_inr(state)),
            "the central and the State tax should be the same amount; one of them is misread",
        );
    }
}

/// The heads together, when none can be missing: a central half has its State half.
fn heads_total(heads: &[HeadRead]) -> Option<i64> {
    let central = heads.iter().any(|h| is_central(h.kind));
    let state = heads.iter().any(|h| is_state(h.kind));
    if heads.is_empty() || central != state {
        return None;
    }
    heads
        .iter()
        .try_fold(0_i64, |sum, h| sum.checked_add(h.amount.value.get()))
}

fn none_refused(rejected: &[RejectedField], fields: &[&str]) -> bool {
    !rejected.iter().any(|r| fields.contains(&r.field.as_str()))
}

const HEADS: [&str; 5] = ["cgst", "sgst", "utgst", "igst", "cess"];

fn check_tax(read: &mut Read<'_>, rejected: &mut Vec<RejectedField>) {
    let (Some(heads), Some(tax)) = (heads_total(read.heads), read.tax.as_ref().map(|t| t.value))
    else {
        return;
    };
    if !none_refused(rejected, &HEADS) {
        return;
    }
    if heads.abs_diff(tax.get()) <= 2 * ROUNDED.unsigned_abs() {
        if let Some(cell) = read.tax.as_mut() {
            cell.place.apart = false;
        }
    } else {
        doubt(read.tax);
        doubt_heads(read.heads, |_| true);
        say(
            rejected,
            "document_tax",
            format_inr(tax),
            "the tax heads printed do not make this total tax; one of the figures is misread",
        );
    }
}

fn check_total(read: &mut Read<'_>, rejected: &mut Vec<RejectedField>) {
    let known = none_refused(rejected, &HEADS) && none_refused(rejected, &["other_charges"]);
    let (true, Some(heads), Some(taxable), Some(total)) = (
        known,
        heads_total(read.heads),
        read.taxable.as_ref().map(|t| t.value.get()),
        read.total.as_ref().map(|t| t.value),
    ) else {
        return;
    };
    let round_off = read.round_off.as_ref().map(|r| r.value.get());
    // With no round-off read, the total may be rounded by less than a rupee and not say so.
    let allowed = if round_off.is_some() {
        ROUNDED * 2
    } else {
        RUPEE
    };
    let gap = taxable
        .checked_add(heads)
        .and_then(|sum| sum.checked_add(round_off.unwrap_or(0)))
        .and_then(|sum| sum.checked_sub(total.get()));
    if gap.is_some_and(|g| g.abs() < allowed) {
        // The bill's own sum bears out which figure is which.
        for cell in [&mut *read.taxable, &mut *read.total].into_iter().flatten() {
            cell.place.apart = false;
        }
        for head in read.heads.iter_mut() {
            head.amount.place.apart = false;
            head.name.place.apart = false;
        }
        if let (Some(_), Some(cell)) = (round_off, read.round_off.as_mut()) {
            cell.place.apart = false;
        }
        return;
    }
    doubt(read.taxable);
    doubt_heads(read.heads, |_| true);
    doubt(read.total);
    say(
        rejected,
        "document_total",
        format_inr(total),
        "the taxable value and the tax printed do not make this total; one of the figures is \
         misread, or a charge between them was not read",
    );
}

/// Nothing on a bill is negative but a discount on the whole of it, so with none printed neither
/// the taxable value nor the total is less than one of its rows. The row is sure of itself: its
/// quantity and rate make its amount.
fn check_against_rows(read: &mut Read<'_>, rejected: &mut Vec<RejectedField>) {
    let Some(row) = read.largest_row else {
        return;
    };
    if !none_refused(rejected, &["other_charges"]) {
        return;
    }
    // A total may be rounded down by less than a rupee.
    let least = row.get().saturating_sub(RUPEE);
    for (field, cell) in [
        ("taxable_value", &mut *read.taxable),
        ("document_total", &mut *read.total),
    ] {
        let Some(value) = cell.as_ref().map(|c| c.value).filter(|v| v.get() <= least) else {
            continue;
        };
        doubt(cell);
        say(
            rejected,
            field,
            format_inr(value),
            "this is less than one of the bill's own rows: it is misread, or a discount on the whole \
             bill was not read",
        );
    }
}
