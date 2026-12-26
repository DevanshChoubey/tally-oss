//! The heading row of a table: which column is which.

use ledgerly_model::TaxLedgerKind;

use super::labels::shape;
use super::layout::{Layout, Row, Segment};

/// What a column of a bill's table holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Serial,
    Description,
    Hsn,
    Quantity,
    Unit,
    Price,
    /// A price or value said to include tax: not a figure a draft takes.
    WithTax,
    /// A discount whose heading says per cent.
    DiscountPercent,
    /// A discount whose heading says an amount.
    DiscountAmount,
    /// A discount whose heading says neither: only a cell with a per cent sign is read.
    Discount,
    /// The row's value after discount and before tax, by name.
    Taxable,
    /// `Amount`: before tax only when the table prints no tax.
    Amount,
    /// The row's value with its tax.
    LineTotal,
    /// The whole GST rate.
    GstRate,
    /// The rate of one head.
    HeadRate,
    /// The amount of one head.
    HeadTax(TaxLedgerKind),
    /// The row's whole tax.
    TotalTax,
    /// A column the reader has no use for; its cells must not be taken for a neighbour's.
    Unknown,
}

/// A column: what it holds and the stretch of the page its heading and cells stand on.
#[derive(Debug, Clone)]
pub(super) struct Column {
    pub kind: Kind,
    /// Where the heading itself is printed.
    pub head: (i64, i64),
    pub x0: i64,
    pub x1: i64,
}

/// A heading, lower case, without punctuation, currency words and Hindi.
fn plain(heading: &str) -> String {
    let mut out = String::new();
    let spaced = heading.replace('%', " % ").replace('/', " / ");
    for word in spaced.split_whitespace() {
        let word = word
            .trim_matches(|c: char| !(c.is_alphanumeric() || c == '%' || c == '/' || c == '#'))
            .to_lowercase();
        let empty = matches!(
            word.as_str(),
            "" | "rs" | "inr" | "in" | "of" | "the" | "&" | "and"
        ) || word.chars().any(|c| matches!(c, '\u{0900}'..='\u{097F}'));
        if empty || (word == "/" && out.is_empty()) {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&word);
    }
    out.trim_end_matches([' ', '/']).to_owned()
}

