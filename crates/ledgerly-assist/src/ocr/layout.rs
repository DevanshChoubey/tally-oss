//! Where the text stands on the page: pieces of text put into rows and joined into segments.
//!
//! An OCR engine cuts a printed row where it likes: `CGST @ 9%` on the left of the page and
//! `1,350.00` on its right come back as two lines. This module puts the pieces of a page into
//! rows, allowing for a page photographed at a slight tilt, and joins the pieces of a row that
//! stand a space apart into one [`Segment`]. It reads no meaning and changes no character.
//!
//! All arithmetic is on whole pixels; the tilt is a slope in thousandths.

use super::OcrLine;

/// The steepest tilt tried, in thousandths (60 is about 3.4 degrees).
const MAX_SLOPE: i64 = 60;
/// The step between the slopes tried.
const SLOPE_STEP: i64 = 2;

/// One recognised line of text with its box, as whole pixels.
#[derive(Debug, Clone)]
pub(super) struct Piece {
    pub text: String,
    pub x0: i64,
    pub x1: i64,
    pub top: i64,
    pub bottom: i64,
    pub confidence: u16,
    /// How far the engine says this piece leans, in thousandths.
    pub lean: Option<i64>,
}

/// Pieces of one row that stand a space apart, read as one text.
#[derive(Debug, Clone)]
pub(super) struct Segment {
    pub page: u32,
    pub text: String,
    pub x0: i64,
    pub x1: i64,
    /// Height of the middle of the text once the tilt is taken out.
    pub y: i64,
    pub height: i64,
    pub bbox: [u32; 4],
    pub confidence: u16,
    /// Whether the text has a place on the page (a cloud answer has none).
    pub placed: bool,
    pub pieces: Vec<Piece>,
}

impl Segment {
    /// The lean the engine gives this text's own pieces, the middle one.
    pub(super) fn lean(&self) -> Option<i64> {
        middle(self.pieces.iter().filter_map(|p| p.lean).collect())
    }

    /// Some of this segment's pieces as a segment of their own.
    pub(super) fn part(&self, pieces: &[Piece]) -> Segment {
        let least = |f: fn(&Piece) -> i64| pieces.iter().map(f).min().unwrap_or(0);
        let most = |f: fn(&Piece) -> i64| pieces.iter().map(f).max().unwrap_or(0);
        let (x0, x1) = (least(|p| p.x0), most(|p| p.x1));
        let (top, bottom) = (least(|p| p.top), most(|p| p.bottom));
        let whole = |v: i64| u32::try_from(v.max(0)).unwrap_or(u32::MAX);
        Segment {
            page: self.page,
            text: joined(pieces.iter().map(|p| p.text.as_str())),
            x0,
            x1,
            y: self.y,
            height: self.height,
            bbox: [whole(x0), whole(top), whole(x1 - x0), whole(bottom - top)],
            confidence: pieces.iter().map(|p| p.confidence).min().unwrap_or(0),
            placed: self.placed,
            pieces: pieces.to_vec(),
        }
    }

    /// Whether the two ranges share at least a third of the narrower one.
    pub(super) fn stands_over(&self, other: &Segment) -> bool {
        let shared = self.x1.min(other.x1) - self.x0.max(other.x0);
        let narrower = (self.x1 - self.x0).min(other.x1 - other.x0).max(1);
        shared * 3 >= narrower
    }
}

/// A row of segments, left to right, as indexes into [`Layout::segments`].
#[derive(Debug, Clone)]
pub(super) struct Row {
    pub page: u32,
    pub y: i64,
    pub height: i64,
    pub segments: Vec<usize>,
}

/// The rows of a document, in reading order.
#[derive(Debug, Default)]
pub(super) struct Layout {
    pub segments: Vec<Segment>,
    pub rows: Vec<Row>,
    /// Pages whose tilt could be read two ways: nothing on them is paired across a row.
    pub unsure_pages: Vec<u32>,
}

