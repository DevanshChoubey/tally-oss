//! What an import says of invoices whose goods wait for a delivery or receipt note (round s111).
//!
//! An invoice with a tracking number moves no stock: its goods move with the note of that number
//! ([`ledgerly_stock::tracking`]). When the books hold no such note, that is right for a bill that
//! came before its goods, and wrong when the note was left out of the import, so it is said.

use std::collections::BTreeSet;

use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::Books;
use ledgerly_stock::tracking::bills_without_note;

use crate::error::ApiError;
use crate::facade::Api;

/// Invoices with a tracking number that no note in the books has.
pub(crate) type WithoutNote = BTreeSet<(VoucherId, String)>;

impl Api {
    /// The invoices whose tracking number no note in the books has.
    pub(crate) fn invoices_without_note(&self) -> Result<WithoutNote, ApiError> {
        match self.cached_books()? {
            Outcome::Value(books) => Ok(without_note(books)),
            Outcome::Unsupported(_) => Ok(WithoutNote::new()),
        }
    }

    /// The same that were not in `before`, each as the voucher and what to say of it.
    pub(crate) fn note_without_note(
        &self,
        before: &WithoutNote,
    ) -> Result<Vec<(String, String)>, ApiError> {
        let Outcome::Value(books) = self.cached_books()? else {
            return Ok(Vec::new());
        };
        let new = without_note(books);
        Ok(new
            .difference(before)
            .filter_map(|(id, number)| {
                let v = books.vouchers.get(id)?;
                Some((
                    books.masters.voucher_name(v),
                    format!(
                        "it has tracking number {number}, and the books have no delivery or \
                         receipt note of that number for its party, so its goods have not moved. \
                         If the note was left out of the import, enter it"
                    ),
                ))
            })
            .collect())
    }
}

/// None for books whose vouchers cannot be read by type: every other check refuses those.
fn without_note(books: &Books) -> WithoutNote {
    bills_without_note(books).unwrap_or_default()
}
