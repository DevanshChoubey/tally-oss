//! Every report without a look of its own, drawn to the mock's `table.t` lines
//! (`design/mock-v2/index.html` lines 148-158; the ledger drill state at about line 1600 draws a
//! register this way): a heading line, one line per row and a total line, in a card.
//!
//! The rows scroll between the heading and the total, and only the rows in view are laid out, so
//! a long register costs only what is on screen (spec 8). The screen moves figures into cells and
//! never computes one.

use egui::{Frame, Rect, Role, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use ledgerly_core::DrCr;

use super::text::{amount_on_side, cell_text};
use super::{TableEvents, ViewCell, ViewKey, ViewReport, ViewRow, ViewRowKind};
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_META, border_width, shadow_1};
use crate::ui::badge::{BadgeKind, badge_width, paint_badge};
use crate::ui::table::{self, CellPlace, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT, T_TOTAL_HEIGHT};
use crate::ui::{a11y, bold_font, kind, tokens};

/// Heading of the label column.
const LABEL_HEADING: &str = "Particulars";
/// The engine's title of the Cheque Register (`ledgerly-reports/src/cheque_register.rs`).
const CHEQUE_REGISTER_TITLE: &str = "Cheque Register";
/// The forex statement's columns that the engine writes as text but the mock right-aligns
/// (`ledgerly-reports/src/forex.rs`, index.html `forex.default`).
const FOREX_FIGURES: [&str; 3] = ["Forex Amount", "Rate of Exchange", "Forex Rate"];
/// Heading of the label column of the group ledgers report (index.html:1600, "Ledger or group").
const GROUP_LABEL_HEADING: &str = "Ledger or group";
/// Heading of the audit log's label column (index.html `audit.default`).
const AUDIT_LABEL: &str = "Seq";
/// Width a figure column takes when there is room (the table's earlier width).
const FIGURE_WIDTH: f32 = 170.0;
/// Width a count column of the Cheque Register takes when there is room, so the bank's name keeps
/// the rest (index.html `cheque-register.default`).
const COUNT_WIDTH: f32 = 130.0;
/// The narrowest a figure column gets on a narrow window.
const FIGURE_MIN: f32 = 90.0;
/// The narrowest the label and each text column get before the figure columns give way.
const FILL_MIN: f32 = 120.0;

/// How a column's cells sit in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKind {
    /// Text and dates: left-aligned, sharing the width left over with the label (`td`).
    Text,
    /// Amounts and quantities: right-aligned in a fixed width (`td.num`).
    Figure,
}

/// The heading of the label column: the group ledgers report (its first column is the GSTIN)
/// lists ledgers and groups, every other report lists particulars.
#[must_use]
pub fn label_heading(report: &ViewReport) -> &'static str {
    let columns = &report.columns;
    if columns.first().is_some_and(|c| c == "GSTIN") {
        GROUP_LABEL_HEADING
    } else if report.title == "Balance Sheet" && columns.first().is_some_and(|c| c != "Liabilities")
    {
        // `balance-sheet.monthly`: the months under "Equity and liabilities".
        super::mock::SHEET_LIABILITIES
    } else if columns.first().is_some_and(|c| c == super::mock::TB_GROUP)
        || super::mock::is_paired(columns)
    {
        // index.html `trial-balance.default`: Ledger, Group, Debit, Credit.
        "Ledger"
    } else if columns.first().is_some_and(|c| c == "Date") && columns.iter().any(|c| c == "User") {
        // `audit.default`: Seq, Date, Time, User, Action, Object (see `mock::audit_log`).
        AUDIT_LABEL
    } else if columns.iter().any(|c| c == "Open Dr") {
        // `outstanding.receivables`: Customer, Bill, Bill date, Due, Open, Overdue.
        "Customer"
    } else if columns.iter().any(|c| c == "Open Cr") {
        "Supplier"
    } else if report.title == "Batch Summary" {
        // `batch-summary.default`: Item, Quantity, Unit, Rate, Value; batches under their item.
        "Item"
    } else if columns
        .first()
        .is_some_and(|c| c == super::mock::GODOWN_QTY)
    {
        // `godown-summary.default`: Godown, Quantity, Unit, Rate, Value.
        "Godown"
    } else if columns.iter().any(|c| c == super::mock::VALUE_HEADING) {
        // `stock-summary.default`: Item, HSN, Quantity, Unit, Value.
        "Item"
    } else {
        LABEL_HEADING
    }
}

/// The kind of each column, read from its first cell that is neither empty nor unsupported (the
/// rows first, then the totals). A column with no such cell is a figure column.
#[must_use]
pub fn column_kinds(report: &ViewReport) -> Vec<ColumnKind> {
    (0..report.columns.len())
        .map(|i| {
            // The overdue column holds words ("31-60 days") but sits at the right like a figure
            // (index.html `outstanding.receivables`).
            if report
                .columns
                .get(i)
                .is_some_and(|c| c == "Overdue" || c == super::mock::AGE)
            {
                return ColumnKind::Figure;
            }
            // The Cheque Register's counts are words to the engine but figures in the mock
            // (index.html `cheque-register.default`: every count column is `num`).
            if report.title == CHEQUE_REGISTER_TITLE {
                return ColumnKind::Figure;
            }
            // The Auto Column balance sheet's figures are written as its sections write them
            // (`mock::balance_sheet_months`), but sit at the right like figures.
            if label_heading(report) == super::mock::SHEET_LIABILITIES {
                return ColumnKind::Figure;
            }
            // The audit log is words and dates throughout: a column of its with nothing in it yet
            // is no column of figures (round s110).
            if label_heading(report) == AUDIT_LABEL {
                return ColumnKind::Text;
            }
            // The forex statement's foreign amounts and rates are words to the engine but
            // figures in the mock (index.html `forex.default`: each is `num`).
            if report
                .columns
                .get(i)
                .is_some_and(|c| FOREX_FIGURES.contains(&c.as_str()))
            {
                return ColumnKind::Figure;
            }
            report
                .rows
                .iter()
                .filter_map(|row| row.cells.get(i))
                .chain(report.totals.get(i))
                .find_map(kind_of)
                .unwrap_or(ColumnKind::Figure)
        })
        .collect()
}

/// The kind a cell says its column is, if it says.
fn kind_of(cell: &ViewCell) -> Option<ColumnKind> {
    match cell {
        ViewCell::Amount(_)
        | ViewCell::Signed(_)
        | ViewCell::Qty(_)
        | ViewCell::Provisional { .. } => Some(ColumnKind::Figure),
        ViewCell::Date(_) => Some(ColumnKind::Text),
        ViewCell::Text(text) => (!text.trim().is_empty()).then_some(ColumnKind::Text),
        ViewCell::Empty | ViewCell::Unsupported(_) => None,
    }
}

/// The left and right of the label column and then of each column, in points from the line's
/// left, for a line `width` wide. Figure columns are 170 points wide, narrowing to 90 so the
/// label and each text column keep 120; the label and the text columns share the rest equally.
#[must_use]
pub fn column_spans(width: f32, kinds: &[ColumnKind]) -> Vec<(f32, f32)> {
    let mut all = Vec::with_capacity(kinds.len() + 1);
    all.push(ColumnKind::Text);
    all.extend_from_slice(kinds);
    ordered_spans(width, &all, FIGURE_WIDTH, &[], &[], FILL_MIN)
}

/// The left and right of each place in a line `width` wide, in the order given (the label's
/// place is a text place wherever it sits). Sized as [`column_spans`] says.
/// `widest` caps a figure column ([`FIGURE_WIDTH`] but for the Cheque Register's counts).
/// `letters` is how long each place's text is: the text places share their room in that
/// proportion, as a browser lays out a table, so the free space goes to the names that need it
/// (UX review F-17). Without it they share equally.
/// `fill_min` is the least room each text place keeps before the figures take the rest:
/// [`FILL_MIN`], or [`WIDE_LABEL`] in a table that scrolls sideways (round s44).
/// `needs` is the width each place's text takes whole; see [`text_widths`].
fn ordered_spans(
    width: f32,
    kinds: &[ColumnKind],
    widest: f32,
    letters: &[f32],
    needs: &[f32],
    fill_min: f32,
) -> Vec<(f32, f32)> {
    let figures = kinds.iter().filter(|k| **k == ColumnKind::Figure).count();
    let fills = kinds.len() - figures;
    let figure = if figures == 0 {
        0.0
    } else {
        ((width - fill_min * f32_of(fills)) / f32_of(figures))
            .clamp(FIGURE_MIN, widest.max(FIGURE_MIN))
    };
    let room = (width - figure * f32_of(figures)).max(0.0);
    let texts = text_widths(kinds, room, letters, needs);
    let mut x = 0.0;
    kinds
        .iter()
        .enumerate()
        .map(|(at, kind)| {
            let w = match kind {
                ColumnKind::Text => texts.get(at).copied().unwrap_or(0.0),
                ColumnKind::Figure => figure,
            };
            let s = (x, x + w);
            x += w;
            s
        })
        .collect()
}

/// The width of each text place (0 for a figure): `room` shared as `letters` say, then a place
/// whose own text would be cut takes what it `needs` from those that have more than they need
/// (round s110: the audit log cut its dates to "30 ..." beside a wide empty column). Where all of
/// them cannot have what they need, the short ones (a number, a date, a time, a code) come first:
/// a name or a sentence can be cut and still be told. Where even they do not fit, the shares stay.
fn text_widths(kinds: &[ColumnKind], room: f32, letters: &[f32], needs: &[f32]) -> Vec<f32> {
    let of = |list: &[f32], at: usize, other: f32| list.get(at).copied().unwrap_or(other);
    let texts = || {
        kinds
            .iter()
            .enumerate()
            .map(|(at, kind)| (at, *kind == ColumnKind::Text))
    };
    let all: f32 = texts()
        .filter(|(_, text)| *text)
        .map(|(at, _)| of(letters, at, 1.0))
        .sum();
    let mut widths: Vec<f32> = texts()
        .map(|(at, text)| {
            if text {
                room * of(letters, at, 1.0) / all.max(f32::MIN_POSITIVE)
            } else {
                0.0
            }
        })
        .collect();
    let gap = |at: usize, width: f32| of(needs, at, 0.0) - width;
    let both = |widths: &[f32]| {
        texts()
            .filter(|(_, text)| *text)
            .map(|(at, _)| gap(at, of(widths, at, 0.0)))
            .fold((0.0_f32, 0.0_f32), |(short, spare), g| {
                (short + g.max(0.0), spare + (-g).max(0.0))
            })
    };
    let (short, spare) = both(&widths);
    if short > 0.0 && spare >= short {
        for ((at, text), width) in texts().zip(widths.iter_mut()) {
            let g = gap(at, *width);
            if text {
                *width += if g > 0.0 { g } else { g * short / spare };
            }
        }
    } else if short > 0.0 {
        short_texts_first(kinds, room, letters, needs, &mut widths);
    }
    widths
}