impl Layout {
    pub(super) fn new(lines: &[OcrLine]) -> Layout {
        let mut layout = Layout::default();
        let mut pages: Vec<u32> = lines.iter().map(|l| l.page).collect();
        pages.sort_unstable();
        pages.dedup();
        for page in pages {
            let mut placed: Vec<Placed> = Vec::new();
            let mut loose: Vec<Placed> = Vec::new();
            for line in lines.iter().filter(|l| l.page == page) {
                if line.text.trim().is_empty() {
                    continue;
                }
                let p = Placed::new(line);
                if p.has_place() {
                    placed.push(p);
                } else {
                    loose.push(p);
                }
            }
            let slope = tilt(&placed);
            if slope.is_none() {
                layout.unsure_pages.push(page);
            }
            for p in &mut placed {
                p.level(slope.unwrap_or(0));
            }
            for row in into_rows(placed) {
                layout.add_row(page, row, true);
            }
            for p in loose {
                layout.add_row(page, vec![p], false);
            }
        }
        layout
    }

    fn add_row(&mut self, page: u32, mut row: Vec<Placed>, placed: bool) {
        row.sort_by_key(|a| (a.piece.x0, a.piece.x1));
        let count = i64::try_from(row.len()).unwrap_or(1).max(1);
        let y = row.iter().map(|p| p.y).sum::<i64>() / count;
        let height = row.iter().map(|p| p.height).max().unwrap_or(1);
        let mut indexes = Vec::new();
        let mut run: Vec<Placed> = Vec::new();
        for next in row {
            let joins = run.last().is_some_and(|last| last.runs_into(&next));
            if !joins && !run.is_empty() {
                indexes.push(self.add_segment(page, &run, placed));
                run.clear();
            }
            run.push(next);
        }
        if !run.is_empty() {
            indexes.push(self.add_segment(page, &run, placed));
        }
        self.rows.push(Row {
            page,
            y,
            height,
            segments: indexes,
        });
    }

    fn add_segment(&mut self, page: u32, run: &[Placed], placed: bool) -> usize {
        let text = joined(run.iter().map(|p| p.piece.text.as_str()));
        let least = |f: fn(&Piece) -> i64| run.iter().map(|p| f(&p.piece)).min().unwrap_or(0);
        let most = |f: fn(&Piece) -> i64| run.iter().map(|p| f(&p.piece)).max().unwrap_or(0);
        let (x0, x1) = (least(|p| p.x0), most(|p| p.x1));
        let (top, bottom) = (least(|p| p.top), most(|p| p.bottom));
        let count = i64::try_from(run.len()).unwrap_or(1).max(1);
        let whole = |v: i64| u32::try_from(v.max(0)).unwrap_or(u32::MAX);
        self.segments.push(Segment {
            page,
            text,
            x0,
            x1,
            y: run.iter().map(|p| p.y).sum::<i64>() / count,
            height: run.iter().map(|p| p.height).max().unwrap_or(1),
            bbox: [whole(x0), whole(top), whole(x1 - x0), whole(bottom - top)],
            confidence: run.iter().map(|p| p.piece.confidence).min().unwrap_or(0),
            placed,
            pieces: run.iter().map(|p| p.piece.clone()).collect(),
        });
        self.segments.len().saturating_sub(1)
    }

    pub(super) fn segment(&self, index: usize) -> Option<&Segment> {
        self.segments.get(index)
    }

    /// The segments of a row, left to right, with their indexes.
    pub(super) fn row_segments<'a>(
        &'a self,
        row: &'a Row,
    ) -> impl DoubleEndedIterator<Item = (usize, &'a Segment)> + 'a {
        row.segments
            .iter()
            .filter_map(|i| self.segments.get(*i).map(|s| (*i, s)))
    }
}

fn joined<'a>(texts: impl Iterator<Item = &'a str>) -> String {
    texts.collect::<Vec<_>>().join(" ")
}

/// A piece on its way into a row.
#[derive(Debug, Clone)]
struct Placed {
    piece: Piece,
    /// The middle of its height, the tilt taken out by [`Placed::level`].
    y: i64,
    height: i64,
    lean: Option<i64>,
}

impl Placed {
    fn new(line: &OcrLine) -> Placed {
        let [x, y, w, h] = line.bbox.map(i64::from);
        Placed {
            piece: Piece {
                text: line.text.trim().to_owned(),
                x0: x,
                x1: x + w,
                top: y,
                bottom: y + h,
                confidence: line.confidence_permille,
                lean: line.tilt_permille.map(i64::from),
            },
            y: y + h / 2,
            height: h.max(1),
            lean: line.tilt_permille.map(i64::from),
        }
    }

    fn has_place(&self) -> bool {
        self.piece.x1 > self.piece.x0 && self.piece.bottom > self.piece.top
    }

