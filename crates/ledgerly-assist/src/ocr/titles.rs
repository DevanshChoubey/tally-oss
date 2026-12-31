//! Telling a document's title from a heading of its table: a credit note, debit note, proforma,
//! quotation or estimate is refused, and a tax invoice that only heads a column or a small table
//! with `Credit Note` is read without that table.

use ledgerly_core::Unsupported;

use super::columns;
use super::layout::{self, Layout};
use super::{OcrLine, RejectedField};
use crate::seam::AssistError;

/// Titles that mean the document is not a supplier's tax invoice: the words, and the name given.
const UNSUPPORTED_HEADINGS: [(&[&str], &str); 6] = [
    (&["credit", "note"], "credit note"),
    (&["debit", "note"], "debit note"),
    (&["proforma"], "proforma"),
    (&["pro", "forma"], "proforma"),
    (&["quotation"], "quotation"),
    (&["estimate"], "estimate"),
];

/// A title of which OCR lost a letter. It counts only with nothing but a title's words after it.
const CUT_HEADINGS: [(&[&str], &str); 4] = [
    (&["credit", "not"], "credit note"),
    (&["redit", "note"], "credit note"),
    (&["debit", "not"], "debit note"),
    (&["ebit", "note"], "debit note"),
];

/// Words that may stand before a title's own (`GST Credit Note`, `Sales Return / Credit Note`).
const BEFORE_TITLE: [&str; 10] = [
    "gst",
    "tax",
    "original",
    "duplicate",
    "revised",
    "supplementary",
    "commercial",
    "sales",
    "purchase",
    "return",
];

/// Words that say which copy of a document this is.
const COPY_WORDS: [&str; 8] = [
    "original",
    "duplicate",
    "triplicate",
    "copy",
    "for",
    "recipient",
    "transporter",
    "supplier",
];

/// Words of a column's heading that may follow `Credit Note` in one.
const COLUMN_WORDS: [&str; 11] = [
    "no",
    "number",
    "num",
    "date",
    "dt",
    "amt",
    "amount",
    "value",
    "particulars",
    "rs",
    "inr",
];

/// The farthest a row of a small table stands under the one before, in heights of its heading.
const ROW_GAP: i64 = 4;

