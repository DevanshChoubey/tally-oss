//! Which lines of an item table are one row: figures over two lines, wrapped descriptions, and
//! descriptions centred beside their figures.

use ledgerly_core::Paise;

use super::columns::{Area, Kind, kind_of, letters_missing};
use super::item::{Cell, ItemRow, Place, parse_grouped_hsn};
use super::labels::shape;
use super::table::{Placed, RowSort, Table, Tables, row_text};

impl Table<'_> {
    /// The rows of the table with the lines of one item row put together: lines that overlap in
    /// height, as when a quantity over its unit is centred beside a description of two lines, are
    /// one row, unless a column would then hold two figures.
    fn bands(&self, rows: &[(usize, RowSort)]) -> Vec<Band> {
        let mut out: Vec<Band> = Vec::new();
        for (n, sort) in rows {
            let Some(row) = self.row(*n) else { continue };
            let cells = self.cells(row);
            let heads = group_code(&row_text(&cells)).is_some();
            let joins = *sort == RowSort::Body
                && !heads
                && out.last().is_some_and(|band| {
                    let close = (row.y - band.last) * 100 < 85 * band.height.min(row.height);
                    let digit = |c: &Placed| c.segment.text.chars().any(|x| x.is_ascii_digit());
                    let clash = cells.iter().any(|(_, c)| {
                        digit(c)
                            && c.column.is_some()
                            && self.kind(c.column) != Some(Kind::Description)
                            && band
                                .cells
                                .iter()
                                .any(|(_, b)| b.column == c.column && digit(b) && !same_place(b, c))
                    });
                    band.sort == RowSort::Body && !band.heads && close && !clash
                });
            match out.last_mut() {
                Some(band) if joins => {
                    band.cells.extend(cells);
                    band.last = row.y;
                }
                _ => out.push(Band {
                    sort: *sort,
                    first: row.y,
                    last: row.y,
                    height: row.height,
                    row: *n,
                    cells,
                    heads,
                }),
            }
        }
        for band in &mut out {
            self.read_once(&mut band.cells);
            band.cells.sort_by_key(|(_, c)| {
                let name = self.kind(c.column) == Some(Kind::Description);
                (name, if name { c.segment.y } else { 0 }, c.segment.x0)
            });
        }
        out
    }

    /// Makes one of the texts an engine returned twice over one place: the longer, where the
    /// other is it with letters missing and no digit differs. Figures that differ are kept as one
    /// cell that says both, to be left out.
    fn read_once(&self, cells: &mut Vec<(usize, Placed)>) {
        let digits = |c: &Placed| -> String {
            let all = c.segment.text.chars();
            all.filter(char::is_ascii_digit).collect()
        };
        let mut kept: Vec<(usize, Placed)> = Vec::new();
        for (i, cell) in cells.drain(..) {
            let named = self.kind(cell.column) == Some(Kind::Description);
            let Some((at, old)) = kept.iter_mut().find(|(_, old)| same_place(old, &cell)) else {
                kept.push((i, cell));
                continue;
            };
            let (mine, theirs) = (digits(old), digits(&cell));
            if mine == theirs && letters_missing(&old.segment.text, &cell.segment.text) {
                if cell.segment.text.len() > old.segment.text.len() {
                    (*at, *old) = (i, cell);
                }
            } else if mine != theirs && !named {
                old.differs = Some(cell.segment.text.trim().to_owned());
            } else {
                kept.push((i, cell));
            }
        }
        *cells = kept;
    }

    /// Whether a row charges a rate on the goods above it and is none itself: a `%` stands under
    /// the unit (Tally prints it so beside a tax ledger), and no quantity or code is printed.
    fn charges_a_rate(&self, cells: &[(usize, Placed)]) -> bool {
        let rated = cells.iter().any(|(_, c)| {
            let text = c.segment.text.trim();
            let sign = text.ends_with('%') && !text.chars().any(char::is_alphabetic);
            sign && self.kind(c.column) == Some(Kind::Unit)
        });
        let sold = cells.iter().any(|(_, c)| {
            matches!(self.kind(c.column), Some(Kind::Quantity | Kind::Hsn))
                && c.segment.text.chars().any(|x| x.is_ascii_digit())
        });
        rated && !sold
    }

    pub(super) fn read_items(&self, rows: &[(usize, RowSort)], out: &mut Tables) {
        // Lines of words since the last row with figures, with their height on the page.
        let mut words: Vec<Line> = Vec::new();
        let mut above: Option<(i64, i64)> = None;
        // The code of the row that heads the group the items stand in, once one was seen.
        let mut group: Option<Group<Cell<String>>> = None;
        let coded = self.has(Kind::Hsn);
        let mut number = None;
        let before = out.items.len();
        for band in self.bands(rows) {
            let cells = &band.cells;
            if let (true, Some((_, first))) = (band.heads, cells.first()) {
                share_out(&mut words, above.take(), None, out);
                out.covered.extend(cells.iter().map(|(i, _)| *i));
                group = group_code(&row_text(cells)).map(|read| match read {
                    Group::Code(value) => Group::Code(Cell {
                        value,
                        place: Place::of(&first.segment),
                    }),
                    Group::Unread => Group::Unread,
                });
                continue;
            }
            match band.sort {
                RowSort::Body => {}
                RowSort::Between | RowSort::End | RowSort::Total => {
                    share_out(&mut words, above.take(), None, out);
                    if let (RowSort::Total, Some(row)) = (band.sort, self.row(band.row)) {
                        self.total_row(row, out);
                    }
                    continue;
                }
            }
            if self.charges_a_rate(cells) {
                share_out(&mut words, above.take(), None, out);
                out.covered.extend(cells.iter().map(|(i, _)| *i));
                out.charges.push(row_text(cells));
                continue;
            }
            if cells.iter().any(|(_, c)| self.is_figure(c)) {
                out.covered.extend(cells.iter().map(|(i, _)| *i));
                let mut item = self.item(cells);
                item.set_apart_number(number);
                number = item.number;
                if !coded {
                    head_with(&mut item, group.as_ref());
                }
                share_out(&mut words, above, Some((item, band.first)), out);
                above = Some((band.last, band.height));
                continue;
            }
            words.push(Line {
                y: band.first,
                height: band.height,
                words: self.words(cells),
                text: row_text(cells),
                segments: cells.iter().map(|(i, _)| *i).collect(),
            });
        }
        share_out(&mut words, above, None, out);
        drop_running_sum(&mut out.items, before);
        for item in &mut out.items {
            item.drop_tag_name();
        }
    }
}

