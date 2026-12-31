//! Finding the bill's own fields: a label, and the value beside it or under it.
//!
//! A label's value is, in this order: the text after it; the text to its right on the same row,
//! up to the next label; the text under it. Two different values for one field are never chosen
//! between. The same value printed twice (a letterhead repeated on the second page) is one value.

use ledgerly_core::{Decimal, Gstin, Paise};
use ledgerly_model::TaxLedgerKind;

use super::RejectedField;
use super::item::{Cell, Place};
use super::labels::{Field, Label, ends_qualified, heads_alone, is_title};
use super::layout::{Layout, Row, Segment};
use super::place::state_of;
use super::table::Tables;
use super::values::{parse_amount_tail, parse_percent, parse_round_off};
use crate::review::NEEDS_REVIEW_PERMILLE;
use level::Level;

mod level;
mod totals;

/// A label found on the document, with the segment it stands in.
#[derive(Debug, Clone, Copy)]
pub(super) struct Hit<'a> {
    pub label: Label<'a>,
    pub segment: usize,
    /// Whether nothing follows it in its segment but its own tail.
    last: bool,
    /// The label before it on its row, in its own segment or to the left.
    pub(super) before: Option<Field>,
}

/// A value for a field, or why there is none. `None`: the label has nothing beside or under it.
pub(super) struct Candidate<T> {
    pub value: Option<Result<(T, Place), String>>,
    pub text: String,
}

/// A tax head as read.
pub(super) struct HeadRead {
    pub kind: TaxLedgerKind,
    pub rate: Option<Decimal>,
    pub name: Cell<String>,
    pub amount: Cell<Paise>,
}

/// The tax heads in draft order, with the names used in reports and suggestions.
pub(super) const HEADS: [(TaxLedgerKind, &str, &str); 5] = [
    (TaxLedgerKind::Cgst, "cgst", "CGST"),
    (TaxLedgerKind::Sgst, "sgst", "SGST"),
    (TaxLedgerKind::Utgst, "utgst", "UTGST"),
    (TaxLedgerKind::Igst, "igst", "IGST"),
    (TaxLedgerKind::Cess, "cess", "Cess"),
];

/// The most a value may stand below its label, in heights of the label.
const BELOW: i64 = 3;

pub(super) struct Fields<'a> {
    pub(super) layout: &'a Layout,
    pub(super) labels: &'a [Vec<Label<'a>>],
    pub(super) tables: &'a Tables,
    pub(super) hits: Vec<Hit<'a>>,
    /// The row of each segment.
    row_of: Vec<usize>,
    pub(super) own: &'a [Gstin],
    /// Segments read as a value that stood apart from its label.
    pub(super) used: Vec<usize>,
    pub rejected: Vec<RejectedField>,
}