/// Gives every short text (one that needs less than [`SHORT_TEXT`]) what it needs, and shares the
/// rest of `room` among the long ones as `letters` say. Leaves `widths` as they are when that would
/// leave a long one less than [`LONG_LEAST`], or when there is no long one to take from.
fn short_texts_first(
    kinds: &[ColumnKind],
    room: f32,
    letters: &[f32],
    needs: &[f32],
    widths: &mut [f32],
) {
    let of = |list: &[f32], at: usize| list.get(at).copied().unwrap_or(0.0);
    let places = || {
        kinds
            .iter()
            .enumerate()
            .filter(|(_, kind)| **kind == ColumnKind::Text)
            .map(|(at, _)| at)
    };
    let long = |at: &usize| of(needs, *at) >= SHORT_TEXT;
    let taken: f32 = places()
        .filter(|at| !long(at))
        .map(|at| of(needs, at))
        .sum();
    let all: f32 = places().filter(long).map(|at| of(letters, at)).sum();
    let rest = room - taken;
    let share = |at: usize| rest * of(letters, at) / all.max(f32::MIN_POSITIVE);
    if places().filter(long).count() == 0 || places().filter(long).any(|at| share(at) < LONG_LEAST)
    {
        return;
    }
    for at in places() {
        if let Some(width) = widths.get_mut(at) {
            *width = if long(&at) { share(at) } else { of(needs, at) };
        }
    }
}

/// Width of the ledger vouchers report's Date column for a date as long as "30 Sep 2026".
const LEDGER_DATE: f32 = 104.0;
/// Widths of its Voucher and Type columns: as wide as "PY/0306" and "Payment" with their padding,
/// so the particulars and the figures keep the rest of a narrow card (round s110: at 68 and 58
/// points both were cut).
const LEDGER_CODES: [f32; 2] = [78.0, 76.0];
/// The least the particulars have beside the ledger's card (round s110): enough for a name such as
/// "Shree Ganesh Traders", which is what the reader looks for. With less, the card goes under the
/// table.
const LEDGER_LABEL: f32 = 150.0;

/// The widths of the Date, Voucher and Type columns: a month's name is longer in Hindi, so the
/// date has 9 points more for each further letter.
fn ledger_fixed() -> [f32; 3] {
    let letters = time::Date::from_calendar_date(2026, time::Month::October, 31)
        .map_or(0, |day| letters_across(&crate::ui::format::date(day)));
    let more = letters.saturating_sub("31 Oct 2026".len());
    let [voucher, kind] = LEDGER_CODES;
    [LEDGER_DATE + 9.0 * f32_of(more), voucher, kind]
}
/// Widths of its Debit, Credit and Balance columns (the balance carries its Dr or Cr word).
const LEDGER_FIGURES: [f32; 3] = [90.0, 90.0, 108.0];

/// The spans of the ledger vouchers report's `places` places (Date, Voucher, Type, Particulars,
/// then three figures): fixed text and figure columns, and the particulars taking what is left.
fn ledger_spans(width: f32, places: usize) -> Vec<(f32, f32)> {
    let fixed = ledger_fixed();
    let taken: f32 = fixed.iter().chain(&LEDGER_FIGURES).sum();
    let label = (width - taken).max(0.0);
    let mut widths: Vec<f32> = fixed.to_vec();
    widths.push(label);
    widths.extend(LEDGER_FIGURES);
    let mut x = 0.0;
    widths
        .into_iter()
        .take(places)
        .map(|w| {
            let s = (x, x + w);
            x += w;
            s
        })
        .collect()
}

/// One place in a line: the label, or a report column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Label,
    Col(usize),
}

/// The ledger vouchers report's columns, as the engine gives them.
const LEDGER_COLUMNS: [&str; 7] = [
    "Date",
    "Particulars",
    "Voucher Type",
    "Voucher No",
    "Debit",
    "Credit",
    "Balance",
];

/// Whether `report` is the ledger vouchers report (its columns are exactly the engine's).
fn is_ledger_report(report: &ViewReport) -> bool {
    report.columns.iter().map(String::as_str).eq(LEDGER_COLUMNS)
}

/// The order the places of a line are drawn in. Every report draws the label first, then its
/// columns in order, except the ledger vouchers report, which follows the mock's ledger table
/// (index.html:1600): Date, Voucher, Type, then the particulars, then Debit, Credit, Balance.
fn place_order(report: &ViewReport) -> Vec<Place> {
    if is_ledger_report(report) {
        return vec![
            Place::Col(0),
            Place::Col(3),
            Place::Col(2),
            Place::Label,
            Place::Col(1),
            Place::Col(4),
            Place::Col(5),
            Place::Col(6),
        ];
    }
    let mut out = vec![Place::Label];
    out.extend((0..report.columns.len()).map(Place::Col));
    out
}

/// `name` in the current language. "Open" is the open balance of a bill here, not the verb the
/// Open key has, so it has its own entry.
fn heading_words(name: &str) -> String {
    if name == "Open" {
        crate::i18n::t("report.col.open")
    } else if let Some(date) = name.strip_prefix("As at ") {
        // The columns of the Schedule III Balance Sheet.
        crate::i18n::tf("schedule3.as_at", &[("date", date)])
    } else {
        crate::i18n::lit(name)
    }
}

/// The heading drawn over column `i`: the engine's, except where the mock names it shorter.
fn column_heading<'a>(report: &ViewReport, name: &'a str) -> &'a str {
    if is_ledger_report(report) {
        match name {
            "Voucher No" => "Voucher",
            "Voucher Type" => "Type",
            other => other,
        }
    } else {
        match name {
            // The engine-facing headings name the side (see `mock.rs`); the mock prints the
            // plain word.
            "Open Dr" | "Open Cr" => "Open",
            "Value Dr" => "Value",
            "Cost Dr" => "Cost",
            "Rate Dr" => "Rate",
            "Amount Dr" => "Amount",
            other => other,
        }
    }
}

/// The height of each line, top to bottom: the heading, one per row, then the total when the
/// report has totals.
#[must_use]
pub fn line_heights(report: &ViewReport) -> Vec<f32> {
    let mut out = Vec::with_capacity(report.rows.len() + 2);
    out.push(T_HEAD_HEIGHT);
    out.extend(report.rows.iter().map(|_| T_ROW_HEIGHT));
    if !report.totals.is_empty() {
        out.push(T_TOTAL_HEIGHT);
    }
    out
}

/// Whether column `i` only repeats the label column: it is headed like the label column and every
/// cell in it is empty or the row's own label. Such a column is not drawn a second time (the
/// ledger vouchers report carries its particulars both as the row label and as a column).
#[must_use]
pub fn repeats_label(report: &ViewReport, i: usize) -> bool {
    report
        .columns
        .get(i)
        .is_some_and(|c| c == LABEL_HEADING || c == "Item")
        && report.rows.iter().all(|row| match row.cells.get(i) {
            Some(ViewCell::Empty) | None => true,
            Some(ViewCell::Text(text)) => *text == row.label,
            Some(_) => false,
        })
        && report
            .totals
            .get(i)
            .is_none_or(|cell| matches!(cell, ViewCell::Empty))
}

/// The text of `cell` in the column headed `heading`. A figure in the `Debit` column is a debit
/// and one in `Credit` a credit, so they drop their Dr or Cr word (the mock prints bare figures,
/// index.html:1604-1605); a figure on the other side of its column keeps its side word. Every
/// other column reads as [`cell_text`] writes it.
#[must_use]
pub fn column_cell_text(heading: &str, cell: &ViewCell) -> String {
    match side_word(heading) {
        "Debit" | "Open Dr" | "Value Dr" | "Cost Dr" | "Rate Dr" | "Amount Dr" => {
            amount_on_side(cell, DrCr::Dr)
        }
        "Credit" | "Open Cr" => amount_on_side(cell, DrCr::Cr),
        _ => cell_text(cell),
    }
}

/// The side word of an Auto Column heading ("Apr 2026 Debit" is a `Debit` column, round s41);
/// any other heading as it is.
fn side_word(heading: &str) -> &str {
    match heading.rsplit_once(' ') {
        Some((_, side @ ("Debit" | "Credit"))) => side,
        Some(_) | None => heading,
    }
}

/// The text drawn for `cell` in the column headed `heading`: [`column_cell_text`], except that a
/// provisional figure is the bare figure. Its reason is the banner's, and the screen reader's
/// (see [`line_name`]); a long reason in the cell was cut off where the figure belongs.
fn drawn_cell_text(heading: &str, cell: &ViewCell) -> String {
    match cell {
        // The fixed words a report writes in a cell (an ageing bucket, a status) are translated;
        // any other text is the company's data and is shown as it is.
        ViewCell::Text(text) if fixed_words(text).is_some() => {
            fixed_words(text).unwrap_or_default()
        }
        // A stock figure the engine does not show: its reason is the report's note (round s96).
        ViewCell::Unsupported(_) if super::stock_words::is_unshown(cell) => {
            super::stock_words::cell_words()
        }
        // A budget column the engine does not show: its reason is the report's note.
        ViewCell::Unsupported(_) if super::analysis_words::budget_unshown(cell).is_some() => {
            super::analysis_words::budget_unshown(cell).unwrap_or_default()
        }
        // An unsupported ratio's subject and reason are the engine's own words.
        ViewCell::Unsupported(_) if super::analysis_words::unsupported(cell).is_some() => {
            super::analysis_words::unsupported(cell).unwrap_or_default()
        }
        // The mock writes a date as "15 Sep 2026" (`fmtDate`), not as the export's 15-Sep-2026.
        ViewCell::Date(d) => crate::ui::format::date(*d),
        ViewCell::Provisional { amount, .. } => {
            column_cell_text(heading, &ViewCell::Amount(*amount))
        }
        ViewCell::Amount(_)
        | ViewCell::Signed(_)
        | ViewCell::Qty(_)
        | ViewCell::Text(_)
        | ViewCell::Empty
        | ViewCell::Unsupported(_) => column_cell_text(heading, cell),
    }
}

