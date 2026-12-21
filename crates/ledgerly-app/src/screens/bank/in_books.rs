//! Statement lines already in the books through another statement (round s110).
//!
//! [`ledgerly_api::Api::bank_lines_in_books`] says which lines of the statement on screen another
//! statement of the ledger lists too, or a voucher dated by hand explains. A certain one shows as in
//! the books, with its voucher; one the files do not settle waits, and names the voucher it may be.
//! Alt+C still opens the voucher dialog on either, with the voucher named and a box to tick: nothing
//! is saved until the person says that the line is another transaction.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_api::{BookedLine, VoucherFacts};

use super::names::voucher_title;
use super::{BankScreen, LineStatus};

/// What a statement line is, or may be, in the books as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InBooks {
    /// The voucher or vouchers, by type, number and date.
    pub voucher: String,
    /// Whether it is certain; when not, only the person can tell.
    pub certain: bool,
}

impl BankScreen {
    /// The voucher the books have, or may have, for statement line `line_no`, when the line has
    /// no match of its own.
    #[must_use]
    pub fn in_books(&self, line_no: u32) -> Option<&InBooks> {
        match self.status(line_no)? {
            LineStatus::Matched => None,
            LineStatus::Pending | LineStatus::Skipped | LineStatus::InBooks => {
                self.in_books.get(&line_no)
            }
        }
    }

    /// Says in the open voucher dialog that the line is another transaction than the one the
    /// books have, or takes that back.
    pub fn set_voucher_another(&mut self, another: bool) {
        if let Some(d) = self.voucher.as_mut() {
            d.another = another;
        }
    }
}

/// The API's lines with their vouchers named, by line number.
pub(super) fn in_books_of(booked: &[BookedLine], known: &VoucherFacts) -> BTreeMap<u32, InBooks> {
    booked
        .iter()
        .map(|line| {
            let names: Vec<String> = line
                .vouchers
                .iter()
                .map(|id| voucher_title(*id, known))
                .collect();
            let found = InBooks {
                voucher: names.join(", "),
                certain: line.certain,
            };
            (line.row, found)
        })
        .collect()
}

/// Where a line stands when its statement is loaded: matched itself, certainly in the books through
/// another statement, or waiting.
pub(super) fn loaded_status(
    line_no: u32,
    matched: &BTreeSet<u32>,
    in_books: &BTreeMap<u32, InBooks>,
) -> LineStatus {
    if matched.contains(&line_no) {
        LineStatus::Matched
    } else if in_books.get(&line_no).is_some_and(|b| b.certain) {
        LineStatus::InBooks
    } else {
        LineStatus::Pending
    }
}
