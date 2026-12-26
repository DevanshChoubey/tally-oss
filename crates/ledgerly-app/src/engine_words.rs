//! The engine's sentences in the language of the screen.
//!
//! The headless crates write their reasons, refusals and errors in English and know nothing of the
//! screen (rule C1). A language says them again from a table of English sentence to its own, kept
//! in `assets/i18n/engine-<code>.toml` for a built-in language or in an `[engine]` table of a
//! community file:
//!
//! ```text
//! "{a} is before the books begin on {b}; enter a later date" = "{a} ... {b} ..."
//! ```
//!
//! A `{place}` stands for a value the engine puts in: a figure, a name, a date, a section. It is
//! copied as it was written, never read or changed. A place whose name starts with `r` holds a
//! sentence of the engine itself (a reason inside a reason) and is said again when the table knows
//! it.
//!
//! Nothing is guessed. A text is translated only when all of it is known: one sentence, or several
//! joined by `; `, `. ` or a line break of which each is known. A text that fits a pattern in two
//! ways, so that it cannot be told where a value ends, stays as the engine wrote it. So a missing
//! entry shows the whole English reason, and never a part of one.

use std::collections::HashMap;
use std::sync::Mutex;

/// The most answers kept; a report asks for the same few on every frame.
const KEPT: usize = 2048;

/// How deep a reason inside a reason is followed.
const DEEPEST: u8 = 4;

/// One English sentence with places for its values, and the same in the language.
#[derive(Debug)]
struct Pattern {
    /// The English words before, between and after the values.
    around: Vec<String>,
    /// The places' names, in the order the English has them.
    places: Vec<String>,
    /// The sentence of the language, with the same places.
    says: String,
    /// How much of the English is fixed: the pattern with the most is the closest one.
    fixed: usize,
}

/// The engine's sentences in one language.
#[derive(Debug, Default)]
pub struct EngineWords {
    exact: HashMap<String, String>,
    patterns: Vec<Pattern>,
    /// Answers already found, `None` for a text the table does not know.
    kept: Mutex<HashMap<String, Option<String>>>,
}

/// Where the places of a sentence are, or `None` when a brace is not closed.
fn pieces(text: &str) -> Option<(Vec<String>, Vec<String>)> {
    let mut around = Vec::new();
    let mut places = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        let (name, next) = after.split_once('}')?;
        around.push(before.to_owned());
        places.push(name.to_owned());
        rest = next;
    }
    around.push(rest.to_owned());
    Some((around, places))
}

/// Whether two sentences have the same places, each once.
fn same_places(one: &[String], other: &[String]) -> bool {
    let sorted = |list: &[String]| {
        let mut list = list.to_vec();
        list.sort();
        list
    };
    let (one, other) = (sorted(one), sorted(other));
    one == other && one.windows(2).all(|pair| pair[0] != pair[1])
}

/// `text` with the case of its first letter turned, for a reason shown as a sentence.
fn first_turned(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let first = chars.next()?;
    let turned: String = if first.is_uppercase() {
        first.to_lowercase().collect()
    } else {
        first.to_uppercase().collect()
    };
    Some(turned + chars.as_str())
}

/// The values of `text` between the pieces `around`, when there is exactly one way to read it.
fn values<'a>(text: &'a str, around: &[String]) -> Option<Vec<&'a str>> {
    let (first, rest) = around.split_first()?;
    let (last, middle) = rest.split_last()?;
    let inside = text
        .strip_prefix(first.as_str())?
        .strip_suffix(last.as_str())?;
    let mut from_left = Vec::with_capacity(rest.len());
    let mut left = inside;
    for piece in middle {
        let (value, after) = left.split_once(piece.as_str())?;
        from_left.push(value);
        left = after;
    }
    from_left.push(left);
    let mut from_right = Vec::with_capacity(rest.len());
    let mut right = inside;
    for piece in middle.iter().rev() {
        let (before, value) = right.rsplit_once(piece.as_str())?;
        from_right.push(value);
        right = before;
    }
    from_right.push(right);
    from_right.reverse();
    // The first and the last way to read it are the same: there is only one.
    let clear = from_left == from_right && from_left.iter().all(|value| !value.is_empty());
    clear.then_some(from_left)
}