/// Takes out a last row that is a figure and nothing else, when it is the sum of the rows before
/// it: Tally prints one under the goods, before the tax. Any other such figure stays to be told of.
fn drop_running_sum(items: &mut Vec<ItemRow>, before: usize) {
    let Some([rows @ .., last]) = items.get(before..) else {
        return;
    };
    let sum = rows.iter().try_fold(Paise::ZERO, |sum, row| {
        sum.checked_add(row.amount.as_ref()?.value).ok()
    });
    let bare = last.name.is_none()
        && last.hsn.is_none()
        && last.quantity.is_none()
        && last.rate.is_none()
        && last.taxes.is_empty();
    let amount = last.amount.as_ref().map(|a| a.value);
    if bare && !rows.is_empty() && amount.is_some() && amount == sum {
        items.pop();
    }
}

/// A row that heads a group of items (`HSN: 3306.10.20`) and is none itself.
enum Group<T> {
    Code(T),
    /// The row looks like one and its code cannot be read.
    Unread,
}

/// Reads such a row. Without its colon only a whole code of six digits or more makes a line of
/// words one: `Sac 25 kg` is part of a description.
fn group_code(text: &str) -> Option<Group<String>> {
    let text = text.trim();
    let pointed = text.split_once(':');
    let (label, code) = pointed.or_else(|| text.split_once(' '))?;
    let label: String = label.chars().filter(|c| c.is_alphanumeric()).collect();
    let label = shape(&label.to_lowercase());
    if !code.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let code = parse_grouped_hsn(code.trim()).ok();
    if kind_of(&label) == Some(Kind::Hsn) {
        let whole = code.as_ref().is_some_and(|c| c.len() >= 6);
        return (pointed.is_some() || whole).then(|| code.map_or(Group::Unread, Group::Code));
    }
    // `H5M:` is the label misread.
    let alike = label.len() == 3
        && label.starts_with('h')
        && label
            .chars()
            .zip("hsn".chars())
            .filter(|(a, b)| a == b)
            .count()
            >= 2;
    (alike && pointed.is_some()).then_some(Group::Unread)
}

