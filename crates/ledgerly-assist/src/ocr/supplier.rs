//! Who the supplier is: the GSTIN and the name outside the buyer's block.

use ledgerly_core::Gstin;

use super::fields::{Candidate, Fields, Hit, head_tail, into_cell};
use super::item::{Cell, Place};
use super::labels::{Field, is_title, labels_in};
use super::layout::Segment;
use super::place::state_of;
use crate::review::NEEDS_REVIEW_PERMILLE;

impl<'a> Fields<'a> {
    /// The supplier's GSTIN: one said to be the supplier's, else a bare one that stands outside
    /// the buyer's block. The company's own is the buyer's on a purchase, wherever it stands.
    pub(super) fn supplier_gstin(&mut self) -> Option<Cell<String>> {
        for hit in &mut self.hits {
            // `GST: 27ZZZZZ1111Z1ZK`: the number, not the tax.
            let first = hit.label.tail.split([' ', ',', '|']).next().unwrap_or("");
            if hit.label.field == Field::AnyGst && Gstin::parse(first).is_ok() {
                hit.label.field = Field::PlainGstin;
            }
        }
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
            // An address or the State may follow on the line.
            let first = text.split([' ', ',', '|', ';']).next().unwrap_or(text);
            Gstin::parse(if first.len() == 15 { first } else { text })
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
        let mut hit = *hit;
        // `Seller Name / Address`: what is left of the heading is no value.
        if only_label_words(hit.label.tail) {
            hit.label.tail = "";
        }
        let hit = &hit;
        let inline = !head_tail(hit.label.tail).is_empty();
        let with_address = hit.label.printed.to_lowercase().contains("address");
        let parse = |text: &str| name_in(text, with_address, inline);
        if !inline {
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
        let mut found = self.head_value(hit, parse);
        // A name told apart from an address by its wording alone waits for the person.
        if let (true, Some(Ok((_, place)))) = (with_address, &mut found.value) {
            place.confidence = NEEDS_REVIEW_PERMILLE;
        }
        found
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
            .map(|(_, y)| *y)
            .min();
        if let Some(company) = self.company_beside_the_buyer(page, tables) {
            return Some(awaiting(company));
        }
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
                    && !is_mark(&s.text)
                    && !self.beside_a_label(*i)
                    && self.pairs(s)
            })
            .map(|(_, s)| s)
            .collect();
        let Some(first) = free.first().copied() else {
            return self.signatory();
        };
        let names: Vec<&Segment> = free
            .iter()
            .filter(|s| may_be_a_name(&s.text))
            .copied()
            .collect();
        if names.is_empty() {
            return self.signatory();
        }
        // The name the bill is signed for.
        let signed = only(&names, |s| self.signed_for(s));
        if let Some(name) = signed {
            return Some(awaiting(name));
        }
        if names.len() > 1 || !may_be_a_name(&first.text) {
            if let Some(name) = self.signatory() {
                return Some(name);
            }
            self.reject(
                "party_name",
                &first.text,
                "nothing on the bill says which line of its heading is the supplier's name",
            );
            return None;
        }
        // A heading's own words name no one. They are not passed over for another line, which
        // nothing would say is the name either.
        (!only_label_words(&first.text)).then(|| awaiting(first))
    }

    /// Whether the text left of this one on its row is a label with nothing after it: this is its
    /// value (`Payment`, `Immediate`).
    fn beside_a_label(&self, segment: usize) -> bool {
        let row = self.layout.rows.get(self.row_number(segment));
        let mut before = None;
        for i in row.map_or(&[][..], |r| r.segments.as_slice()) {
            if *i == segment {
                break;
            }
            before = Some(*i);
        }
        before
            .and_then(|i| self.labels.get(i))
            .and_then(|l| l.last())
            // No number or date is a name: beside those, the text begins another column.
            .is_some_and(|l| {
                let head = matches!(
                    l.field,
                    Field::InvoiceNumber | Field::InvoiceDate | Field::PlainDate
                );
                !head && head_tail(l.tail).is_empty()
            })
    }

    /// The one text above the table, outside the buyer's block, that ends as a company's name
    /// does: it may stand beside the buyer's block.
    fn company_beside_the_buyer(&self, page: u32, table: Option<i64>) -> Option<&'a Segment> {
        if self.hits_of(|f| f == Field::Buyer).is_empty() {
            return None;
        }
        let layout = self.layout;
        let all: Vec<&'a Segment> = layout
            .segments
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                s.page == page
                    && table.is_none_or(|t| s.y < t)
                    && self.labels.get(*i).is_none_or(Vec::is_empty)
                    && is_company(&s.text)
                    && signed_name(&s.text).is_none()
                    && may_be_a_name(&s.text)
                    && self.pairs(s)
                    && !self.beside_a_label(*i)
                    && !self.in_buyers_block(s)
            })
            .map(|(_, s)| s)
            .collect();
        only(&all, |_| true)
    }

    /// The business the bill is signed for (`For Pamba Hardware Pvt. Ltd`), where its heading does
    /// not say who the supplier is: often that is a picture. One business only, and it waits for
    /// the person.
    fn signatory(&self) -> Option<Cell<String>> {
        let mut found: Vec<(&str, &Segment)> = Vec::new();
        for segment in &self.layout.segments {
            let Some(name) = signed_name(&segment.text) else {
                continue;
            };
            let business = ends_as_a_business(name) && may_be_a_name(name);
            if business && !self.in_buyers_block(segment) {
                found.push((name, segment));
            }
        }
        let (name, segment) = *found.first()?;
        let same = found.iter().all(|(n, _)| n.eq_ignore_ascii_case(name));
        same.then(|| Cell {
            value: name.to_owned(),
            ..awaiting(segment)
        })
    }

    /// Whether the bill is signed for this name: `For Pamba Hardware` or `For : Pamba Hardware`
    /// at its foot.
    fn signed_for(&self, name: &Segment) -> bool {
        let bare = |text: &str| {
            let words: Vec<&str> = text.split_whitespace().collect();
            words.join(" ").trim_end_matches([',', '.']).to_lowercase()
        };
        let name = bare(&name.text);
        let mut segments = self.layout.segments.iter();
        segments.any(|s| signed_name(&s.text).is_some_and(|signed| bare(signed) == name))
    }
}

