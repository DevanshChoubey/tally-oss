//! Lines two statements of one account both list (round s110).
//!
//! Banks let a statement be downloaded for any period, so two files often hold the same line.
//! [`repeated_lines`] compares a statement with another of the same ledger and says which of its
//! lines the other one already has. It never guesses: a line is the same line, or it is not, or
//! what the two files say does not settle it and the user is asked ([`Repeat::Unclear`]).
//!
//! # What tells two equal lines apart
//!
//! Two equal charges on one day are two lines. What sets them apart is the balance after each,
//! which a statement states or which follows from its opening balance (MT940), the reference, and
//! how many of them each statement lists for the day.
//!
//! 1. **One run of lines.** Two statements of one account are two windows on one sequence. The
//!    windows are laid over each other so that every line they share agrees in date, direction,
//!    amount and balance after it, and has no differing reference. Windows that only touch (one
//!    closes with the balance the other opens with, and its dates come first) share no line. When
//!    exactly one position fits, it settles every line. When several fit, the one whose every
//!    pair has the same reference, listed once in each file, is taken; failing that, the lines the
//!    positions disagree on are unclear.
//! 2. **Line by line**, when no position fits (the bank changed the order, or added a line to a
//!    day already downloaded). Among the lines of the same date, direction and amount: one that
//!    has the same reference, listed once in each file, or the same balance after it, is the same
//!    line; one with a different reference in a file of the same format is not; when both files
//!    list the whole day and equally many such lines, they pair off in order. Whatever is left is
//!    unclear while the other statement still has such a line to spare, and new when it has not.
//!
//! In files of two formats a line's date may be its transaction date in one and its value date in
//! the other, so either may agree, and references are not compared for a difference (the formats
//! give the customer's or the bank's reference).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_bankfmt::RawLine;
use ledgerly_core::{Date, Paise};

use crate::matcher::{LineDirection, line_flow};
use crate::statement::BankStatement;

/// What another statement says about a line. A line it does not have has no entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Repeat {
    /// The line is this row of the other statement.
    Same(u32),
    /// The line may be one of these rows of the other statement, or a line of its own.
    Unclear(Vec<u32>),
}

/// The lines of `statement` that `other`, a statement of the same ledger, lists too, by row.
#[must_use]
pub fn repeated_lines(statement: &BankStatement, other: &BankStatement) -> BTreeMap<u32, Repeat> {
    let (Some(ours), Some(theirs)) = (Window::new(statement), Window::new(other)) else {
        return BTreeMap::new();
    };
    if ours.last < theirs.first || theirs.last < ours.first {
        return BTreeMap::new();
    }
    let same_format = statement.format_id() == other.format_id();
    match laid_over(&ours, &theirs, same_format) {
        Some(found) => found,
        None => line_by_line(&ours, &theirs, same_format),
    }
}

/// One line that moves money, with the balance after it.
struct Entry<'a> {
    row: u32,
    line: &'a RawLine,
    direction: LineDirection,
    amount: Paise,
    after: Paise,
}

impl Entry<'_> {
    fn reference(&self) -> Option<&str> {
        self.line
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
    }

    /// Both lines have a reference, and it is the same one.
    fn same_reference(&self, other: &Entry<'_>) -> bool {
        match (self.reference(), other.reference()) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            (Some(_) | None, _) => false,
        }
    }

    /// The lines cannot be one line, because files of one format give them two references.
    fn references_differ(&self, other: &Entry<'_>, same_format: bool) -> bool {
        same_format
            && self.reference().is_some()
            && other.reference().is_some()
            && !self.same_reference(other)
    }

    /// The same date, direction and amount.
    fn alike(&self, other: &Entry<'_>, same_format: bool) -> bool {
        self.direction == other.direction
            && self.amount == other.amount
            && dates_agree(self.line, other.line, same_format)
    }

    /// Everything two files say of one line agrees.
    fn agrees(&self, other: &Entry<'_>, same_format: bool) -> bool {
        self.alike(other, same_format)
            && self.after == other.after
            && !self.references_differ(other, same_format)
    }
}

