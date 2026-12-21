//! Voucher number allocation. **Card E4** implements this module.
//!
//! Frozen interface (plan card E4):
//!
//! ```text
//! pub fn next_number(vt: &VoucherType, series: Option<&str>, date: Date, books: &Books) -> Result<String, EngineError>;
//! ```
//!
//! A number is `prefix` + counter (zero-padded to at least `width` digits when Prefill with zero
//! is on) + `suffix`. The counter is the type's Starting Number for the first voucher of a
//! numbering period, then one more than the highest counter already used by any voucher (cancelled ones included,
//! because a cancelled voucher keeps its number) of the same voucher type, series and numbering
//! period (spec section 5, invariant 7). A voucher number that does not fit the type's current
//! `prefix`/`suffix` format (typed by hand, or from before the format changed) is not counted,
//! and the allocator never returns a number already present in the same scope: such a number
//! would carry a counter above the highest one counted, which cannot be.
//!
//! Sales invoices of a GST company are checked against CGST Rules 2017, rule 46(b): at most 16
//! characters, made of letters, digits, hyphen and slash.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, FinancialYear, Month, VoucherId, VoucherTypeId};
use ledgerly_model::{
    BaseVoucherKind, Books, NumberingMethod, Renumbering, RestartPeriod, Voucher, VoucherType,
};

use crate::EngineError;

/// Maximum length of a GST invoice serial number (CGST Rules 2017, rule 46(b)).
const GST_NUMBER_MAX: usize = 16;

/// The numbering period a date falls in, as a comparable key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PeriodKey {
    /// One counter for all dates.
    Always,
    /// The financial year starting 1 April of this year.
    Year(i32),
    /// A calendar month.
    Month(i32, Month),
}

fn invalid(field: &str, reason: impl Into<String>) -> EngineError {
    EngineError::Invalid {
        field: field.to_string(),
        reason: reason.into(),
    }
}

fn period_key(restart: RestartPeriod, date: Date, books: &Books) -> Result<PeriodKey, EngineError> {
    period_key_at(restart, date, books.company.fy_start)
}

/// [`period_key`] for a company whose financial year starts on `fy_start`.
fn period_key_at(
    restart: RestartPeriod,
    date: Date,
    fy_start: Date,
) -> Result<PeriodKey, EngineError> {
    match restart {
        RestartPeriod::Never => Ok(PeriodKey::Always),
        RestartPeriod::Monthly => Ok(PeriodKey::Month(date.year(), date.month())),
        RestartPeriod::Yearly => {
            if fy_start.month() != Month::April || fy_start.day() != 1 {
                return Err(invalid(
                    "numbering",
                    "yearly restart is only supported for financial years starting on 1 April",
                ));
            }
            let fy = FinancialYear::containing(date)
                .map_err(|_| invalid("date", "date is outside the supported calendar range"))?;
            Ok(PeriodKey::Year(fy.start.year()))
        }
    }
}