    fn centre(&self) -> i64 {
        i64::midpoint(self.piece.x0, self.piece.x1)
    }

    fn level(&mut self, slope: i64) {
        self.y -= slope * self.centre() / 1000;
    }

    /// Whether `next` stands at most a wide space to the right of this piece, so the two are one
    /// text. A word space is about a quarter of the letter height; columns stand further apart.
    fn runs_into(&self, next: &Placed) -> bool {
        let gap = next.piece.x0 - self.piece.x1;
        let height = self.height.min(next.height);
        gap * 5 <= height * 3 && gap * 4 >= -height
    }

    /// Whether the two cover the same stretch of the page's width, so they cannot be on one row.
    fn collides(&self, other: &Placed) -> bool {
        let shared = self.piece.x1.min(other.piece.x1) - self.piece.x0.max(other.piece.x0);
        let narrower = (self.piece.x1 - self.piece.x0).min(other.piece.x1 - other.piece.x0);
        shared * 3 > narrower
    }
}

/// The page's tilt in thousandths: the slope at which the most pieces stand level with another.
///
/// Rows set evenly under each other fit a second, false slope nearly as well: the one that puts
/// each figure beside the label one row up or down. Every figure would then be read for the wrong
/// label. The boxes tell the two apart: a box around leaning text is higher the wider it is.
/// `None` when they do not, so that the rows cannot be told.
fn tilt(pieces: &[Placed]) -> Option<i64> {
    let near = (middle(pieces.iter().map(|p| p.height).collect()).unwrap_or(6) / 6).max(1);
    let scores: Vec<(i64, i64)> = (-MAX_SLOPE / SLOPE_STEP..=MAX_SLOPE / SLOPE_STEP)
        .map(|n| {
            let slope = n * SLOPE_STEP;
            (slope, level_pairs(pieces, slope, near))
        })
        .collect();
    if let Some(said) = said_lean(pieces) {
        return Some(nearest_fit(&scores, said));
    }
    let best = scores.iter().map(|s| s.1).max().unwrap_or(0);
    if best == 0 {
        return Some(0);
    }
    // The stretches of slopes that fit well, each with its best fit: (score, slope).
    let mut fits: Vec<(i64, i64)> = Vec::new();
    let mut stretch: Vec<(i64, i64)> = Vec::new();
    for (slope, score) in scores.into_iter().chain(std::iter::once((0, 0))) {
        if score * 5 >= best * 3 {
            stretch.push((slope, score));
        } else if let Some(top) = stretch.iter().map(|s| s.1).max() {
            let tops: Vec<i64> = stretch.iter().filter(|s| s.1 == top).map(|s| s.0).collect();
            fits.extend(middle(tops).map(|slope| (top, slope)));
            stretch.clear();
        }
    }
    if let [(_, only)] = fits.as_slice() {
        // A stretch that takes in no tilt at all is a level page.
        return Some(if only.abs() <= 2 * SLOPE_STEP {
            0
        } else {
            *only
        });
    }
    let Some(lean) = lean(pieces) else {
        // Nothing wide enough to show a lean: only a page that is level best is taken.
        let level = fits.iter().find(|f| f.1.abs() <= 2 * SLOPE_STEP);
        return level.filter(|f| f.0 == best).map(|_| 0);
    };
    let mut by_lean: Vec<(i64, i64)> = fits
        .iter()
        .map(|(_, slope)| ((slope.abs() - lean).abs(), *slope))
        .collect();
    by_lean.sort_unstable();
    // Each measure alone is sometimes wrong, so the rows are paired only when both name one slope:
    // it puts the most pieces level, and it is the nearest to the lean.
    let most = fits.iter().map(|f| f.0).max().unwrap_or(0);
    let top: Vec<i64> = fits.iter().filter(|f| f.0 == most).map(|f| f.1).collect();
    match (by_lean.as_slice(), top.as_slice()) {
        ([(first, slope), (second, _), ..], [best]) if slope == best && second - first >= 4 => {
            Some(if slope.abs() <= 2 * SLOPE_STEP {
                0
            } else {
                *slope
            })
        }
        _ => None,
    }
}

