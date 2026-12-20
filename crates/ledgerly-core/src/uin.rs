use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::state::StateCode;

/// A Unique Identity Number (UIN) the GST system allots to a UN body, an embassy or another
/// notified person.
///
/// The layout, from two sources read 2026-12-20:
/// * the registration FAQ, "Frequently Asked Questions on Registration (Part 2)",
///   <https://cbic-gst.gov.in/pdf/faq-manual/faqs-registration-part2.pdf>, section 2.2 step MF-15,
///   gives the template `22YYAAA99999UIN`: 2-digit state code, 2-digit year, 3-letter country
///   code, 5-digit serial number, then three letters, `UIN`, or `ONP` for an "Other Notified
///   Person";
/// * <https://taxadda.com/gst-number-format-structure-of-gstin/> takes apart two numbers in use (a
///   UN body's and a consulate's): the first twelve characters are the FAQ's, characters 13 and 14
///   are `UN`, and the 15th is a check character, a digit or a letter.
///
/// The two differ on the last three characters, so both are accepted: `UIN`, or `UN` or `ON` and
/// one digit or capital letter. How the check character is worked out is stated by neither, so it
/// is not checked. A UIN is never a GSTIN and [`Gstin::parse`](crate::Gstin::parse) does not accept
/// one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Uin(String);

/// Why a UIN is invalid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum UinError {
    /// Not 15 characters.
    #[error("a UIN has 15 characters; this one has {0}")]
    Length(usize),
    /// The first two characters are not a known state code.
    #[error("'{0}' is not a GST state code")]
    StateCode(String),
    /// Characters 3 and 4 (the year) are not digits.
    #[error("characters 3 and 4 of a UIN are the year, two digits")]
    Year,
    /// Characters 5 to 7 (the country code) are not capital letters.
    #[error("characters 5 to 7 of a UIN are the country code, three capital letters")]
    CountryCode,
    /// Characters 8 to 12 (the serial number) are not digits.
    #[error("characters 8 to 12 of a UIN are the serial number, five digits")]
    Serial,
    /// The last three characters are not `UN` or `ON` and one more (nor the FAQ's `UIN`).
    #[error("a UIN ends in UN (or ON for another notified person) and one more digit or letter")]
    Suffix,
}

impl Uin {
    /// Parses and validates a UIN (length, state code, year, country code, serial, suffix).
    ///
    /// # Errors
    /// A [`UinError`] naming the first problem found.
    pub fn parse(input: &str) -> Result<Self, UinError> {
        let s = input.trim();
        let b = s.as_bytes();
        if b.len() != 15 || !s.is_ascii() {
            return Err(UinError::Length(s.chars().count()));
        }
        let state = s.get(0..2).ok_or(UinError::Length(b.len()))?;
        if !state.bytes().all(|c| c.is_ascii_digit()) {
            return Err(UinError::StateCode(state.to_owned()));
        }
        state
            .parse::<u8>()
            .ok()
            .and_then(|n| StateCode::new(n).ok())
            .ok_or_else(|| UinError::StateCode(state.to_owned()))?;
        if !b
            .get(2..4)
            .is_some_and(|x| x.iter().all(u8::is_ascii_digit))
        {
            return Err(UinError::Year);
        }
        if !b
            .get(4..7)
            .is_some_and(|x| x.iter().all(u8::is_ascii_uppercase))
        {
            return Err(UinError::CountryCode);
        }
        if !b
            .get(7..12)
            .is_some_and(|x| x.iter().all(u8::is_ascii_digit))
        {
            return Err(UinError::Serial);
        }
        let marked = matches!(s.get(12..14), Some("UN" | "ON"))
            && b.get(14)
                .is_some_and(|c| c.is_ascii_digit() || c.is_ascii_uppercase());
        if !marked && s.get(12..15) != Some("UIN") {
            return Err(UinError::Suffix);
        }
        Ok(Uin(s.to_owned()))
    }

    /// The UIN text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The state code (first two characters).
    pub fn state(&self) -> Option<StateCode> {
        self.0
            .get(0..2)?
            .parse::<u8>()
            .ok()
            .and_then(|n| StateCode::new(n).ok())
    }
}

impl TryFrom<String> for Uin {
    type Error = UinError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Uin::parse(&value)
    }
}

impl From<Uin> for String {
    fn from(value: Uin) -> Self {
        value.0
    }
}

impl std::fmt::Display for Uin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Gstin;

    // Provenance: derived. Made-up numbers in the layout of the numbers in use (see `Uin`): state
    // 07 = Delhi, year 24, country code XYZ, serial 00123, UN and a last character.
    const MADE_UP: &str = "0724XYZ00123UN4";

    #[test]
    fn a_made_up_uin_parses() {
        let u = Uin::parse(MADE_UP).unwrap();
        assert_eq!(u.as_str(), MADE_UP);
        assert_eq!(u.state().map(StateCode::get), Some(7));
        assert_eq!(
            Uin::parse(" 2723XYZ00001ONP ").unwrap().as_str(),
            "2723XYZ00001ONP"
        );
    }

    #[test]
    fn the_endings_of_both_sources_are_accepted() {
        // Provenance: derived. Numbers in use end in UN and a digit or letter; the FAQ's
        // template ends in UIN, or ONP for another notified person.
        for ending in ["UN7", "UND", "ON4", "ONP", "UIN"] {
            assert!(
                Uin::parse(&format!("0724XYZ00123{ending}")).is_ok(),
                "{ending}"
            );
        }
        // A GSTIN's Z in place 14, a small letter at the end, and other words are not a UIN's.
        for ending in ["1Z5", "UNd", "UN-", "NUN", "GST", "OS5"] {
            assert_eq!(
                Uin::parse(&format!("0724XYZ00123{ending}")),
                Err(UinError::Suffix),
                "{ending}"
            );
        }
    }

    #[test]
    fn shape_errors() {
        assert_eq!(Uin::parse("0724XYZ0012UIN"), Err(UinError::Length(14)));
        assert_eq!(
            Uin::parse("0024XYZ00123UNI"),
            Err(UinError::StateCode("00".into()))
        );
        assert_eq!(Uin::parse("07A4XYZ00123UIN"), Err(UinError::Year));
        assert_eq!(Uin::parse("0724xyz00123UIN"), Err(UinError::CountryCode));
        assert_eq!(Uin::parse("0724XYZ0O123UIN"), Err(UinError::Serial));
        assert_eq!(Uin::parse("0724XYZ00123GST"), Err(UinError::Suffix));
    }

    #[test]
    fn a_uin_is_not_a_gstin_and_a_gstin_is_not_a_uin() {
        assert!(Gstin::parse(MADE_UP).is_err());
        assert!(Uin::parse("29ABCDE1234F1ZW").is_err());
    }
}
