//! Print templates and PDF rendering.

pub mod cheque;
pub mod copies;
pub mod letter;
pub mod letterhead;
pub mod logo;
pub mod pdf;
pub mod setup;
mod shaped;
pub mod template;

/// The built-in tax invoice template (A4): the header, bill-to details, item and tax tables,
/// totals and amount in words. The terms, which each company writes for itself, are not in it (see
/// [`letterhead::Letterhead`]). It names no `upi_qr` block, because the books do
/// not hold a UPI address to pay to (see `design/PARITY-GAPS.md`).
pub const TAX_INVOICE_A4: &str = include_str!("../templates/tax-invoice-a4.toml");
