//! The order of a statement's lines, settled at import.
//!
//! Banks write a statement oldest line first or newest line first. Everything after import (the
//! running balance check, the statement balance on a date) reads the lines oldest first, so
//! [`settle_order`] works out which way round the file is and turns a newest-first file over. It
//! never guesses:
//!
//! - A file with running balances is read both ways. The way in which every running balance
//!   follows from the one before it is the order. When both ways add up and give different
//!   opening balances, the dates decide; when the dates do not say either, the file is refused.
//! - A file with running balances that add up neither way is left for the statement check, which
//!   names the row where they break.
//! - A file with no running balances (MT940) states its opening and closing balance itself, and
//!   no figure depends on the order of its lines. They are put in date order; lines of one day
//!   keep the order of the file, turned over when the dates of the file fall.
//!
//! Rows keep their number in the file, so a message still points at the row the user sees.

use crate::{BankFmtError, RawLine, RawStatement};
use ledgerly_core::Paise;

/// How the dates of the lines run through the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dates {
    /// All one date, or no two lines.
    Same,
    /// Never falling, and rising at least once.
    Rising,
    /// Never rising, and falling at least once.
    Falling,
    /// Both rising and falling.
    Mixed,
}

/// A statement read in one direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reading {
    opening: Option<Paise>,
    closing: Option<Paise>,
    /// Every running balance, and the closing balance, follows from the opening balance.
    holds: bool,
}

/// Puts the lines of `raw` oldest first, and gives it the opening and closing balance of its
/// balance column where it states none itself.
///
/// The closing balance of the column is the running balance on the latest line. The opening
/// balance is the running balance on the earliest line taken back by that line's own amounts.
/// Both stay unset unless the first and the last line state a balance, and the statement check
/// then reports the missing balance.
///
/// # Errors
/// [`BankFmtError::Format`] when the running balances and the dates do not show which end of the
/// file is the oldest; [`BankFmtError::Row`] when taking a balance back overflows.
pub fn settle_order(mut raw: RawStatement) -> Result<RawStatement, BankFmtError> {
    let dates = dates_of(&raw.lines);
    if raw.lines.iter().all(|line| line.balance.is_none()) {
        if dates == Dates::Falling {
            raw.lines.reverse();
        }
        raw.lines.sort_by_key(|line| line.date);
        return Ok(raw);
    }
    let forward = read(&raw, raw.lines.iter())?;
    let backward = read(&raw, raw.lines.iter().rev())?;
    let turned = match (forward.holds, backward.holds) {
        (true, false) => false,
        (false, true) => {
            if dates == Dates::Rising {
                return Err(order_unknown(
                    "the running balance reads from the last line up, but the dates run from the first line down",
                ));
            }
            true
        }
        (true, true) => {
            let same = forward == backward;
            match dates {
                Dates::Rising => false,
                Dates::Falling => true,
                Dates::Same | Dates::Mixed if same => false,
                Dates::Same | Dates::Mixed => {
                    return Err(order_unknown(
                        "the running balance adds up both from the first line down and from the last line up, and the dates do not tell which is the order",
                    ));
                }
            }
        }
        // Neither adds up: the statement check names the row, read the way the dates run.
        (false, false) => dates == Dates::Falling,
    };
    let reading = if turned { backward } else { forward };
    if turned {
        raw.lines.reverse();
    }
    raw.opening = reading.opening;
    raw.closing = reading.closing;
    Ok(raw)
}

fn order_unknown(why: &str) -> BankFmtError {
    BankFmtError::Format {
        reason: format!(
            "the order of the lines is not clear: {why}. Download the statement with the oldest line first, or for a longer period"
        ),
    }
}

fn dates_of(lines: &[RawLine]) -> Dates {
    let pairs = || lines.iter().zip(lines.iter().skip(1));
    let rises = pairs().any(|(a, b)| a.date < b.date);
    let falls = pairs().any(|(a, b)| a.date > b.date);
    match (rises, falls) {
        (false, false) => Dates::Same,
        (true, false) => Dates::Rising,
        (false, true) => Dates::Falling,
        (true, true) => Dates::Mixed,
    }
}

/// Reads `lines`, the lines of `raw` in one of the two directions.
fn read<'a>(
    raw: &RawStatement,
    lines: impl DoubleEndedIterator<Item = &'a RawLine> + Clone,
) -> Result<Reading, BankFmtError> {
    let (column_opening, column_closing) = column_balances(lines.clone())?;
    let opening = raw.opening.or(column_opening);
    let closing = raw.closing.or(column_closing);
    let holds = match (opening, closing) {
        (Some(opening), Some(closing)) => follows(opening, closing, lines),
        _ => false,
    };
    Ok(Reading {
        opening,
        closing,
        holds,
    })
}

/// The opening and closing balance the balance column gives, when its first and last line state
/// one.
fn column_balances<'a>(
    mut lines: impl DoubleEndedIterator<Item = &'a RawLine> + Clone,
) -> Result<(Option<Paise>, Option<Paise>), BankFmtError> {
    let last = lines.clone().next_back();
    let (Some(first), Some(last)) = (lines.next(), last) else {
        return Ok((None, None));
    };
    let (Some(after_first), Some(closing)) = (first.balance, last.balance) else {
        return Ok((None, None));
    };
    let opening = after_first
        .checked_sub(first.credit)
        .and_then(|b| b.checked_add(first.debit))
        .map_err(|e| BankFmtError::Row {
            row: first.row,
            reason: e.to_string(),
        })?;
    Ok((Some(opening), Some(closing)))
}

/// Whether every running balance of `lines` and `closing` follow from `opening`.
fn follows<'a>(opening: Paise, closing: Paise, lines: impl Iterator<Item = &'a RawLine>) -> bool {
    let mut running = opening;
    for line in lines {
        let Ok(next) = running
            .checked_add(line.credit)
            .and_then(|b| b.checked_sub(line.debit))
        else {
            return false;
        };
        running = next;
        if line.balance.is_some_and(|stated| stated != running) {
            return false;
        }
    }
    running == closing
}
