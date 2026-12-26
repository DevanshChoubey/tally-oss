//! The shapes of a TAN, a BSR code and a challan number, checked when they are entered (round
//! s111). What a company file already holds is never checked: it opens and shows as it is, and
//! only a value that is typed or changed is refused.
//!
//! Sources, read 2026-12-25:
//! - BSR code "7 digits", challan serial number "upto 5 digits": Protean, "Dos and Don'ts for
//!   deductors/collectors" 2(b) (tinpan.proteantech.in/downloads/e-tds/download/
//!   DosandDontsdeductorscollectors.pdf). The Deductors' Manual for regular returns v2.0 (same
//!   folder, deductorsmanualquarterlystatements.zip) says the same: "BSR Code of Collecting Branch
//!   (seven digit) ... Challan Serial No (length less than or equal to 5 digit)".
//! - Book entry: "seven digit receipt number" of Form 24G and "the five digit DDO serial number"
//!   (Form 26Q format v7.8, CD fields 16 and 14).
//! - TAN: "a unique 10 digit alphanumeric code" (Protean's TAN page). Its letters and digits are
//!   printed in none of these; they were observed in the File Validation Utility, the official
//!   offline tool, version 9.5: it takes the TANs of Protean's sample files, one of them
//!   with a digit in the fourth place too, and answers one with a digit in the third place, a letter
//!   in the fifth or a digit in the last with T-FV-1010. It answers an invented TAN of the right
//!   shape so too: the last letter is a check letter. How it is worked out is published nowhere
//!   read, so it is not checked here.

/// Digits in a BSR code, and in a Form 24G receipt number.
const BSR_DIGITS: usize = 7;
/// The most digits in a challan serial number, and in a DDO serial number.
const CHALLAN_DIGITS: usize = 5;

/// Why a TAN is refused, or `None` when it has the shape of one: ten capital letters and digits,
/// the first three letters, the fifth to ninth digits and the last a letter.
#[must_use]
pub fn tan_problem(tan: &str) -> Option<&'static str> {
    let bytes = tan.as_bytes();
    if tan.chars().count() != 10 {
        return Some("a TAN has ten characters");
    }
    if !bytes
        .iter()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return Some("a TAN has only capital letters and digits");
    }
    let shaped = bytes.iter().enumerate().all(|(i, c)| match i {
        0..=2 | 9 => c.is_ascii_uppercase(),
        3 => true,
        _ => c.is_ascii_digit(),
    });
    (!shaped).then_some(
        "a TAN is four letters, five digits and a letter, such as MUMA12345B; copy it from the \
         allotment letter",
    )
}

/// Why a BSR code (or a Form 24G receipt number) is refused, or `None`: it has seven digits, the
/// zeros in front included.
#[must_use]
pub fn bsr_problem(text: &str) -> Option<&'static str> {
    digits_problem(text).or_else(|| {
        (text.len() != BSR_DIGITS).then_some("it has seven digits, with any zeros in front")
    })
}

/// Why a challan serial number (or a DDO serial number) is refused, or `None`: it has one to five
/// digits.
#[must_use]
pub fn challan_number_problem(text: &str) -> Option<&'static str> {
    digits_problem(text)
        .or_else(|| (text.len() > CHALLAN_DIGITS).then_some("it has five digits at the most"))
}

/// Why a number of digits is refused, such as a cheque's: nothing entered, or not digits only.
#[must_use]
pub fn digits_problem(text: &str) -> Option<&'static str> {
    if text.is_empty() {
        Some("enter it, or leave it for later")
    } else if !text.bytes().all(|c| c.is_ascii_digit()) {
        Some("use digits only")
    } else {
        None
    }
}