/// Whether `value` can be a name, a figure or a date: a second sentence inside it means that the
/// pattern took in more than one value.
fn is_one_value(value: &str) -> bool {
    !value.contains("; ") && !value.contains('\n')
}

impl EngineWords {
    /// The table read from the `(English, language)` pairs of a translation file.
    ///
    /// # Errors
    ///
    /// Names the first sentence whose places are not the same, each once, on both sides, or that is
    /// nothing but places.
    pub fn new<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>) -> Result<Self, String> {
        let mut words = Self::default();
        for (english, says) in pairs {
            let bad = || format!("the places of `{english}` do not match its translation");
            let (around, places) = pieces(english).ok_or_else(bad)?;
            let (_, said) = pieces(says).ok_or_else(bad)?;
            if !same_places(&places, &said) {
                return Err(bad());
            }
            if places.is_empty() {
                words.exact.insert(english.to_owned(), says.to_owned());
                continue;
            }
            // Two places with nothing between them cannot be told apart.
            let inner = around.get(1..places.len()).unwrap_or_default();
            if inner.iter().any(String::is_empty) {
                return Err(format!("two places of `{english}` touch"));
            }
            words.patterns.push(Pattern {
                fixed: around.iter().map(String::len).sum(),
                around,
                places,
                says: says.to_owned(),
            });
        }
        words.patterns.sort_by(|a, b| {
            b.fixed
                .cmp(&a.fixed)
                .then_with(|| a.around.cmp(&b.around))
        });
        Ok(words)
    }

    /// Whether the table holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.exact.is_empty() && self.patterns.is_empty()
    }

    /// `text` in the language, or `None` when the table does not know all of it.
    #[must_use]
    pub fn say(&self, text: &str) -> Option<String> {
        if self.is_empty() || !text.chars().any(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        if let Ok(kept) = self.kept.lock()
            && let Some(answer) = kept.get(text)
        {
            return answer.clone();
        }
        let answer = self.whole(text, 0);
        if let Ok(mut kept) = self.kept.lock() {
            if kept.len() >= KEPT {
                kept.clear();
            }
            kept.insert(text.to_owned(), answer.clone());
        }
        answer
    }

    /// One text: a sentence the table has, or several of them joined.
    fn whole(&self, text: &str, depth: u8) -> Option<String> {
        if depth > DEEPEST {
            return None;
        }
        let (body, stop) = text
            .strip_suffix('.')
            .map_or((text, ""), |body| (body, "\u{964}"));
        self.sentence(body, depth)
            .map(|said| said + stop)
            .or_else(|| self.sentence(text, depth))
            .or_else(|| self.joined(text, depth))
    }

    /// A text the table has as one sentence.
    fn sentence(&self, text: &str, depth: u8) -> Option<String> {
        let turned = first_turned(text)?;
        if let Some(said) = self.exact.get(text).or_else(|| self.exact.get(&turned)) {
            return Some(said.clone());
        }
        [text, turned.as_str()]
            .into_iter()
            .find_map(|text| self.by_pattern(text, depth))
    }

    fn by_pattern(&self, text: &str, depth: u8) -> Option<String> {
        self.patterns.iter().find_map(|pattern| {
            let values = values(text, &pattern.around)?;
            let mut filled: HashMap<&str, String> = HashMap::new();
            for (place, value) in pattern.places.iter().zip(values) {
                let said = if place.starts_with('r') {
                    self.whole(value, depth.saturating_add(1))
                        .unwrap_or_else(|| value.to_owned())
                } else if is_one_value(value) {
                    value.to_owned()
                } else {
                    return None;
                };
                filled.insert(place, said);
            }
            fill(&pattern.says, &filled)
        })
    }

    /// Several sentences in one text, when the table knows each of them.
    fn joined(&self, text: &str, depth: u8) -> Option<String> {
        for (join, says) in [("\n", "\n"), (". ", "\u{964} "), ("; ", "; ")] {
            for (at, _) in text.match_indices(join) {
                let (one, rest) = (&text[..at], &text[at + join.len()..]);
                if let Some(first) = self.sentence(one, depth)
                    && let Some(others) = self.whole(rest, depth.saturating_add(1))
                {
                    return Some(format!("{first}{says}{others}"));
                }
            }
        }
        None
    }
}