const HEADINGS: &[(Kind, &[&str])] = &[
    (
        Kind::Serial,
        &[
            "sl",
            "sr",
            "sl no",
            "sr no",
            "s no",
            "s / n",
            "sno",
            "no",
            "#",
            "serial no",
            "si no",
        ],
    ),
    (
        Kind::Description,
        &[
            "description",
            "description goods",
            "description goods services",
            "description services",
            "description service",
            "description goods / services",
            "description goods or services",
            "particulars",
            "item",
            "item name",
            "item description",
            "items",
            "product",
            "product name",
            "product description",
            "name product",
            "name product / service",
            "name item",
            "goods",
            "service",
            "services",
            "service description",
        ],
    ),
    (
        Kind::Hsn,
        &[
            "hsn",
            "sac",
            "hsn / sac",
            "hsn code",
            "sac code",
            "hsn / sac code",
            "hsn no",
            "hsn sac",
            "service code",
        ],
    ),
    (
        Kind::Quantity,
        &[
            "qty",
            "quantity",
            "qty / unit",
            "qty unit",
            "billed qty",
            "total qty",
        ],
    ),
    (Kind::Unit, &["unit", "uom", "per", "units", "uqc"]),
    (
        Kind::Price,
        &[
            "rate",
            "price",
            "unit price",
            "unit rate",
            "rate / unit",
            "price / unit",
            "rate per unit",
            "rate / item",
            "basic rate",
        ],
    ),
    (
        Kind::WithTax,
        &[
            "rate incl tax",
            "rate incl",
            "price incl tax",
            "mrp",
            "rate inclusive tax",
        ],
    ),
    (
        Kind::DiscountPercent,
        &["disc %", "discount %", "dis %", "% disc", "% discount"],
    ),
    (
        Kind::DiscountAmount,
        &[
            "disc amt",
            "discount amt",
            "discount amount",
            "disc amount",
            "less discount amount",
        ],
    ),
    (
        Kind::Discount,
        &["disc", "discount", "less discount", "dis"],
    ),
    (
        Kind::Taxable,
        &[
            "taxable value",
            "taxable amount",
            "taxable",
            "taxable amt",
            "assessable value",
            "value before tax",
        ],
    ),
    (Kind::Amount, &["amount", "value", "amt", "gross amount"]),
    (
        Kind::LineTotal,
        &[
            "total",
            "line total",
            "total amount",
            "net amount",
            "amount incl tax",
            "total value",
            "total amt",
            "amount with tax",
        ],
    ),
    (
        Kind::GstRate,
        &[
            "gst %",
            "gst rate",
            "gst",
            "tax %",
            "tax rate",
            "rate tax",
            "igst %",
            "igst rate",
            "integrated tax rate",
            "gst rate %",
            "tax rate %",
            "igst rate %",
        ],
    ),
    (
        Kind::HeadRate,
        &[
            "cgst %",
            "sgst %",
            "utgst %",
            "cgst rate",
            "sgst rate",
            "utgst rate",
            "cess %",
            "cess rate",
            "central tax rate",
            "state tax rate",
            "sgst / utgst rate",
            "sgst / utgst %",
            "cgst rate %",
            "sgst rate %",
        ],
    ),
    (
        Kind::HeadTax(TaxLedgerKind::Cgst),
        &[
            "cgst",
            "cgst amt",
            "cgst amount",
            "central tax",
            "central tax amount",
        ],
    ),
    (
        Kind::HeadTax(TaxLedgerKind::Sgst),
        &[
            "sgst",
            "sgst amt",
            "sgst amount",
            "state tax",
            "state tax amount",
        ],
    ),
    (
        Kind::HeadTax(TaxLedgerKind::Utgst),
        &["utgst", "utgst amt", "utgst amount"],
    ),
    (
        Kind::HeadTax(TaxLedgerKind::Igst),
        &[
            "igst",
            "igst amt",
            "igst amount",
            "integrated tax",
            "integrated tax amount",
        ],
    ),
    (
        Kind::HeadTax(TaxLedgerKind::Cess),
        &["cess", "cess amt", "cess amount"],
    ),
    (
        Kind::TotalTax,
        &[
            "total tax",
            "total tax amount",
            "tax amount",
            "gst amount",
            "gst amt",
            "tax amt",
            "total gst",
        ],
    ),
];

/// What a heading's words say the column holds. A heading in two languages with a stroke between
/// them is known by the one that is known, when the other says nothing.
pub(super) fn kind_of(heading: &str) -> Option<Kind> {
    let named = |heading: &str| {
        let words = shape(&plain(heading));
        HEADINGS
            .iter()
            .find(|(_, names)| names.iter().any(|n| shape(n) == words))
            .map(|(kind, _)| *kind)
    };
    named(heading).or_else(|| {
        let (first, second) = heading.split_once(" / ")?;
        match (named(first), named(second)) {
            (Some(kind), None) | (None, Some(kind)) => Some(kind),
            (Some(_), Some(_)) | (None, None) => None,
        }
    })
}

/// Words that only finish a heading begun on the row above.
fn finishes(text: &str) -> bool {
    matches!(
        plain(text).as_str(),
        "" | "no"
            | "code"
            | "value"
            | "amount"
            | "amt"
            | "rate"
            | "%"
            | "per"
            | "unit"
            | "tax"
            | "goods"
            | "services"
            | "goods services"
            | "goods / services"
            | "price"
            | "sac"
            | "goods or services"
    )
}

/// A heading cell on its way to being a column.
#[derive(Debug, Clone)]
struct Cell {
    text: String,
    x0: i64,
    x1: i64,
}

impl Cell {
    fn centre(&self) -> i64 {
        i64::midpoint(self.x0, self.x1)
    }
}

