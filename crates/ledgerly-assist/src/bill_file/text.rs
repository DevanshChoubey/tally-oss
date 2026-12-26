//! Putting the characters of a page into words and lines of words.

use super::font::UNKNOWN;
use super::matrix::{ONE, times};
use crate::bill_file::PDF_TEXT_PERMILLE;
use crate::ocr::OcrLine;
use crate::review::NEEDS_REVIEW_PERMILLE;

/// A character on the page, in millionths of the page's units from its top left corner.
#[derive(Debug, Clone)]
pub(super) struct Shown {
    pub text: String,
    pub x0: i64,
    pub x1: i64,
    /// The line it stands on.
    pub baseline: i64,
    /// The letter height.
    pub size: i64,
    /// Drawn so that it can be seen.
    pub seen: bool,
    /// When it was drawn, among everything on the page.
    pub order: usize,
}

/// A stretch of text with no column's gap in it.
#[derive(Debug, Clone)]
pub(super) struct Run {
    pub text: String,
    pub x0: i64,
    pub x1: i64,
    pub baseline: i64,
    pub size: i64,
    pub seen: bool,
    pub order: usize,
}

impl Run {
    fn from(c: &Shown) -> Run {
        Run {
            text: c.text.clone(),
            x0: c.x0,
            x1: c.x1,
            baseline: c.baseline,
            size: c.size,
            seen: c.seen,
            order: c.order,
        }
    }

    /// Adds the next character when it goes on with this text. A gap under 0.15 of the letter
    /// height is spacing inside a word and one up to 0.35 a word space. A wider one is a word
    /// space only when a space character fills it, up to 0.7 (a typewriter font's space is 0.6): the cells of a tight table stand
    /// that close with nothing between them.
    fn add(&mut self, c: &Shown, spaced: bool) -> bool {
        let gap = c.x0.saturating_sub(self.x1);
        let part = |hundredths: i64| times(self.size, hundredths * (ONE / 100));
        let same_line = (c.baseline - self.baseline).abs() <= part(15)
            && (c.size - self.size).abs() <= part(15)
            && c.seen == self.seen;
        if !same_line || gap < -part(30) || gap > part(if spaced { 70 } else { 35 }) {
            return false;
        }
        if gap > part(15) && !self.text.ends_with(' ') {
            self.text.push(' ');
        }
        self.text.push_str(&c.text);
        self.x1 = self.x1.max(c.x1);
        true
    }

    pub(super) fn words(&self) -> usize {
        self.text.split_whitespace().count()
    }

    /// The share of characters the font does not name, against `limit` in a hundred.
    pub(super) fn count_unknown(&self) -> (usize, usize) {
        let unknown = self.text.chars().filter(|c| *c == UNKNOWN).count();
        (unknown, self.text.chars().count())
    }

    /// As a line for the bill reader, the box from the page's top left corner in whole units.
    pub(super) fn line(&self, page: u32) -> OcrLine {
        let whole = |v: i64| u32::try_from((v / ONE).max(0)).unwrap_or(u32::MAX);
        let top = self.baseline - times(self.size, 8 * (ONE / 10));
        // In the scripts of India the order of the shapes drawn is not that of the letters, so a
        // text taken from the shapes can differ from the word seen.
        let indic = |c: char| matches!(c, '\u{0900}'..='\u{0DFF}');
        let sure = self.seen && !self.text.contains(|c| c == UNKNOWN || indic(c));
        OcrLine {
            page,
            text: self.text.trim().to_owned(),
            bbox: [
                whole(self.x0),
                whole(top),
                whole(self.x1 - self.x0).max(1),
                whole(self.size).max(1),
            ],
            confidence_permille: if sure {
                PDF_TEXT_PERMILLE
            } else {
                NEEDS_REVIEW_PERMILLE
            },
            tilt_permille: None,
        }
    }
}

/// Joins characters, in the order they were drawn, into runs. A space only says that the next
/// character begins a word: how far apart they stand decides whether it begins a column.
pub(super) fn into_runs(shown: &[Shown]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut spaced = false;
    for c in shown {
        if c.text.trim().is_empty() {
            spaced = true;
            continue;
        }
        let joined = runs.last_mut().is_some_and(|run| {
            let before = run.text.len();
            let joined = run.add(c, spaced);
            // Two words set close, with a space character between them.
            if joined && spaced && !run.text.get(..=before).is_some_and(|t| t.ends_with(' ')) {
                run.text.insert(before, ' ');
            }
            joined
        });
        if !joined {
            runs.push(Run::from(c));
        }
        spaced = false;
    }
    without_doubles(runs)
}

/// Leaves out a text drawn a second time over itself, which is how some programs print bold.
fn without_doubles(runs: Vec<Run>) -> Vec<Run> {
    let mut kept: Vec<Run> = Vec::new();
    for run in runs {
        let near = |a: i64, b: i64| (a - b).abs() <= 2 * ONE;
        let double = kept.iter().rev().take(50).any(|k| {
            k.text == run.text
                && k.seen == run.seen
                && near(k.x0, run.x0)
                && near(k.baseline, run.baseline)
        });
        if !double {
            kept.push(run);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters 5 wide and 10 high, at the places given.
    fn letters(text: &str, places: &[i64]) -> Vec<Shown> {
        text.chars()
            .zip(places)
            .map(|(c, x)| Shown {
                text: c.to_string(),
                x0: x * ONE,
                x1: (x + 5) * ONE,
                baseline: 100 * ONE,
                size: 10 * ONE,
                seen: true,
                order: 0,
            })
            .collect()
    }

    fn texts(shown: &[Shown]) -> Vec<String> {
        into_runs(shown).into_iter().map(|r| r.text).collect()
    }

    #[test]
    fn gaps_make_words_and_columns() {
        // Letters touching; 3 apart (0.3 of the height); 8 apart (0.8).
        assert_eq!(texts(&letters("abc", &[0, 5, 10])), ["abc"]);
        assert_eq!(texts(&letters("abc", &[0, 5, 13])), ["ab c"]);
        assert_eq!(texts(&letters("abc", &[0, 5, 18])), ["ab", "c"]);
        // A space character between letters set close still parts them.
        assert_eq!(texts(&letters("a b", &[0, 5, 6])), ["a b"]);
    }

    #[test]
    fn a_text_drawn_twice_is_one() {
        let mut twice = letters("ab", &[0, 5]);
        twice.extend(letters("ab", &[0, 5]));
        assert_eq!(texts(&twice), ["ab"]);
    }
}