/// `says` with each place filled once: a value that itself holds braces is not read again.
fn fill(says: &str, values: &HashMap<&str, String>) -> Option<String> {
    let (around, places) = pieces(says)?;
    let mut out = String::new();
    for (at, words) in around.iter().enumerate() {
        out.push_str(words);
        if let Some(place) = places.get(at) {
            out.push_str(values.get(place.as_str())?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code: the tables are known to be right")]
    use super::EngineWords;

    fn table() -> EngineWords {
        EngineWords::new(
            [
                ("the ledger is listed twice", "HI-twice"),
                ("the name is empty; type a name", "HI-empty"),
                ("{a} is before {b}; enter a later date", "HI {b} HI {a} HI"),
                ("Not saved: {r}", "HI-not-saved: {r}"),
                ("bill {a} has {b} open", "HI {a} {b}"),
            ]
            .into_iter(),
        )
        .unwrap()
    }

    // derived: every expected text is the table above filled by hand.
    #[test]
    fn a_known_sentence_is_said_and_its_values_are_kept() {
        let t = table();
        let say = |text: &str| t.say(text);
        assert_eq!(
            say("the ledger is listed twice").as_deref(),
            Some("HI-twice")
        );
        // As a sentence: a capital first and a full stop, which is the language's own.
        assert_eq!(
            say("The ledger is listed twice.").as_deref(),
            Some("HI-twice\u{964}")
        );
        assert_eq!(
            say("2026-04-01 is before 2026-05-01; enter a later date").as_deref(),
            Some("HI 2026-05-01 HI 2026-04-01 HI")
        );
        assert_eq!(
            say("Not saved: the name is empty; type a name.").as_deref(),
            Some("HI-not-saved: HI-empty\u{964}")
        );
    }

    #[test]
    fn a_text_that_is_not_all_known_stays_whole() {
        let t = table();
        assert_eq!(t.say("the ledger is listed twice; and a new reason"), None);
        assert_eq!(t.say("a new reason"), None);
        assert_eq!(t.say(""), None);
        assert_eq!(t.say("1,180.50"), None);
        // The words round an unknown reason are known: the reason itself is not touched.
        assert_eq!(
            t.say("Not saved: a new reason with 1,180.50").as_deref(),
            Some("HI-not-saved: a new reason with 1,180.50")
        );
    }

    #[test]
    fn known_sentences_joined_are_all_said() {
        let t = table();
        assert_eq!(
            t.say("the ledger is listed twice; the name is empty; type a name")
                .as_deref(),
            Some("HI-twice; HI-empty")
        );
        assert_eq!(
            t.say("The ledger is listed twice. Bill X/1 has 5.00 open.")
                .as_deref(),
            Some("HI-twice\u{964} HI X/1 5.00\u{964}")
        );
    }

    #[test]
    fn a_text_that_can_be_read_two_ways_is_left_alone() {
        // The bill's name holds the words that end a name: "A has 1" and 2, or "A" and "1 has 2".
        assert_eq!(table().say("bill A has 1 has 2 open"), None);
    }

    #[test]
    fn a_value_with_braces_is_copied() {
        assert_eq!(
            table().say("bill {b} has 5 open").as_deref(),
            Some("HI {b} 5")
        );
    }

    #[test]
    fn a_table_whose_places_differ_is_refused() {
        for (english, says) in [("{a} is late", "HI"), ("late", "{a}"), ("{a}{b} x", "{a}{b}")] {
            assert!(EngineWords::new([(english, says)].into_iter()).is_err());
        }
    }
}
