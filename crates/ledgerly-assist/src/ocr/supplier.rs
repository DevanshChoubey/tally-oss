//! Who the supplier is: the GSTIN and the name outside the buyer's block.

use ledgerly_core::Gstin;

use super::fields::{Candidate, Fields, Hit, head_tail, into_cell};
use super::item::{Cell, Place};
use super::labels::{Field, is_title};
use super::layout::Segment;
use crate::review::NEEDS_REVIEW_PERMILLE;

impl<'a> Fields<'a> {
    /// The supplier's GSTIN: one said to be the supplier's, else a bare one that stands outside
    /// the buyer's block. The company's own is the buyer's on a purchase, wherever it stands.
    pub(super) fn supplier_gstin(&mut self) -> Option<Cell<String>> {
        let mut hits = self.hits_of(|f| f == Field::SupplierGstin);
        let mut sure = true;
        if hits.is_empty() {
            let plain = self.hits_of(|f| f == Field::PlainGstin);
            let all = plain.len();
            hits = plain;
            hits.retain(|h| self.segment(h).is_none_or(|s| !self.in_buyers_block(s)));
            // With no word on whose it is, and our own GSTINs not known, it may be ours: unless
            // the bill prints another that is said to be the buyer's.
            let buyers = hits.len() < all || !self.hits_of(|f| f == Field::BuyerGstin).is_empty();
            sure = buyers || !self.own.is_empty();
        }
        let parse = |text: &str| {
            Gstin::parse(text)
                .map(|g| g.as_str().to_owned())
                .map_err(|e| format!("not a valid GSTIN: {e}"))
        };
        let found: Vec<Candidate<String>> =
            hits.iter().map(|h| self.head_value(h, parse)).collect();
        let is_own = |c: &Candidate<String>| matches!(&c.value, Some(Ok((v, _))) if self.own.iter().any(|g| g.as_str() == v));
        let (own, others): (Vec<_>, Vec<_>) = found.into_iter().partition(is_own);
        if let (true, Some(own)) = (others.is_empty(), own.first()) {
            self.reject(
                "supplier_gstin",
                &own.text,
                "this is the company's own GSTIN, not the supplier's",
            );
            return None;
        }
        let mut cell = self.choose("supplier_gstin", others).map(into_cell)?;
        if !sure {
            cell.place.confidence = NEEDS_REVIEW_PERMILLE;
        }
        Some(cell)
    }

    /// Whether a segment stands in the block of the buyer or the consignee: under such a heading,
    /// from its left edge to whatever stands beside the heading, down to the table, the totals or
    /// the supplier's own block. Too wide a block only leaves a value to the person.
    fn in_buyers_block(&self, segment: &Segment) -> bool {
        self.hits
            .iter()
            .filter(|h| h.label.field == Field::Buyer)
            .filter_map(|h| self.segment(h).map(|s| (h, s)))
            .any(|(hit, head)| {
                if !self.pairs(head) {
                    return true;
                }
                if segment.page != head.page || segment.y < head.y - head.height / 2 {
                    return false;
                }
                if segment.x0 < head.x0 - 2 * head.height {
                    return false;
                }
                let right = self
                    .layout
                    .rows
                    .get(self.row_number(hit.segment))
                    .and_then(|row| {
                        self.layout
                            .row_segments(row)
                            .map(|(_, s)| s.x0)
                            .find(|x0| *x0 > head.x1)
                    });
                let same_row = (segment.y - head.y).abs() * 2 <= head.height;
                if !same_row && right.is_some_and(|x| segment.x0 >= x - head.height) {
                    return false;
                }
                self.block_end(head).is_none_or(|end| segment.y < end)
            })
    }

    /// Where the block under a buyer's heading ends, when something on the page ends it.
    fn block_end(&self, head: &Segment) -> Option<i64> {
        let table = self
            .tables
            .starts
            .iter()
            .filter(|(page, y)| *page == head.page && *y > head.y)
            .map(|(_, y)| *y)
            .min();
        let label = self
            .hits
            .iter()
            .filter(|h| h.label.field.is_amount() || h.label.field == Field::Party)
            .filter_map(|h| self.segment(h))
            .filter(|s| s.page == head.page && s.y > head.y && head.placed)
            .map(|s| s.y)
            .min();
        [table, label].into_iter().flatten().min()
    }