/// The counter inside `number` when it has the shape `prefix` digits `suffix`.
pub(crate) fn counter_of(
    number: &str,
    prefix: &str,
    suffix: &str,
) -> Result<Option<u64>, EngineError> {
    let Some(rest) = number.strip_prefix(prefix) else {
        return Ok(None);
    };
    let Some(digits) = rest.strip_suffix(suffix) else {
        return Ok(None);
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    digits.parse::<u64>().map(Some).map_err(|_| {
        invalid(
            "number",
            format!("existing number '{number}' has too many digits"),
        )
    })
}

/// Applies the GST serial number rule (rule 46(b)) to a finished number.
fn check_gst_number(number: &str) -> Result<(), EngineError> {
    if !number
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/')
    {
        return Err(invalid(
            "number",
            format!(
                "'{number}' has characters a GST invoice number cannot contain; \
                 use only letters, digits, hyphen and slash (CGST Rules, rule 46(b))"
            ),
        ));
    }
    if number.chars().count() > GST_NUMBER_MAX {
        return Err(EngineError::NumberTooLong {
            number: number.to_string(),
            max: GST_NUMBER_MAX,
        });
    }
    Ok(())
}

/// Whether `v` is in the (type, series, period) scope being allocated.
fn in_scope(
    v: &Voucher,
    vt: &VoucherType,
    series: Option<&str>,
    key: PeriodKey,
    books: &Books,
) -> Result<bool, EngineError> {
    if v.type_id != vt.id || v.rare.series.as_deref() != series {
        return Ok(false);
    }
    Ok(period_key(vt.numbering.restart, v.date, books)? == key)
}

/// Allocates the next number for a voucher of type `vt` dated `date`.
///
/// `series` must be `Some` of one of the type's configured series when the type has series, and
/// `None` when it has none.
///
/// # Errors
/// - [`EngineError::Invalid`] when the type's numbering is not automatic, the series is missing,
///   the financial year is not April-based and yearly restart is requested, an existing number
///   has an unrepresentable counter, the counter overflows, or a GST number contains a character rule 46(b) forbids.
/// - [`EngineError::NotFound`] when `series` is not configured on the type.
/// - [`EngineError::NumberTooLong`] when a GST sales invoice number exceeds 16 characters.
pub fn next_number(
    vt: &VoucherType,
    series: Option<&str>,
    date: Date,
    books: &Books,
) -> Result<String, EngineError> {
    next_number_with(vt, series, date, books, None)
}

/// [`next_number`], with the highest counter in use read from `numbers` when it can tell: the
/// number is the same as [`next_number`] gives, refusals included (round s31).
///
/// # Errors
/// As [`next_number`].
pub fn next_number_indexed(
    vt: &VoucherType,
    series: Option<&str>,
    date: Date,
    books: &Books,
    numbers: &NumberIndex,
) -> Result<String, EngineError> {
    next_number_with(vt, series, date, books, Some(numbers))
}

/// `counter` as automatic numbering writes it: prefix, the counter zero-padded to `width` digits
/// when Prefill with zero is on ("enter 4 in this field ... Prefill with zero to Yes to generate
/// the voucher number as 0001", help.tallysolutions.com/use-voucher-numbering-methods/, read
/// 2026-12-06) and bare when it is off, then suffix.
fn written_number(cfg: &ledgerly_model::NumberingConfig, counter: u64) -> String {
    let width = if cfg.prefill_zero {
        usize::from(cfg.width)
    } else {
        0
    };
    format!("{}{:0>width$}{}", cfg.prefix, counter, cfg.suffix)
}

/// The vouchers whose numbers close up when `deleted`, of type `vt`, is deleted (round s37), each
/// as (before, after); `Err(reason)` when they cannot be renumbered without guessing.
///
/// "Renumber Vouchers": "If the sequence is 1, 2, 3 and voucher 2 is deleted, the remaining
/// vouchers are renumbered as 1, 2"; "Retain Original Voucher No.": "1, 3"
/// (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-06, under the Automatic
/// method). So only an automatic type set to [`Renumbering::Renumber`] renumbers. The sequence is
/// the deleted voucher's own scope (type, series, numbering period, as the allocator counts):
/// every voucher in it with a higher counter, cancelled ones included as they keep their number,
/// takes the counter one less, written as the allocator writes it. A deleted voucher whose number
/// is not of the type's current format was never in the sequence and closes nothing.
///
/// # Errors
/// As [`next_number`] for the numbering period and an over-long counter.
pub(crate) fn renumbered_on_delete(
    deleted: &Voucher,
    vt: &VoucherType,
    books: &Books,
) -> Result<Result<Vec<(Voucher, Voucher)>, String>, EngineError> {
    let cfg = &vt.numbering;
    match (vt.renumber, cfg.method) {
        (Renumbering::Renumber, NumberingMethod::Automatic) => {}
        // The page gives Renumber and Retain under the Automatic method only (round s38).
        (Renumbering::Retain, _)
        | (
            Renumbering::Renumber,
            NumberingMethod::AutomaticManualOverride
            | NumberingMethod::MultiUserAuto
            | NumberingMethod::Manual
            | NumberingMethod::None,
        ) => {
            return Ok(Ok(Vec::new()));
        }
    }
    let written = |counter: u64| written_number(cfg, counter);
    let Some(number) = deleted.number.as_deref() else {
        return Ok(Ok(Vec::new()));
    };
    let Some(gone) = counter_of(number, &cfg.prefix, &cfg.suffix)? else {
        return Ok(Ok(Vec::new()));
    };
    if written(gone) != number {
        return Ok(Err(format!(
            "'{number}' is not written as automatic numbering writes it, so where it sits in the \
             sequence is not known; set the type to Retain Original Voucher No. to delete it"
        )));
    }
    let key = period_key(cfg.restart, deleted.date, books)?;
    let mut moved = Vec::new();
    for v in books.vouchers.values() {
        if v.id == deleted.id || !in_scope(v, vt, deleted.rare.series.as_deref(), key, books)? {
            continue;
        }
        let Some(have) = v.number.as_deref() else {
            continue;
        };
        let Some(counter) = counter_of(have, &cfg.prefix, &cfg.suffix)? else {
            continue;
        };
        if counter <= gone {
            continue;
        }
        if written(counter) != have {
            return Ok(Err(format!(
                "'{have}' is not written as automatic numbering writes it, so it cannot be \
                 renumbered; set the type to Retain Original Voucher No. to delete this voucher"
            )));
        }
        let mut after = v.clone();
        after.number = Some(written(counter - 1).into());
        moved.push((counter, v.clone(), after));
    }
    // In counter order (round s38): applied one after another, each voucher moves to the number
    // the one before it has just left, so no two vouchers ever hold the same number.
    moved.sort_by_key(|(counter, _, _)| *counter);
    Ok(Ok(moved
        .into_iter()
        .map(|(_, before, after)| (before, after))
        .collect()))
}

/// What inserting a voucher before another does to the numbers (round s102).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertPlan {
    /// The number the new voucher takes.
    pub number: String,
    /// The vouchers whose numbers move up by one, each as (before, after), the highest counter
    /// first: applied in this order, each voucher moves to a number nobody holds.
    pub moved: Vec<(Voucher, Voucher)>,
}