/// The cells of a heading row. A segment that is no heading by itself but is one piece by piece
/// (columns set close together) is taken apart.
fn cells(layout: &Layout, row: &Row) -> Vec<Cell> {
    let mut out: Vec<Cell> = Vec::new();
    for (_, seg) in layout.row_segments(row) {
        let apart = kind_of(&seg.text).is_none()
            && seg.pieces.len() > 1
            && seg.pieces.iter().all(|p| kind_of(&p.text).is_some());
        // `GST` and `%` often come back as two texts. The sign alone heads no column.
        let sign = plain(&seg.text) == "%";
        if let (true, Some(before)) = (sign, out.last_mut())
            && seg.x0 - before.x1 <= 2 * seg.height
        {
            before.text.push_str(" %");
            before.x1 = seg.x1;
        } else if apart {
            out.extend(seg.pieces.iter().map(|p| Cell {
                text: p.text.clone(),
                x0: p.x0,
                x1: p.x1,
            }));
        } else {
            out.push(Cell {
                text: seg.text.clone(),
                x0: seg.x0,
                x1: seg.x1,
            });
        }
    }
    out
}

/// Joins a second heading row to the first: a word under a heading finishes it (`Taxable` over
/// `Value`), two or more under one heading are its columns (`CGST` over `Rate` and `Amount`).
fn join(upper: Vec<Cell>, lower: Vec<Cell>) -> Vec<Cell> {
    let mut under: Vec<Vec<Cell>> = upper.iter().map(|_| Vec::new()).collect();
    let mut own = Vec::new();
    for cell in lower {
        let nearest = upper
            .iter()
            .enumerate()
            .min_by_key(|(_, u)| (u.centre() - cell.centre()).abs());
        let home = nearest.filter(|(_, u)| {
            let overlaps = u.x1.min(cell.x1) > u.x0.max(cell.x0);
            // `Rate` and `Amount` stand to the left and right of the head centred over them.
            let taxed = matches!(kind_of(&u.text), Some(Kind::HeadTax(_) | Kind::GstRate))
                && matches!(plain(&cell.text).as_str(), "rate" | "amount" | "amt" | "%");
            overlaps || taxed
        });
        match home.and_then(|(i, _)| under.get_mut(i)) {
            Some(list) => list.push(cell),
            None => own.push(cell),
        }
    }
    let mut out = own;
    for (head, children) in upper.into_iter().zip(under) {
        if children.len() <= 1 {
            let (x0, x1) = children.first().map_or((head.x0, head.x1), |c| {
                (head.x0.min(c.x0), head.x1.max(c.x1))
            });
            let text = children
                .first()
                .map_or(head.text.clone(), |c| format!("{} {}", head.text, c.text));
            out.push(Cell { text, x0, x1 });
        } else {
            out.extend(children.into_iter().map(|c| Cell {
                text: format!("{} {}", head.text, c.text),
                x0: c.x0,
                x1: c.x1,
            }));
        }
    }
    out.sort_by_key(|c| c.x0);
    out
}

fn has_digit(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
}

/// The most rows a heading takes: words set one under the other, centred beside others.
const HEADING_ROWS: usize = 5;

/// The heading that starts at `rows[at]`: its columns and how many rows it takes. `None` when
/// the row is no heading. A heading needs at least three known columns, and every row of it holds
/// heading words only.
pub(super) fn heading_at(layout: &Layout, rows: &[Row], at: usize) -> Option<(Vec<Column>, usize)> {
    let mut heading: Vec<Cell> = Vec::new();
    let mut taken = 0;
    let mut last: Option<&Row> = None;
    for row in rows.iter().skip(at).take(HEADING_ROWS) {
        let near = last.is_none_or(|l| {
            l.page == row.page && (row.y - l.y) * 2 <= 3 * l.height.max(row.height)
        });
        let next = cells(layout, row);
        let known = next.iter().filter(|c| kind_of(&c.text).is_some()).count();
        // The first row may have columns the reader does not know; the rows under it only finish.
        let heads = if taken == 0 {
            known >= 1 && (known >= 2 || next.len() == 1)
        } else {
            next.iter()
                .all(|c| finishes(&c.text) || kind_of(&c.text).is_some())
                || (known >= 3 && heading.len() < 3)
        };
        // One heading in several may be misread with a digit in it; a row of figures has more.
        let figures = next.iter().filter(|c| has_digit(&c.text)).count();
        if !near || !heads || next.is_empty() || figures * 5 > next.len() {
            break;
        }
        heading = if taken == 0 {
            next
        } else {
            join(heading, next)
        };
        taken += 1;
        last = Some(row);
    }
    if heading
        .iter()
        .filter(|c| kind_of(&c.text).is_some())
        .count()
        < 3
    {
        return None;
    }
    let columns = heading
        .into_iter()
        .map(|c| Column {
            kind: kind_of(&c.text).unwrap_or(Kind::Unknown),
            head: (c.x0, c.x1),
            x0: c.x0,
            x1: c.x1,
        })
        .collect();
    Some((columns, taken))
}

