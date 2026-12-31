//! What a picture puts in doubt in an item row: a decimal point lost, a row number read with the
//! name, and a tag taken for a name.

use super::super::columns::{Column, Figures, Kind};
use super::super::layout::Segment;
use super::super::table::{Placed, Table};
use super::super::values::parse_price;
use super::{ItemRow, Place, keep};

/// The figures of a row that may have lost their decimal point, as printed.
#[derive(Debug, Default)]
pub(in super::super) struct Unpointed {
    pub quantity: Option<String>,
    pub rate: Option<String>,
    pub amount: Option<String>,
}

/// A figure read from a picture with three digits or more and no point.
fn unpointed(seg: &Segment) -> Option<String> {
    let text = seg.text.trim();
    let number = text.split_whitespace().next().unwrap_or_default();
    let figures = number.chars().filter(char::is_ascii_digit).count();
    let picture = seg.confidence == crate::review::NEEDS_REVIEW_PERMILLE;
    (picture && figures >= 3 && !number.contains('.')).then(|| text.to_owned())
}

impl Column {
    /// A quantity or value with no point in a column that elsewhere prints one.
    pub(super) fn lost_point(&self, seg: &Segment) -> Option<String> {
        (self.figures == Figures::Pointed)
            .then(|| unpointed(seg))
            .flatten()
    }
}

/// The rate. One with no point is doubted whatever the rest of its column prints.
pub(super) fn take_rate(item: &mut ItemRow, seg: &Segment, text: &str, place: &Place) {
    item.unpointed.rate = unpointed(seg);
    item.rate = keep(parse_price(text), place, &mut item.problems);
}

/// Words that follow a figure as its measure: `100 GM` is a size, not row 100.
const MEASURES: [&str; 14] = [
    "g", "gm", "gms", "grm", "kg", "kgs", "mg", "ml", "l", "ltr", "mm", "cm", "pc", "pcs",
];

/// A name that begins with a number of one to three figures: the number and the words after it.
fn numbered(name: &str) -> Option<(u32, &str)> {
    let (first, rest) = name.split_once(' ')?;
    let digits = (1..=3).contains(&first.len()) && first.chars().all(|c| c.is_ascii_digit());
    let words = rest.chars().any(char::is_alphabetic);
    Some((first.parse().ok().filter(|_| digits && words)?, rest.trim()))
}

impl Table<'_> {
    /// The row number printed in a text of its own: under the serial heading, or a short figure
    /// left of the description's heading in a column that holds no figure of the row.
    pub(super) fn number_apart(&self, cells: &[(usize, Placed)]) -> Option<u32> {
        let description = self.columns.iter().find(|c| c.kind == Kind::Description)?;
        cells.iter().find_map(|(_, cell)| {
            let text = cell.segment.text.trim().trim_end_matches('.');
            let serial = self.kind(cell.column) == Some(Kind::Serial);
            let left = cell.segment.x1 <= description.head.0
                && matches!(
                    self.kind(cell.column),
                    None | Some(Kind::Description | Kind::Unknown)
                );
            let short = (1..=3).contains(&text.len()) && text.chars().all(|c| c.is_ascii_digit());
            (short && (serial || left))
                .then(|| text.parse().ok())
                .flatten()
        })
    }
}

impl ItemRow {
    /// Leaves out the figures with no point that the others do not bear out. One is kept where
    /// quantity, rate and discount make the amount; of two or more the sum shows nothing, since
    /// two lost points can cancel.
    pub(super) fn settle_unpointed(&mut self) {
        let lost = std::mem::take(&mut self.unpointed);
        let count = [&lost.quantity, &lost.rate, &lost.amount]
            .into_iter()
            .flatten()
            .count();
        if count == 0 || (count == 1 && self.agrees) {
            return;
        }
        self.agrees = false;
        if lost.quantity.is_some() {
            self.quantity = None;
        }
        if lost.rate.is_some() {
            self.rate = None;
        }
        if lost.amount.is_some() {
            self.amount = None;
        }
        let said = [
            ("quantity", lost.quantity),
            ("rate", lost.rate),
            ("amount", lost.amount),
        ];
        for (what, text) in said {
            if let Some(text) = text {
                self.problems.push(format!(
                    "the {what} '{text}' may have lost its decimal point, and quantity times \
                     rate does not show that it is right"
                ));
            }
        }
    }

    /// Takes a row number off the start of the name: one that follows the number of the row
    /// before, or stands in a name begun left of its heading and is no size. A row whose number
    /// is printed apart keeps its name as it is.
    pub(in super::super) fn set_apart_number(&mut self, before: Option<u32>) {
        if self.number.is_some() {
            return;
        }
        let Some(name) = &mut self.name else { return };
        let Some((number, rest)) = numbered(&name.value) else {
            return;
        };
        self.number = Some(number);
        let next = rest.split_whitespace().next().unwrap_or_default();
        let size = MEASURES.contains(&next.trim_end_matches('.').to_lowercase().as_str());
        if before.and_then(|n| n.checked_add(1)) == Some(number) || (self.name_left && !size) {
            name.value = rest.to_owned();
        }
    }

    /// A tag alone (`(SCH)`) names nothing: the row then has no description.
    pub(in super::super) fn drop_tag_name(&mut self) {
        let tag = self.name.as_ref().is_some_and(|name| {
            let text = name.value.trim();
            let bracketed = text.starts_with('(') && text.ends_with(')') && !text.contains(' ');
            bracketed || text.eq_ignore_ascii_case("sch")
        });
        if tag {
            self.name = None;
            if !self.problems.iter().any(|p| p == "no description") {
                self.problems.push("no description".to_owned());
            }
        }
    }
}