/// The name after `For` in a text such as `For : Pamba Hardware`.
fn signed_name(text: &str) -> Option<&str> {
    let text = text.trim();
    let space = |c: char| c.is_whitespace() || c == ':';
    text.get(..3)
        .filter(|word| word.eq_ignore_ascii_case("for"))
        .and_then(|_| text.get(3..))
        .filter(|rest| rest.starts_with(space))
        .map(|rest| rest.trim_start_matches(space))
}

/// A page's number, a copy's mark, or a letter or two: printed on a bill, and no one's name.
fn is_mark(text: &str) -> bool {
    let text = text.to_lowercase();
    let copy = text.contains("copy")
        && ["original", "duplicate", "triplicate", "quadruplicate"]
            .iter()
            .any(|w| text.contains(w));
    let page = text.starts_with("page") && text.chars().any(|c| c.is_ascii_digit());
    copy || page || text.chars().filter(|c| c.is_alphanumeric()).count() <= 2
}

/// Words a heading is made of, which alone name no one.
fn only_label_words(text: &str) -> bool {
    const WORDS: &[&str] = &[
        "name",
        "names",
        "address",
        "addr",
        "and",
        "of",
        "the",
        "details",
        "detail",
        "info",
        "information",
        "seller",
        "seller's",
        "supplier",
        "supplier's",
        "vendor",
        "vendor's",
        "registered",
        "office",
        "code",
        "no",
        "number",
        "gstin",
        "uin",
        "pan",
        "with",
        "full",
        "add",
        "particulars",
    ];
    text.split(|c: char| c.is_whitespace() || matches!(c, '&' | '/' | ',' | ':' | '.' | '-'))
        .all(|w| {
            let w = w.trim_matches(['(', ')']).to_lowercase();
            w.is_empty() || WORDS.contains(&w.as_str())
        })
}