/// The words a report's own code writes in a cell. Everything else in a text cell is the
/// company's data (a party, a narration) and is never translated.
const FIXED_CELL_WORDS: &[&str] = &[
    "Not yet due",
    "Overdue",
    "No due date",
    "Due today",
    "0-30 days",
    "31-60 days",
    "61-90 days",
    "Over 90 days",
    "Pending",
    "PASS",
    "FAIL",
    "none",
    "Typed",
    "Not available",
];

/// The rows the engine names itself, whatever their kind: the profit and stock rows.
const RESERVED_ROWS: &[&str] = &[
    "Profit and Loss A/c",
    "Closing stock",
    "Opening stock",
    "Gross profit",
    "Net profit",
    "Gross profit b/f",
    "Gross profit c/o",
    "Net profit c/o",
];

/// `text` in the current language when it is one of the words a report's own code writes: a
/// fixed word, or the count line the outstanding bills' total carries ("7 open bills").
pub(super) fn fixed_words(text: &str) -> Option<String> {
    if FIXED_CELL_WORDS.contains(&text) || RESERVED_ROWS.contains(&text) || text == "Total" {
        return Some(crate::i18n::lit(text));
    }
    if let Some(words) = super::analysis_words::words(text) {
        return Some(words);
    }
    if let Some(date) = english_date(text) {
        return Some(date);
    }
    let count = text.strip_suffix(" open bills")?;
    count
        .chars()
        .all(|c| c.is_ascii_digit())
        .then(|| crate::i18n::tf("report.open_bills", &[("n", count)]))
}

/// `text` written in the current language when it is a date as the English mock writes it
/// (`20 Oct 2026`), which the outstanding bills' text cells carry.
fn english_date(text: &str) -> Option<String> {
    let mut parts = text.split(' ');
    let (day, month, year) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let month = crate::ui::format::month_from_abbrev(month)?;
    let date = time::Date::from_calendar_date(year.parse().ok()?, month, day.parse().ok()?).ok()?;
    let shown = crate::ui::format::date(date);
    (shown != text).then_some(shown)
}

/// The label of `row`: the words of a total, a subtotal or a note are the report's own and are
/// translated; a group, ledger, voucher, item or bill label is the company's data.
pub(super) fn row_label(row: &ViewRow) -> String {
    if RESERVED_ROWS.contains(&row.label.as_str()) {
        return crate::i18n::lit(&row.label);
    }
    // The analysis reports name their rows themselves; a ledger or voucher row is the company's.
    if !matches!(row.key, Some(ViewKey::Ledger(_) | ViewKey::Voucher(_)))
        && let Some(words) = super::analysis_words::words(&row.label)
    {
        return words;
    }
    match row.kind {
        ViewRowKind::Subtotal | ViewRowKind::Text | ViewRowKind::Difference => {
            crate::i18n::lit(&row.label)
        }
        ViewRowKind::Group
        | ViewRowKind::Ledger
        | ViewRowKind::Voucher
        | ViewRowKind::Item
        | ViewRowKind::Bill => row.label.clone(),
    }
}

/// The word on the badge that marks a provisional figure (index.html `badge('Provisional')`).
const PROVISIONAL: &str = "Provisional";
/// Gap between a label and the badge after it, and between the badge and a figure.
const BADGE_GAP: f32 = 6.0;

/// Whether `headings` are the two-sided profit and loss's, where a badge goes beside the label of
/// the side the figure is on (index.html `plScreen`) and not beside the figure.
fn is_two_sided(headings: &[String]) -> bool {
    headings.iter().map(String::as_str).eq([
        super::mock::PL_DEBIT,
        "Particulars",
        super::mock::PL_CREDIT,
    ])
}

/// What a line needs to place the "Provisional" badges of its cells.
struct LineMarks<'a> {
    /// The line.
    rect: Rect,
    /// Where its columns are.
    cols: &'a Columns,
    /// The report's headings.
    headings: &'a [String],
    /// The font its text is drawn in.
    font: &'a egui::FontId,
    /// The right end of the row's label, from the label column's left (the debit side).
    label_end: f32,
    /// The text of the credit side's label, on the two-sided account.
    particulars: Option<&'a str>,
}

impl LineMarks<'_> {
    /// Paints the badge for the provisional figure `figure` in column `i`: right before the
    /// figure, or on the two-sided account after the label of the figure's side.
    fn paint(&self, ui: &Ui, i: usize, figure: &str) {
        let t = tokens(ui);
        let y = self.rect.center().y;
        let text_width = |text: &str| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), self.font.clone(), t.text)
                .size()
                .x
        };
        if is_two_sided(self.headings) {
            let left = if i == 0 {
                self.cols.label(self.rect).left() + self.label_end
            } else {
                let start = self
                    .cols
                    .cell(self.rect, 1)
                    .map_or(self.rect.left(), |(r, _)| r.left() + table::CELL_PAD_X);
                start + self.particulars.map_or(0.0, text_width)
            };
            paint_badge(ui, left + BADGE_GAP, y, BadgeKind::Warn, PROVISIONAL);
        } else if let Some((cell_rect, _)) = self.cols.cell(self.rect, i) {
            let left = cell_rect.right()
                - table::CELL_PAD_X
                - text_width(figure)
                - BADGE_GAP
                - badge_width(ui, PROVISIONAL);
            paint_badge(ui, left, y, BadgeKind::Warn, PROVISIONAL);
        }
    }
}

/// What [`draw`] reports back besides the clicks.
pub(super) struct Drawn {
    /// Clicks and double-clicks on lines.
    pub events: TableEvents,
    /// The selected line's rectangle, when it was laid out this frame.
    pub selected: Option<Rect>,
}

/// Draws the report in a card as tall as the space left. Clicking a line selects it and
/// double-clicking opens it; with `scroll_to_selected` the selected line is brought into view.
pub(super) fn draw(
    ui: &mut Ui,
    report: &ViewReport,
    selected: usize,
    scroll_to_selected: bool,
) -> Drawn {
    let t = tokens(ui);
    let k = kind(ui);
    let mut drawn = Drawn {
        events: TableEvents::default(),
        selected: None,
    };
    let total_height = if report.totals.is_empty() {
        0.0
    } else {
        T_TOTAL_HEIGHT
    };
    let room = (ui.available_height() - T_HEAD_HEIGHT - total_height - 2.0).max(T_ROW_HEIGHT * 3.0);
    let need = wide_width(report).max(least_width(report));
    let mut body = |ui: &mut Ui| {
        Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(border_width(k), t.border))
            .corner_radius(RADIUS_M)
            .shadow(shadow_1(k))
            .show(ui, |ui| {
                let width = ui.available_width().max(need);
                ui.set_min_width(width);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let cols = Columns::new(report, width);
                let (head, _) = ui.allocate_exact_size(vec2(width, T_HEAD_HEIGHT), Sense::hover());
                paint_heading(ui, head, &cols, label_heading(report), report);
                drawn = draw_rows(ui, report, &cols, selected, scroll_to_selected, room);
                if !report.totals.is_empty() {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(width, T_TOTAL_HEIGHT), Sense::hover());
                    paint_total(ui, rect, &cols, report);
                }
            });
    };
    // A table wider than the card (the trial balance with a pair of columns per month) scrolls
    // sideways, as the mock's `trial-balance.monthly` does, rather than squeezing its figures.
    if need > ui.available_width() {
        crate::ui::sideways::table(ui, "report-wide", body);
    } else {
        body(ui);
    }
    drawn
}

/// Width of the label column of a table that scrolls sideways: the mock's `min-width:240px`.
const WIDE_LABEL: f32 = 240.0;
/// Width of each figure column of a table that scrolls sideways.
const WIDE_FIGURE: f32 = 116.0;

/// Narrowest column a table of figures alone keeps before it scrolls sideways (round s43): wide
/// enough for a figure in crores, "1,06,71,500.00", as the monthly balance sheet draws it.
const NARROW_FIGURE: f32 = 96.0;

/// The width a report needs to keep its figures whole: an Auto Column trial balance (round s41)
/// needs a label and every figure at [`WIDE_FIGURE`]; a table of figures alone in several columns
/// (an Auto Column balance sheet or profit and loss, round s43: a Daily one has a column a day)
/// needs a label and every figure at [`NARROW_FIGURE`]; any other report fits the card (0).
fn wide_width(report: &ViewReport) -> f32 {
    if super::mock::is_paired(&report.columns) {
        WIDE_LABEL + WIDE_FIGURE * f32_of(report.columns.len())
    } else if report.columns.len() > 1 && figures_only(report) {
        // The figure columns share one width, so the widest heading sets it for all.
        let figure = report
            .columns
            .iter()
            .map(|label| figure_width(label))
            .fold(NARROW_FIGURE, f32::max);
        WIDE_LABEL + figure * f32_of(report.columns.len())
    } else {
        0.0
    }
}

/// The width under which a report's columns would not fit side by side at their narrowest: the
/// table scrolls sideways there (round s110: the nine columns of the MSME dues left the supplier
/// no room on a 1024 window and put the overdue sum past its edge). The ledger's vouchers have
/// widths of their own.
fn least_width(report: &ViewReport) -> f32 {
    if is_ledger_report(report) {
        return 0.0;
    }
    let columns: f32 = column_kinds(report)
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !repeats_label(report, *i))
        .map(|(_, kind)| match kind {
            ColumnKind::Text if is_columnar(report) => FILL_MIN,
            ColumnKind::Text => LONG_LEAST,
            ColumnKind::Figure if is_columnar(report) => COLUMNAR_FIGURE,
            ColumnKind::Figure => FIGURE_MIN,
        })
        .sum();
    let label = need_of(report, Place::Label);
    let label = if is_columnar(report) {
        label.max(FILL_MIN)
    } else {
        label
    };
    columns + label
}

/// The narrowest figure column of a columnar register (round s111): its ledger columns carry the Dr
/// or Cr word, so "1,06,71,500.00 Cr" has to stay whole.
const COLUMNAR_FIGURE: f32 = 132.0;

/// Whether `report` is a register with its ledgers in columns: more than the five columns of a
/// list of vouchers.
fn is_columnar(report: &ViewReport) -> bool {
    report.columns.len() > 5
        && report.columns.iter().any(|c| c == "Voucher no.")
        && report.columns.iter().any(|c| c == "Amount Dr")
}

/// Width of a column headed by a period, "01-Apr-2026 to 30-Jun-2026" (a quarter, round s57): the
/// mock's `balance-sheet.ledger-quarterly` gives it 220 px, as this does, so the heading and a
/// side-tagged balance in lakhs stay whole.
const RANGE_FIGURE: f32 = 220.0;

