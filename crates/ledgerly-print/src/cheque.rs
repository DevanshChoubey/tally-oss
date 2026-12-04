//! A cheque printed on a layout the user defines in millimetres (round s25).
//!
//! The cheque book set-up of the accounting product takes the cheque's dimensions in millimetres
//! and downloads each bank's format online
//! (`help.tallysolutions.com/cheque-payments-set-up/`, read
//! 2026-11-29); no bank format is built in here. The layout's field names are ours, because the
//! product's appear only in screenshots. Nothing has a default: every position comes from the
//! layout and every printed value from the voucher ([`ChequeFields`]).
//!
//! A layout is TOML:
//!
//! ```toml
//! width_mm = 203
//! height_mm = 92
//! date = { x_mm = 160, y_mm = 10, width_mm = 40 }
//! payee = { x_mm = 20, y_mm = 25, width_mm = 150 }
//! amount_words = { x_mm = 20, y_mm = 40, width_mm = 120 }
//! amount_figures = { x_mm = 160, y_mm = 40, width_mm = 40 }
//! ```
//!
//! `x_mm` is the left edge and `y_mm` the baseline of the first line, from the top-left corner of
//! the cheque; text wraps inside `width_mm`, each further line one line lower. The date prints as
//! `DD-MM-YYYY`, the figures as Indian digit grouping with two decimals, and the words as
//! `ledgerly_core::format::amount_in_words` writes them, all at 10 points in Helvetica. Text that
//! would run past the cheque's edge, and characters no built-in font has, are refused.

use ledgerly_core::format::{amount_in_words, format_inr};
use ledgerly_core::{Date, Paise};
use serde::Deserialize;

use crate::pdf::PrintedDocument;
use crate::template::PrintError;

/// Text size on the cheque, in points.
const SIZE: i32 = 10;

/// Where one value prints, in whole millimetres from the cheque's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spot {
    /// Left edge.
    pub x_mm: u16,
    /// Baseline of the first line.
    pub y_mm: u16,
    /// Width the text wraps in.
    pub width_mm: u16,
}

/// A cheque layout: the cheque's size and where each value prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChequeLayout {
    /// The cheque's width.
    pub width_mm: u16,
    /// The cheque's height.
    pub height_mm: u16,
    /// The cheque's date.
    pub date: Spot,
    /// The payee's name.
    pub payee: Spot,
    /// The amount in words.
    pub amount_words: Spot,
    /// The amount in figures.
    pub amount_figures: Spot,
}

impl ChequeLayout {
    /// Reads a layout from TOML (see the module docs).
    ///
    /// # Errors
    /// [`PrintError::Parse`] when the text is not valid TOML, a key is missing, unknown or of the
    /// wrong type, the cheque has no size, or a spot does not lie on the cheque.
    pub fn from_toml(text: &str) -> Result<Self, PrintError> {
        let layout: ChequeLayout =
            toml::from_str(text).map_err(|e| PrintError::Parse(e.to_string()))?;
        if layout.width_mm == 0 || layout.height_mm == 0 {
            return Err(PrintError::Parse(
                "the cheque's width_mm and height_mm must be more than zero".to_owned(),
            ));
        }
        for (name, spot) in layout.spots() {
            let right = u32::from(spot.x_mm) + u32::from(spot.width_mm);
            if spot.width_mm == 0
                || right > u32::from(layout.width_mm)
                || spot.y_mm == 0
                || spot.y_mm > layout.height_mm
            {
                return Err(PrintError::Parse(format!(
                    "{name} must lie on the cheque: x_mm + width_mm at most {} and y_mm from 1 to {}, width_mm more than zero",
                    layout.width_mm, layout.height_mm
                )));
            }
        }
        Ok(layout)
    }

    fn spots(&self) -> [(&'static str, Spot); 4] {
        [
            ("date", self.date),
            ("payee", self.payee),
            ("amount_words", self.amount_words),
            ("amount_figures", self.amount_figures),
        ]
    }
}

/// The values a cheque prints, all taken from the voucher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChequeFields {
    /// The cheque's date.
    pub date: Date,
    /// Who the cheque is made out to.
    pub payee: String,
    /// The amount.
    pub amount: Paise,
}

/// Millimetres to whole points (72 per 25.4 mm), rounded to the nearest point.
fn points(mm: u16) -> i32 {
    (i32::from(mm) * 720 + 127) / 254
}

/// Prints the cheque on one page the size of the cheque.
///
/// # Errors
/// [`PrintError::Unsupported`] for a character no built-in font has, and
/// [`PrintError::Render`] when wrapped text would run past the bottom of the cheque.
pub fn render_cheque(
    layout: &ChequeLayout,
    fields: &ChequeFields,
) -> Result<PrintedDocument, PrintError> {
    let date = format!(
        "{:02}-{:02}-{:04}",
        fields.date.day(),
        u8::from(fields.date.month()),
        fields.date.year()
    );
    let values = [
        ("date", layout.date, date),
        ("payee", layout.payee, fields.payee.clone()),
        (
            "amount_words",
            layout.amount_words,
            amount_in_words(fields.amount),
        ),
        (
            "amount_figures",
            layout.amount_figures,
            format_inr(fields.amount),
        ),
    ];
    let height = points(layout.height_mm);
    let mut texts: Vec<(i32, i32, i32, String)> = Vec::new();
    for (name, spot, value) in values {
        let x = points(spot.x_mm);
        let mut baseline = points(spot.y_mm);
        for line in crate::pdf::wrap_text(&value, points(spot.width_mm), SIZE) {
            if baseline > height {
                return Err(PrintError::Render {
                    reason: format!(
                        "the {name} does not fit: its lines run past the bottom of the cheque"
                    ),
                });
            }
            texts.push((x, baseline, SIZE, line));
            baseline = baseline.saturating_add(crate::pdf::line_height(SIZE));
        }
    }
    crate::pdf::free_page(points(layout.width_mm), height, &texts)
}