fn dates_agree(a: &RawLine, b: &RawLine, same_format: bool) -> bool {
    a.date == b.date
        || (!same_format
            && (a.value_date == Some(b.date)
                || b.value_date == Some(a.date)
                || (a.value_date.is_some() && a.value_date == b.value_date)))
}

/// A statement as a run of lines.
struct Window<'a> {
    statement: &'a BankStatement,
    entries: Vec<Entry<'a>>,
    first: Date,
    last: Date,
}

impl<'a> Window<'a> {
    /// `None` for a statement with no line, or whose balances leave the money range.
    fn new(statement: &'a BankStatement) -> Option<Self> {
        let (first, last) = statement.period()?;
        let mut after = statement.opening();
        let mut entries = Vec::new();
        for line in statement.lines() {
            after = after
                .checked_add(line.credit)
                .and_then(|b| b.checked_sub(line.debit))
                .ok()?;
            if let Some((direction, amount)) = line_flow(line) {
                entries.push(Entry {
                    row: line.row,
                    line,
                    direction,
                    amount,
                    after,
                });
            }
        }
        Some(Window {
            statement,
            entries,
            first,
            last: statement.end_date().map_or(last, |end| end.max(last)),
        })
    }

    /// Whether the file lists every line of `day`. A file may start or stop in the middle of its
    /// first and last day, unless it states its end date.
    fn covers(&self, day: Date) -> bool {
        self.first < day
            && (day < self.last || self.statement.end_date().is_some_and(|end| day <= end))
    }

    /// Whether this window ends where `next` begins, sharing no line with it.
    fn leads_to(&self, next: &Window<'_>) -> bool {
        self.statement.closing() == next.statement.opening()
            && self
                .statement
                .period()
                .is_some_and(|(_, last)| last <= next.first)
    }

    /// How many lines have the reference of `entry`.
    fn with_reference(&self, entry: &Entry<'_>) -> usize {
        self.entries
            .iter()
            .filter(|e| e.same_reference(entry))
            .count()
    }
}

/// Which line of the other statement each of our lines is, by position, at one way of laying the
/// two over each other.
type Pairs = BTreeMap<usize, usize>;

/// Step 1: every line settled by laying one run over the other; `None` when no position fits.
fn laid_over(
    ours: &Window<'_>,
    theirs: &Window<'_>,
    same_format: bool,
) -> Option<BTreeMap<u32, Repeat>> {
    let mut fits: Vec<Pairs> = positions(ours, theirs, same_format);
    if theirs.leads_to(ours) || ours.leads_to(theirs) {
        fits.push(Pairs::new());
    }
    if fits.len() > 1 {
        let referenced: Vec<&Pairs> = fits
            .iter()
            .filter(|pairs| !pairs.is_empty() && all_referenced(pairs, ours, theirs))
            .collect();
        if let [only] = referenced.as_slice() {
            fits = vec![(*only).clone()];
        }
    }
    let first = fits.first()?;
    let mut out = BTreeMap::new();
    for (i, entry) in ours.entries.iter().enumerate() {
        if fits.iter().all(|pairs| pairs.get(&i) == first.get(&i)) {
            if let Some(row) = first.get(&i).and_then(|j| theirs.entries.get(*j)) {
                out.insert(entry.row, Repeat::Same(row.row));
            }
            continue;
        }
        let rows: BTreeSet<u32> = fits
            .iter()
            .filter_map(|pairs| pairs.get(&i).and_then(|j| theirs.entries.get(*j)))
            .map(|e| e.row)
            .collect();
        out.insert(entry.row, Repeat::Unclear(rows.into_iter().collect()));
    }
    Some(out)
}

/// The positions at which the two runs share at least one line and agree on every one they share.
fn positions(ours: &Window<'_>, theirs: &Window<'_>, same_format: bool) -> Vec<Pairs> {
    let (n, m) = (ours.entries.len(), theirs.entries.len());
    // Either their line `skip` is our first line, or our line `skip` is their first.
    let starts = (0..m)
        .map(|skip| (0, skip))
        .chain((1..n).map(|skip| (skip, 0)));
    starts
        .filter(|(i, j)| {
            ours.entries
                .iter()
                .skip(*i)
                .zip(theirs.entries.iter().skip(*j))
                .all(|(a, b)| a.agrees(b, same_format))
        })
        .map(|(i, j)| (i..n).zip(j..m).collect())
        .collect()
}