/// The name in a text beside or under a label that heads a name. Under a heading that names the
/// address too, the name is taken only where the text shows that no address is part of it.
fn name_in(text: &str, with_address: bool, inline: bool) -> Result<String, String> {
    let mut text = text.trim();
    // `Name: K T Enterprise` under the heading.
    if let Some((before, after)) = text.split_once(':')
        && before.trim().eq_ignore_ascii_case("name")
    {
        text = after.trim();
    }
    let no_name = || Err(format!("'{text}' is no name"));
    // `... BUYER'S NAME KAVERI STORES`: another label runs on inside the text.
    let runs_on = labels_in(text).iter().any(|l| {
        matches!(l.field, Field::Buyer | Field::InvoiceNumber) && !text.starts_with(l.printed)
    });
    let part_of_a_heading =
        only_label_words(text) || text.starts_with(['&', '/', ':']) || text.contains(':');
    if runs_on || part_of_a_heading || is_title(text) || !text.chars().any(char::is_alphabetic) {
        return no_name();
    }
    if !with_address {
        return Ok(text.to_owned());
    }
    if let Some(name) = company_before_address(text) {
        return Ok(name.to_owned());
    }
    // On the label's own line an address may follow with nothing between, so the name has to end
    // as a business's does; on a line of its own, a line of words alone will do.
    let alone = !inline && may_be_a_name(text);
    if alone || ends_as_a_business(text) {
        Ok(text.to_owned())
    } else {
        Err(format!(
            "'{text}' may hold the address too, and where the name ends cannot be told"
        ))
    }
}

fn plain(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// The text up to a `Limited` or `LLP` that a comma, a semicolon or a stroke follows.
fn company_before_address(text: &str) -> Option<&str> {
    let mut end = 0;
    for piece in text.split_inclusive([',', ';', '|']) {
        end += piece.len();
        let before = text
            .get(..end)?
            .trim_end_matches([',', ';', '|'])
            .trim_end();
        if end < text.len() && is_company(before) {
            return Some(before);
        }
    }
    None
}

fn ends_as_a_business(text: &str) -> bool {
    let last = plain(text.split_whitespace().last().unwrap_or(""));
    let ending = is_company(text)
        || matches!(
            last.as_str(),
            "enterprise"
                | "enterprises"
                | "traders"
                | "agencies"
                | "stores"
                | "suppliers"
                | "distributors"
                | "industries"
                | "corporation"
                | "company"
                | "co"
                | "sons"
        );
    let address = text.split_whitespace().any(|w| {
        matches!(
            plain(w).as_str(),
            "road" | "rd" | "street" | "nagar" | "marg" | "lane" | "floor" | "near" | "opp"
        )
    });
    ending && !address && !text.chars().any(|c| c.is_ascii_digit() || c == ',')
}

/// The one segment the test holds for. The same words printed twice are one.
fn only<'s>(all: &[&'s Segment], test: impl Fn(&Segment) -> bool) -> Option<&'s Segment> {
    let mut found = all.iter().copied().filter(|s| test(s));
    let first = found.next()?;
    found.all(|s| s.text == first.text).then_some(first)
}

pub(super) fn is_company(text: &str) -> bool {
    let last = text.split_whitespace().last().unwrap_or("");
    matches!(
        last.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
            .as_str(),
        "limited" | "ltd" | "llp"
    )
}

/// A name whose place is all that says it is the supplier's: it waits for the person.
fn awaiting(segment: &Segment) -> Cell<String> {
    let mut place = Place::of(segment);
    place.confidence = NEEDS_REVIEW_PERMILLE;
    Cell {
        value: segment.text.trim().to_owned(),
        place,
    }
}

/// What a company is, which without another word names none (`Private Limited`).
const FORMS: [&str; 6] = ["private", "pvt", "public", "limited", "ltd", "llp"];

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
        "annexure",
        "enclosure",
        "appendix",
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
        && state_of(text).is_none()
        && words
            .iter()
            .any(|w| w.chars().count() >= 3 && !FORMS.contains(&w.as_str()))
        && !words.iter().any(|w| {
            // `Kaveri Software India Private Limited`.
            NOT_IN_A_NAME.contains(&w.as_str()) && !(w == "india" && is_company(text))
        })
}
