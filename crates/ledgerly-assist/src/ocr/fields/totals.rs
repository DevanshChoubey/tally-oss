//! The bill's whole value: which figure is what is paid, and when none is given.

use ledgerly_core::Paise;

use super::super::item::{Cell, Place};
use super::super::labels::Field;
use super::super::layout::Segment;
use super::super::values::parse_amount_tail;
use super::{BELOW, Fields, Hit, into_cell, is_figure};

impl<'a> Fields<'a> {
    /// The one amount that stands just below a total's label, though not squarely under it: a row
    /// or a little more down, and at most two letter heights to either side. A figure with a label
    /// of its own on its row is that label's.
    pub(super) fn near_figure(&mut self, hit: &Hit<'a>) -> Option<(String, Place)> {
        let from = self.segment(hit)?;
        if !hit.last || !self.pairs(from) {
            return None;
        }
        let near: Vec<(usize, &Segment)> = self
            .layout
            .segments
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                let down = s.y - from.y;
                s.page == from.page
                    && 2 * down > from.height
                    && down <= BELOW * from.height
                    && (s.x0 - from.x1).max(from.x0 - s.x1) <= 2 * from.height
                    && is_money(&s.text)
                    && !self.tables.covered.contains(i)
                    && !self.labelled_on_its_row(*i)
            })
            .collect();
        let [(i, seg)] = near.as_slice() else {
            return None;
        };
        self.used.push(*i);
        Some((seg.text.trim().to_owned(), Place::apart(seg, from)))
    }

    /// The last of three amounts or more beside a total, where the others make it: the value, the
    /// tax and the two together under one `Total`. Only the sum says which it is, so it waits for
    /// the person.
    pub(super) fn sum_beside(&self, hit: &Hit<'a>) -> Option<(Paise, Place)> {
        if !matches!(hit.label.field, Field::PlainTotal | Field::GrandTotal)
            || !hit.label.tail.trim().is_empty()
        {
            return None;
        }
        let figures: Vec<(Paise, &Segment)> = self
            .beside(hit)
            .into_iter()
            .map(|(_, s)| Some((parse_amount_tail(&s.text, false).ok()?.0, s)))
            .collect::<Option<_>>()?;
        let [parts @ .., (whole, segment)] = figures.as_slice() else {
            return None;
        };
        let sum = parts
            .iter()
            .try_fold(Paise::ZERO, |sum, (part, _)| sum.checked_add(*part).ok())?;
        let mut place = Place::of(segment);
        place.confidence = crate::review::NEEDS_REVIEW_PERMILLE;
        (parts.len() >= 2 && sum == *whole).then_some((*whole, place))
    }

    fn labelled_on_its_row(&self, segment: usize) -> bool {
        let row = self.layout.rows.get(self.row_number(segment));
        row.is_some_and(|row| {
            row.segments
                .iter()
                .take_while(|i| **i != segment)
                .any(|i| self.reads_as_label(*i))
        })
    }

    /// The bill's whole value: `Grand Total` and the like; else a bare `Total` that nothing is
    /// added to after it. A bill that names its total is not given another figure in its place,
    /// and a figure with paise that a round-off follows is not what is paid.
    pub(in crate::ocr) fn document_total(&mut self) -> Option<Cell<Paise>> {
        let total = self.total_read();
        let said = self.rejected.iter().any(|r| r.field == "document_total");
        if total.is_none()
            && !said
            && let Some(text) = self.total_printed()
        {
            self.reject("document_total", &text, "no figure was read for the total");
        }
        total
    }

    /// The first text that speaks of a total, when the bill has one.
    fn total_printed(&self) -> Option<String> {
        let mut texts = self.layout.segments.iter().zip(self.labels);
        let (segment, _) = texts.find(|(segment, labels)| {
            let lower = segment.text.to_lowercase();
            labels
                .iter()
                .any(|l| matches!(l.field, Field::GrandTotal | Field::PlainTotal))
                || lower.contains("net amount")
                || lower.contains("net amt")
        })?;
        Some(segment.text.clone())
    }

    fn total_read(&mut self) -> Option<Cell<Paise>> {
        let hits = self.hits_of(|f| f == Field::GrandTotal);
        let mut named = Vec::new();
        let mut unrounded: Option<String> = None;
        for hit in &hits {
            let candidate = self.amount_candidate(hit);
            let before = matches!(&candidate.value, Some(Ok((v, _))) if v.get() % 100 != 0)
                && self.round_off_follows(hit);
            if before {
                unrounded = Some(candidate.text);
            } else {
                named.push(candidate);
            }
        }
        if named.iter().any(|c| c.value.is_some()) {
            return self.choose("document_total", named).map(into_cell);
        }
        if let Some(text) = unrounded {
            self.reject(
                "document_total",
                &text,
                "a round-off is printed after this figure, so it is not the bill's total",
            );
            return None;
        }
        if let Some(candidate) = named.first() {
            let text = candidate.text.clone();
            self.reject(
                "document_total",
                &text,
                "the bill names its total here, and no figure was read for it; no other figure \
                 is taken in its place",
            );
            return None;
        }
        self.plain_total()
    }

    fn plain_total(&mut self) -> Option<Cell<Paise>> {
        let hits = self.hits_of(|f| f == Field::PlainTotal);
        let mut found = Vec::new();
        let mut early: Option<String> = None;
        for hit in &hits {
            let after = self.order(hit);
            if self.more_follows(
                |h| (self.row_number(h.segment), 0),
                (self.row_number(hit.segment), 0),
            ) || self.more_follows(|h| self.order(h), after)
            {
                early = self.segment(hit).map(|s| s.text.clone());
            } else {
                found.push(self.amount_candidate(hit));
            }
        }
        for (n, total) in self.table_totals(Field::PlainTotal).into_iter().enumerate() {
            let row = self
                .tables
                .totals
                .iter()
                .filter(|t| t.field == Field::PlainTotal)
                .nth(n)
                .map_or(0, |t| self.row_number(t.segment));
            if self.more_follows(|h| (self.row_number(h.segment), 0), (row, 0)) {
                early = Some(total.text);
            } else {
                found.push(total);
            }
        }
        if let (true, Some(text)) = (found.is_empty(), early) {
            self.reject(
                "document_total",
                &text,
                "tax or another charge is printed after this total, so it is not the bill's",
            );
            return None;
        }
        self.choose("document_total", found).map(into_cell)
    }

    /// Where a label stands in reading order: its row, then how far right.
    fn order(&self, hit: &Hit<'_>) -> (usize, i64) {
        let x = self.segment(hit).map_or(0, |s| s.x0);
        (self.row_number(hit.segment), x)
    }

    fn round_off_follows(&self, total: &Hit<'_>) -> bool {
        let at = self.order(total);
        self.hits
            .iter()
            .any(|h| h.label.field == Field::RoundOff && self.order(h) > at)
    }

    /// Whether the bill goes on to add or take off something after the total that stands `at`: a
    /// charge or a round-off, or the tax when none stood before it.
    fn more_follows(&self, place: impl Fn(&Hit<'a>) -> (usize, i64), at: (usize, i64)) -> bool {
        let is_tax = |f: Field| matches!(f, Field::Tax(_) | Field::StateOrUnionTax | Field::AnyGst);
        let places = |wanted: &dyn Fn(Field) -> bool| -> Vec<(usize, i64)> {
            self.hits
                .iter()
                .filter(|h| wanted(h.label.field) && (self.has_figure(h) || self.figure_under(h)))
                .filter(|h| !self.is_nil(h))
                .map(&place)
                .collect()
        };
        let taxes = places(&is_tax);
        let taxed_above = taxes.iter().any(|p| *p < at);
        let taxed_after = taxes.iter().any(|p| *p > at);
        let changed_after = places(&|f| matches!(f, Field::RoundOff | Field::Adjustment))
            .iter()
            .any(|p| *p > at);
        changed_after || (taxed_after && !taxed_above)
    }

    /// Whether this is a charge or discount whose figure, after the label and beside it, reads as
    /// exactly `0.00`: it changes nothing. A figure missing or not read so changes something for
    /// all that is known.
    pub(super) fn is_nil(&self, hit: &Hit<'_>) -> bool {
        if hit.label.field != Field::Adjustment {
            return false;
        }
        let mut figure = hit.label.tail.to_owned();
        for (_, segment) in self.beside(hit) {
            if !is_figure(&segment.text) {
                break;
            }
            figure.push(' ');
            figure.push_str(segment.text.trim());
        }
        is_money(&figure)
            && matches!(parse_amount_tail(&figure, true), Ok((amount, _)) if amount == Paise::ZERO)
    }

    fn figure_under(&self, hit: &Hit<'_>) -> bool {
        self.under(hit)
            .first()
            .is_some_and(|(_, s)| parse_amount_tail(&s.text, false).is_ok())
    }
}

/// Whether a text is one amount written with its paise. A figure that does not stand squarely
/// under its label is taken only then: a lone `2` or a PIN code is no total.
fn is_money(text: &str) -> bool {
    let paise = text.trim().rsplit_once('.').map_or(0, |(_, p)| p.len());
    paise == 2 && parse_amount_tail(text, false).is_ok()
}