/// The width a figure column headed `label` needs in a table that scrolls sideways: a period's
/// range needs [`RANGE_FIGURE`], any other heading (a month, a day) [`NARROW_FIGURE`]. The table's
/// figure columns all take the widest of these.
fn figure_width(label: &str) -> f32 {
    if label.contains(" to ") {
        RANGE_FIGURE
    } else {
        NARROW_FIGURE
    }
}

/// Whether every cell of every row is a figure or empty, and some cell is a figure.
fn figures_only(report: &ViewReport) -> bool {
    let mut any = false;
    for cell in report.rows.iter().flat_map(|r| r.cells.iter()) {
        match cell {
            ViewCell::Empty => {}
            ViewCell::Amount(_)
            | ViewCell::Signed(_)
            | ViewCell::Provisional { .. }
            | ViewCell::Unsupported(_) => any = true,
            // The Auto Column balance sheet writes its figures as text (`balance_sheet_months`).
            ViewCell::Text(text) if is_figure_text(text) => any = true,
            ViewCell::Qty(_) | ViewCell::Text(_) | ViewCell::Date(_) => return false,
        }
    }
    any
}

/// Whether `text` is an amount as the statements write one: "12,53,000.00", with its side or a
/// minus or without.
fn is_figure_text(text: &str) -> bool {
    let bare = text
        .strip_suffix(" Dr")
        .or_else(|| text.strip_suffix(" Cr"))
        .unwrap_or(text)
        .trim_start_matches(['-', '\u{2212}']);
    bare.rsplit_once('.').is_some_and(|(rupees, paise)| {
        !rupees.is_empty()
            && rupees.chars().all(|c| c.is_ascii_digit() || c == ',')
            && paise.len() == 2
            && paise.chars().all(|c| c.is_ascii_digit())
    })
}

/// The width a ledger's table needs to stand beside the ledger's card: every column of its vouchers
/// whole and [`LEDGER_LABEL`] for the particulars; for its monthly and daily summaries, the
/// periods and the figures (round s110).
pub(super) fn ledger_width(report: &ViewReport) -> f32 {
    if is_ledger_report(report) {
        ledger_fixed().iter().chain(&LEDGER_FIGURES).sum::<f32>() + LEDGER_LABEL
    } else {
        (FILL_MIN + NARROW_FIGURE * f32_of(report.columns.len())).max(wide_width(report))
    }
}

/// The integrity certificate's facts as (what, value) lines, the engine's cells as written: each
/// row's label and the text of its first cell. Nothing is worked out here.
#[must_use]
pub(super) fn certificate_lines(report: &ViewReport) -> Vec<(String, String)> {
    report
        .rows
        .iter()
        .map(|row| {
            // The engine's first cell repeats the label; its last is the value.
            let value = row.cells.last().map_or_else(String::new, cell_text);
            (row.label.clone(), value)
        })
        .collect()
}

/// The label of a certificate line in the current language; a checkpoint's names its day.
fn certificate_label(label: &str) -> String {
    match label.strip_prefix("Checkpoint ") {
        Some(day) => crate::i18n::tf("report.checkpoint", &[("day", day)]),
        None => crate::i18n::lit(label),
    }
}

/// The integrity certificate as the mock draws it (index.html `audit.integrity`): a card titled
/// "Integrity certificate" with one fact per line, the label at the left and the value at the
/// right, no column headings. A long value (the head hash) wraps inside its column.
pub(super) fn draw_certificate(ui: &mut Ui, report: &ViewReport) -> Drawn {
    let t = tokens(ui);
    let lines = certificate_lines(report);
    crate::ui::card::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        crate::ui::mock_table::panel_title(ui, None, &crate::i18n::lit("Integrity certificate"));
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let width = ui.available_width();
        let value_left = (width * 0.5).floor();
        for (what, value) in &lines {
            let mono = value.len() > 40;
            let font = if mono {
                egui::FontId::monospace(crate::theme::TEXT_META)
            } else {
                egui::FontId::proportional(TEXT_BODY)
            };
            let value = &fixed_words(value).unwrap_or_else(|| value.clone());
            let what = &certificate_label(what);
            let galley = ui.painter().layout(
                value.clone(),
                font,
                t.text,
                (width - value_left - table::CELL_PAD_X).max(40.0),
            );
            let height = T_ROW_HEIGHT.max(galley.size().y + 14.0 + 1.0);
            let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            a11y::name(
                ui,
                &response,
                Role::Row,
                &a11y::join(&[what.as_str(), value.as_str()]),
            );
            table::paint_cell_rule(ui, rect);
            table::paint_cell_text(
                ui,
                rect,
                1.0,
                what,
                egui::FontId::proportional(TEXT_BODY),
                t.text,
                CellPlace::Left(table::CELL_PAD_X),
            );
            let y = rect.top() + (rect.height() - 1.0 - galley.size().y) / 2.0;
            ui.painter()
                .galley(pos2(rect.left() + value_left, y), galley, t.text);
        }
    });
    Drawn {
        events: TableEvents::default(),
        selected: None,
    }
}

/// The rows, in a scroll area at most `max_height` tall that lays out only the rows in view.
fn draw_rows(
    ui: &mut Ui,
    report: &ViewReport,
    cols: &Columns,
    selected: usize,
    scroll_to_selected: bool,
    max_height: f32,
) -> Drawn {
    let mut drawn = Drawn {
        events: TableEvents::default(),
        selected: None,
    };
    let count = report.rows.len();
    ScrollArea::vertical()
        .id_salt(("u7-report-lines", report.token.0.as_str()))
        .max_height(max_height)
        .auto_shrink([false, true])
        .show_viewport(ui, |ui, viewport| {
            let top = ui.max_rect().top();
            let left = ui.max_rect().left();
            let width = ui.max_rect().width();
            let heights = row_heights(ui, report, cols, width);
            let mut offsets = Vec::with_capacity(count.saturating_add(1));
            let mut sum = 0.0;
            offsets.push(sum);
            for h in &heights {
                sum += h;
                offsets.push(sum);
            }
            ui.set_height(sum);
            let line = |i: usize| {
                Rect::from_min_size(
                    pos2(left, top + offsets.get(i).copied().unwrap_or(sum)),
                    vec2(width, heights.get(i).copied().unwrap_or(T_ROW_HEIGHT)),
                )
            };
            if scroll_to_selected && selected < count {
                ui.scroll_to_rect(line(selected), None);
            }
            let first = row_at(&offsets, viewport.min.y);
            let end = row_at(&offsets, viewport.max.y)
                .saturating_add(1)
                .min(count);
            for (i, row) in report.rows.iter().enumerate().take(end).skip(first) {
                let rect = line(i);
                let response = ui.interact(rect, ui.scope_id().with(("line", i)), Sense::click());
                let state = RowState {
                    selected: i == selected,
                    hovered: response.hovered(),
                    sub: line_is_emphasised(&report.columns, row.kind),
                };
                a11y::name(ui, &response, Role::Row, &line_name(row));
                a11y::focus_ring(ui, &response, rect);
                if is_band(&report.columns, row) {
                    // `band()`: the whole row on the quiet `surface-2`, never the selection's
                    // tint, so a band never reads as a second selected row (UX review F-22).
                    ui.painter().rect_filled(rect, 0.0, tokens(ui).surface_2);
                }
                paint_line(ui, rect, cols, &report.columns, row, state);
                if state.selected {
                    drawn.selected = Some(rect);
                }
                if response.clicked() {
                    drawn.events.clicked = Some(i);
                }
                if response.double_clicked() {
                    drawn.events.opened = Some(i);
                }
            }
        });
    drawn
}

/// The row whose line holds `y` points below the first line's top, from the lines' tops
/// `offsets` (one more than the rows: the last is the bottom of the last line).
fn row_at(offsets: &[f32], y: f32) -> usize {
    offsets
        .partition_point(|top| *top <= y.max(0.0))
        .saturating_sub(1)
}

/// The mock's line of body text: 13 px at line-height 1.45, drawn on whole points.
const TEXT_LINE: f32 = 19.0;

/// The height of each row's line: one line, or one more [`TEXT_LINE`] for each further line of a
/// label that wraps (round s47, [`Columns::wrap_label`]).
fn row_heights(ui: &Ui, report: &ViewReport, cols: &Columns, width: f32) -> Vec<f32> {
    let line = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, T_ROW_HEIGHT));
    report
        .rows
        .iter()
        .map(|row| {
            let font = row_font(ui, line_is_emphasised(&report.columns, row.kind));
            wrapped_label(ui, cols, line, row, &font).map_or(T_ROW_HEIGHT, |g| {
                T_ROW_HEIGHT + TEXT_LINE * f32_of(g.rows.len().saturating_sub(1))
            })
        })
        .collect()
}

/// The font of a row's text: semibold for an emphasised row.
fn row_font(ui: &Ui, sub: bool) -> egui::FontId {
    if sub {
        bold_font(ui, TEXT_BODY)
    } else {
        egui::FontId::proportional(TEXT_BODY)
    }
}

/// The label of `row` laid out on more lines, when its table wraps labels and the label is too
/// long for its column on one line; `None` otherwise.
fn wrapped_label(
    ui: &Ui,
    cols: &Columns,
    line: Rect,
    row: &ViewRow,
    font: &egui::FontId,
) -> Option<std::sync::Arc<egui::Galley>> {
    if !cols.wrap_label {
        return None;
    }
    let label = row_label(row);
    let room =
        (cols.label_of(line, row).width() - table::indent(row.depth) - table::CELL_PAD_X).max(40.0);
    let t = tokens(ui);
    let one = ui
        .painter()
        .layout_no_wrap(label.clone(), font.clone(), t.text);
    if one.size().x <= room {
        return None;
    }
    Some(ui.painter().layout(label, font.clone(), t.text, room))
}

/// A count as points.
fn f32_of(n: usize) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a count past 2^24 lines only loses a fraction of a point"
    )]
    let x = n as f32;
    x
}

/// Group, subtotal and difference rows are semibold on `surface-2` (`tr.sub`); the rest are plain.
fn emphasised(kind: ViewRowKind) -> bool {
    match kind {
        ViewRowKind::Group | ViewRowKind::Subtotal | ViewRowKind::Difference => true,
        ViewRowKind::Ledger
        | ViewRowKind::Voucher
        | ViewRowKind::Item
        | ViewRowKind::Bill
        | ViewRowKind::Text => false,
    }
}

