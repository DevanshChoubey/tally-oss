//! Statement lines that are already in the books through another statement (round s110).
//!
//! Statements are downloaded for any period, so the files of one account overlap. The product's
//! documentation says a transaction already reconciled by hand is not looked at when a statement
//! holding it is imported, and that making a voucher for one whose details are already in the
//! books first asks (<https://help.tallysolutions.com/faq-banking-tally/>, read 2026-12-21). No
//! page of it says what becomes of a line two statements both list, so the rule here is
//! Ledgerly's own:
//!
//! - a line that is the same line as one of another stored statement of the ledger
//!   ([`ledgerly_bank::overlap`]), and that one is matched, is in the books already. It is not
//!   suggested for anything, and a voucher is made from it only when the person says it is
//!   another transaction ([`Api::voucher_from_repeated_bank_line`]);
//! - a line the two files do not settle, or one with the amount and date of a voucher that was
//!   given its bank date by hand, may be in the books. The person is asked in the same way.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ledgerly_bank::matcher::{LineDirection, line_flow};
use ledgerly_bank::overlap::{Repeat, repeated_lines};
use ledgerly_bank::statement::BankStatement;
use ledgerly_core::{BankStatementId, Date, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::{BankMatch, Books, Voucher, VoucherStatus};

use crate::error::ApiError;
use crate::facade::Api;

/// What a voucher is called in front of a person: its type, number and date, never its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherTitle {
    /// The name of the voucher type.
    pub kind: String,
    /// The voucher number, when it has one.
    pub number: Option<String>,
    /// The voucher date.
    pub date: Date,
}

impl VoucherTitle {
    /// The title of `voucher` in `books`.
    pub(crate) fn of(books: &Books, voucher: &Voucher) -> Self {
        VoucherTitle {
            kind: books
                .masters
                .voucher_types
                .get(&voucher.type_id)
                .map_or_else(|| "Voucher".to_owned(), |t| t.name.clone()),
            number: voucher.number.as_deref().map(str::to_owned),
            date: voucher.date,
        }
    }

    /// The title of the voucher `id`, or words for one that is not there.
    pub(crate) fn name(books: &Books, id: VoucherId) -> String {
        books.vouchers.get(&id).map_or_else(
            || "a voucher that is not in the books".to_owned(),
            |v| VoucherTitle::of(books, v).to_string(),
        )
    }
}

impl fmt::Display for VoucherTitle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kind)?;
        if let Some(number) = &self.number {
            write!(f, " {number}")?;
        }
        let month: String = self.date.month().to_string().chars().take(3).collect();
        write!(f, " of {} {month} {}", self.date.day(), self.date.year())
    }
}

/// A statement line that is, or may be, in the books already though it has no match of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookedLine {
    /// The line, by its row in the file.
    pub row: u32,
    /// The vouchers it is, or may be, in the books as.
    pub vouchers: Vec<VoucherId>,
    /// Whether it is certain. When not, only the person can tell.
    pub certain: bool,
}

/// The rows of a statement the matcher treats differently.
#[derive(Debug, Default)]
pub(crate) struct SettledRows {
    /// Matched, or certainly in the books: nothing is suggested for them.
    pub(crate) done: BTreeSet<u32>,
    /// Perhaps in the books: the person picks, and no rule applies.
    pub(crate) unclear: BTreeSet<u32>,
}

impl Api {
    /// The lines of `statement` with no match of their own that are, or may be, in the books
    /// already: see the module documentation. In row order.
    ///
    /// # Errors
    /// [`ApiError::UnknownBankStatement`] when the company file holds no such statement;
    /// [`ApiError::Store`] when the audit log cannot be read; [`ApiError::Stale`] after a saved
    /// change whose reload failed.
    ///
    /// Returns `Outcome::Unsupported` when the books cannot be read.
    pub fn bank_lines_in_books(
        &self,
        statement: BankStatementId,
    ) -> Result<Outcome<Vec<BookedLine>>, ApiError> {
        let held = self.held_statement(statement)?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let journal = self.journal()?;
        let matches = crate::bank_ai::live_matches(journal.iter().map(|r| &r.event));
        let own: BTreeSet<u32> = matches
            .iter()
            .filter(|m| m.statement == statement)
            .flat_map(|m| m.statement_lines.iter().copied())
            .collect();
        let mut found: BTreeMap<u32, BookedLine> = BTreeMap::new();
        for (id, other) in self.held()? {
            if *id == statement || other.ledger() != held.ledger() {
                continue;
            }
            let there: Vec<&BankMatch> = matches.iter().filter(|m| m.statement == *id).collect();
            if there.is_empty() {
                continue;
            }
            for (row, repeat) in repeated_lines(held, other) {
                if own.contains(&row) {
                    continue;
                }
                let (rows, certain) = match repeat {
                    Repeat::Same(theirs) => (vec![theirs], true),
                    Repeat::Unclear(theirs) => (theirs, false),
                };
                add(&mut found, row, vouchers_of(&there, &rows), certain);
            }
        }
        add_dated_by_hand(&mut found, held, &own, &matches, books);
        Ok(Outcome::Value(found.into_values().collect()))
    }

