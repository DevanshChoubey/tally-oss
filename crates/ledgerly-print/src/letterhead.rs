//! What a company chooses to print on its documents besides the figures (round s110). Nothing here
//! has a default text: a field nobody set prints nothing.

use crate::shaped;
use crate::template::PrintError;

/// The company's own printed matter.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Letterhead {
    /// The terms or declaration printed at the foot of a tax invoice and a proforma invoice, as
    /// typed, line breaks kept. Empty prints nothing.
    pub terms: String,
}

/// Checks that every word of `text` can be printed with the built-in fonts, so a setting that
/// would stop every later print is refused when it is typed.
///
/// # Errors
/// [`PrintError::Unsupported`] naming the first character no built-in font has.
pub fn check_printable(text: &str) -> Result<(), PrintError> {
    text.split_whitespace()
        .filter(|word| shaped::needed(word))
        .try_for_each(|word| shaped::check(word, false))
}