/// Whether a line of `kind` is drawn semibold on `surface-2` in a table with these headings.
///
/// The two-sided account draws its group lines plain (index.html `plScreen`: only the Total line
/// is bold); every other table keeps `tr.sub` for them.
fn line_is_emphasised(headings: &[String], kind: ViewRowKind) -> bool {
    emphasised(kind) && !(kind == ViewRowKind::Group && is_two_sided(headings))
}

/// Whether `row` is a band of the two-sided account ("Trading account"), drawn on `surface-2`.
fn is_band(headings: &[String], row: &ViewRow) -> bool {
    row.kind == ViewRowKind::Text && is_two_sided(headings)
}

/// The letters a text place is sized for: its longest text, between [`LETTERS`]'s bounds so a code
/// keeps room for its heading and one long name does not take the line. The first lines say it: a
/// long report is not read whole on every frame.
fn letters_of(report: &ViewReport, place: Place) -> f32 {
    let (least, most) = LETTERS;
    f32_of(
        longest_of(report, place)
            .unwrap_or(least)
            .clamp(least, most),
    )
}

/// The width a text place takes to show its longest text and its heading whole, up to a GSTIN's
/// fifteen letters: a date, a time, a voucher number.
fn need_of(report: &ViewReport, place: Place) -> f32 {
    let heading = match place {
        Place::Label => label_heading(report),
        Place::Col(i) => report.columns.get(i).map_or("", String::as_str),
    };
    // As they are drawn: a date and a heading are longer or shorter in another language.
    let heading_letters = letters_across(&match place {
        Place::Label => crate::i18n::lit(heading),
        Place::Col(_) => heading_words(column_heading(report, heading)),
    });
    let dates = match place {
        Place::Label => None,
        Place::Col(i) => report
            .rows
            .iter()
            .take(200)
            .filter_map(|row| match row.cells.get(i)? {
                ViewCell::Date(day) => Some(letters_across(&crate::ui::format::date(*day))),
                // The outstanding bills write their dates as text.
                ViewCell::Text(text) => english_date(text).map(|date| letters_across(&date)),
                ViewCell::Amount(_)
                | ViewCell::Signed(_)
                | ViewCell::Qty(_)
                | ViewCell::Provisional { .. }
                | ViewCell::Empty
                | ViewCell::Unsupported(_) => None,
            })
            .max(),
    };
    // The label column also holds the word "Total" of the last line.
    let total = match place {
        Place::Label if !report.totals.is_empty() => "Total".len(),
        Place::Label | Place::Col(_) => 0,
    };
    let letters = longest_of(report, place)
        .unwrap_or(0)
        .max(heading_letters)
        .max(dates.unwrap_or(0))
        .max(total);
    (f32_of(letters) * LETTER_WIDTH + 2.0 * table::CELL_PAD_X).min(SHORT_TEXT)
}

/// The letters of `text` that take room across: a Devanagari sign drawn above or below its letter
/// takes none.
fn letters_across(text: &str) -> usize {
    let above_or_below = |c: &char| matches!(c, '\u{900}'..='\u{902}' | '\u{93c}' | '\u{941}'..='\u{948}' | '\u{94d}');
    text.chars().filter(|c| !above_or_below(c)).count()
}

/// About the width of a letter of body text.
const LETTER_WIDTH: f32 = 7.6;
/// The most [`need_of`] asks for: a longer text is a name or a sentence, which may be cut.
const SHORT_TEXT: f32 = 140.0;

/// The least width a long text is left for the sake of the short ones: a few of its letters.
const LONG_LEAST: f32 = 56.0;

/// The letters of the longest text of a place.
fn longest_of(report: &ViewReport, place: Place) -> Option<usize> {
    let lines = report.rows.iter().take(200);
    match place {
        Place::Label => lines
            .map(|row| row.label.chars().count() + 2 * usize::from(row.depth))
            .max(),
        Place::Col(i) => lines
            .filter_map(|row| row.cells.get(i))
            .map(|cell| cell_text(cell).chars().count())
            .max(),
    }
}

/// The fewest and the most letters [`letters_of`] gives.
const LETTERS: (usize, usize) = (10, 40);

/// Where the label and each column sit across a line, and how their cells sit in them.
struct Columns {
    /// The label's span.
    label: (f32, f32),
    /// The span a line with no drill key (the ledger report's opening and closing balances) draws
    /// its label across, so the words are not clipped: from the Voucher column to the label's end.
    wide_label: Option<(f32, f32)>,
    /// For each report column, its span and how its cells sit; `None` when it is not drawn (see
    /// [`repeats_label`]).
    cols: Vec<Option<((f32, f32), CellPlace)>>,
    /// Whether a label too long for its column wraps onto more lines (round s47): in a table
    /// that scrolls sideways, as the mock's `trial-balance.monthly` wraps a long ledger name.
    wrap_label: bool,
}

impl Columns {
    fn new(report: &ViewReport, width: f32) -> Self {
        let kinds = column_kinds(report);
        let order: Vec<Place> = place_order(report)
            .into_iter()
            .filter(|p| match p {
                Place::Label => true,
                Place::Col(i) => !repeats_label(report, *i),
            })
            .collect();
        let order_kinds: Vec<ColumnKind> = order
            .iter()
            .map(|p| match p {
                Place::Label => ColumnKind::Text,
                Place::Col(i) => kinds.get(*i).copied().unwrap_or(ColumnKind::Figure),
            })
            .collect();
        let spans = if is_ledger_report(report) {
            ledger_spans(width, order.len())
        } else {
            // Round s57: in a table that scrolls sideways a column headed by a period's range
            // keeps the room `figure_width` gives it.
            let widest = if report.title == CHEQUE_REGISTER_TITLE {
                COUNT_WIDTH
            } else if wide_width(report) > 0.0 {
                report
                    .columns
                    .iter()
                    .map(|label| figure_width(label))
                    .fold(FIGURE_WIDTH, f32::max)
            } else {
                FIGURE_WIDTH
            };
            let letters: Vec<f32> = order.iter().map(|p| letters_of(report, *p)).collect();
            // A table that scrolls sideways keeps its label whole (mock `trial-balance.daily`).
            let fill_min = if wide_width(report) > 0.0 {
                WIDE_LABEL
            } else {
                FILL_MIN
            };
            let needs: Vec<f32> = order.iter().map(|p| need_of(report, *p)).collect();
            ordered_spans(width, &order_kinds, widest, &letters, &needs, fill_min)
        };
        let mut label = (0.0, width);
        let mut cols = vec![None; kinds.len()];
        for ((place, span), kind) in order.iter().zip(spans).zip(order_kinds) {
            match place {
                Place::Label => label = span,
                Place::Col(i) => {
                    let how = match kind {
                        ColumnKind::Text => CellPlace::Left(table::CELL_PAD_X),
                        ColumnKind::Figure => CellPlace::Right,
                    };
                    if let Some(slot) = cols.get_mut(*i) {
                        *slot = Some((span, how));
                    }
                }
            }
        }
        let wide_label = is_ledger_report(report).then_some((ledger_fixed()[0], label.1));
        Self {
            label,
            wide_label,
            cols,
            wrap_label: wide_width(report) > 0.0 && !is_ledger_report(report),
        }
    }

    fn span(line: Rect, (left, right): (f32, f32)) -> Rect {
        Rect::from_min_max(
            pos2(line.left() + left, line.top()),
            pos2(line.left() + right, line.bottom()),
        )
    }

    /// The label part of `line`.
    fn label(&self, line: Rect) -> Rect {
        Self::span(line, self.label)
    }

    /// The label part of a `row`'s line: wider for a line with no drill key in the ledger report.
    fn label_of(&self, line: Rect, row: &ViewRow) -> Rect {
        match (self.wide_label, &row.key) {
            (Some(span), None) => Self::span(line, span),
            _ => self.label(line),
        }
    }

    /// Report column `i` of `line` and where its text goes; `None` past the last column or for a
    /// column that is not drawn.
    fn cell(&self, line: Rect, i: usize) -> Option<(Rect, CellPlace)> {
        let (span, place) = (*self.cols.get(i)?)?;
        Some((Self::span(line, span), place))
    }
}

/// The heading line in the `th` style: the label column's heading, then each column's at its
/// right.
fn paint_heading(ui: &Ui, rect: Rect, cols: &Columns, label: &str, report: &ViewReport) {
    let t = tokens(ui);
    table::paint_head_rule(ui, rect);
    let font = bold_font(ui, TEXT_META);
    table::paint_cell_text(
        ui,
        cols.label(rect),
        1.0,
        &crate::i18n::lit(label),
        font.clone(),
        t.text_3,
        CellPlace::Left(table::CELL_PAD_X),
    );
    // Auto Column (mock `trial-balance.monthly`): the column's name over its Debit and Credit
    // pair, the side word under it.
    let paired = super::mock::is_paired(&report.columns);
    for (i, name) in report.columns.iter().enumerate() {
        if let Some((cell_rect, place)) = cols.cell(rect, i) {
            if paired {
                let (top, side) = name.rsplit_once(' ').unwrap_or(("", name.as_str()));
                let lower =
                    Rect::from_min_max(pos2(cell_rect.min.x, cell_rect.center().y), cell_rect.max);
                let side = heading_words(side);
                table::paint_cell_text(ui, lower, 1.0, &side, font.clone(), t.text_3, place);
                if i % 2 == 0
                    && let Some((next, _)) = cols.cell(rect, i + 1)
                {
                    let upper =
                        Rect::from_min_max(cell_rect.min, pos2(next.max.x, cell_rect.center().y));
                    table::paint_cell_text(ui, upper, 1.0, top, font.clone(), t.text_2, place);
                }
                continue;
            }
            let name = heading_words(column_heading(report, name));
            let room = cell_rect.width() - 2.0 * table::CELL_PAD_X;
            if let Some((upper, lower)) = two_lines(ui, &name, &font, room) {
                let middle = cell_rect.center().y;
                let top = Rect::from_min_max(cell_rect.min, pos2(cell_rect.max.x, middle));
                let bottom = Rect::from_min_max(pos2(cell_rect.min.x, middle), cell_rect.max);
                for (half, words) in [(top, upper), (bottom, lower)] {
                    table::paint_cell_text(ui, half, 1.0, words, font.clone(), t.text_3, place);
                }
                continue;
            }
            table::paint_cell_text(ui, cell_rect, 1.0, &name, font.clone(), t.text_3, place);
        }
    }
}

