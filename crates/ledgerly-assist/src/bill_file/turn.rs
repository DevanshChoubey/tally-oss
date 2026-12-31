//! Which way up a picture of a bill stands (round s113).
//!
//! A phone held over a bill often stores the photo on its side or upside down, and its EXIF
//! orientation does not say so. The OCR reader makes little of such a picture. So the picture is
//! read as it is, and only when that reading does not look like a bill is it read at the other
//! three turns. A turn is taken only when its reading is better than every other by a clear
//! margin; else the picture stays as it was.
//!
//! Two things are counted in a reading:
//! - the different words a printed bill carries ([`BILL_WORDS`]): text that lies on its side or
//!   on its head does not spell them;
//! - the letters and figures that stand in pieces shaped like words and amounts, which is all a
//!   handwritten bill, or one with no English on it, can show.

use std::collections::BTreeSet;

use image::ImageFormat;
use ledgerly_core::CancelToken;

use super::{as_png, decode_picture};
use crate::ocr::OcrOutput;
use crate::seam::AssistError;

/// Words a supplier's bill prints in English.
const BILL_WORDS: [&str; 19] = [
    "amount",
    "bill",
    "cgst",
    "date",
    "description",
    "gst",
    "gstin",
    "hsn",
    "igst",
    "invoice",
    "qty",
    "quantity",
    "rate",
    "rupees",
    "sgst",
    "tax",
    "taxable",
    "total",
    "value",
];
/// A reading with this many different bill words is a bill the right way up.
const CLEARLY_A_BILL: usize = 3;
/// A turn taken by its letters and figures alone has at least this many: about a dozen words.
const LEAST_WEIGHT: usize = 60;
/// A picture with a shorter side below this holds no bill a reader could make out.
const LEAST_SIDE: u32 = 100;

/// How a picture was turned before it was read, clockwise.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PageTurn {
    /// As the file holds it, its EXIF orientation applied.
    #[default]
    Unturned,
    /// A quarter clockwise.
    Right,
    /// Half round.
    Half,
    /// A quarter anticlockwise.
    Left,
}

impl PageTurn {
    /// The turn in degrees clockwise, as a stored draft keeps it.
    pub fn degrees(self) -> u16 {
        match self {
            PageTurn::Unturned => 0,
            PageTurn::Right => 90,
            PageTurn::Half => 180,
            PageTurn::Left => 270,
        }
    }

    /// The turn of `degrees` clockwise; `None` for anything but 0, 90, 180 and 270.
    pub fn from_degrees(degrees: u64) -> Option<PageTurn> {
        match degrees {
            0 => Some(PageTurn::Unturned),
            90 => Some(PageTurn::Right),
            180 => Some(PageTurn::Half),
            270 => Some(PageTurn::Left),
            _ => None,
        }
    }

    /// `image` turned this way.
    pub fn apply(self, image: image::DynamicImage) -> image::DynamicImage {
        match self {
            PageTurn::Unturned => image,
            PageTurn::Right => image.rotate90(),
            PageTurn::Half => image.rotate180(),
            PageTurn::Left => image.rotate270(),
        }
    }
}

/// What a reading shows of being the right way up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sense {
    /// The different [`BILL_WORDS`].
    words: usize,
    /// Letters and figures in pieces shaped like words and amounts.
    weight: usize,
}