/// The number a voucher inserted before `at`, of type `vt`, takes, and the vouchers that move up
/// (round s102); `Err(reason)` when they cannot be renumbered without guessing.
///
/// "Renumber Vouchers" "ensures that when you insert or delete a voucher, the existing voucher
/// numbers are adjusted automatically"; the Day Book page's example: a sales voucher inserted
/// between numbers 2 and 3 becomes number 3 and the old number 3 becomes 4
/// (help.tallysolutions.com/use-voucher-numbering-methods/ and /day-book-tally/, read
/// 2026-12-20). So an automatic type set to [`Renumbering::Renumber`] gives the new voucher the
/// counter of `at`, and every voucher of `at`'s scope (type, series, numbering period) with that
/// counter or a higher one, cancelled ones included, takes the counter one more. Under "Retain
/// Original Voucher No." (and for the methods the page gives no renumbering for) the pages do not
/// say which number an inserted voucher takes: it takes the next free number and no other number
/// changes.
///
/// # Errors
/// As [`next_number`] for the numbering period, the series and an over-long counter.
pub(crate) fn plan_insertion(
    at: &Voucher,
    vt: &VoucherType,
    books: &Books,
    numbers: Option<&NumberIndex>,
) -> Result<Result<InsertPlan, String>, EngineError> {
    let cfg = &vt.numbering;
    if !matches!(
        (vt.renumber, cfg.method),
        (Renumbering::Renumber, NumberingMethod::Automatic)
    ) {
        let number = next_number_with(vt, at.rare.series.as_deref(), at.date, books, numbers)?;
        return Ok(Ok(InsertPlan {
            number,
            moved: Vec::new(),
        }));
    }
    let written = |counter: u64| written_number(cfg, counter);
    let label = at.number.as_deref().unwrap_or_default();
    let Some(stand) = at
        .number
        .as_deref()
        .map(|n| counter_of(n, &cfg.prefix, &cfg.suffix))
        .transpose()?
        .flatten()
        .filter(|counter| written(*counter) == label)
    else {
        return Ok(Err(format!(
            "'{label}' is not written as automatic numbering writes it, so where it sits in the \
             sequence is not known; set the type to Retain Original Voucher No. to insert here"
        )));
    };
    let key = period_key(cfg.restart, at.date, books)?;
    let mut moved = Vec::new();
    for v in books.vouchers.values() {
        if !in_scope(v, vt, at.rare.series.as_deref(), key, books)? {
            continue;
        }
        let Some(have) = v.number.as_deref() else {
            continue;
        };
        let Some(counter) = counter_of(have, &cfg.prefix, &cfg.suffix)? else {
            continue;
        };
        if counter < stand {
            continue;
        }
        if written(counter) != have {
            return Ok(Err(format!(
                "'{have}' is not written as automatic numbering writes it, so it cannot be \
                 renumbered; set the type to Retain Original Voucher No. to insert here"
            )));
        }
        let up = counter
            .checked_add(1)
            .ok_or_else(|| invalid("number", "the counter cannot go higher"))?;
        let mut after = v.clone();
        after.number = Some(written(up).into());
        moved.push((counter, v.clone(), after));
    }
    moved.sort_by_key(|(counter, _, _)| std::cmp::Reverse(*counter));
    Ok(Ok(InsertPlan {
        number: written(stand),
        moved: moved
            .into_iter()
            .map(|(_, before, after)| (before, after))
            .collect(),
    }))
}