/// A heading too long for `room` in two lines, broken where the longer one is shortest; `None`
/// when it fits on one or is one word.
fn two_lines<'a>(
    ui: &Ui,
    name: &'a str,
    font: &egui::FontId,
    room: f32,
) -> Option<(&'a str, &'a str)> {
    let width = |words: &str| {
        let color = tokens(ui).text_3;
        let galley = ui
            .painter()
            .layout_no_wrap(words.to_owned(), font.clone(), color);
        galley.size().x
    };
    if width(name) <= room {
        return None;
    }
    name.match_indices(' ')
        .map(|(at, _)| {
            let (upper, lower) = name.split_at(at);
            let lower = lower.trim_start();
            (width(upper).max(width(lower)), (upper, lower))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, halves)| halves)
}

/// A row: fill, rule and bar by [`table::paint_row`], the label at its depth's indent and each
/// figure at its column's right.
fn paint_line(
    ui: &Ui,
    rect: Rect,
    cols: &Columns,
    headings: &[String],
    row: &ViewRow,
    state: RowState,
) {
    let t = tokens(ui);
    table::paint_row(ui, rect, state);
    let font = row_font(ui, state.sub);
    let label = row_label(row);
    let label_rect = cols.label_of(rect, row);
    let label_end = if let Some(galley) = wrapped_label(ui, cols, rect, row, &font) {
        // Round s47: the long label on its lines, from the top padding of a one-line row.
        let end = table::indent(row.depth) + galley.size().x;
        let y = rect.top() + (T_ROW_HEIGHT - 1.0 - TEXT_LINE) / 2.0;
        ui.painter().with_clip_rect(label_rect).galley(
            pos2(label_rect.left() + table::indent(row.depth), y),
            galley,
            t.text,
        );
        end
    } else {
        table::paint_cell_text(
            ui,
            label_rect,
            1.0,
            &label,
            font.clone(),
            t.text,
            CellPlace::Left(table::indent(row.depth)),
        );
        table::indent(row.depth)
            + ui.painter()
                .layout_no_wrap(label.clone(), font.clone(), t.text)
                .size()
                .x
    };
    let particulars = match row.cells.get(1) {
        Some(ViewCell::Text(text)) => Some(text.as_str()),
        Some(_) | None => None,
    };
    let marks = LineMarks {
        rect,
        cols,
        headings,
        font: &font,
        label_end,
        particulars,
    };
    for (i, cell) in row.cells.iter().enumerate() {
        if let Some((cell_rect, place)) = cols.cell(rect, i) {
            let heading = headings.get(i).map_or("", String::as_str);
            let text = drawn_cell_text(heading, cell);
            let ink = if is_overdue_cell(heading, cell) {
                t.bad
            } else {
                t.text
            };
            table::paint_cell_text(ui, cell_rect, 1.0, &text, font.clone(), ink, place);
            if matches!(cell, ViewCell::Provisional { .. }) {
                marks.paint(ui, i, &text);
            }
        }
    }
}

/// Whether `cell` is an Overdue cell naming an ageing bucket past the due date, which the mock
/// draws in red ink (index.html:2331, `color:var(--bad)`).
#[must_use]
pub(super) fn is_overdue_cell(heading: &str, cell: &ViewCell) -> bool {
    heading == "Overdue"
        && matches!(cell, ViewCell::Text(text) if super::mock::OVERDUE_BUCKETS.contains(&text.as_str()))
}

/// What a screen reader says for a row: its label, then each cell as the row draws it, in column
/// order (`cell_text` keeps the Dr or Cr word).
fn line_name(row: &ViewRow) -> String {
    let cells: Vec<String> = row.cells.iter().map(cell_text).collect();
    let mut parts: Vec<&str> = vec![row.label.as_str()];
    parts.extend(cells.iter().map(String::as_str));
    a11y::join(&parts)
}

/// The total line: semibold, with the rule above and the double rule below.
fn paint_total(ui: &Ui, rect: Rect, cols: &Columns, report: &ViewReport) {
    let (headings, totals) = (report.columns.as_slice(), report.totals.as_slice());
    let t = tokens(ui);
    table::paint_total_rules(ui, rect);
    let font = bold_font(ui, TEXT_BODY);
    // index.html `stockScreen`: the stock summary's total reads "Total closing stock" with the
    // engine's tag, the figure being the stock engine's.
    let stock = headings.iter().any(|h| h == "Cost Dr");
    let label = crate::i18n::lit(if stock {
        "Total closing stock"
    } else {
        "Total"
    });
    table::paint_cell_text(
        ui,
        cols.label(rect),
        3.0,
        &label,
        font.clone(),
        t.text,
        CellPlace::Left(table::CELL_PAD_X),
    );
    // index.html `godown-summary`: "Total" with the engine's tag.
    if stock || headings.iter().any(|h| h == "Rate Dr") {
        table::paint_engine_tag(ui, cols.label(rect), &label, &font);
    }
    let marks = LineMarks {
        rect,
        cols,
        headings,
        font: &font,
        label_end: 0.0,
        particulars: None,
    };
    if totals.iter().any(super::stock_words::is_unshown) {
        paint_unshown_total(ui, cols.label(rect), &label, &font, report);
    }
    for (i, cell) in totals.iter().enumerate() {
        if let Some((cell_rect, place)) = cols.cell(rect, i) {
            let text = drawn_cell_text(headings.get(i).map_or("", String::as_str), cell);
            let cell_rect = match place {
                CellPlace::Left(_) => words_rect(rect, cell_rect, cols, totals),
                CellPlace::Right => cell_rect,
            };
            table::paint_cell_text(ui, cell_rect, 3.0, &text, font.clone(), t.text, place);
            if matches!(cell, ViewCell::Provisional { .. }) {
                marks.paint(ui, i, &text);
            }
        }
    }
}

/// The room for words on the total line that start in `cell`: over the empty cells after it, to
/// the next cell that holds something (round s111: "7 open bills" was cut to "7 open bi..." in a
/// voucher number's column with empty cells beside it).
fn words_rect(line: Rect, cell: Rect, cols: &Columns, totals: &[ViewCell]) -> Rect {
    let filled = totals
        .iter()
        .enumerate()
        .filter(|(_, total)| !matches!(total, ViewCell::Empty))
        .filter_map(|(i, _)| cols.cell(line, i).map(|(rect, _)| rect))
        .chain(std::iter::once(cols.label(line)));
    let end = filled
        .map(|rect| rect.left())
        .filter(|left| *left >= cell.right() - 0.5)
        .fold(line.right(), f32::min);
    Rect::from_min_max(cell.min, pos2(end, cell.max.y))
}

/// The words of a total that would include an item without a value, in the label column after
/// the label and its tag: the figure's own cell is too narrow to name the items.
fn paint_unshown_total(
    ui: &Ui,
    label_rect: Rect,
    label: &str,
    font: &egui::FontId,
    report: &ViewReport,
) {
    let t = tokens(ui);
    let width = |text: &str, font: egui::FontId| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font, t.text)
            .size()
            .x
    };
    let tag = width(
        &crate::i18n::lit("engine"),
        egui::FontId::proportional(crate::theme::TEXT_META - 2.0),
    );
    let left = table::CELL_PAD_X + width(label, font.clone()) + 8.0 + tag + 12.0 + 12.0;
    let text = super::stock_words::total_words(&super::stock_words::refused_names(report));
    table::paint_cell_text(
        ui,
        label_rect,
        3.0,
        &text,
        font.clone(),
        t.bad,
        CellPlace::Left(left),
    );
}

