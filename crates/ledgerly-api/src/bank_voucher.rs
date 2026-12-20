//! A voucher made from a statement line the books do not have (round s32, mock state
//! `bank.create-voucher`).
//!
//! The product's reconciliation screen has "C: Create Voucher" for a transaction under "Amount Not
//! Reflected in Company Books": a payment, receipt or journal is recorded, and after saving the
//! line leaves that section
//! (<https://help.tallysolutions.com/article/te9rel61/Banking/new_voucher_bank_reconciliation.htm>,
//! read 2026-12-06). The page names no fields, so what is filled in is Ledgerly's own design:
//!
//! - a withdrawal makes a payment (debit the chosen ledger, credit the bank), a deposit a receipt
//!   (debit the bank, credit the chosen ledger), of the first active type of that kind;
//! - dated the line's date, numbered by the engine, with the narration the person typed;
//! - the bank line carries the line's reference as its instrument number;
//! - a bill-wise ledger takes the whole amount On Account, as voucher entry does when no bill is
//!   typed;
//! - the chosen ledger may not be a cash or bank ledger: a transfer between accounts is a contra.
//!
//! The voucher and its match to the line (a manual match, or a rule match when a saved bank rule
//! suggests that ledger for the line, round s48; the line's date as the bank date) are
//! one commit, so the books never hold the voucher without its match.

use ledgerly_bank::matcher::{LineDirection, line_flow};
use ledgerly_core::{
    BankStatementId, Date, LedgerId, Outcome, Paise, SignedAmount, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    BankAllocation, BankMatch, BaseVoucherKind, BillAllocation, BillRefKind, Books, InstrumentKind,
    LedgerLine, MatchKind, ReservedGroup, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_store::Event;

use crate::command::{Command, CommandResult};
use crate::error::ApiError;
use crate::facade::Api;

/// What the refusals of [`Api::voucher_from_bank_line`] say they were for.
const WHAT: &str = "a voucher from a bank line";

/// The person's choices for a voucher made from a statement line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankLineVoucher {
    /// The statement line, by its row in the file.
    pub row: u32,
    /// The ledger on the other side of the bank: paid to for a withdrawal, received from for a
    /// deposit. Not a cash or bank ledger.
    pub ledger: LedgerId,
    /// The voucher's narration.
    pub narration: String,
}

impl Api {
    /// The bank matches `cmd` takes back, or `Unsupported` when it would undo what a confirmed
    /// bank match rests on.
    ///
    /// - An alteration that removes the bank date from every bank line of a matched voucher
    ///   takes back each match naming it: the product, on saving an altered reconciled voucher,
    ///   offers to remove the bank date, and for a voucher reconciled by linking "the
    ///   reconciliation link with the bank transaction gets removed from the voucher"
    ///   (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06). The
    ///   caller commits a `MatchRemoved` for each with the alteration.
    /// - An alteration that keeps a bank date while changing a bank line's ledger, amount or
    ///   bank date, or drops the line, is `Unsupported`: the match set that bank date from a
    ///   statement line of a fixed amount, so the reconciliation would count a cleared amount
    ///   the bank never showed.
    /// - Cancelling or deleting a matched voucher is `Unsupported`: that page says nothing of
    ///   either, so Ledgerly keeps its own refusal.
    ///
    /// Any other command, or a voucher in no match, is `Value` of no matches.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read.
    pub(crate) fn matched_voucher_guard(
        &self,
        cmd: &Command,
        books: &Books,
    ) -> Result<Outcome<Vec<BankMatch>>, ApiError> {
        let (id, what, removes) = if let Command::AlterVoucher(v) = cmd {
            let Some(before) = books.vouchers.get(&v.id) else {
                return Ok(Outcome::Value(Vec::new()));
            };
            if cleared_lines(before) == cleared_lines(v) {
                return Ok(Outcome::Value(Vec::new()));
            }
            (
                v.id,
                "altering a matched voucher's bank line",
                cleared_lines(v).is_empty(),
            )
        } else if let Command::CancelVoucher(id) = cmd {
            (*id, "cancelling a matched voucher", false)
        } else if let Command::DeleteVoucher(id) | Command::DeleteVoucherKeepingNumbers(id) = cmd {
            (*id, "deleting a matched voucher", false)
        } else {
            return Ok(Outcome::Value(Vec::new()));
        };
        let journal = self.journal()?;
        let matches: Vec<BankMatch> =
            crate::bank_ai::live_matches(journal.iter().map(|r| &r.event))
                .into_iter()
                .filter(|m| m.vouchers.contains(&id))
                .collect();
        if matches.is_empty() || removes {
            return Ok(Outcome::Value(matches));
        }
        let rows: Vec<String> = matches
            .iter()
            .flat_map(|m| m.statement_lines.iter().map(u32::to_string))
            .collect();
        Ok(Outcome::unsupported(
            what,
            format!(
                "the voucher is matched to statement line {} at its bank date and amount; \
                 the reconciliation would count an amount the bank never showed",
                rows.join(", ")
            ),
        ))
    }

