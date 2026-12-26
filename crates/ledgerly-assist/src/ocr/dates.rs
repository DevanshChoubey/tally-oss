//! The bill's own date.

use ledgerly_core::Date;

use super::fields::{Fields, Hit, into_cell};
use super::item::{Cell, Place};
use super::labels::Field;
use super::values::{BillDate, day_first, parse_date};
use crate::review::NEEDS_REVIEW_PERMILLE;

impl<'a> Fields<'a> {
    pub(super) fn date(&mut self, today: Option<Date>) -> Option<Cell<Date>> {
        let plain = self.hits_of(|f| f == Field::PlainDate);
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
        if let (true, Some(other)) = (hits.is_empty(), others.first()) {
            let text = self.segment(other).map_or("", |s| s.text.as_str());
            self.reject(
                "date",
                text,
                "this date stands with another document's number, not the invoice's",
            );
            return None;
        }
        let found = hits
            .iter()
            .map(|h| self.head_value(h, |text| parse_date(text, today)))
            .collect();
        let (read, place) = self.choose("date", found)?;
        self.settled_date(read, place, today)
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