/// The lean the engine gives the page's lines: the middle one, when at least three say it and half
/// of them are within a hundredth of it. One line may be curved or misjudged.
fn said_lean(pieces: &[Placed]) -> Option<i64> {
    let said: Vec<i64> = pieces.iter().filter_map(|p| p.lean).collect();
    let lean = middle(said.clone())?;
    let near = said.iter().filter(|s| (*s - lean).abs() <= 10).count();
    (said.len() >= 3 && near * 2 >= said.len()).then_some(lean)
}

/// The slope within a hundredth of `said` at which the most pieces stand level, the nearest of
/// equals; `said` itself when none does.
fn nearest_fit(scores: &[(i64, i64)], said: i64) -> i64 {
    let near = |slope: i64| (slope - said).abs();
    let mut close: Vec<(i64, i64, i64)> = scores
        .iter()
        .filter(|(slope, score)| near(*slope) <= 10 && *score > 0)
        .map(|(slope, score)| (-score, near(*slope), *slope))
        .collect();
    close.sort_unstable();
    close.first().map_or(said, |(_, _, slope)| *slope)
}

/// The height of a text's box without the tails of its letters: a box around `Taxable` is lower
/// than one around `Supply` in the same print, on a level page too.
fn without_tails(p: &Placed) -> i64 {
    let tails = |c: char| {
        matches!(
            c,
            'g' | 'j' | 'p' | 'q' | 'y' | 'Q' | '(' | ')' | '@' | '/' | ','
        )
    };
    if p.piece.text.contains(tails) {
        p.height * 4 / 5
    } else {
        p.height
    }
}

/// The middle value.
fn middle(mut values: Vec<i64>) -> Option<i64> {
    values.sort_unstable();
    values.get(values.len() / 2).copied()
}

/// How far the text leans, in thousandths and without its direction, by how much higher the boxes
/// of wide texts are than those of narrow ones. `None` with too few of either.
fn lean(pieces: &[Placed]) -> Option<i64> {
    let wide = |p: &&Placed| p.piece.x1 - p.piece.x0;
    let high = middle(pieces.iter().map(|p| p.height).collect())?;
    let narrow: Vec<&Placed> = pieces.iter().filter(|p| wide(p) <= 4 * high).collect();
    if narrow.len() < 2 {
        return None;
    }
    let base = middle(narrow.iter().map(|p| without_tails(p)).collect())?;
    let across = middle(narrow.iter().map(wide).collect())?;
    let leans: Vec<i64> = pieces
        .iter()
        .filter(|p| wide(p) >= 6 * high)
        .map(|p| ((without_tails(p) - base) * 1000 / (wide(&p) - across).max(1)).max(0))
        .collect();
    if leans.len() < 2 {
        return None;
    }
    middle(leans)
}

/// How many pairs of pieces stand within `near` pixels of level at this slope. Pieces one above
/// the other are not a row at any slope and are not counted.
fn level_pairs(pieces: &[Placed], slope: i64, near: i64) -> i64 {
    let mut levelled: Vec<(i64, &Placed)> = pieces
        .iter()
        .map(|p| (p.y - slope * p.centre() / 1000, p))
        .collect();
    levelled.sort_by_key(|l| l.0);
    let mut count = 0;
    for (n, (y, piece)) in levelled.iter().enumerate() {
        // Only the few nearest: a row has a handful of pieces, and a hostile page has thousands
        // on one height.
        for (other_y, other) in levelled.iter().skip(n + 1).take(12) {
            if other_y - y > near {
                break;
            }
            if !piece.collides(other) {
                count += 1;
            }
        }
    }
    count
}