/// Which column a stretch of the page stands under: the one it shares width with. `None` when it
/// shares width with none or with several.
pub(super) fn column_under(columns: &[Column], x0: i64, x1: i64) -> Option<usize> {
    let mut under = columns
        .iter()
        .enumerate()
        .filter(|(_, c)| c.x1.min(x1) > c.x0.max(x0));
    match (under.next(), under.next()) {
        (Some((i, _)), None) => Some(i),
        _ => None,
    }
}

/// Lets the first and last columns reach the figures set past their headings: with no heading
/// further out, a cell there can stand under no other. Eight letter heights is as far as a
/// centred heading and a figure set to the edge stand apart.
pub(super) fn reach_out(columns: &mut [Column], cells: &[Segment]) {
    let height = cells.iter().map(|c| c.height).max().unwrap_or(0);
    if let Some(first) = columns.first_mut() {
        let least = cells.iter().map(|c| c.x0).min().unwrap_or(first.x0);
        first.x0 = first.x0.min(least.max(first.x0 - 8 * height));
    }
    if let Some(last) = columns.last_mut() {
        let most = cells.iter().map(|c| c.x1).max().unwrap_or(last.x1);
        last.x1 = last.x1.max(most.min(last.x1 + 8 * height));
    }
}

impl Column {
    /// Whether a cell stands under the printed heading, not only under its widened column.
    pub(super) fn heads(&self, cell: &Segment) -> bool {
        self.head.1.min(cell.x1) > self.head.0.max(cell.x0)
    }
}

/// Widens each column by the cells that stand clearly under it, so that a short figure set to
/// the right of a wide column is still placed. A cell under two headings widens none, and a
/// column never grows over its neighbour's heading.
pub(super) fn widen(columns: &mut [Column], cells: &[Segment]) {
    let headings: Vec<(i64, i64)> = columns.iter().map(|c| (c.x0, c.x1)).collect();
    for _ in 0..3 {
        let mut grew = false;
        for cell in cells {
            let Some(i) = column_under(columns, cell.x0, cell.x1) else {
                continue;
            };
            let clear = headings
                .iter()
                .enumerate()
                .all(|(n, (x0, x1))| n == i || (*x1).min(cell.x1) <= (*x0).max(cell.x0));
            if let (true, Some(column)) = (clear, columns.get_mut(i)) {
                let (x0, x1) = (column.x0.min(cell.x0), column.x1.max(cell.x1));
                grew |= x0 < column.x0 || x1 > column.x1;
                (column.x0, column.x1) = (x0, x1);
            }
        }
        if !grew {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_in_their_ordinary_words() {
        for (text, kind) in [
            ("Description of Goods", Kind::Description),
            ("HSN/SAC", Kind::Hsn),
            ("Rate (Rs.)", Kind::Price),
            ("Taxable Value (\u{20b9})", Kind::Taxable),
            ("Disc. %", Kind::DiscountPercent),
            ("GST%", Kind::GstRate),
            ("विवरण / Particulars", Kind::Description),
            ("Sl. No.", Kind::Serial),
        ] {
            assert_eq!(kind_of(text), Some(kind), "{text}");
        }
        assert_eq!(kind_of("Batch"), None);
        assert_eq!(kind_of("Oty"), Some(Kind::Quantity));
        for (kind, names) in HEADINGS {
            for name in *names {
                assert_eq!(kind_of(name), Some(*kind), "{name}");
            }
        }
    }
}
