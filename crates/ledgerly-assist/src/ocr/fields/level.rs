//! What stands level with a label, and what is another label: on a page that leans, and on a
//! photo where one block leans by itself.

use super::super::layout::Segment;
use super::super::supplier::is_company;
use super::{Fields, is_colon, only_colons};

/// The furthest a label's colon and value stand from it, in heights of the label.
const REACH: i64 = 15;

/// What the values that begin with a colon say of a label, going by their own lean.
pub(super) enum Level<'a> {
    /// No such value is level with it.
    Unsaid,
    One(usize, &'a Segment),
    /// Two are about as level as each other.
    Torn,
}

impl<'a> Fields<'a> {
    /// Whether a text reads as a label the reader may not know, and so is no value: it ends in a
    /// colon, holds another colon after words (`Bill Type: Credit`), or the next piece on its row
    /// begins with one (`Drug Lic No`, `: 123`). `Name:` before a name is not such a label.
    pub(super) fn reads_as_label(&self, segment: usize) -> bool {
        let Some(text) = self.layout.segment(segment).map(|s| s.text.trim()) else {
            return false;
        };
        if self.is_label(segment) {
            return true;
        }
        let words =
            |s: &str| s.chars().any(char::is_alphabetic) && !s.chars().any(|c| c.is_ascii_digit());
        if let Some((before, _)) = text.split_once(is_colon) {
            return words(before) && !before.trim().eq_ignore_ascii_case("name");
        }
        let next = self
            .layout
            .rows
            .get(self.row_number(segment))
            .and_then(|row| {
                self.layout
                    .row_segments(row)
                    .skip_while(|(i, _)| *i != segment)
                    .nth(1)
            });
        // Only a colon that could be this text's: close by, and no company's name before it.
        let height = self.layout.segment(segment).map_or(0, |s| s.height);
        let end = self.layout.segment(segment).map_or(0, |s| s.x1);
        words(text)
            && !is_company(text)
            && next.is_some_and(|(_, s)| {
                s.text.trim_start().starts_with(is_colon) && s.x0 - end <= REACH * height
            })
    }

    /// The segments right of this one that stand level with it, left to right, whatever row they
    /// were put in. On a page that still leans a little, pieces far to the left can draw a row
    /// away from a value that stands level with its own label.
    pub(super) fn level_with(&self, from: &Segment) -> Vec<(usize, &'a Segment)> {
        let layout = self.layout;
        let mut level: Vec<(usize, &'a Segment)> = layout
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.page == from.page
                    && s.placed
                    && s.x0 >= from.x1
                    && (s.y - from.y).abs() * 2 <= from.height.min(s.height)
            })
            .collect();
        level.sort_by_key(|(_, s)| s.x0);
        level
    }

    /// How far the middle of `value` stands below the level of `label`, when the engine says how
    /// the value leans: the lean times the distance between them is taken out.
    fn off(label: &Segment, value: &Segment) -> Option<i64> {
        let own = value.lean()?;
        let lean = label.lean().map_or(own, |l| i64::midpoint(own, l));
        let [lx, ly, lw, lh] = label.bbox.map(i64::from);
        let [vx, vy, vw, vh] = value.bbox.map(i64::from);
        let across = (vx + vw / 2) - (lx + lw / 2);
        Some((vy + vh / 2) - (ly + lh / 2) - lean * across / 1000)
    }

    /// Whether a value near the label is, by its own lean, on another line than the label.
    pub(super) fn off_level(label: &Segment, value: &Segment) -> bool {
        value.x0 - label.x1 <= REACH * label.height
            && Self::off(label, value)
                .is_some_and(|off| off.abs() * 2 > label.height.min(value.height))
    }

    /// The value with a colon before it that stands level with the label, by the value's lean.
    pub(super) fn level_value(&self, from: &Segment) -> Level<'a> {
        let layout = self.layout;
        let near = |s: &Segment| {
            s.page == from.page
                && s.placed
                && s.x0 >= from.x1 - from.height
                && s.x0 - from.x1 <= REACH * from.height
        };
        let mut level: Vec<(i64, usize, &'a Segment)> = layout
            .segments
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                near(s)
                    && s.text.starts_with(is_colon)
                    && !only_colons(&s.text)
                    && !self.tables.covered.contains(i)
            })
            .filter_map(|(i, s)| Some((Self::off(from, s)?.abs(), i, s)))
            .filter(|(off, _, s)| off * 2 <= from.height.min(s.height))
            // Nothing else stands between the two on that line.
            .filter(|(_, i, value)| {
                !layout.segments.iter().enumerate().any(|(j, s)| {
                    j != *i
                        && near(s)
                        && s.x0 >= from.x1
                        && s.x1 <= value.x0
                        && !only_colons(&s.text)
                        && Self::off(value, s).is_some_and(|off| off.abs() * 2 <= s.height)
                })
            })
            .collect();
        level.sort_by_key(|(off, i, _)| (*off, *i));
        match level.as_slice() {
            [] => Level::Unsaid,
            [(first, ..), (second, ..), ..] if second - first <= from.height / 4 => Level::Torn,
            [(_, i, s), ..] => Level::One(*i, s),
        }
    }
}