    /// The rows of `statement` the matcher passes over, and those it leaves to the person.
    pub(crate) fn settled_rows(
        &self,
        statement: BankStatementId,
    ) -> Result<Outcome<SettledRows>, ApiError> {
        let mut rows = SettledRows::default();
        for m in self.bank_matches(statement)? {
            rows.done.extend(m.statement_lines);
        }
        Ok(self.bank_lines_in_books(statement)?.map(|booked| {
            for line in booked {
                if line.certain {
                    rows.done.insert(line.row);
                } else {
                    rows.unclear.insert(line.row);
                }
            }
            rows
        }))
    }

    /// Why no voucher is made from line `row` of `statement` unless the person says it is another
    /// transaction; `None` when the books have nothing like it.
    pub(crate) fn repeat_refusal(
        &self,
        statement: BankStatementId,
        row: u32,
        books: &Books,
    ) -> Result<Option<String>, ApiError> {
        let booked = match self.bank_lines_in_books(statement)? {
            Outcome::Value(booked) => booked,
            Outcome::Unsupported(u) => return Ok(Some(u.reason)),
        };
        Ok(booked.into_iter().find(|b| b.row == row).map(|line| {
            let names: Vec<String> = line
                .vouchers
                .iter()
                .map(|id| VoucherTitle::name(books, *id))
                .collect();
            let names = names.join(", ");
            if line.certain {
                format!(
                    "another statement has this same line and it is in the books as {names}; \
                     make a voucher only if this is another transaction"
                )
            } else {
                format!(
                    "this line may be in the books already, as {names}; \
                     make a voucher only if this is another transaction"
                )
            }
        }))
    }
}

/// Records that `row` is, or may be, `vouchers`. What is certain replaces what is not.
fn add(
    found: &mut BTreeMap<u32, BookedLine>,
    row: u32,
    vouchers: BTreeSet<VoucherId>,
    certain: bool,
) {
    if vouchers.is_empty() {
        return;
    }
    let line = found.entry(row).or_insert_with(|| BookedLine {
        row,
        vouchers: Vec::new(),
        certain,
    });
    if certain && !line.certain {
        line.vouchers.clear();
        line.certain = true;
    }
    if certain == line.certain {
        for id in vouchers {
            if !line.vouchers.contains(&id) {
                line.vouchers.push(id);
            }
        }
    }
}

/// The vouchers the matches `there` give to any of `rows`.
fn vouchers_of(there: &[&BankMatch], rows: &[u32]) -> BTreeSet<VoucherId> {
    there
        .iter()
        .filter(|m| m.statement_lines.iter().any(|row| rows.contains(row)))
        .flat_map(|m| m.vouchers.iter().copied())
        .collect()
}

/// Adds the vouchers whose bank date was typed, not matched, that have a line's amount,
/// direction and date.
fn add_dated_by_hand(
    found: &mut BTreeMap<u32, BookedLine>,
    held: &BankStatement,
    own: &BTreeSet<u32>,
    matches: &[BankMatch],
    books: &Books,
) {
    let bank = held.ledger();
    let linked: BTreeSet<VoucherId> = matches
        .iter()
        .filter(|m| m.ledger.is_none_or(|ledger| ledger == bank))
        .flat_map(|m| m.vouchers.iter().copied())
        .collect();
    let dated: Vec<(VoucherId, Cleared)> = books
        .vouchers
        .values()
        .filter(|v| !linked.contains(&v.id))
        .filter_map(|v| Some((v.id, cleared(v, bank)?)))
        .collect();
    if dated.is_empty() {
        return;
    }
    for line in held.lines().iter().filter(|l| !own.contains(&l.row)) {
        let Some((direction, amount)) = line_flow(line) else {
            continue;
        };
        let like: BTreeSet<VoucherId> = dated
            .iter()
            .filter(|(_, c)| {
                c.direction == direction
                    && c.amount == amount
                    && (c.on == line.date || Some(c.on) == line.value_date)
            })
            .map(|(id, _)| *id)
            .collect();
        add(found, line.row, like, false);
    }
}

/// What a voucher with a bank date moved on the bank, and when.
struct Cleared {
    direction: LineDirection,
    amount: Paise,
    on: Date,
}

/// What `voucher` moved on `bank`, when its line there has a bank date.
fn cleared(voucher: &Voucher, bank: LedgerId) -> Option<Cleared> {
    match voucher.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => {}
        VoucherStatus::Optional | VoucherStatus::Cancelled => return None,
    }
    let mut net = Paise::ZERO;
    let mut on = None;
    for line in voucher.ledger_lines.iter().filter(|l| l.ledger == bank) {
        net = net.checked_add(line.amount.to_signed().ok()?).ok()?;
        on = on.or(line.rare.bank.as_ref().and_then(|b| b.bank_date));
    }
    let on = on?;
    if net.is_zero() {
        return None;
    }
    Some(if net.is_negative() {
        Cleared {
            direction: LineDirection::Withdrawal,
            amount: net.checked_neg().ok()?,
            on,
        }
    } else {
        Cleared {
            direction: LineDirection::Deposit,
            amount: net,
            on,
        }
    })
}