    /// Posts a payment (for a withdrawal) or a receipt (for a deposit) for statement line
    /// `entry.row` of `statement`, dated the line's date, and matches it to the line with the
    /// line's date as the bank date, in one commit. The match is a rule match when the saved bank
    /// rules suggest `entry.ledger` for the line now ([`Api::bank_suggestions_with_saved_rules`]),
    /// otherwise a manual one.
    ///
    /// `Unsupported`, with nothing written, when the statement has no such line, the line moves
    /// no money or is already matched, the ledger does not exist or is a cash or bank ledger, or
    /// the company has no active payment or receipt type.
    ///
    /// # Errors
    /// - [`ApiError::UnknownBankStatement`] when this session does not hold `statement`.
    /// - [`ApiError::Engine`] when the engine refuses the voucher (the period lock covers the
    ///   date, for one). Nothing is written.
    /// - [`ApiError::Store`] when the commit fails.
    pub fn voucher_from_bank_line(
        &mut self,
        statement: BankStatementId,
        entry: &BankLineVoucher,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        let held = self.held_statement(statement)?;
        let bank = held.ledger();
        let Some(line) = held.lines().iter().find(|l| l.row == entry.row).cloned() else {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("the statement has no line at row {}", entry.row),
            ));
        };
        let Some((direction, amount)) = line_flow(&line) else {
            return Ok(Outcome::unsupported(
                WHAT,
                "the line moves no money: it needs a withdrawal or a deposit, not both",
            ));
        };
        if self
            .bank_matches(statement)?
            .iter()
            .any(|m| m.statement_lines.contains(&entry.row))
        {
            return Ok(Outcome::unsupported(
                WHAT,
                "this statement line is already matched",
            ));
        }
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(other) = books.masters.ledgers.get(&entry.ledger) else {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("ledger {} does not exist", entry.ledger.0),
            ));
        };
        if is_cash_or_bank(books, entry.ledger) {
            return Ok(Outcome::unsupported(
                WHAT,
                format!(
                    "'{}' is a cash or bank ledger: a transfer between accounts is a contra \
                     voucher; enter it on the contra screen",
                    other.name
                ),
            ));
        }
        let kind = match direction {
            LineDirection::Withdrawal => BaseVoucherKind::Payment,
            LineDirection::Deposit => BaseVoucherKind::Receipt,
        };
        let Some(type_id) = books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == kind && t.active)
            .map(|t| t.id)
        else {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("the company has no active {kind:?} voucher type"),
            ));
        };
        let bill_wise = other.bill_wise.is_some();
        let voucher = regular_voucher(
            type_id,
            line.date,
            entry.narration.trim().to_owned(),
            lines(
                direction,
                amount,
                (bank, line.reference.clone()),
                (entry.ledger, bill_wise),
            ),
        );
        let kind = self.bank_line_match_kind(statement, entry.row, entry.ledger)?;
        self.execute_with(
            Command::PostVoucher(voucher),
            None,
            match_with(statement, entry.row, line.date, kind),
        )
    }
}

