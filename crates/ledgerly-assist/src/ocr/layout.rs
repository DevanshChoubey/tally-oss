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
            },
            y: y + h / 2,
            height: h.max(1),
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
/// `None` when two different slopes fit equally well, so that the rows cannot be told.
fn tilt(pieces: &[Placed]) -> Option<i64> {
    let mut heights: Vec<i64> = pieces.iter().map(|p| p.height).collect();
    heights.sort_unstable();
    let Some(typical) = heights.get(heights.len() / 2).copied() else {
        return Some(0);
    };
    let near = (typical / 6).max(1);
    let scores: Vec<(i64, i64)> = (-MAX_SLOPE / SLOPE_STEP..=MAX_SLOPE / SLOPE_STEP)
        .map(|n| {
            let slope = n * SLOPE_STEP;
            (slope, level_pairs(pieces, slope, near))
        })
        .collect();
    let level = scores.iter().find(|s| s.0 == 0).map_or(0, |s| s.1);
    let best = scores.iter().map(|s| s.1).max().unwrap_or(0);
    // A level page wins a near tie: a tilt must explain clearly more rows than none does.
    if best * 5 <= level * 6 {
        return Some(0);
    }
    let fits: Vec<i64> = scores.iter().filter(|s| s.1 == best).map(|s| s.0).collect();
    let (first, last) = (fits.first().copied()?, fits.last().copied()?);
    let runs_on = fits
        .windows(2)
        .all(|w| matches!(w, [a, b] if b - a == SLOPE_STEP));
    runs_on.then_some(i64::midpoint(first, last))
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
    /// `slope` thousandths, worked out by hand: 700 x 0.026 = 18.
    fn page(slope: u32) -> Vec<OcrLine> {
        let mut out = Vec::new();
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
            out.push(line(label, [40, y + 90 * slope / 1000, 100, 20]));
            out.push(line(amount, [740, y + 790 * slope / 1000, 100, 20]));
        }
        out
    }

    #[test]
    fn labels_and_amounts_share_a_row_level_or_tilted() {
        for slope in [0, 10, 26] {
            let got = rows(&page(slope));
            assert_eq!(got.len(), 5, "{slope}: {got:?}");
            assert_eq!(got[0], ["Taxable Value", "15,000.00"], "{slope}");
            assert_eq!(got[4], ["Total", "17,700.00"], "{slope}");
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