#[cfg(test)]
mod provisional_marks {
    //! A provisional figure is drawn as the figure with a "Provisional" badge; the reason is the
    //! banner's, never the cell's (the 2026-11-25 capture of `stock-summary.provisional` drew the
    //! reason, cut off, where the value belongs).
    //!
    //! provenance: design/mock-v2/index.html `stockScreen` (line 2348: the badge sits before the
    //! bare value, line 2349: the total carries one too) and `plScreen` (line 2238: `prov` on the
    //! closing stock line, the badge beside its label).
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "test code: the fixture is known to build"
    )]

    use super::*;
    use crate::screens::report_view::{ReportToken, ViewParams, ViewRow};
    use egui::Shape;
    use ledgerly_core::{Paise, Period, SignedAmount};
    use time::macros::date;

    const REASON: &str =
        "negative stock: item Steel pickaxe 2.5 kg first went below zero on 2026-11-19";

    fn provisional(side: DrCr, paise: i64) -> ViewCell {
        ViewCell::Provisional {
            amount: SignedAmount {
                amount: Paise::new(paise),
                side,
            },
            reason: REASON.to_owned(),
        }
    }

    pub(super) fn report(
        columns: &[&str],
        rows: Vec<ViewRow>,
        totals: Vec<ViewCell>,
    ) -> ViewReport {
        ViewReport {
            token: ReportToken("provisional".to_owned()),
            title: "t".to_owned(),
            params: ViewParams {
                period: Period::new(date!(2026 - 04 - 01), date!(2026 - 11 - 20)).unwrap(),
                detail: crate::screens::report_view::ViewDetail::Condensed,
            },
            columns: columns.iter().map(|c| (*c).to_owned()).collect(),
            rows,
            totals,
            notes: Vec::new(),
        }
    }

    // derived: a heading too long for its figure column is on two lines, not cut; a short one and
    // one that fits stay on one. The column of a figure is 170 points at most.
    #[test]
    fn a_long_heading_is_on_two_lines_and_not_cut() {
        let cols = ["Late Amount", "Interest for Whole Months"];
        let amount = |p| ViewCell::Signed(Paise::new(p));
        let r = report(
            &cols,
            vec![line("Bill 1", vec![amount(100), amount(200)])],
            Vec::new(),
        );
        let ctx = egui::Context::default();
        let narrow = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(440.0, 400.0))),
            ..egui::RawInput::default()
        };
        let mut drawn = Vec::new();
        let out = ctx.run_ui(narrow, |ui| {
            draw(ui, &r, 0, false);
        });
        for clipped in &out.shapes {
            texts(&clipped.shape, &mut drawn);
        }
        out.drop_without_applying_deltas();
        for whole in ["Late Amount", "Interest for", "Whole Months"] {
            assert!(drawn.iter().any(|d| d == whole), "{whole}: {drawn:?}");
        }
    }

    #[test]
    fn the_cheque_register_counts_sit_at_the_right_like_figures() {
        // provenance: derived from design/mock-v2/index.html `cheque-register.default` (s25):
        // every count column is `class="num"`, so the counts are right-aligned and the bank's
        // name keeps the rest of the row.
        let cols = [
            "Available Cheques",
            "Unreconciled",
            "Reconciled",
            "Cancelled",
            "Out of Period",
        ];
        let counts = || {
            ["24", "1", "0", "0", "0"]
                .iter()
                .map(|n| ViewCell::Text((*n).to_owned()))
                .collect::<Vec<_>>()
        };
        let mut r = report(
            &cols,
            vec![line("Saptagiri Commercial Bank A/c", counts())],
            counts(),
        );
        r.title = "Cheque Register".to_owned();
        assert_eq!(column_kinds(&r), vec![ColumnKind::Figure; 5]);
        // The mock's Particulars column is about 310 of the card's 1022 points (the 1280-point
        // capture): the bank's name is shown whole.
        let cols = Columns::new(&r, 1022.0);
        assert!(cols.label.1 - cols.label.0 >= 300.0, "{:?}", cols.label);
    }

    #[test]
    fn the_forex_amounts_and_rates_sit_at_the_right_like_figures() {
        // provenance: derived from design/mock-v2/index.html `forex.default` (s26): Forex Amount,
        // Rate of Exchange and Forex Rate are `class="num"` though the engine writes them as text
        // ("$ 500.00 Dr", "83"); the Date column stays text.
        let cols = [
            "Date",
            "Forex Amount",
            "Rate of Exchange",
            "Forex Rate",
            "Forex Gain/Loss",
        ];
        let text = |t: &str| ViewCell::Text(t.to_owned());
        let r = report(
            &cols,
            vec![line(
                "GAI/01",
                vec![
                    text("14 Nov 2026"),
                    text("$ 1000.00 Dr"),
                    text("83"),
                    text("84"),
                    ViewCell::Amount(SignedAmount::cr(Paise::new(100_000))),
                ],
            )],
            Vec::new(),
        );
        assert_eq!(
            column_kinds(&r),
            vec![
                ColumnKind::Text,
                ColumnKind::Figure,
                ColumnKind::Figure,
                ColumnKind::Figure,
                ColumnKind::Figure,
            ]
        );
    }

    fn line(label: &str, cells: Vec<ViewCell>) -> ViewRow {
        ViewRow {
            key: None,
            label: label.to_owned(),
            depth: 0,
            kind: ViewRowKind::Item,
            cells,
        }
    }

    fn texts(shape: &Shape, out: &mut Vec<String>) {
        if let Shape::Text(t) = shape {
            out.push(t.galley.text().to_owned());
        } else if let Shape::Vec(inner) = shape {
            for s in inner {
                texts(s, out);
            }
        }
    }

    fn drawn_texts(report: &ViewReport) -> Vec<String> {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            draw(ui, report, 0, false);
        });
        let mut drawn = Vec::new();
        for clipped in &out.shapes {
            texts(&clipped.shape, &mut drawn);
        }
        out.drop_without_applying_deltas();
        drawn
    }

    #[test]
    fn the_stock_summary_draws_a_badge_and_the_bare_value_never_the_reason() {
        // derived: the pickaxe's 70 nos at 470.00 is 32,900.00 (index.html: ITEMS cost 470);
        // the total 13,90,759.00 is the engine's. Neither cell shows the reason; each has a badge.
        let r = report(
            &["HSN", "Quantity", "Unit", "Cost Dr", "Value Dr"],
            vec![
                line(
                    "Steel pickaxe 2.5 kg",
                    vec![
                        ViewCell::Text("none".to_owned()),
                        ViewCell::Empty,
                        ViewCell::Text("nos".to_owned()),
                        ViewCell::Amount(SignedAmount::dr(Paise::new(47_000))),
                        provisional(DrCr::Dr, 3_290_000),
                    ],
                ),
                line(
                    "Monoblock pump 1 HP",
                    vec![
                        ViewCell::Text("8413".to_owned()),
                        ViewCell::Empty,
                        ViewCell::Text("nos".to_owned()),
                        ViewCell::Empty,
                        ViewCell::Amount(SignedAmount::dr(Paise::new(8_340_000))),
                    ],
                ),
            ],
            vec![
                ViewCell::Empty,
                ViewCell::Empty,
                ViewCell::Empty,
                ViewCell::Empty,
                provisional(DrCr::Dr, 139_075_900),
            ],
        );
        let drawn = drawn_texts(&r);
        assert!(
            drawn.iter().all(|t| !t.contains("below zero")),
            "the reason is drawn in a cell: {drawn:?}"
        );
        assert!(drawn.iter().any(|t| t == "32,900.00"), "{drawn:?}");
        // provenance: index.html `stockScreen` line 2355: the total row reads "Total closing
        // stock" followed by the green "engine" tag; the Cost column shows the rate 470.00.
        assert!(
            drawn.iter().any(|t| t == "Total closing stock"),
            "{drawn:?}"
        );
        assert!(drawn.iter().any(|t| t == "engine"), "{drawn:?}");
        assert!(drawn.iter().any(|t| t == "470.00"), "{drawn:?}");
        assert!(drawn.iter().any(|t| t == "13,90,759.00"), "{drawn:?}");
        assert_eq!(
            drawn.iter().filter(|t| *t == "Provisional").count(),
            2,
            "one badge on the item and one on the total: {drawn:?}"
        );
    }

    #[test]
    fn the_profit_and_loss_marks_a_provisional_line_with_a_badge_not_a_label_suffix() {
        // derived: the closing stock 13,90,759.00 sits on the credit side; its line reads
        // "Closing stock" with a badge, not "Closing stock (provisional)".
        let r = report(
            &["Debit", "Particulars", "Credit"],
            vec![line(
                "Opening stock",
                vec![
                    ViewCell::Amount(SignedAmount::dr(Paise::new(91_200_000))),
                    ViewCell::Text("Closing stock".to_owned()),
                    provisional(DrCr::Cr, 139_075_900),
                ],
            )],
            Vec::new(),
        );
        let drawn = drawn_texts(&r);
        assert!(
            drawn.iter().all(|t| !t.contains("(provisional")),
            "{drawn:?}"
        );
        assert!(drawn.iter().all(|t| !t.contains("below zero")), "{drawn:?}");
        assert!(drawn.iter().any(|t| t == "13,90,759.00"), "{drawn:?}");
        assert_eq!(drawn.iter().filter(|t| *t == "Provisional").count(), 1);
    }

    const RETURN_REASON: &str = "debit note DN/0007 returns goods at a rate other than their cost: 6,61,440.00 or 6,56,440.00, 5,000.00 apart";

    fn refused_cell(what: &str) -> ViewCell {
        ViewCell::Unsupported(ledgerly_core::Unsupported {
            what: what.to_owned(),
            reason: RETURN_REASON.to_owned(),
        })
    }

    fn refused_report() -> ViewReport {
        report(
            &["HSN", "Quantity", "Unit", "Cost Dr", "Value Dr"],
            vec![line(
                "Drip lateral",
                vec![
                    ViewCell::Text("none".to_owned()),
                    ViewCell::Empty,
                    ViewCell::Text("nos".to_owned()),
                    refused_cell("stock summary: closing rate of Drip lateral"),
                    refused_cell("stock summary: closing value of Drip lateral"),
                ],
            )],
            vec![
                ViewCell::Empty,
                ViewCell::Empty,
                ViewCell::Empty,
                ViewCell::Empty,
                refused_cell("stock summary: total"),
            ],
        )
    }

    #[test]
    fn a_refused_stock_figure_and_the_total_that_includes_it_draw_not_shown_never_the_reason() {
        // provenance: derived from design/mock-v2/index.html `stock-summary.item-refused`: the
        // item's cost and value cells read "Not shown", the total reads "Not shown: no value for
        // <item>", and the reason is the note's, not the cell's (a cell is too narrow for it).
        let drawn = drawn_texts(&refused_report());
        assert_eq!(
            drawn.iter().filter(|t| t.as_str() == "Not shown").count(),
            3,
            "{drawn:?}"
        );
        assert!(
            drawn
                .iter()
                .any(|t| t.starts_with("Not shown: no value for")),
            "{drawn:?}"
        );
        assert!(
            drawn
                .iter()
                .all(|t| !t.contains("Unsupported") && !t.contains("DN/0007")),
            "{drawn:?}"
        );
    }

    #[test]
    fn the_screen_readers_name_for_a_refused_line_carries_the_full_reason() {
        // provenance: derived (round s96): the reader has no narrow cell, so it hears each cell
        // as the engine wrote it, the reason with it.
        let r = refused_report();
        let name = line_name(r.rows.first().unwrap());
        assert!(name.contains("Drip lateral"), "{name}");
        assert!(name.contains(RETURN_REASON), "{name}");
    }
}

#[cfg(test)]
mod s14_look {
    //! Round s14: the two-sided profit and loss draws plain group lines and shaded bands, and a
    //! date reads as the mock writes it.
    //!
    //! provenance: design/mock-v2/index.html `plScreen`: `band()` is a row on `accent-soft`
    //! (line 2237), group lines are plain `td`s (class `g` carries no weight, line 2236) and only
    //! the Total line is bold; the ledger report's rows write a date as "15 Sep 2026" (`fmtDate`).
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "test code: the fixture is known to build"
    )]

    use super::*;
    use time::macros::date;

    fn two_sided() -> Vec<String> {
        [
            super::super::mock::PL_DEBIT,
            "Particulars",
            super::super::mock::PL_CREDIT,
        ]
        .map(str::to_owned)
        .to_vec()
    }

    fn row(kind: ViewRowKind, label: &str) -> ViewRow {
        ViewRow {
            key: None,
            label: label.to_owned(),
            depth: 0,
            kind,
            cells: Vec::new(),
        }
    }

    #[test]
    fn a_group_line_of_the_two_sided_account_is_plain_but_elsewhere_it_is_bold() {
        let plain = vec!["Group".to_owned(), "Debit".to_owned()];
        assert!(line_is_emphasised(&plain, ViewRowKind::Group));
        assert!(!line_is_emphasised(&two_sided(), ViewRowKind::Group));
        assert!(line_is_emphasised(&two_sided(), ViewRowKind::Subtotal));
    }

    #[test]
    fn a_band_is_a_text_line_of_the_two_sided_account() {
        let band = row(ViewRowKind::Text, "Trading account");
        assert!(is_band(&two_sided(), &band));
        assert!(!is_band(&["Debit".to_owned()], &band));
        assert!(!is_band(
            &two_sided(),
            &row(ViewRowKind::Group, "Purchase Accounts")
        ));
    }

    #[test]
    fn a_date_cell_is_drawn_as_day_month_name_year() {
        assert_eq!(
            drawn_cell_text("Date", &ViewCell::Date(date!(2026 - 09 - 15))),
            "15 Sep 2026"
        );
    }
}

