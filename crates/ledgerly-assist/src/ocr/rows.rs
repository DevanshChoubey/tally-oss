//! Which lines of an item table are one row: figures over two lines, wrapped descriptions, and
//! descriptions centred beside their figures.

use super::columns::Kind;
use super::item::{Cell, ItemRow};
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
            let joins = *sort == RowSort::Body
                && out.last().is_some_and(|band| {
                    let close = (row.y - band.last) * 100 < 85 * band.height.min(row.height);
                    let digit = |c: &Placed| c.segment.text.chars().any(|x| x.is_ascii_digit());
                    let clash = cells.iter().any(|(_, c)| {
                        digit(c)
                            && self.kind(c.column) != Some(Kind::Description)
                            && band
                                .cells
                                .iter()
                                .any(|(_, b)| b.column == c.column && digit(b))
                    });
                    band.sort == RowSort::Body && close && !clash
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
                }),
            }
        }
        for band in &mut out {
            band.cells.sort_by_key(|(_, c)| {
                let name = self.kind(c.column) == Some(Kind::Description);
                (name, if name { c.segment.y } else { 0 }, c.segment.x0)
            });
        }
        out
    }

    pub(super) fn read_items(&self, rows: &[(usize, RowSort)], out: &mut Tables) {
        // Lines of words since the last row with figures, with their height on the page.
        let mut words: Vec<Line> = Vec::new();
        let mut above: Option<(i64, i64)> = None;
        for band in self.bands(rows) {
            let cells = &band.cells;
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
            if cells.iter().any(|(_, c)| self.is_figure(c)) {
                out.covered.extend(cells.iter().map(|(i, _)| *i));
                let item = self.item(cells);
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
    }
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
