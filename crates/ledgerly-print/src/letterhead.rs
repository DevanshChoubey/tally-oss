//! What a company chooses to print on its documents besides the figures (round s110). Nothing here
//! has a default text: a field nobody set prints nothing.

use crate::logo::Logo;
use crate::shaped;
use crate::template::PrintError;

/// The company's own printed matter.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Letterhead {
    /// The logo, printed at the head of the first page of every document.
    pub logo: Option<Logo>,
    /// The bank account a tax invoice or a proforma invoice asks to be paid into.
    pub pay_to: Option<PayTo>,
    /// The terms or declaration printed at the foot of a tax invoice and a proforma invoice, as
    /// typed, line breaks kept. Empty prints nothing.
    pub terms: String,
    /// The words under the space for a signature, below "For" and the company's name (CGST Rules
    /// rule 46(q) asks a tax invoice for the "signature or digital signature of the supplier or
    /// his authorised representative"). Empty prints "Authorised signatory" on every document a rule
    /// asks for a signature, and no space for one on an order.
    pub signatory: String,
}

/// A bank account as an invoice prints it; an empty field prints nothing.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct PayTo {
    /// The bank's name.
    pub bank: String,
    /// The branch.
    pub branch: String,
    /// The account number.
    pub account_number: String,
    /// The IFSC.
    pub ifsc: String,
}

impl std::fmt::Debug for PayTo {
    // An account number is never written to a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PayTo").finish_non_exhaustive()
    }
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