/// Whether every pair has one reference, listed once in each file.
fn all_referenced(pairs: &Pairs, ours: &Window<'_>, theirs: &Window<'_>) -> bool {
    pairs.iter().all(
        |(i, j)| match (ours.entries.get(*i), theirs.entries.get(*j)) {
            (Some(a), Some(b)) => {
                a.same_reference(b) && ours.with_reference(a) == 1 && theirs.with_reference(b) == 1
            }
            (Some(_) | None, _) => false,
        },
    )
}

/// Step 2: each line against the lines of its date, direction and amount.
fn line_by_line(
    ours: &Window<'_>,
    theirs: &Window<'_>,
    same_format: bool,
) -> BTreeMap<u32, Repeat> {
    let mut pairs = Pairs::new();
    pair_where(&mut pairs, ours, theirs, |a, b| {
        a.alike(b, same_format)
            && a.same_reference(b)
            && ours.with_reference(a) == 1
            && theirs.with_reference(b) == 1
    });
    pair_where(&mut pairs, ours, theirs, |a, b| a.agrees(b, same_format));
    let mut out: BTreeMap<u32, Repeat> = BTreeMap::new();
    for (i, entry) in ours.entries.iter().enumerate() {
        if let Some(b) = pairs.get(&i).and_then(|j| theirs.entries.get(*j)) {
            out.insert(entry.row, Repeat::Same(b.row));
            continue;
        }
        let spare = spare_like(entry, &pairs, theirs, same_format);
        if spare.is_empty() {
            continue;
        }
        let waiting: Vec<u32> = ours
            .entries
            .iter()
            .enumerate()
            .filter(|(k, e)| !pairs.contains_key(k) && e.alike(entry, true))
            .filter(|(_, e)| spare_like(e, &pairs, theirs, same_format) == spare)
            .map(|(_, e)| e.row)
            .collect();
        let day = entry.line.date;
        let in_order = waiting.len() == spare.len() && ours.covers(day) && theirs.covers(day);
        let at = waiting.iter().position(|row| *row == entry.row);
        let repeat = match at.and_then(|at| spare.get(at)) {
            Some(row) if in_order => Repeat::Same(*row),
            Some(_) | None => Repeat::Unclear(spare),
        };
        out.insert(entry.row, repeat);
    }
    out
}

/// The rows of `theirs` in no pair that `entry` may be.
fn spare_like(
    entry: &Entry<'_>,
    pairs: &Pairs,
    theirs: &Window<'_>,
    same_format: bool,
) -> Vec<u32> {
    theirs
        .entries
        .iter()
        .enumerate()
        .filter(|(j, b)| {
            !pairs.values().any(|taken| taken == j)
                && entry.alike(b, same_format)
                && !entry.references_differ(b, same_format)
        })
        .map(|(_, b)| b.row)
        .collect()
}

/// Adds the pairs of still unpaired lines for which `same` holds, when neither line has another
/// partner it holds for.
fn pair_where(
    pairs: &mut Pairs,
    ours: &Window<'_>,
    theirs: &Window<'_>,
    same: impl Fn(&Entry<'_>, &Entry<'_>) -> bool,
) {
    let taken: BTreeSet<usize> = pairs.values().copied().collect();
    let found: Vec<(usize, usize)> = ours
        .entries
        .iter()
        .enumerate()
        .filter(|(i, _)| !pairs.contains_key(i))
        .flat_map(|(i, a)| {
            theirs
                .entries
                .iter()
                .enumerate()
                .filter(|(j, b)| !taken.contains(j) && same(a, b))
                .map(move |(j, _)| (i, j))
                .collect::<Vec<_>>()
        })
        .collect();
    for (i, j) in &found {
        let alone = found.iter().filter(|(a, b)| a == i || b == j).count() == 1;
        if alone {
            pairs.insert(*i, *j);
        }
    }
}