impl<'a> Fields<'a> {
    pub(super) fn new(
        layout: &'a Layout,
        labels: &'a [Vec<Label<'a>>],
        tables: &'a Tables,
        own: &'a [Gstin],
    ) -> Self {
        let mut row_of = vec![0; layout.segments.len()];
        let mut hits = Vec::new();
        for (n, row) in layout.rows.iter().enumerate() {
            let mut before = None;
            for index in &row.segments {
                if let Some(slot) = row_of.get_mut(*index) {
                    *slot = n;
                }
                let is_title = layout.segment(*index).is_none_or(|s| is_title(&s.text));
                // `From` and `To` among other headings are columns of a table, not blocks.
                let lone = labels
                    .get(*index)
                    .and_then(|l| l.first())
                    .is_some_and(|l| heads_alone(l.printed));
                if is_title || (lone && row.segments.len() > 3) || tables.covered.contains(index) {
                    continue;
                }
                let found = labels.get(*index).map_or(&[][..], Vec::as_slice);
                for (i, label) in found.iter().enumerate() {
                    let mut label = *label;
                    if i == 0 && label.field == Field::PlainDate && qualified(layout, row, *index) {
                        label.field = Field::Other;
                    }
                    hits.push(Hit {
                        label,
                        segment: *index,
                        last: i + 1 == found.len(),
                        before,
                    });
                    before = Some(label.field);
                }
            }
        }
        Fields {
            layout,
            labels,
            tables,
            hits,
            row_of,
            own,
            used: Vec::new(),
            rejected: Vec::new(),
        }
    }

    pub(super) fn reject(&mut self, field: &str, text: &str, reason: impl Into<String>) {
        self.rejected.push(RejectedField {
            field: field.to_owned(),
            text: text.to_owned(),
            reason: reason.into(),
        });
    }

    pub(super) fn segment(&self, hit: &Hit<'_>) -> Option<&'a Segment> {
        self.layout.segment(hit.segment)
    }

    pub(super) fn row_number(&self, segment: usize) -> usize {
        self.row_of.get(segment).copied().unwrap_or(0)
    }

    pub(super) fn hits_of(&self, wanted: impl Fn(Field) -> bool) -> Vec<Hit<'a>> {
        self.hits
            .iter()
            .filter(|h| wanted(h.label.field))
            .copied()
            .collect()
    }

    /// Whether the page's rows can be trusted for pairing.
    pub(super) fn pairs(&self, segment: &Segment) -> bool {
        segment.placed && !self.layout.unsure_pages.contains(&segment.page)
    }

    fn is_label(&self, segment: usize) -> bool {
        self.labels.get(segment).is_some_and(|l| {
            l.first().is_some_and(|label| {
                self.layout
                    .segment(segment)
                    .is_some_and(|s| starts_with_label(&s.text, label))
            })
        })
    }

    /// The segments right of a label on its row, up to the next label.
    pub(super) fn beside(&self, hit: &Hit<'_>) -> Vec<(usize, &'a Segment)> {
        let Some(from) = self.segment(hit) else {
            return Vec::new();
        };
        if !hit.last || !self.pairs(from) {
            return Vec::new();
        }
        let Some(row) = self.layout.rows.get(self.row_number(hit.segment)) else {
            return Vec::new();
        };
        let mut right: Vec<(usize, &'a Segment)> = self
            .layout
            .row_segments(row)
            .skip_while(|(i, _)| *i != hit.segment)
            .skip(1)
            .collect();
        if right.is_empty() {
            right = self.level_with(from);
        }
        right
            .into_iter()
            .filter(|(_, s)| !only_colons(&s.text))
            .take_while(|(i, _)| !self.is_label(*i) && !self.tables.covered.contains(i))
            .collect()
    }

    /// The segments under a label in its column, nearest first, up to the next label there.
    pub(super) fn under(&self, hit: &Hit<'_>) -> Vec<(usize, &'a Segment)> {
        let Some(from) = self.segment(hit) else {
            return Vec::new();
        };
        if !hit.last || !self.pairs(from) || ends_a_longer_text(from, &hit.label) {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut last = from;
        for row in self
            .layout
            .rows
            .iter()
            .skip(self.row_number(hit.segment) + 1)
        {
            if row.page != from.page || row.y - last.y > BELOW * from.height {
                break;
            }
            let Some((i, seg)) = self
                .layout
                .row_segments(row)
                .find(|(_, s)| from.stands_over(s) && !only_colons(&s.text))
            else {
                continue;
            };
            if self.is_label(i) || self.tables.covered.contains(&i) {
                break;
            }
            out.push((i, seg));
            last = seg;
        }
        out
    }

    /// The value of a label in the bill's head, read with `parse`.
    pub(super) fn head_value<T>(
        &mut self,
        hit: &Hit<'a>,
        parse: impl Fn(&str) -> Result<T, String>,
    ) -> Candidate<T> {
        let Some(from) = self.segment(hit) else {
            return Candidate {
                value: None,
                text: String::new(),
            };
        };
        let tail = head_tail(hit.label.tail);
        let mut text = from.text.clone();
        if !tail.is_empty() {
            let value = self.not_cut(hit, tail).and_then(|()| parse(tail));
            return Candidate {
                value: Some(value.map(|v| (v, Place::of(from)))),
                text,
            };
        }
        let places = match self.level_value(from) {
            // A colon and the value's own lean say which value is this label's.
            Level::One(i, seg) if hit.last && self.pairs(from) => [Some((i, seg)), None],
            Level::Torn if hit.last && self.pairs(from) => {
                return Candidate {
                    value: Some(Err("two values stand about level with the label".to_owned())),
                    text,
                };
            }
            Level::One(..) | Level::Torn | Level::Unsaid => [
                self.beside(hit)
                    .into_iter()
                    .next()
                    .filter(|(_, s)| !Self::off_level(from, s)),
                self.under(hit).into_iter().next(),
            ],
        };
        let mut failed = None;
        for (i, seg) in places.into_iter().flatten() {
            if self.reads_as_label(i) {
                continue;
            }
            match parse(after_colon(&seg.text)) {
                Ok(value) => {
                    self.used.push(i);
                    let place = Place::apart(seg, from);
                    return Candidate {
                        value: Some(Ok((value, place))),
                        text,
                    };
                }
                Err(reason) if failed.is_none() => {
                    text = format!("{} {}", from.text, seg.text);
                    failed = Some(reason);
                }
                Err(_) => {}
            }
        }
        Candidate {
            value: failed.map(Err),
            text,
        }
    }

    /// Refuses a value with more text close to its right: the reader may have cut it in two.
    fn not_cut(&self, hit: &Hit<'a>, tail: &str) -> Result<(), String> {
        let (Some(from), Some((_, next))) =
            (self.segment(hit), self.beside(hit).into_iter().next())
        else {
            return Ok(());
        };
        // `Table: 12` is another label with its value.
        let labelled = next
            .text
            .split_whitespace()
            .take(3)
            .any(|w| w.ends_with(':'));
        if !labelled && next.x0 - from.x1 < 2 * from.height {
            Err(format!(
                "'{tail}' is followed closely by '{}'; one value may have been cut in two",
                next.text
            ))
        } else {
            Ok(())
        }
    }

    /// The text of the figure a label stands before, and where the figure is: what follows the
    /// label together with every figure to its right, so that two figures are seen as two; else
    /// the one figure under it.
    fn figure_of(&mut self, hit: &Hit<'a>, allow_rate: bool) -> Option<(String, Place)> {
        let from = self.segment(hit)?;
        let mut text = hit.label.tail.to_owned();
        let mut place = Place::of(from);
        let mut beside = Vec::new();
        for (i, seg) in self.beside(hit) {
            if !is_figure(&seg.text) {
                break;
            }
            beside.push((i, seg));
        }
        let tail_is_whole = parse_amount_tail(&text, allow_rate).is_ok();
        for (i, seg) in &beside {
            text.push(' ');
            text.push_str(seg.text.trim());
            if !tail_is_whole {
                place = Place::apart(seg, from);
            }
            self.used.push(*i);
        }
        let only_a_rate = parse_percent(text.trim().trim_matches(['@', '(', ')', ' ']), false);
        if !text.trim().is_empty() && (!allow_rate || only_a_rate.is_err()) {
            return Some((text.trim().to_owned(), place));
        }
        let under = self.under(hit);
        let mut figures = under.iter().take_while(|(_, s)| is_figure(&s.text));
        match (figures.next(), figures.next()) {
            (Some((i, seg)), None) => {
                self.used.push(*i);
                let place = Place::apart(seg, from);
                Some((
                    format!("{text} {}", seg.text.trim()).trim().to_owned(),
                    place,
                ))
            }
            // A column of figures under the label: which is the label's is not said.
            (Some(_), Some(_)) => {
                let all: Vec<&str> = under.iter().map(|(_, s)| s.text.trim()).collect();
                Some((all.join(" "), place))
            }
            (None, _) if !text.trim().is_empty() => Some((text.trim().to_owned(), place)),
            (None, _) => None,
        }
    }

    fn amount_candidate(&mut self, hit: &Hit<'a>) -> Candidate<Paise> {
        let mut figure = self.figure_of(hit, false);
        if figure.is_none() && hit.label.field == Field::GrandTotal {
            figure = self.near_figure(hit);
        }
        let label = self.segment(hit).map_or(String::new(), |s| s.text.clone());
        if let Some((value, place)) = self.sum_beside(hit) {
            return Candidate {
                value: Some(Ok((value, place))),
                text: label,
            };
        }
        match figure {
            Some((text, place)) => Candidate {
                value: Some(parse_amount_tail(&text, false).map(|(p, _)| (p, place))),
                text: if label.contains(&text) {
                    label
                } else {
                    format!("{label} {text}")
                },
            },
            None => Candidate {
                value: None,
                text: label,
            },
        }
    }

    /// The one value among the candidates. A label with nothing beside it counts only when it is
    /// the only one.
    pub(super) fn choose<T: PartialEq>(
        &mut self,
        name: &str,
        candidates: Vec<Candidate<T>>,
    ) -> Option<(T, Place)> {
        let any = candidates.iter().any(|c| c.value.is_some());
        let first_text = candidates.first()?.text.clone();
        let count = candidates.len();
        let mut chosen: Option<(T, Place)> = None;
        let mut failure: Option<(String, String)> = None;
        let mut differ = false;
        for candidate in candidates {
            match candidate.value {
                None if any => {}
                None => {
                    let reason = "nothing follows the label".to_owned();
                    failure = failure.or(Some((candidate.text, reason)));
                }
                Some(Err(reason)) => failure = failure.or(Some((candidate.text, reason))),
                Some(Ok((value, place))) => match &chosen {
                    None => chosen = Some((value, place)),
                    Some((kept, _)) => differ |= *kept != value,
                },
            }
        }
        if differ || (chosen.is_some() && failure.is_some()) {
            self.reject(
                name,
                &first_text,
                format!("{count} lines carry this label; the reader does not choose between them"),
            );
            return None;
        }
        if let Some((text, reason)) = failure {
            self.reject(name, &text, reason);
            return None;
        }
        chosen
    }

    // --- the head of the bill ---------------------------------------------------------------

    pub(super) fn invoice_number(&mut self) -> Option<Cell<String>> {
        let hits = self.hits_of(|f| f == Field::InvoiceNumber);
        let found = hits
            .iter()
            .map(|h| self.head_value(h, invoice_number))
            .collect();
        if hits.is_empty() {
            return self.bare_number();
        }
        self.choose("invoice_number", found).map(into_cell)
    }

    /// `No. 2216`, on a bill that names no invoice number: the only text of that form above the
    /// table and the totals. It does not say what it numbers, so it waits for the person.
    fn bare_number(&mut self) -> Option<Cell<String>> {
        let mut found: Vec<Cell<String>> = Vec::new();
        for (i, seg) in self.layout.segments.iter().enumerate() {
            let mut words = seg.text.split_whitespace();
            let named = words
                .next()
                .is_some_and(|w| matches!(w.to_lowercase().as_str(), "no." | "no.:" | "no:"));
            let rest: Vec<&str> = words.filter(|w| *w != ":").collect();
            if !named || self.tables.covered.contains(&i) {
                continue;
            }
            if let [number] = rest.as_slice()
                && let Ok(value) = invoice_number(number)
            {
                let mut place = Place::of(seg);
                place.confidence = NEEDS_REVIEW_PERMILLE;
                found.push(Cell { value, place });
            }
        }
        match found.len() {
            1 => found.pop(),
            _ => None,
        }
    }

    pub(super) fn place_of_supply(&mut self) -> Option<Cell<String>> {
        let hits = self.hits_of(|f| f == Field::PlaceOfSupply);
        let parse = |text: &str| {
            state_of(text)
                .map(|_| text.trim().to_owned())
                .ok_or_else(|| format!("'{text}' does not name one State"))
        };
        let found = hits.iter().map(|h| self.head_value(h, parse)).collect();
        self.choose("place_of_supply", found).map(into_cell)
    }

    // --- the totals -------------------------------------------------------------------------

    fn table_totals(&self, wanted: Field) -> Vec<Candidate<Paise>> {
        self.tables
            .totals
            .iter()
            .filter(|t| t.field == wanted)
            .filter_map(|t| {
                let seg = self.layout.segment(t.segment)?;
                Some(Candidate {
                    value: Some(t.value.clone().map(|v| (v, Place::apart(seg, seg)))),
                    text: seg.text.clone(),
                })
            })
            .collect()
    }

    fn amounts(&mut self, wanted: Field) -> Vec<Candidate<Paise>> {
        let hits = self.hits_of(|f| f == wanted);
        hits.iter().map(|h| self.amount_candidate(h)).collect()
    }

    pub(super) fn taxable(&mut self) -> Option<Cell<Paise>> {
        let mut found = self.amounts(Field::Taxable);
        found.extend(self.table_totals(Field::Taxable));
        if found.is_empty() {
            found = self.sub_total();
        }
        self.choose("taxable_value", found).map(into_cell)
    }

    /// `Sub Total` is the taxable value only when the next line of the totals is the tax: a
    /// discount or a charge between them changes what is taxed.
    fn sub_total(&mut self) -> Vec<Candidate<Paise>> {
        let hits = self.hits_of(|f| f == Field::SubTotal);
        let Some(last) = hits.last().copied() else {
            return Vec::new();
        };
        let row = self.row_number(last.segment);
        let next = self
            .hits
            .iter()
            .find(|h| {
                h.label.field.is_amount() && self.row_number(h.segment) > row && !self.is_nil(h)
            })
            .map(|h| h.label.field);
        match next {
            Some(Field::Tax(_) | Field::StateOrUnionTax) if hits.len() == 1 => {
                vec![self.amount_candidate(&last)]
            }
            _ => {
                let text = self.segment(&last).map_or("", |s| s.text.as_str());
                self.reject(
                    "taxable_value",
                    text,
                    "the bill does not say that this sub-total is the taxable value",
                );
                Vec::new()
            }
        }
    }

    pub(super) fn document_tax(&mut self) -> Option<Cell<Paise>> {
        let mut found = self.amounts(Field::TotalTax);
        found.extend(self.table_totals(Field::TotalTax));
        self.choose("document_tax", found).map(into_cell)
    }

    fn has_figure(&self, hit: &Hit<'_>) -> bool {
        let digit = |s: &str| s.chars().any(|c| c.is_ascii_digit());
        digit(hit.label.tail) || self.beside(hit).iter().any(|(_, s)| digit(&s.text))
    }

    pub(super) fn round_off(&mut self) -> Option<Cell<Paise>> {
        let hits = self.hits_of(|f| f == Field::RoundOff);
        let mut found = Vec::new();
        for hit in &hits {
            let label = self.segment(hit).map_or(String::new(), |s| s.text.clone());
            let less = label.trim_start().to_lowercase().starts_with("less");
            let value = self
                .figure_of(hit, false)
                .map(|(text, place)| parse_round_off(&text, less).map(|v| (v, place)));
            found.push(Candidate { value, text: label });
        }
        self.choose("round_off", found).map(into_cell)
    }

    /// Reports each charge or discount on the bill that a draft has no field for.
    pub(super) fn report_adjustments(&mut self) {
        for hit in self.hits_of(|f| f == Field::Adjustment) {
            if !self.has_figure(&hit) || self.is_nil(&hit) {
                continue;
            }
            let text = self.segment(&hit).map_or("", |s| s.text.as_str());
            self.reject(
                "other_charges",
                text,
                "a charge or discount on the whole bill; enter it in the voucher form",
            );
        }
    }

    pub(super) fn heads(&mut self, union_territory: Option<bool>) -> Vec<HeadRead> {
        let mut out = Vec::new();
        for (kind, name, label) in HEADS {
            if let Some(head) = self.head(kind, name, label, union_territory) {
                out.push(head);
            }
        }
        out
    }

    fn head(
        &mut self,
        kind: TaxLedgerKind,
        name: &str,
        label: &str,
        union_territory: Option<bool>,
    ) -> Option<HeadRead> {
        let shared = matches!(
            (kind, union_territory),
            (TaxLedgerKind::Sgst, Some(false) | None) | (TaxLedgerKind::Utgst, Some(true))
        );
        let hits =
            self.hits_of(|f| f == Field::Tax(kind) || (shared && f == Field::StateOrUnionTax));
        let mut table = self.table_totals(Field::Tax(kind));
        if shared {
            table.extend(self.table_totals(Field::StateOrUnionTax));
        }
        let mut found = Vec::new();
        for hit in &hits {
            found.push(self.head_candidate(hit, union_territory));
        }
        // Rows with a rate each are the tax at each rate; the table's total is the head's.
        let per_rate = found.len() > 1
            && found
                .iter()
                .all(|c| matches!(&c.value, None | Some(Ok(((_, Some(_), _), _)))));
        if per_rate && !table.is_empty() {
            found.clear();
        }
        let labelled = found.iter().any(|c| c.value.is_some());
        let mut names = Vec::new();
        let mut values: Vec<Candidate<Paise>> = Vec::new();
        for candidate in found {
            let value = candidate.value.map(|v| {
                v.map(|((paise, rate, printed), place)| {
                    names.push((rate, printed));
                    (paise, place)
                })
            });
            values.push(Candidate {
                value,
                text: candidate.text,
            });
        }
        if !labelled {
            values.clear();
        }
        values.extend(table);
        let (value, place) = self.choose(name, values)?;
        let (rate, printed) = names.into_iter().next().unwrap_or_else(|| {
            let cell = Cell {
                value: label.to_owned(),
                place: place.clone(),
            };
            (None, cell)
        });
        Some(HeadRead {
            kind,
            rate,
            name: printed,
            amount: Cell { value, place },
        })
    }

    fn head_candidate(
        &mut self,
        hit: &Hit<'a>,
        union_territory: Option<bool>,
    ) -> Candidate<(Paise, Option<Decimal>, Cell<String>)> {
        let segment = self.segment(hit);
        let text = segment.map_or(String::new(), |s| s.text.clone());
        let figure = self.figure_of(hit, true);
        let (Some(segment), Some((figure, place))) = (segment, figure) else {
            return Candidate { value: None, text };
        };
        if hit.label.field == Field::StateOrUnionTax && union_territory.is_none() {
            return Candidate {
                value: Some(Err(
                    "the label names both State and Union territory tax, and the supplier's \
                     State was not read"
                        .to_owned(),
                )),
                text,
            };
        }
        let name = Cell {
            value: hit.label.printed.to_owned(),
            place: Place::of(segment),
        };
        // A label over a table's column, with only a rate: no amount is printed for it here.
        let value =
            parse_amount_tail(&figure, true).map(|(paise, rate)| ((paise, rate, name), place));
        Candidate {
            value: Some(value),
            text,
        }
    }
}

pub(super) fn into_cell<T>((value, place): (T, Place)) -> Cell<T> {
    Cell { value, place }
}

/// Whether the text begins with this label (and not only holds it further on).
fn starts_with_label(text: &str, label: &Label<'_>) -> bool {
    text.find(label.printed).is_some_and(|at| {
        text.get(..at).is_some_and(|before| {
            before.trim_end().ends_with('/')
                || before
                    .split_whitespace()
                    .all(|w| !w.chars().any(|c| c.is_ascii_alphanumeric()) || is_lead(w))
        })
    })
}

/// Whether the label is the last words of a text that begins with something else: what stands
/// below that text need not stand below the label.
fn ends_a_longer_text(segment: &Segment, label: &Label<'_>) -> bool {
    let text = segment.text.trim_end_matches([' ', '.']);
    label.tail.is_empty() && text.ends_with(label.printed) && !starts_with_label(text, label)
}

/// Whether the text close to the left of a `Date` says it is another date (`FSSAI Exp`).
fn qualified(layout: &Layout, row: &Row, date: usize) -> bool {
    let before = row.segments.iter().take_while(|i| **i != date).last();
    let (Some(before), Some(date)) = (
        before.and_then(|i| layout.segment(*i)),
        layout.segment(date),
    ) else {
        return false;
    };
    date.x0 - before.x1 <= 2 * date.height && ends_qualified(&before.text)
}

fn is_lead(word: &str) -> bool {
    let word = word.trim_end_matches(':').to_lowercase();
    matches!(word.as_str(), "add" | "less" | "output" | "input")
}

fn is_colon(c: char) -> bool {
    matches!(c, ':' | '\u{ff1a}')
}

fn only_colons(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| is_colon(c) || c.is_whitespace())
}