/// The voucher a new voucher `v` of type `vt` goes before when it is added on its date (round
/// s103): among the vouchers of its type, series and numbering period dated after `v`, the one
/// with the lowest counter; `None` when there is none, and the new voucher is the last of its
/// sequence.
///
/// "Add": the new voucher "gets added to the last position of that voucher type for the selected
/// date and all the remaining vouchers of that particular type are renumbered"
/// (help.tallysolutions.com/day-book-tally/, read 2026-12-20). A voucher whose number is not of
/// the type's form has no counter and is not looked at.
///
/// # Errors
/// As [`next_number`] for the numbering period and an over-long counter.
pub(crate) fn first_after(
    v: &Voucher,
    vt: &VoucherType,
    books: &Books,
) -> Result<Option<VoucherId>, EngineError> {
    let cfg = &vt.numbering;
    let key = period_key(cfg.restart, v.date, books)?;
    let mut best: Option<(u64, VoucherId)> = None;
    for other in books.vouchers.values() {
        if other.date <= v.date || !in_scope(other, vt, v.rare.series.as_deref(), key, books)? {
            continue;
        }
        let Some(counter) = other
            .number
            .as_deref()
            .map(|n| counter_of(n, &cfg.prefix, &cfg.suffix))
            .transpose()?
            .flatten()
        else {
            continue;
        };
        let found = (counter, other.id);
        if best.is_some_and(|lowest| lowest <= found) {
            continue;
        }
        best = Some(found);
    }
    Ok(best.map(|(_, id)| id))
}

/// A voucher of `at`'s scope dated on or before `upto` whose counter is `at`'s or higher (round
/// s103): a new voucher dated `upto` that goes before `at` would then take a number that is not in
/// date order with it, and where it belongs is not known.
///
/// # Errors
/// As [`next_number`] for the numbering period and an over-long counter.
pub(crate) fn numbered_out_of_order<'a>(
    at: &Voucher,
    upto: Date,
    vt: &VoucherType,
    books: &'a Books,
) -> Result<Option<&'a Voucher>, EngineError> {
    let cfg = &vt.numbering;
    let Some(stand) = at
        .number
        .as_deref()
        .map(|n| counter_of(n, &cfg.prefix, &cfg.suffix))
        .transpose()?
        .flatten()
    else {
        return Ok(None);
    };
    let key = period_key(cfg.restart, at.date, books)?;
    for other in books.vouchers.values() {
        if other.date > upto || !in_scope(other, vt, at.rare.series.as_deref(), key, books)? {
            continue;
        }
        let counter = other
            .number
            .as_deref()
            .map(|n| counter_of(n, &cfg.prefix, &cfg.suffix))
            .transpose()?
            .flatten();
        if counter.is_some_and(|c| c >= stand) {
            return Ok(Some(other));
        }
    }
    Ok(None)
}

pub(crate) fn next_number_with(
    vt: &VoucherType,
    series: Option<&str>,
    date: Date,
    books: &Books,
    numbers: Option<&NumberIndex>,
) -> Result<String, EngineError> {
    let cfg = &vt.numbering;
    match cfg.method {
        NumberingMethod::Automatic
        | NumberingMethod::AutomaticManualOverride
        | NumberingMethod::MultiUserAuto => {}
        NumberingMethod::Manual => {
            return Err(invalid(
                "numbering",
                format!("'{}' uses manual numbering; type the number in", vt.name),
            ));
        }
        NumberingMethod::None => {
            return Err(invalid(
                "numbering",
                format!("'{}' does not use voucher numbers", vt.name),
            ));
        }
    }

    match series {
        Some(s) if !cfg.series.iter().any(|c| c == s) => {
            return Err(EngineError::NotFound {
                what: format!("series '{s}' of voucher type '{}'", vt.name),
            });
        }
        None if !cfg.series.is_empty() => {
            return Err(invalid(
                "series",
                format!("'{}' has several series; choose one", vt.name),
            ));
        }
        Some(_) | None => {}
    }

    let key = period_key(cfg.restart, date, books)?;
    let highest = match numbers.and_then(|n| n.highest(vt, series, key, books)) {
        Some(highest) => highest,
        None => highest_by_scan(vt, series, key, books)?,
    };
    // The period's first number is the Starting Number (round s37).
    let counter = highest
        .checked_add(1)
        .ok_or_else(|| invalid("number", "the counter cannot go higher"))?
        .max(cfg.start);

    let number = written_number(cfg, counter);

    let is_gst_invoice = books.company.features.gst && vt.base == BaseVoucherKind::Sales;
    if is_gst_invoice {
        check_gst_number(&number)?;
    }

    // No second pass over the books looks for `number` already in scope: a voucher holding
    // exactly `number` would have counter `counter` (prefix, digits, suffix read back), and every
    // counter in scope is at most `highest`, one less. One pass keeps a save on a large company
    // within spec section 8's 30 ms.
    Ok(number)
}