    pub(super) fn supplier_name(&mut self) -> Option<Cell<String>> {
        let hits = self.hits_of(|f| f == Field::Party);
        if hits.is_empty() {
            return self.name_from_heading();
        }
        let found = hits.iter().map(|h| self.labelled_name(h)).collect();
        self.choose("party_name", found).map(into_cell)
    }

    fn labelled_name(&mut self, hit: &Hit<'a>) -> Candidate<String> {
        let parse = |text: &str| {
            let text = text.trim();
            if is_title(text) || !text.chars().any(char::is_alphabetic) {
                Err(format!("'{text}' is no name"))
            } else {
                Ok(text.to_owned())
            }
        };
        if head_tail(hit.label.tail).is_empty() {
            let named = |list: Vec<(usize, &'a Segment)>| {
                list.into_iter()
                    .next()
                    .is_some_and(|(_, s)| parse(&s.text).is_ok())
            };
            if named(self.beside(hit)) && named(self.under(hit)) {
                return Candidate {
                    value: Some(Err(
                        "a name may stand beside the label or under it".to_owned()
                    )),
                    text: self.segment(hit).map_or(String::new(), |s| s.text.clone()),
                };
            }
        }
        self.head_value(hit, parse)
    }

    /// The supplier's name from the top of the first page, when no label says it: the first text
    /// there that is no title, label or value, and only when no other text there could be a name
    /// too. Its place is all that says it is the name, so it always waits for the person.
    fn name_from_heading(&mut self) -> Option<Cell<String>> {
        let page = self.layout.rows.first()?.page;
        let labels = self
            .hits
            .iter()
            .filter(|h| h.label.field.is_amount() || h.label.field == Field::Buyer)
            .filter_map(|h| self.segment(h))
            .filter(|s| s.page == page)
            .map(|s| s.y - s.height / 2);
        let tables = self
            .tables
            .starts
            .iter()
            .filter(|(p, _)| *p == page)
            .map(|(_, y)| *y);
        let end = labels.chain(tables).min();
        let free: Vec<&Segment> = self
            .layout
            .rows
            .iter()
            .take_while(|r| r.page == page && end.is_none_or(|e| r.y < e))
            .flat_map(|r| self.layout.row_segments(r))
            .filter(|(i, s)| {
                self.labels.get(*i).is_none_or(Vec::is_empty)
                    && !self.used.contains(i)
                    && !self.tables.covered.contains(i)
                    && !is_title(&s.text)
                    && self.pairs(s)
            })
            .map(|(_, s)| s)
            .collect();
        let first = *free.first()?;
        let names = free.iter().filter(|s| may_be_a_name(&s.text)).count();
        if names == 0 {
            return None;
        }
        if names > 1 || !may_be_a_name(&first.text) {
            self.reject(
                "party_name",
                &first.text,
                "nothing on the bill says which line of its heading is the supplier's name",
            );
            return None;
        }
        let mut place = Place::of(first);
        place.confidence = NEEDS_REVIEW_PERMILLE;
        Some(Cell {
            value: first.text.trim().to_owned(),
            place,
        })
    }
}

/// Whether a line of a letterhead could be a business's name: words only, and none that says it
/// is an address, a trade or a slogan.
fn may_be_a_name(text: &str) -> bool {
    const NOT_IN_A_NAME: &[&str] = &[
        "road",
        "rd",
        "street",
        "st",
        "nagar",
        "marg",
        "lane",
        "floor",
        "near",
        "opp",
        "opposite",
        "behind",
        "dist",
        "district",
        "taluk",
        "tehsil",
        "village",
        "pin",
        "phase",
        "sector",
        "plot",
        "block",
        "colony",
        "layout",
        "estate",
        "state",
        "india",
        "phone",
        "dealers",
        "manufacturers",
        "wholesalers",
        "stockists",
        "retailers",
        "specialist",
        "specialists",
        "suppliers",
        "authorised",
        "authorized",
        "certified",
        "subject",
        "jurisdiction",
        "original",
        "duplicate",
        "copy",
        "thank",
        "welcome",
        "kinds",
        "quality",
        "best",
        "since",
        "composition",
        "taxable",
        "supplies",
    ];
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect();
    let plain = text.chars().all(|c| {
        c.is_alphabetic()
            || c.is_whitespace()
            || matches!(c, '&' | '.' | '\'' | '-' | '(' | ')')
            || matches!(c, '\u{0900}'..='\u{097F}')
    });
    plain
        && words.iter().any(|w| w.chars().count() >= 3)
        && !words.iter().any(|w| NOT_IN_A_NAME.contains(&w.as_str()))
}
