//! The tables of a bill: its item rows, and the tax summary by HSN or rate.
//!
//! A table is read only under a heading row whose columns the reader knows. Every row that
//! carries a figure is counted: one that cannot be read whole is reported with what is wrong
//! with it, never dropped. No figure is added up: the totals taken from a table are the ones its
//! own total row prints.

use std::collections::BTreeSet;

use ledgerly_core::Paise;

use super::columns::{Column, Kind, column_under, heading_at, kind_of, reach_out, widen};
use super::item::{Cell, ItemRow, Place, keep, percent_off};
use super::labels::{Field, Label};
use super::layout::{Layout, Piece, Row, Segment};
use super::values::{parse_cell_amount, parse_hsn, parse_percent, parse_price, parse_quantity};
use crate::proposal::DraftDiscount;

/// A figure a table's own total row prints.
#[derive(Debug)]
pub(super) struct TableTotal {
    pub field: Field,
    pub value: Result<Paise, String>,
    pub segment: usize,
}

/// What the tables of a document hold.
#[derive(Debug, Default)]
pub(super) struct Tables {
    pub items: Vec<ItemRow>,
    /// Whether an item table was found.
    pub found: bool,
    /// Item rows in a table whose columns the reader could not tell apart.
    pub unread: usize,
    /// Whether headings of a table stand on a page with no table read under them.
    pub passed_over: bool,
    pub totals: Vec<TableTotal>,
    /// Segments that belong to a table and are not read as labels.
    pub covered: BTreeSet<usize>,
    /// The page and row height each table starts at.
    pub starts: Vec<(u32, i64)>,
}

impl Tables {
    /// The largest amount among the rows whose quantity and rate make it.
    pub(super) fn largest_row(&self) -> Option<Paise> {
        self.items
            .iter()
            .filter(|i| i.agrees)
            .filter_map(|i| i.amount.as_ref().map(|a| a.value))
            .max()
    }
}

/// Whether a table lists items or sums the tax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Items,
    TaxSummary,
}

fn sort_of(columns: &[Column]) -> Option<Sort> {
    let has = |f: fn(Kind) -> bool| columns.iter().any(|c| f(c.kind));
    let valued = has(|k| matches!(k, Kind::Taxable | Kind::Amount | Kind::LineTotal));
    if has(|k| k == Kind::Description) && valued {
        Some(Sort::Items)
    } else if has(|k| matches!(k, Kind::HeadTax(_))) && has(|k| k == Kind::Taxable) {
        Some(Sort::TaxSummary)
    } else {
        None
    }
}

/// What a row of a table is, by the text it starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowSort {
    /// Items or their wrapped words.
    Body,
    /// `Sub Total`, `Carried forward`, a discount line: no item, and items may follow.
    Between,
    /// The table's own total row.
    Total,
    /// The first line of the bill's totals or of what comes after the table.
    End,
}

const BETWEEN: [&str; 8] = [
    "carried forward",
    "carried over",
    "c/f",
    "brought forward",
    "b/f",
    "page total",
    "continued",
    "continued on next page",
];