/// The highest counter in use in the scope, over every voucher of the books.
fn highest_by_scan(
    vt: &VoucherType,
    series: Option<&str>,
    key: PeriodKey,
    books: &Books,
) -> Result<u64, EngineError> {
    let cfg = &vt.numbering;
    let mut highest: u64 = 0;
    for v in books.vouchers.values() {
        if !in_scope(v, vt, series, key, books)? {
            continue;
        }
        let counter = match &v.number {
            Some(n) => counter_of(n, &cfg.prefix, &cfg.suffix)?,
            None => None,
        };
        if let Some(c) = counter {
            highest = highest.max(c);
        }
    }
    Ok(highest)
}

/// The numbers the vouchers of the books use, kept beside the books so that a new number and a
/// check that a number is free do not read every voucher (round s31; spec section 8, a save within
/// 30 ms on a company of 1,000,000 vouchers).
///
/// It is built from the books with [`NumberIndex::build`] and kept current with
/// [`NumberIndex::forget`] and [`NumberIndex::note`] at every voucher the books change. It only
/// ever shortens the work, never changes an answer:
/// - the highest counter of a scope is read from it only when every voucher of the type was read
///   with the type's current prefix, suffix and restart and the company's current financial year,
///   and no number of the scope has a counter too long to read; otherwise the books are read as
///   before, which also gives the refusal;
/// - a number found in it is checked against the voucher in the books before it is called taken.
///
/// The API compares it with one built from a full replay of the log after every save in a debug
/// build, as it does the books.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumberIndex {
    /// The start of the financial year the periods were worked out with.
    fy_start: Option<Date>,
    /// The format each type's counters were read with, and how many numbered vouchers of the
    /// type were read with it.
    formats: BTreeMap<VoucherTypeId, (Format, u64)>,
    /// Types whose vouchers could not all be read the same way: the books are read for them.
    unread: BTreeSet<VoucherTypeId>,
    /// How many vouchers use each counter, per type, series and period.
    counters: BTreeMap<ScopeKey, BTreeMap<u64, u32>>,
    /// How many numbers of each scope have a counter too long to read.
    too_long: BTreeMap<ScopeKey, u32>,
    /// Every numbered voucher, under a hash of its type, series and number.
    numbers: NumberSet,
}

/// Parts of [`NumberSet`]: a hash's top four bits choose its part.
const NUMBER_PARTS: usize = 16;

/// Every numbered voucher under its number's hash, held in [`NUMBER_PARTS`] sets by the hash's top
/// bits, so that [`NumberIndex::build`] makes one part at a time from the threads' sorted runs and
/// lets go of each run's share as it goes: making one set of every number at once would hold a list
/// of all of them beside it (round s66: memory at 1,000,000 vouchers).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct NumberSet {
    parts: [BTreeSet<(u64, VoucherId)>; NUMBER_PARTS],
}

impl NumberSet {
    /// The part a hash is kept in.
    fn part(h: u64) -> usize {
        usize::try_from(h >> 60).unwrap_or(0)
    }

    /// The lowest hash of part `p`.
    fn lowest(p: usize) -> u64 {
        u64::try_from(p).map_or(u64::MAX, |p| p << 60)
    }

    fn insert(&mut self, entry: (u64, VoucherId)) {
        if let Some(part) = self.parts.get_mut(Self::part(entry.0)) {
            part.insert(entry);
        }
    }

    fn remove(&mut self, entry: &(u64, VoucherId)) -> bool {
        self.parts
            .get_mut(Self::part(entry.0))
            .is_some_and(|part| part.remove(entry))
    }

    /// The vouchers kept under hash `h`.
    fn under(&self, h: u64) -> impl Iterator<Item = VoucherId> + '_ {
        self.parts
            .get(Self::part(h))
            .into_iter()
            .flat_map(move |part| part.range((h, VoucherId(0))..=(h, VoucherId(u64::MAX))))
            .map(|(_, id)| *id)
    }

    /// The set of every entry of `runs`, each sorted. The parts are made from the highest down;
    /// each run gives up its share of a part (its tail) as soon as the part is made.
    fn from_sorted_runs(mut runs: Vec<Vec<(u64, VoucherId)>>) -> Self {
        let mut set = NumberSet::default();
        for (p, part) in set.parts.iter_mut().enumerate().rev() {
            let lowest = Self::lowest(p);
            let starts: Vec<usize> = runs
                .iter()
                .map(|run| run.partition_point(|(h, _)| *h < lowest))
                .collect();
            let count = runs
                .iter()
                .zip(&starts)
                .map(|(run, start)| run.len().saturating_sub(*start))
                .sum();
            let mut entries = Vec::with_capacity(count);
            for (run, start) in runs.iter_mut().zip(starts) {
                entries.extend(run.drain(start..));
                run.shrink_to_fit();
            }
            *part = entries.into_iter().collect();
        }
        set
    }
}

