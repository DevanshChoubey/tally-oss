//! The heading row of a table: which column is which.

use ledgerly_model::TaxLedgerKind;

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

/// What a heading's words say the column holds.
pub(super) fn kind_of(heading: &str) -> Option<Kind> {
    let words = plain(heading);
    HEADINGS
        .iter()
        .find(|(_, names)| names.contains(&words.as_str()))
        .map(|(kind, _)| *kind)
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
    let mut out = Vec::new();
    for (_, seg) in layout.row_segments(row) {
        let apart = kind_of(&seg.text).is_none()
            && seg.pieces.len() > 1
            && seg.pieces.iter().all(|p| kind_of(&p.text).is_some());
        if apart {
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
            let taxed = matches!(
                kind_of(&u.text),
                Some(Kind::HeadTax(_) | Kind::GstRate | Kind::TotalTax)
            );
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

/// The heading that starts at `rows[at]`: its columns and how many rows it takes. `None` when
/// the row is no heading. A heading needs at least three known columns.
pub(super) fn heading_at(layout: &Layout, rows: &[Row], at: usize) -> Option<(Vec<Column>, usize)> {
    let first = rows.get(at)?;
    let mut heading = cells(layout, first);
    let known = |cells: &[Cell]| cells.iter().filter(|c| kind_of(&c.text).is_some()).count();
    if known(&heading) < 2 || heading.iter().any(|c| has_digit(&c.text)) {
        return None;
    }
    let mut taken = 1;
    for next in rows.iter().skip(at + 1).take(2) {
        let near = next.page == first.page
            && next.y - first.y <= 2 * first.height.max(next.height) * i64::try_from(taken).ok()?;
        let lower = cells(layout, next);
        let heads = !lower.is_empty()
            && lower
                .iter()
                .all(|c| !has_digit(&c.text) && (finishes(&c.text) || kind_of(&c.text).is_some()));
        if !(near && heads) {
            break;
        }
        heading = join(heading, lower);
        taken += 1;
    }
    if known(&heading) < 3 {
        return None;
    }
    let columns = heading
        .into_iter()
        .map(|c| Column {
            kind: kind_of(&c.text).unwrap_or(Kind::Unknown),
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

/// Widens each column by the cells that stand clearly under it, so that a short figure set to
/// the right of a wide column is still placed. A cell under two headings widens none, and a
/// column never grows over its neighbour's heading.
pub(super) fn widen(columns: &mut [Column], cells: &[&Segment]) {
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
    }
}