impl Sense {
    fn of(read: &OcrOutput) -> Sense {
        let mut words = BTreeSet::new();
        let mut weight = 0_usize;
        for line in &read.lines {
            for run in line.text.split(|c: char| !c.is_alphabetic()) {
                let lower = run.to_lowercase();
                if let Some(word) = BILL_WORDS.iter().find(|w| **w == lower) {
                    words.insert(*word);
                }
                let long = run.chars().count();
                if long >= 4 {
                    weight = weight.saturating_add(long);
                }
            }
            for figure in line
                .text
                .split(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
            {
                weight = weight.saturating_add(figure_weight(figure));
            }
        }
        Sense {
            words: words.len(),
            weight,
        }
    }

    /// Whether this reading is better than `other` by a clear margin.
    fn clearly_beats(self, other: Sense) -> bool {
        let by_words = self.words >= other.words.saturating_add(2) && self.weight > other.weight;
        let by_weight = self.words >= other.words
            && self.weight >= LEAST_WEIGHT
            && self.weight >= other.weight.saturating_mul(2);
        by_words || by_weight
    }
}

/// The digits of an amount with two decimals, or of a number of five digits and more.
fn figure_weight(figure: &str) -> usize {
    let figure = figure.trim_matches([',', '.']);
    let digits = |text: &str| text.chars().filter(char::is_ascii_digit).count();
    let amount = figure
        .rsplit_once('.')
        .is_some_and(|(whole, paise)| digits(whole) > 0 && paise.len() == 2 && digits(paise) == 2);
    if amount {
        return digits(figure);
    }
    figure
        .split([',', '.'])
        .map(str::len)
        .filter(|long| *long >= 5)
        .sum()
}

/// Reads the picture `png` through `read`, turned the way it reads best. The lines' boxes are in
/// the pixels of the turned picture.
///
/// A picture whose first reading is clearly a bill is read once. A turn whose reading fails is
/// passed over.
///
/// # Errors
/// What `read` returns for the picture as it is, and [`AssistError::Cancelled`].
pub fn read_turned(
    png: &[u8],
    read: impl Fn(&[u8]) -> Result<OcrOutput, AssistError>,
    cancel: &CancelToken,
) -> Result<(OcrOutput, PageTurn), AssistError> {
    let first = read(png)?;
    let as_it_is = Sense::of(&first);
    let unturned = |first| Ok((first, PageTurn::Unturned));
    if as_it_is.words >= CLEARLY_A_BILL {
        return unturned(first);
    }
    // A picture that does not decode here was the reader's to refuse.
    let Ok(picture) = decode_picture(png, ImageFormat::Png, false) else {
        return unturned(first);
    };
    if picture.width().min(picture.height()) < LEAST_SIDE {
        return unturned(first);
    }
    let mut others: Vec<(Sense, OcrOutput, PageTurn)> = Vec::new();
    for turn in [PageTurn::Right, PageTurn::Left, PageTurn::Half] {
        if cancel.is_cancelled() {
            return Err(AssistError::Cancelled);
        }
        let turned = match as_png(&turn.apply(picture.clone())) {
            Ok(turned) => turned,
            Err(e) => {
                tracing::warn!(degrees = turn.degrees(), error = %e, "turn not tried");
                continue;
            }
        };
        match read(&turned) {
            Ok(output) => {
                let sense = Sense::of(&output);
                // The right way up: the turns left can not spell a bill's words.
                if sense.words >= CLEARLY_A_BILL && sense.clearly_beats(as_it_is) {
                    return Ok((output, turn));
                }
                others.push((sense, output, turn));
            }
            Err(AssistError::Cancelled) => return Err(AssistError::Cancelled),
            Err(e) => {
                tracing::warn!(degrees = turn.degrees(), error = %e, "turn not read");
            }
        }
    }
    if cancel.is_cancelled() {
        return Err(AssistError::Cancelled);
    }
    let best = others.iter().position(|(sense, _, turn)| {
        sense.clearly_beats(as_it_is)
            && others
                .iter()
                .all(|(other, _, of)| of == turn || sense.clearly_beats(*other))
    });
    match best {
        Some(at) => {
            let (_, output, turn) = others.swap_remove(at);
            Ok((output, turn))
        }
        None => unturned(first),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::OcrLine;

    fn sense(text: &str) -> Sense {
        Sense::of(&OcrOutput {
            doc_hash: String::new(),
            lines: vec![OcrLine {
                page: 1,
                text: text.to_owned(),
                bbox: [0; 4],
                confidence_permille: 0,
                tilt_permille: None,
            }],
        })
    }

    #[test]
    fn words_amounts_and_long_numbers_are_counted_and_scraps_are_not() {
        // GSTIN 5 letters; 1,180.00 six digits; 560001 six digits; `ab`, `12` and `4.5` none.
        assert_eq!(
            sense("GSTIN: ab 12 4.5 1,180.00 560001."),
            Sense {
                words: 1,
                weight: 17
            }
        );
        // A word counts once however often it stands, and only whole.
        assert_eq!(sense("Total total TOTAL subtotals").words, 1);
    }

    #[test]
    fn a_turn_is_stored_in_degrees_and_read_back() {
        for turn in [
            PageTurn::Unturned,
            PageTurn::Right,
            PageTurn::Half,
            PageTurn::Left,
        ] {
            assert_eq!(PageTurn::from_degrees(turn.degrees().into()), Some(turn));
        }
        assert_eq!(PageTurn::from_degrees(45), None);
    }
}
