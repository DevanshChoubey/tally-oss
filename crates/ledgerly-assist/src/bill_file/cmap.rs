//! A font's map from codes to characters (`ToUnicode`, ISO 32000-1, 9.10.3).
//!
//! The map is a small program, and programs that write PDFs lay it out in many ways, so only its
//! two tables are looked for: `beginbfchar` and `beginbfrange`. Anything else is passed over.

use std::collections::BTreeMap;

/// The most codes a map may give: a two-byte font has 65,536.
const MAX_CODES: usize = 70_000;

/// A piece of the program.
#[derive(Debug, PartialEq, Eq)]
enum Token<'a> {
    /// `<0041>`, as its bytes.
    Hex(Vec<u8>),
    Open,
    Close,
    Word(&'a [u8]),
}

struct Tokens<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        loop {
            let (first, after) = self.rest.split_first()?;
            match first {
                b if b.is_ascii_whitespace() || *b == 0 => self.rest = after,
                b'%' => {
                    let line = after.iter().position(|b| matches!(b, b'\n' | b'\r'));
                    self.rest = line.and_then(|n| after.get(n..)).unwrap_or_default();
                }
                b'[' => {
                    self.rest = after;
                    return Some(Token::Open);
                }
                b']' => {
                    self.rest = after;
                    return Some(Token::Close);
                }
                b'<' if after.first() != Some(&b'<') => {
                    let end = after.iter().position(|b| *b == b'>')?;
                    let (inside, rest) = after.split_at_checked(end)?;
                    self.rest = rest.get(1..).unwrap_or_default();
                    return Some(Token::Hex(hex(inside)));
                }
                _ => {
                    let end = after
                        .iter()
                        .position(|b| {
                            b.is_ascii_whitespace() || matches!(b, b'<' | b'[' | b']' | b'%')
                        })
                        .map_or(self.rest.len(), |n| n + 1);
                    let (word, rest) = self.rest.split_at_checked(end)?;
                    self.rest = rest;
                    return Some(Token::Word(word));
                }
            }
        }
    }
}

/// The bytes of a hexadecimal string; an odd last digit is followed by 0 (7.3.4.3).
fn hex(inside: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = inside
        .iter()
        .filter_map(|b| char::from(*b).to_digit(16))
        .filter_map(|d| u8::try_from(d).ok())
        .collect();
    digits
        .chunks(2)
        .map(|pair| match pair {
            [high, low] => high << 4 | low,
            [high] => high << 4,
            _ => 0,
        })
        .collect()
}

fn code(bytes: &[u8]) -> Option<u32> {
    (1..=4)
        .contains(&bytes.len())
        .then(|| bytes.iter().fold(0, |c, b| c << 8 | u32::from(*b)))
}

fn units(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks(2)
        .map(|c| match c {
            [high, low] => u16::from(*high) << 8 | u16::from(*low),
            [one] => u16::from(*one),
            _ => 0,
        })
        .collect()
}

/// The text of each code. A code given two different texts is left out: which one the reader's
/// eye would see is not known.
pub(super) fn read(program: &[u8]) -> BTreeMap<u32, String> {
    let mut map: BTreeMap<u32, Option<String>> = BTreeMap::new();
    let mut left = MAX_CODES;
    let mut put = |code: u32, text: &[u16]| {
        let text = String::from_utf16_lossy(text);
        map.entry(code)
            .and_modify(|kept| {
                if kept.as_ref() != Some(&text) {
                    *kept = None;
                }
            })
            .or_insert(Some(text));
    };
    let mut tokens = Tokens { rest: program };
    while let Some(token) = tokens.next() {
        match token {
            Token::Word(b"beginbfchar") => {
                while let (Some(Token::Hex(from)), Some(Token::Hex(to))) =
                    (tokens.next(), tokens.next())
                {
                    if left == 0 {
                        break;
                    }
                    left -= 1;
                    if let Some(from) = code(&from) {
                        put(from, &units(&to));
                    }
                }
            }
            Token::Word(b"beginbfrange") => {
                read_ranges(&mut tokens, &mut left, &mut put);
            }
            Token::Word(_) | Token::Hex(_) | Token::Open | Token::Close => {}
        }
    }
    map.into_iter()
        .filter_map(|(code, text)| text.map(|t| (code, t)))
        .collect()
}

/// `<first> <last> <text>`, the text's last unit counting up, or `<first> <last> [<text> ...]`.
fn read_ranges(tokens: &mut Tokens<'_>, left: &mut usize, put: &mut impl FnMut(u32, &[u16])) {
    while let (Some(Token::Hex(first)), Some(Token::Hex(last))) = (tokens.next(), tokens.next()) {
        let (Some(first), Some(last)) = (code(&first), code(&last)) else {
            return;
        };
        match tokens.next() {
            Some(Token::Hex(text)) => {
                let text = units(&text);
                for (n, code) in (first..=last).enumerate() {
                    if *left == 0 {
                        return;
                    }
                    *left -= 1;
                    let mut text = text.clone();
                    let next = text
                        .last()
                        .copied()
                        .and_then(|unit| u16::try_from(n).ok().and_then(|n| unit.checked_add(n)));
                    let (Some(slot), Some(next)) = (text.last_mut(), next) else {
                        break;
                    };
                    *slot = next;
                    put(code, &text);
                }
            }
            Some(Token::Open) => {
                let mut code = first;
                while let Some(Token::Hex(text)) = tokens.next() {
                    if *left == 0 {
                        return;
                    }
                    *left -= 1;
                    if code <= last {
                        put(code, &units(&text));
                    }
                    code = code.saturating_add(1);
                }
            }
            _ => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_tables_are_read_however_they_are_laid_out() {
        let map = read(
            b"/CIDInit /ProcSet findresource begin\n1 begincodespacerange<00><FF>endcodespacerange\n\
              2 beginbfchar <01><0041>\n<02> <00660069> endbfchar\n\
              2 beginbfrange <10><12><0030> <20> <21> [<0915> <20B9>] endbfrange endcmap",
        );
        let got: Vec<(u32, &str)> = map.iter().map(|(c, t)| (*c, t.as_str())).collect();
        assert_eq!(
            got,
            [
                (0x01, "A"),
                (0x02, "fi"),
                (0x10, "0"),
                (0x11, "1"),
                (0x12, "2"),
                (0x20, "\u{915}"),
                (0x21, "\u{20b9}"),
            ]
        );
    }

    #[test]
    fn a_code_given_two_characters_has_none() {
        let map = read(b"beginbfchar <01> <0031> <01> <0037> <02> <0032> endbfchar");
        assert_eq!(map.keys().copied().collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn a_range_made_to_be_endless_is_cut() {
        let map = read(b"beginbfrange <00000000> <FFFFFFFF> <0000> endbfrange");
        assert!(map.len() <= MAX_CODES);
    }
}