/// What a counter is read with.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Format {
    prefix: String,
    suffix: String,
    restart: RestartPeriod,
}

impl Format {
    fn of(vt: &VoucherType) -> Self {
        Format {
            prefix: vt.numbering.prefix.clone(),
            suffix: vt.numbering.suffix.clone(),
            restart: vt.numbering.restart,
        }
    }
}

/// A type, series and numbering period.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ScopeKey {
    type_id: VoucherTypeId,
    series: Option<String>,
    period: (i32, u8),
}

impl ScopeKey {
    fn new(type_id: VoucherTypeId, series: Option<&str>, key: PeriodKey) -> Self {
        ScopeKey {
            type_id,
            series: series.map(str::to_owned),
            period: period_of(key),
        }
    }
}

/// A numbering period as a comparable pair.
fn period_of(key: PeriodKey) -> (i32, u8) {
    match key {
        PeriodKey::Always => (i32::MIN, 0),
        PeriodKey::Year(y) => (y, 0),
        PeriodKey::Month(y, m) => (y, u8::from(m)),
    }
}

/// A numbering scope: a voucher type, series and period.
type ScopeId<'a> = (VoucherTypeId, Option<&'a str>, (i32, u8));

/// What one thread read of one scope: how many counters were too long to read, and the others,
/// sorted. Only the counters are kept per voucher, eight bytes each, so the threads' reads take a
/// sixth of the room a list of every voucher's scope and counter took (round s65: memory at
/// 1,000,000 vouchers).
#[derive(Default)]
struct ScopeRead {
    too_long: u32,
    counters: Vec<u64>,
}

/// What one thread of [`NumberIndex::build`] read from its share of the vouchers.
struct Read<'a> {
    hashes: Vec<(u64, VoucherId)>,
    /// How many numbered vouchers of each known type were read.
    formats: BTreeMap<VoucherTypeId, u64>,
    unread: Vec<VoucherTypeId>,
    scopes: BTreeMap<ScopeId<'a>, ScopeRead>,
    failed: bool,
}

impl Read<'_> {
    fn failed() -> Self {
        Read {
            hashes: Vec::new(),
            formats: BTreeMap::new(),
            unread: Vec::new(),
            scopes: BTreeMap::new(),
            failed: true,
        }
    }
}

/// [`NumberIndex::note`] of each of `vouchers`, in the form [`NumberIndex::build`] merges.
fn read_numbers<'a>(
    vouchers: impl ExactSizeIterator<Item = &'a Voucher>,
    books: &Books,
    fy_start: Date,
) -> Read<'a> {
    let mut read = Read {
        hashes: Vec::with_capacity(vouchers.len()),
        formats: BTreeMap::new(),
        unread: Vec::new(),
        scopes: BTreeMap::new(),
        failed: false,
    };
    for v in vouchers {
        let Some(number) = v.number.as_deref() else {
            continue;
        };
        read.hashes.push((
            number_hash(v.type_id, v.rare.series.as_deref(), number),
            v.id,
        ));
        let Some(vt) = books.masters.voucher_types.get(&v.type_id) else {
            read.unread.push(v.type_id);
            continue;
        };
        let count = read.formats.entry(v.type_id).or_insert(0);
        *count = count.saturating_add(1);
        let cfg = &vt.numbering;
        let Ok(key) = period_key_at(cfg.restart, v.date, fy_start) else {
            read.unread.push(v.type_id);
            continue;
        };
        let counter = match counter_of(number, &cfg.prefix, &cfg.suffix) {
            Ok(None) => continue,
            Ok(Some(c)) => Some(c),
            Err(_) => None,
        };
        let scope = read
            .scopes
            .entry((v.type_id, v.rare.series.as_deref(), period_of(key)))
            .or_default();
        match counter {
            Some(c) => scope.counters.push(c),
            None => scope.too_long = scope.too_long.saturating_add(1),
        }
    }
    read
}

/// The entries of one scope met so far while [`NumberIndex::build`] merges the threads' reads.
struct ScopeCount<'a> {
    key: ScopeId<'a>,
    /// How many numbers of the scope have a counter too long to read.
    too_long: u32,
    /// Each counter with how many vouchers use it, in counter order.
    counts: Vec<(u64, u32)>,
}

