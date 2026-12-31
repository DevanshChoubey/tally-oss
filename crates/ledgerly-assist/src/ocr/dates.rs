//! The bill's own date.

use ledgerly_core::Date;

use super::fields::{Fields, Hit, into_cell};
use super::item::{Cell, Place};
use super::labels::Field;
use super::values::{BillDate, day_first, parse_date};
use crate::review::NEEDS_REVIEW_PERMILLE;

/// Words that make a `Date` after them some other date than the bill's.
const OTHER_DATE_WORDS: [&str; 16] = [
    "exp",
    "expiry",
    "expires",
    "expiration",
    "mfg",
    "mfd",
    "manufacture",
    "manufacturing",
    "due",
    "valid",
    "validity",
    "renewal",
    "before",
    "use",
    "pkd",
    "packed",
];

impl<'a> Fields<'a> {
    pub(super) fn date(&mut self, today: Option<Date>) -> Option<Cell<Date>> {
        let (elsewhere, plain): (Vec<Hit<'a>>, Vec<Hit<'a>>) = self
            .hits_of(|f| f == Field::PlainDate)
            .into_iter()
            .partition(|h| self.dates_something_else(h));
        let mut named = self.hits_of(|f| f == Field::InvoiceDate);
        named.extend(
            plain
                .iter()
                .filter(|h| h.before == Some(Field::InvoiceNumber)),
        );
        let (others, free): (Vec<Hit<'a>>, Vec<Hit<'a>>) = plain
            .into_iter()
            .partition(|h| h.before == Some(Field::OtherDocument));
        let hits = if named.is_empty() { free } else { named };
        let passed_over = others
            .first()
            .map(|h| {
                (
                    h,
                    "this date stands with another document's number, not the invoice's",
                )
            })
            .or_else(|| {
                elsewhere.first().map(|h| {
                    (
                        h,
                        "this is an expiry, making, packing or due date, not the bill's",
                    )
                })
            });
        if let (true, Some((other, reason))) = (hits.is_empty(), passed_over) {
            let text = self.segment(other).map_or("", |s| s.text.as_str());
            self.reject("date", text, reason);
            return None;
        }
        let found = hits
            .iter()
            .map(|h| self.head_value(h, |text| parse_date(text, today)))
            .collect();
        let (read, place) = self.choose("date", found)?;
        self.settled_date(read, place, today)
    }

    /// Whether the words just before a bare `Date`, in its own text, say what else it dates
    /// (`FSSAI Exp Date`, `Mfg. Dt`). A word with a figure ends them: it is another value.
    fn dates_something_else(&self, hit: &Hit<'_>) -> bool {
        let Some(segment) = self.segment(hit) else {
            return false;
        };
        let at = hit
            .label
            .printed
            .as_ptr()
            .addr()
            .checked_sub(segment.text.as_ptr().addr());
        at.and_then(|at| segment.text.get(..at))
            .is_some_and(|before| {
                before
                    .split_whitespace()
                    .rev()
                    .take_while(|w| !w.contains(|c: char| c.is_ascii_digit()))
                    .take(3)
                    .flat_map(|w| w.split(|c: char| !c.is_alphabetic()))
                    .any(|w| OTHER_DATE_WORDS.contains(&w.to_ascii_lowercase().as_str()))
            })
    }

    /// The date with what else is known of it: the order its numbers are in, and today.
    fn settled_date(
        &mut self,
        read: BillDate,
        mut place: Place,
        today: Option<Date>,
    ) -> Option<Cell<Date>> {
        let text = read.day.to_string();
        if read.swappable {
            // Another date on the bill may show the order; else it is day first, as Indian bills
            // write it, and the person looks.
            let orders: Vec<bool> = self
                .layout
                .segments
                .iter()
                .flat_map(|s| s.text.split_whitespace())
                .filter_map(day_first)
                .collect();
            if orders.contains(&false) {
                self.reject(
                    "date",
                    &text,
                    "another date on the bill is written month first, so this one may be too",
                );
                return None;
            }
            if orders.is_empty() {
                place.confidence = NEEDS_REVIEW_PERMILLE;
            }
        }
        if read.short_year {
            place.confidence = NEEDS_REVIEW_PERMILLE;
        }
        if today.is_some_and(|t| read.day > t) {
            place.confidence = NEEDS_REVIEW_PERMILLE;
            self.reject("date", &text, "this date is after today; check it");
        }
        Some(into_cell((read.day, place)))
    }
}