fn words_of(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// The unsupported title a text begins with, and the words after it.
fn title_in(words: &[String]) -> Option<(&'static str, &[String])> {
    let is_note = |w: &String| w == "credit" || w == "debit";
    let mut rest = words;
    loop {
        match rest {
            [first, tail @ ..] if BEFORE_TITLE.contains(&first.as_str()) => rest = tail,
            // `Credit / Debit Note`.
            [first, tail @ ..] if is_note(first) && tail.first().is_some_and(is_note) => {
                rest = tail;
            }
            _ => break,
        }
    }
    let after = |heading: &[&str]| {
        let (start, after) = rest.split_at_checked(heading.len())?;
        start.iter().eq(heading.iter()).then_some(after)
    };
    let whole = UNSUPPORTED_HEADINGS
        .iter()
        .find_map(|(heading, name)| after(heading).map(|a| (*name, a)));
    whole.or_else(|| {
        let title_word =
            |w: &String| COPY_WORDS.contains(&w.as_str()) || BEFORE_TITLE.contains(&w.as_str());
        CUT_HEADINGS.iter().find_map(|(heading, name)| {
            after(heading)
                .filter(|a| a.iter().all(title_word))
                .map(|a| (*name, a))
        })
    })
}

fn unsupported(name: &str) -> AssistError {
    AssistError::Unsupported(Unsupported {
        what: format!("reading a document headed '{name}'"),
        reason: "only a supplier's tax invoice is read into a purchase draft; enter this document \
                 in the voucher form"
            .to_owned(),
    })
}

/// Whether a text could head a column of a table.
fn heads_column(text: &str) -> bool {
    let words = words_of(text);
    columns::kind_of(text).is_some()
        || !words.is_empty() && words.iter().all(|w| COLUMN_WORDS.contains(&w.as_str()))
}

/// Whether this row prints `Tax Invoice` as the page's title: by itself, or with which copy it is.
fn titles_tax_invoice(layout: &Layout, row: &layout::Row) -> bool {
    let is_title = |text: &str| {
        let words = words_of(text);
        let own = words
            .iter()
            .filter(|w| *w != "gst" && !COPY_WORDS.contains(&w.as_str()));
        match own.collect::<Vec<_>>().as_slice() {
            // The `T` of a title is often misread (`lax Invoice`); no other word ends so.
            [tax, invoice] => tax.len() == 3 && tax.ends_with("ax") && *invoice == "invoice",
            _ => false,
        }
    };
    layout.row_segments(row).any(|(_, s)| is_title(&s.text))
        && !layout.row_segments(row).any(|(_, s)| heads_column(&s.text))
}

/// Whether `Credit Note`, found in segment `at` of row `n` with `after` following it, is plainly
/// the heading of a column on a tax invoice: more column words follow it, its row is a row of
/// headings with no figure or colon, and the page's title `Tax Invoice` stands above. Anything less
/// is not clear, and the document is refused.
fn is_column_heading(layout: &Layout, n: usize, at: usize, after: &[String]) -> bool {
    let Some(row) = layout.rows.get(n) else {
        return false;
    };
    let column_words = after.iter().all(|w| COLUMN_WORDS.contains(&w.as_str()));
    if after.is_empty() || !column_words || layout.unsure_pages.contains(&row.page) {
        return false;
    }
    let figured = |text: &str| text.contains(|c: char| c == ':' || c.is_ascii_digit());
    if layout
        .row_segments(row)
        .any(|(_, s)| !s.placed || figured(&s.text))
    {
        return false;
    }
    let beside = layout
        .row_segments(row)
        .filter(|(i, s)| *i != at && heads_column(&s.text))
        .count();
    // The first word after `Credit Note` completes its own heading.
    let headings = beside + after.len().saturating_sub(1);
    headings >= 2
        && layout
            .rows
            .iter()
            .take(n)
            .any(|above| titles_tax_invoice(layout, above))
}

/// Whether `proforma` or its like, found in row `n`, is a word of a sentence, on a page titled
/// `Tax Invoice` above: `Please refer to the quote and/or proforma invoice for details`. A title's
/// row holds few words but a title's own.
fn is_in_a_sentence(layout: &Layout, n: usize) -> bool {
    let Some(row) = layout.rows.get(n) else {
        return false;
    };
    let words = layout
        .row_segments(row)
        .flat_map(|(_, s)| words_of(&s.text));
    let running = words
        .filter(|w| w.chars().all(char::is_alphabetic))
        .filter(|w| !COPY_WORDS.contains(&w.as_str()) && !BEFORE_TITLE.contains(&w.as_str()))
        .filter(|w| {
            !matches!(
                w.as_str(),
                "invoice" | "proforma" | "quotation" | "estimate"
            )
        })
        .count();
    let above = layout.rows.iter().take(n).filter(|r| r.page == row.page);
    running >= 5
        && above
            .into_iter()
            .any(|above| titles_tax_invoice(layout, above))
}

/// Refuses a document titled as something other than a tax invoice. Returns the rows at which a
/// small table of credit or debit notes starts.
fn check_titles(layout: &Layout) -> Result<Vec<usize>, AssistError> {
    let mut tables = Vec::new();
    for (n, row) in layout.rows.iter().enumerate() {
        for (at, segment) in layout.row_segments(row) {
            // From each piece on: a heading may be joined to the one before it.
            for from in 0..segment.pieces.len() {
                let text: Vec<&str> = segment
                    .pieces
                    .iter()
                    .skip(from)
                    .map(|p| p.text.as_str())
                    .collect();
                let words = words_of(&text.join(" "));
                let Some((name, after)) = title_in(&words) else {
                    continue;
                };
                let note = matches!(name, "credit note" | "debit note");
                if !note && is_in_a_sentence(layout, n) {
                    continue;
                }
                if !note || !is_column_heading(layout, n, at, after) {
                    return Err(unsupported(name));
                }
                // Notes listed by number or date: a table of its own.
                let listed = after
                    .first()
                    .is_some_and(|w| matches!(w.as_str(), "no" | "number" | "num" | "date" | "dt"));
                if listed {
                    tables.push(n);
                }
            }
        }
        check_cut_row(layout, row)?;
    }
    Ok(tables)
}

/// A title cut into pieces that stand apart (`CREDIT` and `NOTE`): refused when the row holds
/// nothing but a title's words.
fn check_cut_row(layout: &Layout, row: &layout::Row) -> Result<(), AssistError> {
    let texts: Vec<&str> = layout
        .row_segments(row)
        .map(|(_, s)| s.text.as_str())
        .collect();
    let words = words_of(&texts.join(" "));
    let title_word = |w: &String| {
        matches!(w.as_str(), "credit" | "debit" | "note" | "pro" | "forma")
            || BEFORE_TITLE.contains(&w.as_str())
            || COPY_WORDS.contains(&w.as_str())
    };
    match title_in(&words) {
        Some((name, _)) if words.iter().all(title_word) => Err(unsupported(name)),
        _ => Ok(()),
    }
}

/// The text of a small table of notes, from its heading row down to the first wide gap: the boxes
/// of the segments under the heading, and what is said of them.
fn note_table(layout: &Layout, start: usize) -> (Vec<(u32, [u32; 4])>, Option<RejectedField>) {
    let Some(head) = layout.rows.get(start) else {
        return (Vec::new(), None);
    };
    let left = layout.row_segments(head).map(|(_, s)| s.x0).min();
    let right = layout.row_segments(head).map(|(_, s)| s.x1).max();
    let (Some(left), Some(right)) = (left, right) else {
        return (Vec::new(), None);
    };
    let text: Vec<&str> = layout
        .row_segments(head)
        .map(|(_, s)| s.text.as_str())
        .collect();
    let said = RejectedField {
        field: "credit_note_table".to_owned(),
        text: text.join(" "),
        reason: "a table of credit or debit notes; it and what stands close under it were not read"
            .to_owned(),
    };
    let mut boxes = Vec::new();
    let mut last = head.y;
    for row in layout.rows.iter().skip(start) {
        if row.page != head.page || row.y - last > ROW_GAP * head.height {
            break;
        }
        last = row.y;
        boxes.extend(
            layout
                .row_segments(row)
                .filter(|(_, s)| s.x1 > left && s.x0 < right)
                .map(|(_, s)| (s.page, s.bbox)),
        );
    }
    (boxes, Some(said))
}

/// The layout of what is to be read: the document refused by its title, or its lines laid out
/// without any small table of credit or debit notes.
pub(super) fn document(lines: &[OcrLine]) -> Result<(Layout, Vec<RejectedField>), AssistError> {
    let layout = Layout::new(lines);
    let tables = check_titles(&layout)?;
    if tables.is_empty() {
        return Ok((layout, Vec::new()));
    }
    let mut boxes = Vec::new();
    let mut said = Vec::new();
    for start in tables {
        let (mut found, reason) = note_table(&layout, start);
        boxes.append(&mut found);
        said.extend(reason);
    }
    let inside = |line: &OcrLine| {
        let [x, y, w, h] = line.bbox.map(u64::from);
        boxes.iter().any(|(page, b)| {
            let [bx, by, bw, bh] = b.map(u64::from);
            *page == line.page && x >= bx && y >= by && x + w <= bx + bw && y + h <= by + bh
        })
    };
    let kept: Vec<OcrLine> = lines.iter().filter(|l| !inside(l)).cloned().collect();
    Ok((Layout::new(&kept), said))
}