impl ScopeCount<'_> {
    /// Counts one counter; the counters come sorted.
    fn count(&mut self, counter: u64) {
        match self.counts.last_mut() {
            Some((last, n)) if *last == counter => *n = n.saturating_add(1),
            Some(_) | None => self.counts.push((counter, 1)),
        }
    }
}

/// The items of `runs`, each sorted, in sorted order.
fn merged<T: Ord + Copy>(runs: &[Vec<T>]) -> impl Iterator<Item = T> + '_ {
    let mut heads: Vec<std::slice::Iter<'_, T>> = runs.iter().map(|run| run.iter()).collect();
    std::iter::from_fn(move || {
        let mut best: Option<(usize, T)> = None;
        for (i, head) in heads.iter().enumerate() {
            if let Some(&item) = head.as_slice().first()
                && best.is_none_or(|(_, b)| item < b)
            {
                best = Some((i, item));
            }
        }
        let (i, item) = best?;
        heads.get_mut(i).and_then(Iterator::next);
        Some(item)
    })
}

/// The hash a number is kept under: of its type, series and text.
fn number_hash(type_id: VoucherTypeId, series: Option<&str>, number: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    type_id.0.hash(&mut h);
    series.hash(&mut h);
    number.hash(&mut h);
    h.finish()
}