/// Gives an item of a table with no HSN column the code of the row heading its group. It waits for
/// the person, since only its place says whose code it is.
fn head_with(item: &mut ItemRow, group: Option<&Group<Cell<String>>>) {
    if item.hsn.is_some() {
        return;
    }
    match group {
        Some(Group::Code(code)) => {
            let mut code = code.clone();
            code.place.confidence = crate::review::NEEDS_REVIEW_PERMILLE;
            item.hsn = Some(code);
        }
        Some(Group::Unread) => item
            .problems
            .push("no HSN: the row that heads this group was not read".to_owned()),
        None => {}
    }
}

/// Whether two texts are printed over nearly the same place.
fn same_place(a: &Placed, b: &Placed) -> bool {
    Area::of(&a.segment).mostly_on(Area::of(&b.segment))
}

/// The lines of a table that are one row of it.
struct Band {
    sort: RowSort,
    /// The heights of its first and last line on the page.
    first: i64,
    last: i64,
    height: i64,
    /// Its first row in the layout.
    row: usize,
    cells: Vec<(usize, Placed)>,
    /// Whether it is a row that heads a group of items, and so no item.
    heads: bool,
}

/// A line of a table with no figure in it.
struct Line {
    y: i64,
    height: i64,
    /// Its words, when they stand under the description and nothing else does.
    words: Option<Cell<String>>,
    text: String,
    segments: Vec<usize>,
}

/// Gives the lines of words between two rows with figures to the row they belong to, then adds
/// the next row. A wrapped description runs on under its row, or stands around it when the
/// figures are centred beside it, so the widest gap parts the two rows. When no gap is clearly
/// the widest, the words go to the row above, as a description that runs on, and both rows'
/// descriptions wait for the person.
fn share_out(
    lines: &mut Vec<Line>,
    above: Option<(i64, i64)>,
    next: Option<(ItemRow, i64)>,
    out: &mut Tables,
) {
    let lines = std::mem::take(lines);
    let mut heights: Vec<i64> = above.iter().map(|(y, _)| *y).collect();
    heights.extend(lines.iter().map(|l| l.y));
    heights.extend(next.iter().map(|(_, y)| *y));
    let gaps: Vec<i64> = heights
        .windows(2)
        .map(|w| w.iter().rev().copied().reduce(|a, b| a - b).unwrap_or(0))
        .collect();
    let mut unsure = false;
    // How many of the lines go to the row above.
    let up = match (above, &next) {
        (None, _) => 0,
        (Some((_, height)), None) => {
            // Nothing follows: the lines set close under the row, one after the other.
            lines
                .iter()
                .zip(&gaps)
                .take_while(|(l, gap)| **gap * 5 <= 9 * height.max(l.height))
                .count()
        }
        (Some(_), Some(_)) => {
            let widest = gaps.iter().copied().max().unwrap_or(0);
            let at = gaps.iter().position(|g| *g == widest).unwrap_or(0);
            let clear = gaps
                .iter()
                .enumerate()
                .all(|(i, g)| i == at || g * 5 <= widest * 4);
            unsure = !clear && !lines.is_empty();
            if clear { at } else { lines.len() }
        }
    };
    let follows = next.is_some();
    let mut lead: Vec<Cell<String>> = Vec::new();
    for (n, line) in lines.into_iter().enumerate() {
        if n < up {
            let Some(item) = out.items.last_mut() else {
                continue;
            };
            match line.words {
                Some(words) => item.go_on_with(words),
                None => item
                    .problems
                    .push(format!("'{}' under the row was not read", line.text)),
            }
            if unsure {
                item.doubt_name();
            }
        } else if follows {
            lead.extend(line.words);
        } else {
            // Words after the table's last row are no part of it.
            continue;
        }
        out.covered.extend(line.segments);
    }
    if let Some((mut item, _)) = next {
        for words in lead.into_iter().rev() {
            item.lead_with(words);
        }
        if unsure {
            item.doubt_name();
        }
        out.items.push(item);
    }
}