/// A head value after a dash or a colon: `Invoice No - KS/42`, `: KS/42`.
pub(super) fn head_tail(tail: &str) -> &str {
    tail.trim_start_matches(|c: char| {
        c.is_whitespace() || is_colon(c) || matches!(c, '-' | '\u{2013}')
    })
}

/// A value that stands apart, without a colon left on it. A dash is taken off only after a colon:
/// alone it may be a minus sign.
fn after_colon(text: &str) -> &str {
    let text = text.trim();
    if text.starts_with(is_colon) {
        head_tail(text)
    } else {
        text
    }
}

/// Whether a text beside a total is a figure or a part of one: a digit, or nothing but a sign or
/// a currency mark.
fn is_figure(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
        || !text.chars().any(char::is_alphanumeric)
        || matches!(
            text.trim().to_ascii_lowercase().trim_end_matches('.'),
            "rs" | "inr"
        )
}

/// Rule 46(b): at most sixteen characters, of letters, numerals, hyphen and slash. A number is
/// asked for at least one digit, so that a word beside the label is not taken for it.
fn invoice_number(text: &str) -> Result<String, String> {
    let text = text.trim();
    let allowed = text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '/'));
    if !allowed || text.is_empty() || text.len() > 16 || !text.chars().any(|c| c.is_ascii_digit()) {
        return Err(format!(
            "'{text}' is not an invoice number as rule 46(b) of the CGST Rules has it: at most 16 \
             letters, digits, hyphens and slashes"
        ));
    }
    Ok(text.to_owned())
}
