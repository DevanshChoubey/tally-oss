//! The company's own printed matter on a document (round s110): see [`crate::letterhead`].

use super::page::{BODY, Canvas, leading};
use crate::letterhead::{Letterhead, PayTo};
use crate::logo::Logo;
use crate::template::PrintError;

/// The space left for a signature, in points.
const SIGNATURE: i32 = 36;

/// Prints the logo at the top of the first page.
pub(super) fn logo(canvas: &mut Canvas, logo: Option<&Logo>) {
    if let Some(logo) = logo {
        canvas.logo(logo);
        canvas.skip(6);
    }
}

/// Prints the bank account to pay into, when the company chose one, and the terms or declaration,
/// when it set one.
pub(super) fn payment_and_terms(canvas: &mut Canvas, own: &Letterhead) -> Result<(), PrintError> {
    if let Some(account) = &own.pay_to {
        canvas.skip(8);
        bank(canvas, account)?;
    }
    if own.terms.trim().is_empty() {
        return Ok(());
    }
    canvas.skip(8);
    canvas.paragraph("Terms", BODY, true)?;
    canvas.paragraph(own.terms.trim_end(), BODY, false)
}

fn bank(canvas: &mut Canvas, account: &PayTo) -> Result<(), PrintError> {
    canvas.paragraph("Bank details for payment", BODY, true)?;
    for (label, value) in [
        ("Bank", &account.bank),
        ("Branch", &account.branch),
        ("Account No.", &account.account_number),
        ("IFSC", &account.ifsc),
    ] {
        if !value.trim().is_empty() {
            canvas.paragraph(&format!("{label}: {}", value.trim()), BODY, false)?;
        }
    }
    Ok(())
}

/// Prints "For" and the company's name, a space to sign in, and `signatory` under it, against the
/// right margin and on one page. Prints nothing for an empty `signatory`.
pub(super) fn signature(
    canvas: &mut Canvas,
    company: &str,
    signatory: &str,
) -> Result<(), PrintError> {
    if signatory.trim().is_empty() {
        return Ok(());
    }
    canvas.skip(8);
    let line = leading(BODY);
    canvas.ensure(line.saturating_mul(2).saturating_add(SIGNATURE));
    canvas.right_lines(&format!("For {company}"), BODY, true)?;
    canvas.skip(SIGNATURE);
    canvas.right_lines(signatory.trim(), BODY, false)
}
