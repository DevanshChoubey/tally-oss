//! Letters to a party: a statement of account, a payment reminder, a balance confirmation.
//!
//! A letter is the company's name and address, the title and its date line, the party's name and
//! address, then paragraphs, tables and signature lines in the order given. Every text, each
//! figure included, comes ready from the caller: nothing is computed here. A figure column is as
//! wide as its widest figure, so a figure is never broken across two lines; the text columns
//! share what is left. A table that runs over the page repeats its heading.
//!
//! The layout is this project's own. It uses A4, the only paper on which the widest statement
//! (three figure columns) was laid out.

use crate::pdf::{
    LetterPart, PrintedDocument, letter_line_height, letter_table_width, letter_width, render_parts,
};
use crate::template::PrintError;

/// How a column of a letter's table is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LetterColumn {
    /// Text against the left edge, sharing the width the other columns leave.
    Text,
    /// As [`LetterColumn::Text`], with twice the width of one.
    Wide,
    /// Text against the left edge, as wide as its widest cell (a date).
    Narrow,
    /// Against the right edge, as wide as its widest cell (a figure).
    Figure,
}

/// One row of a letter's table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LetterRow {
    /// One cell per heading; an empty cell is `""`.
    pub cells: Vec<String>,
    /// Printed bold (an opening, total or closing line).
    pub bold: bool,
}

/// A table in a letter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LetterTable {
    /// The column headings.
    pub headings: Vec<String>,
    /// How each column is laid out, one entry per heading.
    pub columns: Vec<LetterColumn>,
    /// The rows, in print order.
    pub rows: Vec<LetterRow>,
}

/// One part of a letter's body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LetterBlock {
    /// Text; its line breaks and blank lines are kept.
    Text(String),
    /// Bold text.
    Heading(String),
    /// A table.
    Table(LetterTable),
    /// Lines that stay on one page together, such as a signature.
    Together(Vec<String>),
}

/// A letter to print.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Letter {
    /// The company's name.
    pub company: String,
    /// The lines under it: address, GSTIN, PAN.
    pub company_lines: Vec<String>,
    /// The letter's title, such as "Statement of Account".
    pub title: String,
    /// The period or date it is for.
    pub date_line: String,
    /// Who it is to: the party's name, then its address lines.
    pub to: Vec<String>,
    /// The body, in order.
    pub body: Vec<LetterBlock>,
}

/// Space between the parts of a letter, in points.
const GAP: i32 = 10;

/// Adds `text` line by line; a blank line is an empty line's height.
fn push_text<'a>(parts: &mut Vec<LetterPart<'a>>, text: &'a str, bold: bool) {
    for line in text.lines() {
        if line.trim().is_empty() {
            parts.push(LetterPart::Gap(letter_line_height()));
        } else {
            parts.push(LetterPart::Text { text: line, bold });
        }
    }
}

/// The width of each column of `table`, in points; they add up to the letter's width.
fn widths(table: &LetterTable) -> Result<Vec<i32>, PrintError> {
    let count = table.headings.len();
    if table.columns.len() != count || table.rows.iter().any(|r| r.cells.len() != count) {
        return Err(PrintError::Render {
            reason: "a letter's table has a different number of cells than headings".to_owned(),
        });
    }
    let own = |n: usize| {
        table
            .rows
            .iter()
            .filter_map(|r| r.cells.get(n))
            .chain(table.headings.get(n))
            .map(|c| letter_table_width(c))
            .fold(0_i32, i32::max)
    };
    let fixed: Vec<Option<i32>> = table
        .columns
        .iter()
        .enumerate()
        .map(|(n, c)| match c {
            LetterColumn::Text | LetterColumn::Wide => None,
            LetterColumn::Narrow | LetterColumn::Figure => Some(own(n)),
        })
        .collect();
    let shares = |c: &LetterColumn| match c {
        LetterColumn::Text => 1_i32,
        LetterColumn::Wide => 2,
        LetterColumn::Narrow | LetterColumn::Figure => 0,
    };
    let texts = table
        .columns
        .iter()
        .map(shares)
        .fold(0_i32, i32::saturating_add);
    let used = fixed
        .iter()
        .flatten()
        .fold(0_i32, |a, w| a.saturating_add(*w));
    let left = letter_width().saturating_sub(used);
    // The text columns need room for a few letters each; amounts that take it cannot be printed
    // whole on this paper.
    let share = left / texts.max(1);
    if left < 0 || (texts > 0 && share < MIN_TEXT) {
        return Err(PrintError::Unsupported {
            reason: "the amounts are too wide to print side by side on A4".to_owned(),
        });
    }
    Ok(fixed
        .into_iter()
        .zip(&table.columns)
        .map(|(w, c)| w.unwrap_or_else(|| share.saturating_mul(shares(c))))
        .collect())
}

/// The least width of a text column, in points.
const MIN_TEXT: i32 = 24;

/// A table's columns and rows in the form the page takes.
struct Laid {
    widths: Vec<i32>,
    right: Vec<bool>,
    rows: Vec<Vec<String>>,
    bold: Vec<bool>,
}

/// Renders `letter` on A4, with "Page n of N" at the foot of each page.
///
/// # Errors
/// [`PrintError::Unsupported`] for a character no built-in font has, or for amounts too wide to
/// print side by side; [`PrintError::Render`] when a table's rows, columns and headings differ in
/// number, so a figure is never printed under the wrong heading.
pub fn render_letter(letter: &Letter) -> Result<PrintedDocument, PrintError> {
    let mut laid = Vec::new();
    for block in &letter.body {
        if let LetterBlock::Table(table) = block {
            laid.push(Laid {
                widths: widths(table)?,
                right: table
                    .columns
                    .iter()
                    .map(|c| *c == LetterColumn::Figure)
                    .collect(),
                rows: table.rows.iter().map(|r| r.cells.clone()).collect(),
                bold: table.rows.iter().map(|r| r.bold).collect(),
            });
        }
    }
    let mut tables = laid.iter();
    let mut parts = Vec::new();
    push_text(&mut parts, &letter.company, true);
    for line in &letter.company_lines {
        push_text(&mut parts, line, false);
    }
    parts.push(LetterPart::Gap(GAP));
    push_text(&mut parts, &letter.title, true);
    push_text(&mut parts, &letter.date_line, false);
    parts.push(LetterPart::Gap(GAP));
    for (n, line) in letter.to.iter().enumerate() {
        push_text(&mut parts, line, n == 0);
    }
    for block in &letter.body {
        parts.push(LetterPart::Gap(GAP));
        match block {
            LetterBlock::Text(text) => push_text(&mut parts, text, false),
            LetterBlock::Heading(text) => {
                // A heading stays with the first lines under it.
                parts.push(LetterPart::Keep(letter_line_height().saturating_mul(4)));
                push_text(&mut parts, text, true);
            }
            LetterBlock::Table(table) => {
                if let Some(laid) = tables.next() {
                    parts.push(LetterPart::Table {
                        headings: &table.headings,
                        widths: &laid.widths,
                        right: &laid.right,
                        rows: &laid.rows,
                        bold: &laid.bold,
                    });
                }
            }
            LetterBlock::Together(lines) => {
                let count = i32::try_from(lines.len()).unwrap_or(i32::MAX);
                parts.push(LetterPart::Keep(letter_line_height().saturating_mul(count)));
                for line in lines {
                    if line.is_empty() {
                        parts.push(LetterPart::Gap(letter_line_height()));
                    } else {
                        push_text(&mut parts, line, false);
                    }
                }
            }
        }
    }
    render_parts(&parts)
}