#[cfg(test)]
mod s14_overdue_ink {
    //! The Overdue cell of a bill past its due date is red ink, as the mock draws it.
    //!
    //! provenance: design/mock-v2/index.html:2331: `b.overdue>0 ? <span style="color:var(--bad)">`
    //! and otherwise plain text ("not due", "on demand"). The engine's buckets for a bill past its
    //! due date are `0-30 days` to `Over 90 days`; `Not yet due`, `No due date` and the "Due
    //! today" of a bill 0 days overdue are not overdue and keep plain ink.

    use super::*;

    #[test]
    fn only_a_bucket_past_the_due_date_in_the_overdue_column_is_red() {
        for bucket in ["0-30 days", "31-60 days", "61-90 days", "Over 90 days"] {
            assert!(is_overdue_cell(
                "Overdue",
                &ViewCell::Text(bucket.to_owned())
            ));
        }
        for plain in ["Not yet due", "No due date", "Due today", ""] {
            assert!(!is_overdue_cell(
                "Overdue",
                &ViewCell::Text(plain.to_owned())
            ));
        }
        // The same words in another column are not an overdue mark.
        assert!(!is_overdue_cell(
            "Bill",
            &ViewCell::Text("31-60 days".to_owned())
        ));
    }
}

#[cfg(test)]
mod s14_certificate {
    //! The integrity certificate reads as facts, one per line.
    //!
    //! provenance: design/mock-v2/index.html `audit.integrity`: label and value per line under the
    //! title "Integrity certificate". The values are the engine's cells, passed through.

    #![allow(
        clippy::unwrap_used,
        reason = "test code: the fixture is known to build"
    )]

    use super::*;
    use crate::screens::report_view::{ReportToken, ViewDetail, ViewParams};

    #[test]
    fn each_engine_row_is_one_line_with_its_value_as_written() {
        let row = |label: &str, text: &str| ViewRow {
            key: None,
            label: label.to_owned(),
            depth: 0,
            kind: ViewRowKind::Text,
            // The engine's rows carry the label as their first cell and the value as their second
            // (`ledgerly-reports` `audit.rs` `text_row`).
            cells: vec![
                ViewCell::Text(label.to_owned()),
                ViewCell::Text(text.to_owned()),
            ],
        };
        let report = ViewReport {
            token: ReportToken("t".to_owned()),
            title: "Integrity certificate".to_owned(),
            params: ViewParams {
                period: ledgerly_core::Period::new(
                    time::macros::date!(2026 - 04 - 01),
                    time::macros::date!(2026 - 11 - 20),
                )
                .unwrap(),
                detail: ViewDetail::Detailed,
            },
            columns: vec!["Item".to_owned(), "Value".to_owned()],
            rows: vec![row("Result", "PASS"), row("Events checked", "156")],
            totals: Vec::new(),
            notes: Vec::new(),
        };
        assert_eq!(
            certificate_lines(&report),
            vec![
                ("Result".to_owned(), "PASS".to_owned()),
                ("Events checked".to_owned(), "156".to_owned()),
            ]
        );
    }
}

#[cfg(test)]
mod name_room {
    //! UX review F-17: the free space of a line goes to the text that needs it.
    use super::*;
    use crate::screens::report_view::ViewRow;

    #[test]
    fn an_item_s_name_gets_more_room_than_its_code_and_unit() {
        // provenance: derived, `stock-summary.default`: at the 960 points of a 1280 point window
        // the mock shows "Drip lateral 16 mm, 400 m" whole: 25 letters of about 7 points and the
        // paddings make 195.
        let row = ViewRow {
            key: None,
            label: "Drip lateral 16 mm, 400 m".to_owned(),
            depth: 0,
            kind: ViewRowKind::Ledger,
            cells: ["3917", "roll"]
                .map(|text| ViewCell::Text(text.to_owned()))
                .to_vec(),
        };
        let report = super::provisional_marks::report(&["HSN", "Unit"], vec![row], Vec::new());
        // The three figure columns take 170 points each.
        let cols = Columns::new(&report, 960.0 - 3.0 * 170.0);
        assert!(cols.label.1 >= 195.0, "{:?}", cols.label);
    }
}

#[cfg(test)]
mod s43_wide {
    //! Round s43: a table of figures alone in many columns (a Daily balance sheet, a column a
    //! day) scrolls sideways rather than cutting its figures short.
    //!
    //! provenance: derived. 30 columns at 96 points and a 200-point label need 3,080 points; a
    //! table with a text cell, or of one column, fits the card as before (0).
    #![allow(
        clippy::unwrap_used,
        reason = "test code: the fixture is known to build"
    )]

    use super::*;
    use crate::screens::report_view::{ReportToken, ViewDetail, ViewParams, ViewRow, ViewRowKind};

    fn report(columns: usize, cell: ViewCell) -> ViewReport {
        ViewReport {
            token: ReportToken("t".to_owned()),
            title: "Balance Sheet".to_owned(),
            params: ViewParams {
                period: ledgerly_core::Period::new(
                    time::macros::date!(2026 - 04 - 01),
                    time::macros::date!(2026 - 04 - 30),
                )
                .unwrap(),
                detail: ViewDetail::Condensed,
            },
            columns: (1..=columns).map(|d| format!("{d:02}-Apr-2026")).collect(),
            rows: vec![ViewRow {
                key: None,
                label: "Cash".to_owned(),
                depth: 0,
                kind: ViewRowKind::Ledger,
                cells: vec![cell; columns],
            }],
            totals: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// 30 figure columns of 96 px after the 240 px label (round s45: the mock's `min-width:240px`;
    /// 3,080 when the label was 200 px).
    #[test]
    fn many_columns_of_figures_scroll_sideways() {
        let figure = ViewCell::Signed(ledgerly_core::Paise::new(350_000_000));
        assert!((wide_width(&report(30, figure.clone())) - 3_120.0).abs() < 0.5);
        assert!(wide_width(&report(1, figure)).abs() < 0.5);
        assert!(wide_width(&report(30, ViewCell::Text("x".to_owned()))).abs() < 0.5);
    }

    /// Round s57: quarters are headed by their range ("01-Apr-2026 to 30-Jun-2026"); each keeps
    /// [`RANGE_FIGURE`], so neither the heading nor a balance such as "1,93,500.00 Dr" is cut.
    #[test]
    fn columns_headed_by_a_period_keep_room_for_the_range() {
        let figure = ViewCell::Signed(ledgerly_core::Paise::new(350_000_000));
        let mut quarters = report(4, figure);
        quarters.columns = vec![
            "01-Apr-2026 to 30-Jun-2026".to_owned(),
            "01-Jul-2026 to 30-Sep-2026".to_owned(),
            "01-Oct-2026 to 20-Nov-2026".to_owned(),
            "Total".to_owned(),
        ];
        // derived: 240 + 4 x 220 (the figure columns share the widest's width).
        assert!((wide_width(&quarters) - 1_120.0).abs() < 0.5);
        // Each quarter is drawn at least that wide, not cut to the 170 px of a lone figure.
        let cols = Columns::new(&quarters, wide_width(&quarters));
        for col in cols.cols.iter().take(3) {
            let ((from, to), _) = col.unwrap();
            assert!(to - from >= RANGE_FIGURE - 0.5, "{} wide", to - from);
        }
    }

    // derived (round s110): 300 points shared 10 : 10 : 40 are 50, 50 and 200. The first needs 90,
    // so it takes 40 from the two that have spare room (0 and 140 of it): 90, 50, 160. When the
    // needs are more than the room, the shares stay.
    #[test]
    fn a_short_text_is_not_cut_beside_a_column_with_room_to_spare() {
        let kinds = [ColumnKind::Text; 3];
        let near = |got: Vec<f32>, want: [f32; 3]| {
            assert!(
                got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.1),
                "{got:?} not {want:?}"
            );
        };
        let letters = [10.0, 10.0, 40.0];
        near(
            text_widths(&kinds, 300.0, &letters, &[90.0, 50.0, 60.0]),
            [90.0, 50.0, 160.0],
        );
        near(
            text_widths(&kinds, 300.0, &letters, &[200.0, 50.0, 200.0]),
            [50.0, 50.0, 200.0],
        );
    }

    // derived (round s110): the Auto Column balance sheet writes its figures as text; with eight
    // months it needs 240 + 8 x 96 = 1,008 points, so on a narrow page it scrolls and its names
    // stay whole instead of being cut to "C...".
    #[test]
    fn the_monthly_balance_sheet_scrolls_and_keeps_its_names() {
        let months = report(8, ViewCell::Text("1,06,71,500.00".to_owned()));
        assert!((wide_width(&months) - 1_008.0).abs() < 0.5);
        for figure in ["0.00", "12,500.00 Dr", "\u{2212}5.25"] {
            assert!(is_figure_text(figure), "{figure}");
        }
        for word in ["", "3917", "SI/0412", "Not yet due", "1.5", ".00"] {
            assert!(!is_figure_text(word), "{word}");
        }
    }

    /// Round s44: a table that scrolls sideways keeps its label column at [`WIDE_LABEL`], as the
    /// mock's `trial-balance.daily` keeps the ledger's name whole, rather than the narrowest fill.
    #[test]
    fn a_table_that_scrolls_sideways_keeps_its_label_wide() {
        let figure = ViewCell::Signed(ledgerly_core::Paise::new(350_000_000));
        let mut paired = report(60, figure.clone());
        paired.columns = (1..=30)
            .flat_map(|d| {
                [
                    format!("{d:02}-Apr-2026 Debit"),
                    format!("{d:02}-Apr-2026 Credit"),
                ]
            })
            .collect();
        for wide in [report(30, figure), paired] {
            let width = wide_width(&wide);
            let cols = Columns::new(&wide, width);
            let (from, to) = cols.label;
            assert!(
                to - from >= WIDE_LABEL - 0.5,
                "label {} wide in a table {width} wide",
                to - from
            );
        }
    }

    /// Round s45 (coordinator ruling 2026-12-07): the mock's monthly and daily tables give their
    /// label column `min-width:240px` (`design/mock-v2/index.html`, `tbMonthly`, `bsGroupMonthly`),
    /// so a name such as "Saptagiri Commercial Bank A/c" stays whole.
    #[test]
    fn a_table_that_scrolls_sideways_keeps_the_mocks_240_px_label() {
        let figure = ViewCell::Signed(ledgerly_core::Paise::new(350_000_000));
        let wide = report(24, figure);
        let width = wide_width(&wide);
        let cols = Columns::new(&wide, width);
        let (from, to) = cols.label;
        assert!(to - from >= 239.5, "label {} wide", to - from);
    }
}
