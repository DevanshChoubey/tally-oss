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
//! - tax at source is worked out as on any payment or receipt, and a voucher it would change is
//!   refused: the amount is the bank's (round s110). For a payment made with TDS taken off,
//!   `bank_voucher_tds` asks the amount before tax (round s111);
//! - the chosen ledger may not be a cash or bank ledger: a transfer between accounts is a contra.
//!
//! Round s104: [`Api::vouchers_from_bank_lines`] makes several at once, each exactly as one line is
//! made here, in one commit.
//!
//! The voucher and its match to the line (a manual match, or a rule match when a saved bank rule
//! suggests that ledger for the line, round s48; the line's date as the bank date) are
//! one commit, so the books never hold the voucher without its match.

use std::collections::BTreeSet;

use ledgerly_bank::matcher::{LineDirection, line_flow};
use ledgerly_core::{
    BankStatementId, Date, Gstin, LedgerId, Outcome, Paise, SignedAmount, Unsupported, VoucherId,
    VoucherTypeId,
};
use ledgerly_engine::numbering::NumberIndex;
use ledgerly_model::{
    BankAllocation, BankMatch, BaseVoucherKind, BillAllocation, BillRefKind, Books, InstrumentKind,
    LedgerLine, MatchKind, ReservedGroup, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_store::follow::{Followed, follow};
use ledgerly_store::{CommitReceipt, Event};

use crate::command::{Command, CommandResult};
use crate::error::ApiError;
use crate::facade::{Api, Committed};

/// What the refusals of [`Api::voucher_from_bank_line`] say they were for.
const WHAT: &str = "a voucher from a bank line";

/// What the refusals of [`Api::vouchers_from_bank_lines`] say they were for.
const WHAT_MANY: &str = "vouchers from bank lines";

/// What [`Api::vouchers_from_bank_lines`] saved.
#[derive(Debug, Clone)]
pub struct BankVouchersMade {
    /// The vouchers as stored, in the order of the lines given, each with its id, its number and
    /// the bank date its match gave it.
    pub vouchers: Vec<Voucher>,
    /// The one commit that holds every voucher and its match.
    pub receipt: CommitReceipt,
}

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
    /// - An alteration that removes the bank date from every line a match dated (those on its bank
    ///   ledger) takes back that match: the product, on saving an altered reconciled voucher,
    ///   offers to remove the bank date, and for a voucher reconciled by linking "the
    ///   reconciliation link with the bank transaction gets removed from the voucher"
    ///   (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06). The
    ///   caller commits a `MatchRemoved` for each with the alteration.
    /// - An alteration that keeps a bank date while changing a bank line's ledger, amount or
    ///   bank date, or drops the line, is `Unsupported`: the match set that bank date from a
    ///   statement line of a fixed amount, so the reconciliation would count a cleared amount
    ///   the bank never showed.
    /// - An alteration that makes a voucher with a bank date optional is `Unsupported`, matched or
    ///   not: the optional voucher leaves the books, and its bank date would stay (round s110).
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
        let (id, what, altered) = if let Command::AlterVoucher(v) = cmd {
            let Some(before) = books.vouchers.get(&v.id) else {
                return Ok(Outcome::Value(Vec::new()));
            };
            if leaves_the_books(before, v) && !cleared_lines(v, None).is_empty() {
                return Ok(Outcome::unsupported(
                    "making a reconciled voucher optional",
                    "an optional voucher is not in the books, so the bank date on it would clear \
                     an amount the books do not hold; remove the bank date first",
                ));
            }
            (
                v.id,
                "altering a matched voucher's bank line",
                Some((before, v)),
            )
        } else if let Command::CancelVoucher(id) = cmd {
            (*id, "cancelling a matched voucher", None)
        } else if let Command::DeleteVoucher(id) | Command::DeleteVoucherKeepingNumbers(id) = cmd {
            (*id, "deleting a matched voucher", None)
        } else {
            return Ok(Outcome::Value(Vec::new()));
        };
        if altered.is_some_and(|(before, v)| cleared_lines(before, None) == cleared_lines(v, None))
        {
            return Ok(Outcome::Value(Vec::new()));
        }
        let journal = self.journal()?;
        let mut removed = Vec::new();
        let mut matches = Vec::new();
        for m in crate::bank_ai::live_matches(journal.iter().map(|r| &r.event)) {
            if !m.vouchers.contains(&id) {
                continue;
            }
            let Some((before, after)) = altered else {
                matches.push(m);
                continue;
            };
            let now = cleared_lines(after, m.ledger);
            if now.is_empty() {
                removed.push(m);
            } else if now != cleared_lines(before, m.ledger) {
                matches.push(m);
            }
        }
        if matches.is_empty() {
            return Ok(Outcome::Value(removed));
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
    /// no money or is already matched, the ledger does not exist or is a cash or bank ledger, the
    /// company has no active payment or receipt type, or tax is deducted or collected at source on
    /// the voucher.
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
        self.post_from_bank_line(statement, entry, None, false)
    }

    /// [`Api::voucher_from_bank_line`] with the company's GSTIN the voucher belongs to (round
    /// s111). It is recorded when the voucher needs one, as a payment on a GST ledger does in a
    /// company with several: each registration pays its own tax (CGST Act s.25(4)). Any other
    /// voucher is made as if none were given. `another` is as for
    /// [`Api::voucher_from_repeated_bank_line`].
    ///
    /// # Errors
    /// As [`Api::voucher_from_bank_line`].
    pub fn voucher_from_bank_line_of(
        &mut self,
        statement: BankStatementId,
        entry: &BankLineVoucher,
        gstin: Option<&Gstin>,
        another: bool,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        self.post_from_bank_line(statement, entry, gstin, another)
    }

    /// [`Api::voucher_from_bank_line`] for a line that is, or may be, in the books already
    /// ([`Api::bank_lines_in_books`]), which that call refuses. To be called only when the person
    /// has been shown the voucher the books have and has said that this line is another
    /// transaction (the product too asks before it makes a voucher whose details the books have:
    /// help.tallysolutions.com/faq-banking-tally/, read 2026-12-21).
    ///
    /// # Errors
    /// As [`Api::voucher_from_bank_line`].
    pub fn voucher_from_repeated_bank_line(
        &mut self,
        statement: BankStatementId,
        entry: &BankLineVoucher,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        self.post_from_bank_line(statement, entry, None, true)
    }

    /// Posts and matches the voucher of `entry`. `another` when the person said that a line like
    /// one in the books is another transaction.
    fn post_from_bank_line(
        &mut self,
        statement: BankStatementId,
        entry: &BankLineVoucher,
        gstin: Option<&Gstin>,
        another: bool,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        let made = match self.prepare_bank_voucher(statement, entry, gstin, another)? {
            Outcome::Value(made) => made,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let matched = match_with(statement, &made);
        self.execute_with(Command::PostVoucher(made.voucher.clone()), None, matched)
    }

    /// Posts a payment or a receipt for each of `entries`, in the order given, and matches each
    /// to its statement line with the line's date as the bank date, all in one commit (round
    /// s104). Each voucher is made exactly as [`Api::voucher_from_bank_line`] makes it: the
    /// same type for the direction, the line's date, On Account for a bill-wise ledger, the
    /// same refusals of a cash or bank ledger and of a locked date, and the same engine checks,
    /// numbered one after another as if saved one at a time.
    ///
    /// `Unsupported`, with nothing written, when any one is refused: the reason names the
    /// statement line. A line listed twice, or none listed, is refused too.
    ///
    /// # Errors
    /// As [`Api::voucher_from_bank_line`], except that a refusal of the engine for one voucher is
    /// `Unsupported` naming its line.
    pub fn vouchers_from_bank_lines(
        &mut self,
        statement: BankStatementId,
        entries: &[BankLineVoucher],
    ) -> Result<Outcome<BankVouchersMade>, ApiError> {
        self.vouchers_from_bank_lines_of(statement, entries, None)
    }

    /// [`Api::vouchers_from_bank_lines`] with the company's GSTIN for those of the vouchers that
    /// need one ([`Api::voucher_from_bank_line_of`]).
    ///
    /// # Errors
    /// As [`Api::vouchers_from_bank_lines`].
    pub fn vouchers_from_bank_lines_of(
        &mut self,
        statement: BankStatementId,
        entries: &[BankLineVoucher],
        gstin: Option<&Gstin>,
    ) -> Result<Outcome<BankVouchersMade>, ApiError> {
        if entries.is_empty() {
            return Ok(Outcome::unsupported(
                WHAT_MANY,
                "no statement line was chosen",
            ));
        }
        let mut seen = BTreeSet::new();
        for entry in entries {
            if !seen.insert(entry.row) {
                return Ok(Outcome::unsupported(
                    WHAT_MANY,
                    format!("statement line {} is chosen twice", entry.row),
                ));
            }
        }
        let mut made = Vec::new();
        for entry in entries {
            match self.prepare_bank_voucher(statement, entry, gstin, false)? {
                Outcome::Value(one) => made.push(one),
                Outcome::Unsupported(u) => {
                    return Ok(Outcome::Unsupported(name_line(entry.row, u)));
                }
            }
        }
        if let Some(u) = self.taxed_together(&made)? {
            return Ok(Outcome::Unsupported(u));
        }
        let planned = |api: &Api| api.plan_bank_vouchers(statement, &made);
        let worked: Vec<_> = made.iter().map(|one| one.voucher.clone()).collect();
        match self.commit_planned(None, |_| Vec::new(), &worked, planned)? {
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
            Outcome::Value(Committed::Nothing) => Ok(Outcome::unsupported(
                WHAT_MANY,
                "the vouchers made nothing to save",
            )),
            Outcome::Value(Committed::Saved(events, receipt)) => {
                // The match saved after each voucher sets its bank date, so they are read back.
                let books = match self.cached_books()? {
                    Outcome::Value(books) => books,
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                };
                let vouchers = events
                    .iter()
                    .filter_map(|event| {
                        if let Event::VoucherPosted(v) = event {
                            Some(books.vouchers.get(&v.id).unwrap_or(v).clone())
                        } else {
                            None
                        }
                    })
                    .collect();
                Ok(Outcome::Value(BankVouchersMade { vouchers, receipt }))
            }
        }
    }

    /// The refusal when tax at source applies to vouchers of `made` taken together that each alone
    /// escapes: two payments within a party's balance one by one may be more than it together.
    /// Each voucher is worked with the amounts of those to the same ledger up to its date in it.
    fn taxed_together(&self, made: &[Prepared]) -> Result<Option<Unsupported>, ApiError> {
        let key = |v: &Voucher| {
            let mut lines: Vec<_> = v
                .ledger_lines
                .iter()
                .map(|l| (l.ledger, l.amount.side == ledgerly_core::DrCr::Dr))
                .collect();
            lines.sort_unstable();
            lines
        };
        for one in made {
            let mut total = Paise::ZERO;
            let mut count = 0_usize;
            for other in made
                .iter()
                .filter(|o| o.date <= one.date && key(&o.voucher) == key(&one.voucher))
            {
                if let Some(line) = other.voucher.ledger_lines.first() {
                    total = total
                        .checked_add(line.amount.amount)
                        .map_err(ledgerly_engine::EngineError::from)?;
                    count = count.saturating_add(1);
                }
            }
            if count < 2 {
                continue;
            }
            let mut all = one.voucher.clone();
            for line in &mut all.ledger_lines {
                line.amount.amount = total;
                for bill in &mut line.bills {
                    bill.amount.amount = total;
                }
            }
            if let Outcome::Unsupported(u) = self.untaxed_at_source(all)? {
                return Ok(Some(name_line(one.row, u)));
            }
        }
        Ok(None)
    }

    /// The events of posting each voucher of `made` and matching it, worked out one after another
    /// on books that hold the ones before: ids, numbers and the engine's checks come out as they
    /// would if the vouchers were saved one at a time. `Unsupported` names the line of the first
    /// voucher the checks refuse.
    fn plan_bank_vouchers(
        &self,
        statement: BankStatementId,
        made: &[Prepared],
    ) -> Result<Outcome<Vec<Event>>, ApiError> {
        let mut scratch = match self.cached_books()? {
            Outcome::Value(books) => books.clone(),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut all = Vec::new();
        for one in made {
            let command = Command::PostVoucher(one.voucher.clone());
            if let Some(u) = self.payroll_refusal(&command)? {
                return Ok(Outcome::Unsupported(name_line(one.row, u)));
            }
            let numbers = NumberIndex::build(&scratch);
            let mut events = match self.plan_in(&scratch, &numbers, command) {
                Ok(Outcome::Value(events)) => events,
                Ok(Outcome::Unsupported(u)) => {
                    return Ok(Outcome::Unsupported(name_line(one.row, u)));
                }
                Err(ApiError::Engine(e)) => {
                    return Ok(Outcome::unsupported(
                        WHAT_MANY,
                        format!("statement line {}: {e}", one.row),
                    ));
                }
                Err(other) => return Err(other),
            };
            let matched = match_with(statement, one)(&events);
            events.extend(matched);
            match follow(&mut scratch, &events)? {
                Followed::Current => {}
                Followed::Reload => {
                    return Ok(Outcome::unsupported(
                        WHAT_MANY,
                        format!(
                            "statement line {}: the books must be read again before the next \
                             voucher can be checked; make the vouchers one at a time",
                            one.row
                        ),
                    ));
                }
            }
            all.extend(events);
        }
        Ok(Outcome::Value(all))
    }

    /// [`Api::draft_bank_voucher`] with nothing left to ask: no GSTIN to choose and no line that
    /// tax at source would change.
    fn prepare_bank_voucher(
        &self,
        statement: BankStatementId,
        entry: &BankLineVoucher,
        gstin: Option<&Gstin>,
        another: bool,
    ) -> Result<Outcome<Prepared>, ApiError> {
        let made = match self.draft_bank_voucher(statement, entry, another)? {
            Outcome::Value(made) => made,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Prepared {
            row,
            date,
            bank,
            voucher,
            kind,
        } = made;
        Ok(self
            .asks_nothing(books, voucher, gstin)?
            .map(|voucher| Prepared {
                row,
                date,
                bank,
                voucher,
                kind,
            }))
    }

    /// The voucher a statement line makes, and how it is matched, checked against the statement
    /// and the books but not posted; its GSTIN and tax at source are still to be asked and worked
    /// out. `Unsupported` as for [`Api::voucher_from_bank_line`]; a line that is or may be in the
    /// books already is refused unless `another`.
    pub(crate) fn draft_bank_voucher(
        &self,
        statement: BankStatementId,
        entry: &BankLineVoucher,
        another: bool,
    ) -> Result<Outcome<Prepared>, ApiError> {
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
        if !another && let Some(reason) = self.repeat_refusal(statement, entry.row, books)? {
            return Ok(Outcome::unsupported(WHAT, reason));
        }
        let Some(other) = books.masters.ledgers.get(&entry.ledger) else {
            return Ok(Outcome::unsupported(
                WHAT,
                "the chosen ledger does not exist in this company",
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
        let Some(type_id) = active_type(books, kind) else {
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
        Ok(Outcome::Value(Prepared {
            row: entry.row,
            date: line.date,
            bank,
            voucher,
            kind: self.bank_line_match_kind(statement, entry.row, entry.ledger)?,
        }))
    }

    /// `voucher` of `gstin` ([`of_gstin`]); or why it cannot be made: no GSTIN was given for one
    /// that needs it, or tax at source is to be worked out.
    fn asks_nothing(
        &self,
        books: &Books,
        voucher: Voucher,
        gstin: Option<&Gstin>,
    ) -> Result<Outcome<Voucher>, ApiError> {
        match of_gstin(books, voucher, gstin)? {
            Outcome::Value(voucher) => self.untaxed_at_source(voucher),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }
}

/// `voucher`, of `gstin` when it posts to a GST tax ledger, which belongs to one GSTIN of several
/// (rounds s110 and s111). `Unsupported` when it needs one and none was given.
pub(crate) fn of_gstin(
    books: &Books,
    mut voucher: Voucher,
    gstin: Option<&Gstin>,
) -> Result<Outcome<Voucher>, ApiError> {
    if let (Some(u), None) = (crate::registration::unasked(&voucher, books)?, gstin) {
        return Ok(Outcome::Unsupported(u));
    }
    if crate::registration::registration_question(&voucher, books)? {
        voucher.rare.gst_registration = gstin.cloned();
    }
    Ok(Outcome::Value(voucher))
}

/// The first active voucher type of `kind`.
fn active_type(books: &Books, kind: BaseVoucherKind) -> Option<VoucherTypeId> {
    books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == kind && t.active)
        .map(|t| t.id)
}

/// A voucher made from a statement line, with what its match needs.
pub(crate) struct Prepared {
    /// The statement line, by its row.
    pub(crate) row: u32,
    /// The line's date: the voucher's date and the bank date.
    pub(crate) date: Date,
    /// The bank ledger of the statement.
    pub(crate) bank: LedgerId,
    /// The voucher, with no id or number yet.
    pub(crate) voucher: Voucher,
    /// How its match is recorded.
    pub(crate) kind: MatchKind,
}

/// `u` with the statement line it is about in front of its reason.
fn name_line(row: u32, u: Unsupported) -> Unsupported {
    Unsupported {
        what: u.what,
        reason: format!("statement line {row}: {}", u.reason),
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

/// The extra event for the commit that posts `made`: its match to its statement line (manual, or a
/// rule match when a saved rule suggested the ledger), with the line's date as the bank date.
pub(crate) fn match_with(
    statement: BankStatementId,
    made: &Prepared,
) -> impl Fn(&[Event]) -> Vec<Event> + use<> {
    let (row, bank_date, kind, bank) = (made.row, made.date, made.kind, made.bank);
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
                    ledger: Some(bank),
                })
            })
            .into_iter()
            .collect()
    }
}

/// Whether altering `before` to `after` takes it out of the books: made optional (round s110).
pub(crate) fn leaves_the_books(before: &Voucher, after: &Voucher) -> bool {
    let counts = |v: &Voucher| match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    };
    counts(before) && !counts(after)
}

/// The bank lines of `v` that carry a bank date, those on `bank` when given, as (ledger, amount, bank
/// date), sorted: what a confirmed match rests on.
fn cleared_lines(v: &Voucher, bank: Option<LedgerId>) -> Vec<(LedgerId, SignedAmount, Date)> {
    let mut out: Vec<(LedgerId, SignedAmount, Date)> = v
        .ledger_lines
        .iter()
        .filter(|l| bank.is_none_or(|bank| l.ledger == bank))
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