/// Groups levelled pieces into rows, top to bottom. A piece joins a row when its middle is
/// within half a letter height of the row's and it covers no stretch the row already covers.
fn into_rows(mut pieces: Vec<Placed>) -> Vec<Vec<Placed>> {
    pieces.sort_by_key(|p| (p.y, p.piece.x0));
    let mut rows: Vec<(i64, Vec<Placed>)> = Vec::new();
    for piece in pieces {
        // The last few rows only: rows are found top to bottom.
        let home = rows
            .iter_mut()
            .rev()
            .take(3)
            .filter(|(y, row)| {
                let height = row
                    .iter()
                    .map(|p| p.height)
                    .min()
                    .unwrap_or(1)
                    .min(piece.height);
                (piece.y - y).abs() * 2 <= height && !row.iter().any(|p| p.collides(&piece))
            })
            .min_by_key(|(y, _)| (piece.y - y).abs());
        match home {
            Some((y, row)) => {
                row.push(piece);
                let count = i64::try_from(row.len()).unwrap_or(1).max(1);
                *y = row.iter().map(|p| p.y).sum::<i64>() / count;
            }
            None => rows.push((piece.y, vec![piece])),
        }
    }
    rows.sort_by_key(|(y, row)| (*y, row.iter().map(|p| p.piece.x0).min()));
    rows.into_iter().map(|(_, row)| row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, bbox: [u32; 4]) -> OcrLine {
        OcrLine {
            page: 1,
            text: text.to_owned(),
            bbox,
            confidence_permille: 0,
            tilt_permille: None,
        }
    }

    fn rows(lines: &[OcrLine]) -> Vec<Vec<String>> {
        let layout = Layout::new(lines);
        layout
            .rows
            .iter()
            .map(|r| {
                layout
                    .row_segments(r)
                    .map(|(_, s)| s.text.clone())
                    .collect()
            })
            .collect()
    }

    /// Five rows 30 apart; the amounts stand 700 to the right, and every x moves a piece down by
    /// `slope` thousandths, worked out by hand: 700 x 0.026 = 18. A box is higher by its width's
    /// share of the slope, as an upright box around leaning text is.
    fn page(slope: u32) -> Vec<OcrLine> {
        let leaning = |text: &str, x: u32, y: u32, w: u32| {
            line(text, [x, y + x * slope / 1000, w, 20 + w * slope / 1000])
        };
        let mut out = vec![
            leaning("Kaveri Stationers at the Lake Road", 40, 20, 400),
            leaning("Amount in words as shown there", 40, 300, 400),
        ];
        for (n, (label, amount)) in [
            ("Taxable Value", "15,000.00"),
            ("CGST", "1,350.00"),
            ("SGST", "1,350.00"),
            ("Total Tax", "2,700.00"),
            ("Total", "17,700.00"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 100 + 30 * u32::try_from(n).unwrap();
            out.push(leaning(label, 40, y, 100));
            out.push(leaning(amount, 740, y, 80));
        }
        out
    }

    #[test]
    fn labels_and_amounts_share_a_row_level_or_tilted() {
        for slope in [0, 10, 26] {
            let got = rows(&page(slope));
            assert_eq!(got.len(), 7, "{slope}: {got:?}");
            assert_eq!(got[1], ["Taxable Value", "15,000.00"], "{slope}");
            assert_eq!(got[5], ["Total", "17,700.00"], "{slope}");
        }
    }

    /// The same rows further apart than they are high, tilted so that a second slope puts each
    /// amount beside the next label: rows 42 apart, amounts 600 to the right, 42 / 600 = 70
    /// thousandths between the two. A box 300 wide leans by 300 x 0.020 = 6.
    #[test]
    fn a_tilt_that_would_shift_every_row_by_one_is_not_taken() {
        let mut lines = Vec::new();
        for n in 0..5_u32 {
            let y = 200 + 42 * n;
            let label = format!("{n} label");
            lines.push(line(&label, [1000, y + 20, 80, 22]));
            lines.push(line(&format!("{n}.00"), [1600, y + 32, 80, 22]));
        }
        // Without wide texts there is no telling: nothing is paired.
        assert_eq!(Layout::new(&lines).unsure_pages, [1]);
        lines.push(line("a wide line of text", [100, 500, 300, 26]));
        lines.push(line("another of the same", [100, 700, 300, 26]));
        let got = rows(&lines);
        for n in 0..5 {
            let row = vec![format!("{n} label"), format!("{n}.00")];
            assert!(got.contains(&row), "{got:?}");
        }
    }

    #[test]
    fn a_space_apart_is_one_text_and_a_column_apart_is_two() {
        let got = rows(&[
            line("Invoice", [40, 100, 70, 20]),
            line("No:", [116, 101, 30, 20]),
            line("KS/42", [152, 100, 50, 20]),
            line("Date", [400, 100, 40, 20]),
        ]);
        assert_eq!(got, vec![vec!["Invoice No: KS/42", "Date"]]);
    }

    #[test]
    fn text_with_no_box_is_a_row_of_its_own() {
        let got = rows(&[line("Total 5.00", [0; 4]), line("Date 1/2/2026", [0; 4])]);
        assert_eq!(got.len(), 2);
    }
}