fn row_sort(layout: &Layout, labels: &[Vec<Label<'_>>], row: &Row) -> RowSort {
    let mut sort = RowSort::Body;
    for (i, seg) in layout.row_segments(row) {
        let lower = seg.text.trim().trim_end_matches(['.', ':']).to_lowercase();
        if BETWEEN.iter().any(|b| lower.starts_with(b)) {
            return RowSort::Between;
        }
        let Some(label) = labels.get(i).and_then(|l| l.first()) else {
            if nearly_total(&lower) {
                return RowSort::End;
            }
            continue;
        };
        // `Total Station` is a thing sold; `Total`, `Total 5.00` and `CGST @ 9%` are not.
        let figures = label
            .tail
            .chars()
            .all(|c| !c.is_alphabetic() || c == 'R' || c == 's');
        let titled = seg.text.trim_end().ends_with(':');
        let ends = figures && label.field.is_amount()
            || titled && matches!(label.field, Field::Other | Field::Party | Field::Buyer);
        let next = if figures && label.field == Field::PlainTotal {
            RowSort::Total
        } else if figures && matches!(label.field, Field::SubTotal | Field::Adjustment) {
            RowSort::Between
        } else if ends {
            RowSort::End
        } else {
            continue;
        };
        // A freight line inside the table with its own quantity is an item row.
        let taken_off = lower.contains("discount") || lower.starts_with("less");
        let sold = row.segments.len() > 2 && label.field == Field::Adjustment && !taken_off;
        if next == RowSort::Between && sold {
            continue;
        }
        sort = next;
        break;
    }
    sort
}

/// Whether a text is `total` with one letter lost or misread (`Tota`, `lotal`). Such a row is no
/// item, and no value is read from it either.
fn nearly_total(text: &str) -> bool {
    let word = text.strip_prefix("grand ").unwrap_or(text);
    let same = word
        .chars()
        .zip("total".chars())
        .filter(|(a, b)| a == b)
        .count();
    let end = word
        .chars()
        .rev()
        .zip("latot".chars())
        .filter(|(a, b)| a == b)
        .count();
    let letters = word.chars().count();
    word.chars().all(char::is_alphanumeric)
        && ((letters == 5 && same == 4) || (letters == 4 && same.max(end) == 4))
}

/// Finds and reads every table.
pub(super) fn read_tables(layout: &Layout, labels: &[Vec<Label<'_>>]) -> Tables {
    let mut out = Tables::default();
    let mut at = 0;
    while let Some(row) = layout.rows.get(at) {
        let heading = if layout.unsure_pages.contains(&row.page) {
            None
        } else {
            heading_at(layout, &layout.rows, at)
        };
        let Some((columns, taken)) = heading else {
            if let Some(rows) = run_together(layout, labels, at) {
                out.found = true;
                out.unread += rows;
            }
            at += 1;
            continue;
        };
        let Some(sort) = sort_of(&columns) else {
            at += 1;
            continue;
        };
        out.starts.push((row.page, row.y));
        let first = at + taken;
        for heading_row in layout.rows.iter().skip(at).take(taken) {
            out.covered.extend(heading_row.segments.iter().copied());
        }
        let mut table = Table::new(layout, labels, columns, sort, first);
        table.read(&mut out);
        at = table.end.max(first);
        if sort == Sort::Items && !table.closed {
            at = go_on(layout, labels, &mut out, table.columns.clone(), at);
        }
    }
    super::unread::count_unread(layout, &mut out);
    out
}

/// A table that ran to the foot of its page with no total goes on over the next page, when that
/// page repeats no heading: its rows are the ones whose figures stand under the same columns.
fn go_on(
    layout: &Layout,
    labels: &[Vec<Label<'_>>],
    out: &mut Tables,
    columns: Vec<Column>,
    at: usize,
) -> usize {
    let Some(page) = layout.rows.get(at).map(|r| r.page) else {
        return at;
    };
    let on_page = |r: &&Row| r.page == page;
    let count = layout.rows.iter().skip(at).take_while(on_page).count();
    let repeats = (at..at + count).any(|n| heading_at(layout, &layout.rows, n).is_some());
    if repeats {
        return at;
    }
    let begins = (at..at + count).find(|n| {
        layout.rows.get(*n).is_some_and(|r| {
            let under = layout
                .row_segments(r)
                .filter(|(_, s)| column_under(&columns, s.x0, s.x1).is_some())
                .count();
            under >= 3 && under == r.segments.len() && row_sort(layout, labels, r) == RowSort::Body
        })
    });
    let Some(begins) = begins else {
        return at;
    };
    let before = out.items.len();
    let mut table = Table::new(layout, labels, columns, Sort::Items, begins);
    table.read(out);
    // The page prints no heading, so what each column holds is carried over, not read.
    for item in out.items.iter_mut().skip(before) {
        item.distrust();
    }
    table.end.max(begins + 1)
}

/// A table whose heading came back as one text (`Item Qty Rate Amount`): its columns cannot be
/// told apart, so its rows are counted and none is read.
fn run_together(layout: &Layout, labels: &[Vec<Label<'_>>], at: usize) -> Option<usize> {
    let row = layout.rows.get(at)?;
    let (_, seg) = layout.row_segments(row).next()?;
    if row.segments.len() > 2 || seg.text.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let words = seg.text.split_whitespace();
    let mut known = 0;
    let mut described = false;
    for kind in words.filter_map(kind_of) {
        known += 1;
        described |= kind == Kind::Description;
    }
    if known < 3 || !described {
        return None;
    }
    let count = layout
        .rows
        .iter()
        .skip(at + 1)
        .take_while(|r| {
            r.page == row.page
                && !matches!(row_sort(layout, labels, r), RowSort::Total | RowSort::End)
        })
        .filter(|r| layout.row_segments(r).any(|(_, s)| ends_in_figure(&s.text)))
        .count();
    Some(count)
}

fn ends_in_figure(text: &str) -> bool {
    text.split_whitespace()
        .next_back()
        .is_some_and(|w| parse_cell_amount(w).is_ok())
}

pub(super) struct Table<'a> {
    layout: &'a Layout,
    labels: &'a [Vec<Label<'a>>],
    columns: Vec<Column>,
    sort: Sort,
    first: usize,
    /// The row after the table.
    end: usize,
    /// Whether the table's end was seen (a total, or the bill's totals).
    closed: bool,
}

/// A cell of a row, given to its column.
pub(super) struct Placed {
    pub column: Option<usize>,
    pub segment: Segment,
}

impl<'a> Table<'a> {
    fn new(
        layout: &'a Layout,
        labels: &'a [Vec<Label<'a>>],
        columns: Vec<Column>,
        sort: Sort,
        first: usize,
    ) -> Self {
        Table {
            layout,
            labels,
            columns,
            sort,
            first,
            end: first,
            closed: false,
        }
    }

    pub(super) fn row(&self, n: usize) -> Option<&'a Row> {
        self.layout.rows.get(n)
    }

    /// The rows of the table, up to its end or the foot of the page.
    fn span(&mut self) -> Vec<(usize, RowSort)> {
        let mut rows = Vec::new();
        let page = self.row(self.first).map(|r| r.page);
        let mut n = self.first;
        while let Some(row) = self.row(n) {
            if Some(row.page) != page || heading_at(self.layout, &self.layout.rows, n).is_some() {
                break;
            }
            let sort = row_sort(self.layout, self.labels, row);
            if sort == RowSort::End {
                self.closed = true;
                break;
            }
            rows.push((n, sort));
            n += 1;
            if sort == RowSort::Total {
                self.closed = true;
                break;
            }
        }
        self.end = n;
        rows
    }

    fn read(&mut self, out: &mut Tables) {
        let rows = self.span();
        let cells: Vec<Segment> = rows
            .iter()
            .filter(|(_, sort)| matches!(sort, RowSort::Body | RowSort::Total))
            .filter_map(|(n, _)| self.row(*n))
            .flat_map(|r| self.cells(r))
            .map(|(_, c)| c.segment)
            .collect();
        reach_out(&mut self.columns, &cells);
        widen(&mut self.columns, &cells);
        match self.sort {
            Sort::Items => {
                out.found = true;
                self.read_items(&rows, out);
                self.total_after_tax(out);
            }
            Sort::TaxSummary => self.read_summary(&rows, out),
        }
    }

    /// The cells of a row, each given to its column. A segment that stands under several columns
    /// is cells set close together: its pieces are given to their columns one by one.
    pub(super) fn cells(&self, row: &Row) -> Vec<(usize, Placed)> {
        let mut out: Vec<(usize, Placed)> = Vec::new();
        for (i, segment) in self.layout.row_segments(row) {
            let column = column_under(&self.columns, segment.x0, segment.x1);
            if column.is_some() || segment.pieces.len() < 2 {
                let segment = segment.clone();
                out.push((i, Placed { column, segment }));
                continue;
            }
            let mut group: Vec<Piece> = Vec::new();
            let mut under = None;
            for piece in &segment.pieces {
                let next = column_under(&self.columns, piece.x0, piece.x1);
                if !group.is_empty() && (next != under || next.is_none()) {
                    let segment = segment.part(&group);
                    out.push((
                        i,
                        Placed {
                            column: under,
                            segment,
                        },
                    ));
                    group.clear();
                }
                under = next;
                group.push(piece.clone());
            }
            let segment = segment.part(&group);
            out.push((
                i,
                Placed {
                    column: under,
                    segment,
                },
            ));
        }
        out
    }

    pub(super) fn kind(&self, column: Option<usize>) -> Option<Kind> {
        column.and_then(|i| self.columns.get(i)).map(|c| c.kind)
    }

    /// Whether a cell makes its row an item row: a digit under a quantity, price or value.
    pub(super) fn is_figure(&self, cell: &Placed) -> bool {
        let digit = cell.segment.text.chars().any(|c| c.is_ascii_digit());
        let valued = matches!(
            self.kind(cell.column),
            Some(
                Kind::Quantity
                    | Kind::Price
                    | Kind::Taxable
                    | Kind::Amount
                    | Kind::LineTotal
                    | Kind::WithTax
            )
        );
        // A figure under no column, or under several, still makes the row one to report.
        let astray = cell.column.is_none() && parse_cell_amount(&cell.segment.text).is_ok();
        (digit && valued) || astray
    }

    /// The words of a row that carries nothing but words under the description.
    pub(super) fn words(&self, cells: &[(usize, Placed)]) -> Option<Cell<String>> {
        let [(_, only)] = cells else {
            return None;
        };
        (self.kind(only.column) == Some(Kind::Description)).then(|| Cell {
            value: only.segment.text.trim().to_owned(),
            place: Place::of(&only.segment),
        })
    }

    pub(super) fn item(&self, cells: &[(usize, Placed)]) -> ItemRow {
        let mut item = ItemRow {
            text: row_text(cells),
            ..ItemRow::default()
        };
        let digit = |c: &Placed| c.segment.text.chars().any(|x| x.is_ascii_digit());
        let mut seen: Vec<usize> = Vec::new();
        let mut astray = false;
        for (_, cell) in cells {
            match cell.column {
                Some(i) if !seen.contains(&i) => seen.push(i),
                // Words of one description that stand apart are still its words.
                Some(i) if self.kind(Some(i)) == Some(Kind::Description) => {}
                // A unit printed under its quantity.
                Some(i) if self.kind(Some(i)) == Some(Kind::Quantity) && !digit(cell) => {}
                // Words under no heading put no figure in doubt.
                None if !digit(cell) => item.problems.push(format!(
                    "'{}' stands under no heading",
                    cell.segment.text.trim()
                )),
                _ => astray = true,
            }
        }
        let left = cells.iter().map(|(_, c)| c.segment.x0).min();
        for (_, cell) in cells {
            let Some(column) = cell.column.and_then(|i| self.columns.get(i)) else {
                continue;
            };
            let twice = cells
                .iter()
                .filter(|(_, c)| {
                    c.column == cell.column && (column.kind != Kind::Quantity || digit(c))
                })
                .count()
                > 1;
            // When a figure stands under no one column, only what stands right under its own
            // heading is read, and the person looks at the row.
            let sure = column.heads(&cell.segment) && !twice;
            if astray && !sure && column.kind != Kind::Description {
                continue;
            }
            // A row number whose heading was not read stands left of the description.
            let number = cell.segment.text.trim().chars().all(|c| c.is_ascii_digit());
            if left == Some(cell.segment.x0) && twice && number && column.kind == Kind::Description
            {
                continue;
            }
            self.take(&mut item, column.kind, &cell.segment);
            if let (Kind::Quantity, Some(unit), None) = (column.kind, &column.unit, &item.unit) {
                item.unit = Some(Cell {
                    value: unit.clone(),
                    place: Place::of(&cell.segment),
                });
            }
        }
        if astray {
            item.problems
                .push("a figure does not stand under one heading".to_owned());
            item.distrust();
        }
        if item.name.is_none() {
            item.problems.push("no description".to_owned());
        }
        let counts = |c: &&Column| c.kind == Kind::Unknown && c.unit.is_some();
        if !self.has(Kind::Quantity) && self.columns.iter().filter(counts).count() > 1 {
            item.problems.push(
                "two columns hold a quantity, and the bill does not say which the rate is for"
                    .to_owned(),
            );
        }
        if self.priced_with_tax() {
            item.problems.push(
                "the price and the amount include tax, so neither is the taxable value".to_owned(),
            );
        }
        item.settle_amount();
        item.code_in_name();
        // A discount not read, or a figure under a heading not known, may be why they differ.
        let explained = self.has(Kind::Discount)
            || self.has(Kind::DiscountPercent)
            || self.has(Kind::DiscountAmount)
            || cells
                .iter()
                .any(|(_, c)| digit(c) && self.kind(c.column) == Some(Kind::Unknown));
        item.check_product(explained);
        item.settle();
        item
    }

    /// Whether the table prints tax, so that a bare `Amount` may hold it.
    fn prints_tax(&self) -> bool {
        self.columns
            .iter()
            .any(|c| matches!(c.kind, Kind::HeadTax(_) | Kind::TotalTax))
    }

    /// Whether the only prices the table prints are said to include tax: then so do its amounts.
    fn priced_with_tax(&self) -> bool {
        self.has(Kind::WithTax) && !self.has(Kind::Price) && !self.has(Kind::Taxable)
    }

    fn has(&self, kind: Kind) -> bool {
        self.columns.iter().any(|c| c.kind == kind)
    }

    /// Whether this column is the row's value before tax.
    fn is_value(&self, kind: Kind) -> bool {
        match kind {
            Kind::Taxable => true,
            Kind::Amount => {
                !self.has(Kind::Taxable) && !self.prints_tax() && !self.priced_with_tax()
            }
            // `Total` as the only value of a table that prints no tax.
            Kind::LineTotal => {
                !self.has(Kind::Taxable)
                    && !self.has(Kind::Amount)
                    && !self.prints_tax()
                    && !self.priced_with_tax()
            }
            Kind::Serial
            | Kind::Description
            | Kind::Hsn
            | Kind::Quantity
            | Kind::Unit
            | Kind::Price
            | Kind::WithTax
            | Kind::DiscountPercent
            | Kind::DiscountAmount
            | Kind::Discount
            | Kind::GstRate
            | Kind::HeadRate
            | Kind::HeadTax(_)
            | Kind::TotalTax
            | Kind::Unknown => false,
        }
    }

    fn take(&self, item: &mut ItemRow, kind: Kind, seg: &Segment) {
        let place = Place::of(seg);
        let text = seg.text.trim();
        // A dash is how a bill prints an empty cell.
        if matches!(text, "-" | "--" | "\u{2013}" | "\u{2014}") && kind != Kind::Description {
            return;
        }
        match kind {
            Kind::Description => item.describe(Cell {
                value: text.to_owned(),
                place,
            }),
            Kind::Hsn => item.hsn = keep(parse_hsn(text), &place, &mut item.problems),
            Kind::Quantity if !text.chars().any(|c| c.is_ascii_digit()) => {
                item.unit = Some(Cell {
                    value: text.trim_end_matches('.').to_owned(),
                    place,
                });
            }
            Kind::Quantity => {
                if let Some(read) = keep(parse_quantity(text), &place, &mut item.problems) {
                    let (number, unit) = read.value;
                    item.quantity = Some(Cell {
                        value: number,
                        place: place.clone(),
                    });
                    if let Some(unit) = unit {
                        item.unit = Some(Cell { value: unit, place });
                    }
                }
            }
            Kind::Unit => {
                let word = text.trim_end_matches('.');
                if word.chars().any(|c| c.is_ascii_digit()) {
                    item.problems.push(format!("'{text}' is not a unit"));
                } else {
                    item.unit = Some(Cell {
                        value: word.to_owned(),
                        place,
                    });
                }
            }
            Kind::Price => item.rate = keep(parse_price(text), &place, &mut item.problems),
            Kind::DiscountPercent => {
                item.discount = keep(
                    parse_percent(text, true).map(percent_off),
                    &place,
                    &mut item.problems,
                );
            }
            Kind::DiscountAmount => {
                item.discount = keep(
                    parse_cell_amount(text).map(DraftDiscount::Amount),
                    &place,
                    &mut item.problems,
                );
            }
            Kind::Discount => {
                item.discount = keep(bare_discount(text), &place, &mut item.problems);
            }
            Kind::GstRate => {
                item.gst_rate = keep(parse_percent(text, true), &place, &mut item.problems);
            }
            Kind::Taxable | Kind::Amount | Kind::LineTotal if self.is_value(kind) => {
                item.amount = keep(parse_cell_amount(text), &place, &mut item.problems);
            }
            Kind::Amount if self.prints_tax() && !self.has(Kind::Taxable) => {
                item.maybe_amount = keep(parse_cell_amount(text), &place, &mut item.problems);
            }
            Kind::HeadTax(_) => item.taxes.extend(parse_cell_amount(text).ok()),
            Kind::LineTotal => item.with_tax = parse_cell_amount(text).ok(),
            Kind::Taxable
            | Kind::Amount
            | Kind::Serial
            | Kind::WithTax
            | Kind::HeadRate
            | Kind::TotalTax
            | Kind::Unknown => {}
        }
    }

    /// The figures of the item table's own total row. One figure alone beside `Total` is left to
    /// the label reader.
    pub(super) fn total_row(&self, row: &'a Row, out: &mut Tables) {
        let cells = self.cells(row);
        let figures = cells
            .iter()
            .filter(|(_, c)| c.segment.text.chars().any(|x| x.is_ascii_digit()))
            .count();
        if figures < 2 {
            return;
        }
        out.covered.extend(cells.iter().map(|(i, _)| *i));
        self.take_totals(&cells, out);
    }

    /// Some bills print the tax as rows of the item table and its total row under them. That
    /// row's value is then the bill's whole value, whatever the column is headed.
    fn total_after_tax(&self, out: &mut Tables) {
        let Some(page) = self.row(self.end).map(|r| r.page) else {
            return;
        };
        for (n, row) in self.layout.rows.iter().enumerate().skip(self.end).take(12) {
            if row.page != page || heading_at(self.layout, &self.layout.rows, n).is_some() {
                return;
            }
            if row_sort(self.layout, self.labels, row) != RowSort::Total {
                continue;
            }
            let cells = self.cells(row);
            let figure = |c: &Placed| c.segment.text.chars().any(|x| x.is_ascii_digit());
            let figures = cells.iter().filter(|(_, c)| figure(c)).count();
            let astray = cells.iter().any(|(_, c)| c.column.is_none() && figure(c));
            if figures < 2 || astray {
                return;
            }
            let value = cells
                .iter()
                .find(|(_, c)| self.kind(c.column).is_some_and(|k| self.is_value(k)));
            if let Some((i, cell)) = value {
                out.totals.push(TableTotal {
                    field: Field::PlainTotal,
                    value: parse_cell_amount(cell.segment.text.trim()),
                    segment: *i,
                });
                out.covered.extend(cells.iter().map(|(i, _)| *i));
            }
            return;
        }
    }

    fn take_totals(&self, cells: &[(usize, Placed)], out: &mut Tables) {
        let astray = cells
            .iter()
            .any(|(_, c)| c.column.is_none() && c.segment.text.chars().any(|x| x.is_ascii_digit()));
        if astray {
            return;
        }
        for (i, cell) in cells {
            let field = match self.kind(cell.column) {
                Some(Kind::Taxable) => Field::Taxable,
                Some(Kind::HeadTax(head)) => Field::Tax(head),
                Some(Kind::TotalTax) => Field::TotalTax,
                // Items: `Total` is the bill's only when nothing is added after it.
                Some(Kind::LineTotal) if self.sort == Sort::Items => Field::PlainTotal,
                Some(Kind::Amount) if self.sort == Sort::Items && self.is_value(Kind::Amount) => {
                    Field::PlainTotal
                }
                _ => continue,
            };
            out.totals.push(TableTotal {
                field,
                value: parse_cell_amount(cell.segment.text.trim()),
                segment: *i,
            });
        }
    }

    /// The tax summary: the figures of its total row, or of its only row. With several rows and
    /// no total row nothing is taken, since the reader adds nothing up.
    fn read_summary(&self, rows: &[(usize, RowSort)], out: &mut Tables) {
        let mut body: Vec<Vec<(usize, Placed)>> = Vec::new();
        let mut total = None;
        for (n, sort) in rows {
            let Some(row) = self.row(*n) else { continue };
            let cells = self.cells(row);
            let figures = cells
                .iter()
                .filter(|(_, c)| c.column.is_some() && parse_cell_amount(&c.segment.text).is_ok())
                .count();
            if figures >= 2 {
                out.covered.extend(cells.iter().map(|(i, _)| *i));
                if *sort == RowSort::Total {
                    total = Some(cells);
                } else {
                    body.push(cells);
                }
            }
        }
        match (total, body.as_slice()) {
            (Some(cells), _) => self.take_totals(&cells, out),
            (None, [only]) => self.take_totals(only, out),
            (None, _) => {}
        }
    }
}

/// A discount under a heading that says neither per cent nor amount: a cell with a per cent sign,
/// or nothing, which is nothing either way.
fn bare_discount(text: &str) -> Result<DraftDiscount, String> {
    if parse_cell_amount(text) == Ok(Paise::ZERO) {
        return Ok(DraftDiscount::Amount(Paise::ZERO));
    }
    parse_percent(text, false)
        .map(percent_off)
        .map_err(|_| format!("the discount '{text}' may be a percentage or an amount"))
}

pub(super) fn row_text(cells: &[(usize, Placed)]) -> String {
    cells
        .iter()
        .map(|(_, c)| c.segment.text.trim())
        .collect::<Vec<_>>()
        .join(" ")
}