/// `true` when `ledger` is under Cash-in-Hand, Bank Accounts or Bank OD A/c, at any depth.
pub(crate) fn is_cash_or_bank(books: &Books, ledger: LedgerId) -> bool {
    let mut next = books.masters.ledgers.get(&ledger).and_then(|l| l.group);
    for _ in 0..=books.masters.groups.len() {
        let Some(group) = next.and_then(|g| books.masters.groups.get(&g)) else {
            return false;
        };
        match group.reserved {
            Some(
                ReservedGroup::CashInHand | ReservedGroup::BankAccounts | ReservedGroup::BankOd,
            ) => {
                return true;
            }
            Some(_) | None => next = group.parent,
        }
    }
    false
}

/// The two lines of the voucher: the bank line, with the statement's reference as its instrument
/// number, and the other ledger's, On Account when that ledger keeps bills. A payment lists the
/// ledger paid first, a receipt the bank first: the order voucher entry saves them in.
fn lines(
    direction: LineDirection,
    amount: Paise,
    (bank, reference): (LedgerId, Option<String>),
    (ledger, bill_wise): (LedgerId, bool),
) -> Vec<LedgerLine> {
    let (bank_side, other_side) = match direction {
        LineDirection::Withdrawal => (SignedAmount::cr(amount), SignedAmount::dr(amount)),
        LineDirection::Deposit => (SignedAmount::dr(amount), SignedAmount::cr(amount)),
    };
    let bank_line = LedgerLine {
        rare: ledgerly_model::LineRareFields {
            bank: Some(BankAllocation {
                instrument: InstrumentKind::Other,
                instrument_number: reference,
                instrument_date: None,
                bank_date: None,
                favouring: None,
            }),
            ..ledgerly_model::LineRareFields::EMPTY
        }
        .into(),
        ledger: bank,
        amount: bank_side,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    };
    let bills = if bill_wise {
        vec![BillAllocation {
            kind: BillRefKind::OnAccount,
            name: String::new(),
            due_date: None,
            credit_days: None,
            amount: other_side,
        }]
    } else {
        Vec::new()
    };
    let other_line = LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: other_side,
        bills: bills.into(),
        cost: Vec::new().into(),
    };
    match direction {
        LineDirection::Withdrawal => vec![other_line, bank_line],
        LineDirection::Deposit => vec![bank_line, other_line],
    }
}

/// A regular voucher of `type_id` on `date` with `narration` and `ledger_lines`; the engine gives
/// it its id and number.
fn regular_voucher(
    type_id: VoucherTypeId,
    date: Date,
    narration: String,
    ledger_lines: Vec<LedgerLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: narration.into(),
        ledger_lines: ledger_lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

/// The extra event for the commit that posts the voucher: its match to statement line `row`, of
/// `kind` (manual, or a rule match when a saved rule suggested the ledger), with `bank_date` as the
/// bank date.
fn match_with(
    statement: BankStatementId,
    row: u32,
    bank_date: Date,
    kind: MatchKind,
) -> impl Fn(&[Event]) -> Vec<Event> {
    move |events| {
        events
            .iter()
            .find_map(|event| {
                if let Event::VoucherPosted(v) = event {
                    Some(v.id)
                } else {
                    None
                }
            })
            .map(|id| {
                Event::MatchConfirmed(BankMatch {
                    statement,
                    statement_lines: vec![row],
                    vouchers: vec![id],
                    kind,
                    bank_date,
                })
            })
            .into_iter()
            .collect()
    }
}

/// The bank lines of `v` that carry a bank date, as (ledger, amount, bank date), sorted: what a
/// confirmed match rests on.
fn cleared_lines(v: &Voucher) -> Vec<(LedgerId, SignedAmount, Date)> {
    let mut out: Vec<(LedgerId, SignedAmount, Date)> = v
        .ledger_lines
        .iter()
        .filter_map(|l| {
            l.rare
                .bank
                .as_ref()
                .and_then(|b| b.bank_date)
                .map(|d| (l.ledger, l.amount, d))
        })
        .collect();
    out.sort_by_key(|(ledger, amount, date)| {
        (
            *ledger,
            amount.side == ledgerly_core::DrCr::Dr,
            amount.amount,
            *date,
        )
    });
    out
}
