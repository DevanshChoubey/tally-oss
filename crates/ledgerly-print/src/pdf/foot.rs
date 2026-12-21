//! The company's own printed matter on a document (round s110): see [`crate::letterhead`].

use super::page::{BODY, Canvas};
use crate::letterhead::Letterhead;
use crate::template::PrintError;

/// Prints the terms or declaration, when the company set one.
pub(super) fn terms(canvas: &mut Canvas, own: &Letterhead) -> Result<(), PrintError> {
    if own.terms.trim().is_empty() {
        return Ok(());
    }
    canvas.skip(8);
    canvas.paragraph("Terms", BODY, true)?;
    canvas.paragraph(own.terms.trim_end(), BODY, false)
}