impl NumberIndex {
    /// The numbers of every voucher of `books`: what [`NumberIndex::note`] of each voucher in turn
    /// gives, worked out on several threads for a large company.
    #[must_use]
    pub fn build(books: &Books) -> Self {
        let fy_start = books.company.fy_start;
        let count = books.vouchers.len();
        let threads = std::thread::available_parallelism()
            .map_or(1, std::num::NonZeroUsize::get)
            .clamp(1, 8);
        let size = count.div_ceil(threads).max(1);
        // Each thread walks its own share of the books' vouchers; no list of every voucher is
        // held beside them (round s65: memory at 1,000,000 vouchers).
        let parts: Vec<Read<'_>> = std::thread::scope(|scope| {
            let running: Vec<_> = (0..count)
                .step_by(size)
                .map(|start| {
                    scope.spawn(move || {
                        let share = books.vouchers.values().skip(start).take(size);
                        let mut read = read_numbers(share, books, fy_start);
                        read.hashes.sort_unstable();
                        for scope in read.scopes.values_mut() {
                            scope.counters.sort_unstable();
                            scope.counters.shrink_to_fit();
                        }
                        read
                    })
                })
                .collect();
            running
                .into_iter()
                .map(|t| t.join().unwrap_or_else(|_| Read::failed()))
                .collect()
        });
        let mut index = NumberIndex {
            fy_start: Some(fy_start),
            ..NumberIndex::default()
        };
        // Each thread's numbers and scopes come sorted; the scopes are merged as they are read
        // and the numbers taken part by part (`NumberSet`), so no second list of every voucher's
        // numbers is held beside the threads' own (rounds s60 and s66: memory at 1,000,000
        // vouchers). The scopes, the larger, are let go first.
        let mut hash_runs = Vec::with_capacity(parts.len());
        let mut scope_reads: BTreeMap<ScopeId<'_>, Vec<ScopeRead>> = BTreeMap::new();
        for part in parts {
            if part.failed {
                // A thread stopped: every type is read from the books.
                index
                    .unread
                    .extend(books.masters.voucher_types.keys().copied());
                index
                    .unread
                    .extend(books.vouchers.values().map(|v| v.type_id));
            }
            hash_runs.push(part.hashes);
            for (key, read) in part.scopes {
                scope_reads.entry(key).or_default().push(read);
            }
            index.unread.extend(part.unread);
            for (type_id, count) in part.formats {
                let Some(vt) = books.masters.voucher_types.get(&type_id) else {
                    continue;
                };
                let entry = index
                    .formats
                    .entry(type_id)
                    .or_insert_with(|| (Format::of(vt), 0));
                entry.1 = entry.1.saturating_add(count);
            }
        }
        // Each scope's counters come sorted from each thread; they are merged as they are read,
        // so no second list of them is held beside the threads' own. The scopes are let go one by
        // one, before the numbers are merged.
        for (key, reads) in scope_reads {
            let too_long = reads
                .iter()
                .fold(0_u32, |n, r| n.saturating_add(r.too_long));
            let runs: Vec<Vec<u64>> = reads.into_iter().map(|r| r.counters).collect();
            let mut scope = ScopeCount {
                key,
                too_long,
                counts: Vec::new(),
            };
            for counter in merged(&runs) {
                scope.count(counter);
            }
            drop(runs);
            index.add_scope(scope);
        }
        index.numbers = NumberSet::from_sorted_runs(hash_runs);
        index
    }

    /// Keeps what [`NumberIndex::build`] counted for one scope.
    fn add_scope(&mut self, done: ScopeCount<'_>) {
        let (type_id, series, period) = done.key;
        let scope = ScopeKey {
            type_id,
            series: series.map(str::to_owned),
            period,
        };
        if done.too_long > 0 {
            self.too_long.insert(scope.clone(), done.too_long);
        }
        if !done.counts.is_empty() {
            self.counters
                .insert(scope, done.counts.into_iter().collect());
        }
    }

    /// Adds voucher `v`, as it is now in `books`.
    pub fn note(&mut self, v: &Voucher, books: &Books) {
        if self.fy_start != Some(books.company.fy_start) {
            // The periods were worked out for another year start: read the books for this type.
            self.unread.insert(v.type_id);
        }
        self.change(v, books.masters.voucher_types.get(&v.type_id), true);
    }

    /// Takes voucher `v` out, as it was when it was added; `books` are the books it was in.
    pub fn forget(&mut self, v: &Voucher, books: &Books) {
        self.change(v, books.masters.voucher_types.get(&v.type_id), false);
    }

    fn change(&mut self, v: &Voucher, vt: Option<&VoucherType>, add: bool) {
        let Some(number) = v.number.as_deref() else {
            return;
        };
        let hashed = (
            number_hash(v.type_id, v.rare.series.as_deref(), number),
            v.id,
        );
        if add {
            self.numbers.insert(hashed);
        } else if !self.numbers.remove(&hashed) {
            self.unread.insert(v.type_id);
        }
        let (Some(vt), Some(fy_start)) = (vt, self.fy_start) else {
            self.unread.insert(v.type_id);
            return;
        };
        let format = Format::of(vt);
        match self.formats.get_mut(&v.type_id) {
            Some((held, _)) if *held != format => {
                self.unread.insert(v.type_id);
                return;
            }
            Some((_, count)) if add => *count = count.saturating_add(1),
            Some((_, count)) => {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    self.formats.remove(&v.type_id);
                }
            }
            None if add => {
                self.formats.insert(v.type_id, (format.clone(), 1));
            }
            None => {
                self.unread.insert(v.type_id);
                return;
            }
        }
        let Ok(key) = period_key_at(format.restart, v.date, fy_start) else {
            self.unread.insert(v.type_id);
            return;
        };
        let scope = ScopeKey::new(v.type_id, v.rare.series.as_deref(), key);
        match counter_of(number, &format.prefix, &format.suffix) {
            Ok(None) => {}
            Ok(Some(counter)) => {
                let counts = self.counters.entry(scope.clone()).or_default();
                let count = counts.entry(counter).or_insert(0);
                if add {
                    *count = count.saturating_add(1);
                } else if *count == 0 {
                    self.unread.insert(v.type_id);
                } else {
                    *count -= 1;
                }
                if *count == 0 {
                    counts.remove(&counter);
                }
                if counts.is_empty() {
                    self.counters.remove(&scope);
                }
            }
            Err(_) => {
                let count = self.too_long.entry(scope.clone()).or_insert(0);
                if add {
                    *count = count.saturating_add(1);
                } else if *count == 0 {
                    self.unread.insert(v.type_id);
                } else {
                    *count -= 1;
                }
                if *count == 0 {
                    self.too_long.remove(&scope);
                }
            }
        }
    }

    /// The highest counter in use in the scope, when the index can tell it exactly.
    fn highest(
        &self,
        vt: &VoucherType,
        series: Option<&str>,
        key: PeriodKey,
        books: &Books,
    ) -> Option<u64> {
        if self.fy_start != Some(books.company.fy_start) || self.unread.contains(&vt.id) {
            return None;
        }
        if self
            .formats
            .get(&vt.id)
            .is_some_and(|(held, _)| *held != Format::of(vt))
        {
            return None;
        }
        let scope = ScopeKey::new(vt.id, series, key);
        if self.too_long.contains_key(&scope) {
            return None;
        }
        Some(
            self.counters
                .get(&scope)
                .and_then(|counts| counts.keys().next_back().copied())
                .unwrap_or(0),
        )
    }

    /// The vouchers that may hold `number` in the type and series: every voucher that does is
    /// among them; the caller checks each against the books.
    pub(crate) fn holders(
        &self,
        type_id: VoucherTypeId,
        series: Option<&str>,
        number: &str,
    ) -> impl Iterator<Item = VoucherId> + '_ {
        let h = number_hash(type_id, series, number);
        self.numbers.under(h)
    }
}
