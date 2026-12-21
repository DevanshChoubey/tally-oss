//! The draft of a voucher being entered: text as typed, and its conversion to a voucher.

use ledgerly_core::{
    Date, DrCr, FinancialYear, LedgerId, MoneyError, Outcome, Paise, SignedAmount, VoucherId,
    VoucherTypeId,
};
use ledgerly_model::{
    BankAllocation, BillAllocation, BillRefKind, InstrumentKind, Ledger, LedgerLine, Masters,
    Voucher, VoucherError, VoucherMode, VoucherStatus, validate::LineTotals,
};
use thiserror::Error;

use super::amount::{AmountError, eval_amount};
use super::date::{EntryDateError, parse_entry_date};
use super::kind::EntryKind;
use crate::screens::gstin_choice::GstinChoice;

/// The id a voucher carries until the store assigns one on commit.
pub const UNASSIGNED_VOUCHER_ID: VoucherId = VoucherId(0);

/// The ledger of a draft line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerRef {
    /// An existing ledger.
    Chosen(LedgerId),
    /// A ledger created inline (Alt+C) that the host has not created yet.
    Pending(String),
}

/// The part of a line's amount that settles one open bill, as typed in the bill-wise details
/// (TallyPrime's Bill-wise Details: reference type Agst Ref,
/// <https://help.tallysolutions.com/advances-received/>, read 2026-11-25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillDraft {
    /// The name of the open bill.
    pub name: String,
    /// The amount settled, in rupees as typed.
    pub amount_text: String,
}

/// The bank details of a line on a bank account, as typed: the product's Bank Allocations ask the
/// transaction type with the Inst No. and Inst date
/// (<https://help.tallysolutions.com/record-payment-transactions/>, read 2026-12-06). On a
/// payment or receipt the account's are typed in the head ([`VoucherDraft::mode_text`],
/// [`VoucherDraft::inst_no_text`], [`VoucherDraft::inst_date_text`]); on any other line in the
/// bank details that open after its amount (round s32).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BankText {
    /// The transaction type as typed (any start of Cheque, NEFT, RTGS, IMPS, UPI, Card or Other).
    pub mode: String,
    /// The Inst No. (cheque or reference number); blank for none.
    pub inst_no: String,
    /// The Inst date as typed; blank for none.
    pub inst_date: String,
}

/// One line of a voucher being entered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRow {
    /// The ledger, once picked.
    pub ledger: Option<LedgerRef>,
    /// The text in the ledger field (the typed query, or the picked ledger's name).
    pub ledger_text: String,
    /// Debit or credit.
    pub side: DrCr,
    /// The text in the amount field; may be an expression such as `1200*18%`.
    pub amount_text: String,
    /// What the line settles, for a ledger that tracks bills: the open bills it is set against.
    pub bills: Vec<BillDraft>,
    /// Whether the bill-wise details of the line were accepted. With none typed they mean the
    /// whole amount is On Account (not linked to a bill).
    pub bills_done: bool,
    /// The parts of the line given to cost centres, for a ledger with cost centres applicable.
    pub cost: Vec<super::cost::CostDraft>,
    /// Whether the cost centres of the line were accepted.
    pub cost_done: bool,
    /// The references typed by hand under the open bills (New Ref, Agst Ref, Advance, On
    /// Account).
    pub refs: Vec<super::refs::RefDraft>,
    /// The bank details of a line on a bank account other than a payment's or receipt's account.
    pub bank: BankText,
    /// The ledger the bank details, bills and cost centres were typed for, while another is being
    /// typed in its place ([`DraftRow::drop_ledger`]).
    pub details_of: Option<LedgerId>,
}

impl DraftRow {
    /// An empty line on `side`.
    #[must_use]
    pub fn empty(side: DrCr) -> Self {
        DraftRow {
            ledger: None,
            ledger_text: String::new(),
            side,
            amount_text: String::new(),
            bills: Vec::new(),
            bills_done: false,
            cost: Vec::new(),
            cost_done: false,
            refs: Vec::new(),
            bank: BankText::default(),
            details_of: None,
        }
    }

    /// The ledger's name is being typed again: the ledger goes, and its details stay until
    /// [`DraftRow::take_ledger`] says whether the same one is back.
    pub(super) fn drop_ledger(&mut self) {
        if let Some(LedgerRef::Chosen(id)) = self.ledger.take() {
            self.details_of = Some(id);
        }
    }

    /// Puts `ledger` on the line. Bank details, bills and cost centres typed for another ledger go:
    /// they are that ledger's own, and the entry asks them again for this one.
    pub(super) fn take_ledger(&mut self, ledger: LedgerRef) {
        let same = match (&ledger, self.details_of.take()) {
            (_, None) => true,
            (LedgerRef::Chosen(id), Some(before)) => *id == before,
            (LedgerRef::Pending(_), Some(_)) => false,
        };
        if !same {
            self.bills.clear();
            self.refs.clear();
            self.bills_done = false;
            self.cost.clear();
            self.cost_done = false;
            self.bank = BankText::default();
        }
        self.ledger = Some(ledger);
    }

    pub(super) fn is_blank(&self) -> bool {
        self.ledger.is_none()
            && self.ledger_text.trim().is_empty()
            && self.amount_text.trim().is_empty()
    }
}

/// How far the entered lines are from balancing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Balance {
    /// Debits equal credits (also true while nothing is entered).
    Balanced,
    /// One more line of `amount` on `side` would balance the voucher.
    Needs {
        /// Side of the missing line.
        side: DrCr,
        /// Its amount.
        amount: Paise,
    },
}

/// Why a draft cannot be shown or turned into a voucher.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DraftError {
    /// An amount field could not be evaluated.
    #[error("line {line}: {source}")]
    Amount {
        /// 1-based line number.
        line: usize,
        /// What is wrong.
        source: AmountError,
    },
    /// The date could not be read.
    #[error(transparent)]
    Date(#[from] EntryDateError),
    /// An invariant of spec 5 failed.
    #[error(transparent)]
    Voucher(#[from] VoucherError),
    /// Money arithmetic overflowed.
    #[error(transparent)]
    Money(#[from] MoneyError),
    /// An amount in a foreign currency that cannot go on the line (round s26): a symbol no
    /// currency has, a ledger kept in a currency given another amount, or a bill with no amount in
    /// the line's currency.
    #[error("line {line}: {reason}")]
    Forex {
        /// 1-based line number.
        line: usize,
        /// What is wrong.
        reason: String,
    },
    /// A line has an amount without a ledger, or a ledger without an amount.
    #[error("line {line} is incomplete: it needs both a ledger and an amount")]
    IncompleteLine {
        /// 1-based line number.
        line: usize,
    },
    /// A line names a ledger created inline that does not exist yet.
    #[error("line {line}: the ledger '{name}' has not been created yet")]
    PendingLedger {
        /// 1-based line number.
        line: usize,
        /// The ledger's name.
        name: String,
    },
    /// A line amount is zero.
    #[error("line {line}: an amount of zero cannot be posted")]
    ZeroAmount {
        /// 1-based line number.
        line: usize,
    },
    /// A line's ledger tracks bills and its bill-wise details were not accepted.
    #[error("line {line}: settle the amount against bills first (Enter on its amount opens them)")]
    BillsNeeded {
        /// 1-based line number.
        line: usize,
    },
    /// The bills settled on a line do not add up to the line's amount.
    #[error("line {line}: the bills settle {} but the line is {}", crate::ui::format::amount(*settled), crate::ui::format::amount(*amount))]
    BillsMismatch {
        /// 1-based line number.
        line: usize,
        /// What the bills settle, in rupees.
        settled: Paise,
        /// The line's amount.
        amount: Paise,
    },
    /// The mode is none of the instruments.
    #[error("the mode '{0}' is none of Cheque, NEFT, RTGS, IMPS, UPI, Card or Other")]
    Mode(String),
    /// A line on a bank account has no transaction type; none is assumed, as no page names a
    /// default.
    #[error(
        "{0} is a bank account: give its transaction type in Mode (Cheque, NEFT, RTGS, IMPS, UPI, Card or Other)."
    )]
    ModeMissing(String),
    /// The Inst date does not read as a date.
    #[error("the Inst date '{0}' is not a date (dd-mm-yyyy)")]
    InstDate(String),
    /// A mode is set but the account is not a bank account.
    #[error("a mode applies to a bank account; the account is not one")]
    ModeNeedsBank,
    /// A line's ledger takes cost centres and its cost centres were not accepted.
    #[error("line {line}: give the amount to cost centres first (Enter on its amount opens them)")]
    CostNeeded {
        /// 1-based line number.
        line: usize,
    },
    /// A ledger takes cost centres but the company has no cost category.
    #[error("line {line}: the ledger takes cost centres, but the company has no cost category")]
    NoCostCategory {
        /// 1-based line number.
        line: usize,
    },
    /// A typed cost centre is not in the category.
    #[error("line {line}: no cost centre '{name}' in {category}")]
    UnknownCostCentre {
        /// 1-based line number.
        line: usize,
        /// The name as typed.
        name: String,
        /// The category's name.
        category: String,
    },
    /// The line does not exist.
    #[error("there is no line {line}")]
    NoSuchLine {
        /// 1-based line number.
        line: usize,
    },
    /// A reference typed under the open bills names none of the four types.
    #[error("line {line}: the type '{typed}' is none of New Ref, Agst Ref, Advance or On Account")]
    RefKind {
        /// 1-based line number.
        line: usize,
        /// What was typed.
        typed: String,
    },
    /// A New Ref, Agst Ref or Advance typed without a name.
    #[error("line {line}: give the {kind} a name")]
    RefName {
        /// 1-based line number.
        line: usize,
        /// The type's label.
        kind: &'static str,
    },
    /// A reference's due date or credit days reads as neither (round s32).
    #[error("line {line}: '{typed}' is neither credit days (30) nor a due date (dd-mm-yyyy)")]
    RefDue {
        /// 1-based line number.
        line: usize,
        /// What was typed.
        typed: String,
    },
}

/// A voucher being entered: text fields as typed, turned into a [`Voucher`] only by
/// [`VoucherDraft::build_voucher`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherDraft {
    /// Voucher type.
    pub type_id: VoucherTypeId,
    /// Entry kind of the type.
    pub kind: EntryKind,
    /// The date field as typed.
    pub date_text: String,
    /// Narration.
    pub narration: String,
    /// The lines. There is always at least one.
    pub rows: Vec<DraftRow>,
    /// The mode of a single-entry voucher as typed (NEFT, UPI, ...), kept on the bank line.
    pub mode_text: String,
    /// The Inst No. of a single-entry voucher's bank account as typed; blank for none.
    pub inst_no_text: String,
    /// The Inst date of a single-entry voucher's bank account as typed; blank for none.
    pub inst_date_text: String,
    /// A payment or receipt in double entry mode (round s34): each ledger its own Dr or Cr line,
    /// as a journal is entered (Ctrl+H changes single entry mode to double entry mode,
    /// <https://help.tallysolutions.com/record-payment-transactions/>, read 2026-12-06). A saved
    /// payment or receipt with more than one line on its paying side opens so.
    pub double_entry: bool,
    /// The Voucher no. box as typed (round s38); blank leaves the number to the engine.
    pub number_text: String,
    /// The number the screen last prefilled in the box (Automatic (Manual Override)); a box still
    /// holding it leaves the number to the engine, so the save takes the next free one.
    pub number_prefill: Option<String>,
    /// Which of the company's GSTINs the voucher belongs to (round s110); needed only when it
    /// carries GST, which `shell::submit` checks when it is saved.
    pub registration: GstinChoice,
    /// Regular, or the mark Ctrl+L (Optional) or Ctrl+Shift+T (Post-Dated) put on the voucher
    /// (round s110).
    pub status: VoucherStatus,
}

impl VoucherDraft {
    /// A draft with one empty line on the kind's first side. A single-entry draft (payment or
    /// receipt) starts with its account line and one particulars line on the other side.
    #[must_use]
    pub fn new(type_id: VoucherTypeId, kind: EntryKind, date_text: String) -> Self {
        let rows = if kind.is_single_entry() {
            vec![
                DraftRow::empty(kind.first_side()),
                DraftRow::empty(kind.first_side().opposite()),
            ]
        } else {
            vec![DraftRow::empty(kind.first_side())]
        };
        VoucherDraft {
            type_id,
            kind,
            date_text,
            narration: String::new(),
            rows,
            mode_text: String::new(),
            inst_no_text: String::new(),
            inst_date_text: String::new(),
            double_entry: false,
            number_text: String::new(),
            number_prefill: None,
            registration: GstinChoice::default(),
            status: VoucherStatus::Regular,
        }
    }

    /// `true` when the draft is in single-entry style: line 0 is the cash or bank account, which
    /// the user picks once, and the lines after it are the ledgers paid or received. The account's
    /// amount is the total of those lines and is never typed.
    #[must_use]
    pub fn is_single_entry(&self) -> bool {
        self.kind.is_single_entry() && !self.double_entry
    }

    /// The number the sheet shows for the line at `index`: as [`EntryKind::shown_line`], and in
    /// double entry mode every line counts from 1.
    #[must_use]
    pub fn shown_line(&self, index: usize) -> usize {
        if self.is_single_entry() {
            self.kind.shown_line(index)
        } else {
            index.saturating_add(1)
        }
    }

    /// Adds an empty particulars line on the side opposite the account (single entry only).
    pub fn push_particular(&mut self) {
        self.rows
            .push(DraftRow::empty(self.kind.first_side().opposite()));
    }

    /// The total of the particulars lines (every line after the account in single entry), or
    /// `None` while none of them has an amount. An entry aid: the engine checks the voucher when
    /// it posts.
    ///
    /// # Errors
    /// The first particulars line whose amount is invalid, or an overflow.
    pub fn particulars_total(&self) -> Result<Option<Paise>, DraftError> {
        let mut total: Option<Paise> = None;
        for (index, _) in self.rows.iter().enumerate().skip(1) {
            if let Some(amount) = self.line_amount(index)? {
                total = Some(match total {
                    Some(sum) => sum.checked_add(amount)?,
                    None => amount,
                });
            }
        }
        Ok(total)
    }

    /// `true` when no line holds anything and there is no narration (the date does not count).
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.narration.trim().is_empty() && self.rows.iter().all(DraftRow::is_blank)
    }

    /// The amount of line `index` (0-based): `None` while its amount field is empty.
    ///
    /// # Errors
    /// [`DraftError::Amount`] when the text is not a valid amount, [`DraftError::NoSuchLine`].
    pub fn line_amount(&self, index: usize) -> Result<Option<Paise>, DraftError> {
        if index == 0 && self.is_single_entry() {
            return self.particulars_total();
        }
        let line = self.shown_line(index);
        let row = self
            .rows
            .get(index)
            .ok_or(DraftError::NoSuchLine { line })?;
        if row.amount_text.trim().is_empty() {
            return Ok(None);
        }
        eval_amount(&row.amount_text)
            .map(Some)
            .map_err(|source| DraftError::Amount { line, source })
    }

    /// How far the lines entered so far are from balancing.
    ///
    /// # Errors
    /// The first line whose amount is invalid, or an overflow.
    pub fn balance(&self) -> Result<Balance, DraftError> {
        let mut dr = Paise::ZERO;
        let mut cr = Paise::ZERO;
        for (i, row) in self.rows.iter().enumerate() {
            let Some(amount) = self.line_amount(i)? else {
                continue;
            };
            match row.side {
                DrCr::Dr => dr = dr.checked_add(amount)?,
                DrCr::Cr => cr = cr.checked_add(amount)?,
            }
        }
        Ok(match dr.cmp(&cr) {
            std::cmp::Ordering::Equal => Balance::Balanced,
            std::cmp::Ordering::Greater => Balance::Needs {
                side: DrCr::Cr,
                amount: dr.checked_sub(cr)?,
            },
            std::cmp::Ordering::Less => Balance::Needs {
                side: DrCr::Dr,
                amount: cr.checked_sub(dr)?,
            },
        })
    }

    /// The debit and credit totals of the lines that have a ledger and an amount, while the rest
    /// are still being typed (UX review F-23): the model's own sums ([`LineTotals`]), which the
    /// voucher is checked with when it is saved. The amount offered on the next, still empty line
    /// is not part of the entry.
    ///
    /// # Errors
    /// The first line whose amount is invalid, or an overflow.
    pub fn running_totals(&self) -> Result<LineTotals, DraftError> {
        let mut amounts = Vec::with_capacity(self.rows.len());
        for (i, row) in self.rows.iter().enumerate() {
            if let (Some(_), Some(amount)) = (&row.ledger, self.line_amount(i)?) {
                amounts.push(SignedAmount {
                    amount,
                    side: row.side,
                });
            }
        }
        LineTotals::of_amounts(amounts).map_err(DraftError::Voucher)
    }

    /// Appends a line. When the lines are out of balance it is on the side that balances and its
    /// amount is prefilled with the difference; otherwise it is empty, on the last line's side.
    ///
    /// # Errors
    /// The errors of [`VoucherDraft::balance`]; nothing is appended then.
    pub fn push_prefilled_row(&mut self) -> Result<(), DraftError> {
        let row = match self.balance()? {
            Balance::Needs { side, amount } => DraftRow {
                amount_text: amount.to_rupees().to_string(),
                ..DraftRow::empty(side)
            },
            Balance::Balanced => {
                DraftRow::empty(self.rows.last().map_or(self.kind.first_side(), |r| r.side))
            }
        };
        self.rows.push(row);
        Ok(())
    }

    /// Turns the draft into a voucher: no number (the store allocates it), regular status,
    /// as-voucher mode, id [`UNASSIGNED_VOUCHER_ID`]. Blank lines are skipped.
    ///
    /// A line whose ledger tracks bills needs its bill-wise details (every kind has them since
    /// s25) and a ledger with cost centres its cost centres; without them the draft is an error.
    ///
    /// # Errors
    /// A [`DraftError`] naming the line or field that is wrong, including
    /// [`VoucherError::BeforeBooksBegin`], [`VoucherError::UnknownLedger`], [`VoucherError::Empty`]
    /// and [`VoucherError::Unbalanced`]. The engine checks all invariants again when it posts.
    pub fn build_voucher(
        &self,
        masters: &Masters,
        fy: FinancialYear,
        books_begin: Date,
    ) -> Result<Outcome<Voucher>, DraftError> {
        let (date, lines) = match self.build_lines(masters, fy, books_begin)? {
            Outcome::Value(built) => built,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let totals = LineTotals::of(&lines).map_err(DraftError::Voucher)?;
        // Entry-aid check on the typed lines so the user hears about it before the host is asked
        // to post; `validate_voucher` (ledgerly-model, spec 5 invariant 1) and the engine decide
        // for real when the voucher is posted. The sums are the model's own ([`LineTotals`]).
        if totals.debit != totals.credit {
            return Err(VoucherError::Unbalanced {
                dr: totals.debit,
                cr: totals.credit,
            }
            .into());
        }
        let rows: Vec<(usize, &DraftRow)> = self.built_rows().collect();
        let forex = super::forex::forex_of(masters, &rows, &lines, self.is_single_entry())?;
        let mut voucher = self.voucher_with(date, lines);
        voucher.rare.forex = forex.into();
        if let Some(gstin) = self.registration.chosen() {
            voucher.rare.gst_registration = Some(gstin.clone());
        }
        Ok(Outcome::Value(voucher))
    }

    /// The rows [`VoucherDraft::build_lines`] makes lines of, with their indexes, in order.
    fn built_rows(&self) -> impl Iterator<Item = (usize, &DraftRow)> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(i, r)| !r.is_blank() || (*i == 0 && self.is_single_entry()))
    }

    /// The ledger lines of the draft and its date, with no check that they balance: what the foot
    /// box of a journal totals while the lines are still being typed.
    ///
    /// # Errors
    /// The errors of [`VoucherDraft::build_voucher`] except the balance check.
    pub fn build_lines(
        &self,
        masters: &Masters,
        fy: FinancialYear,
        books_begin: Date,
    ) -> Result<Outcome<(Date, Vec<LedgerLine>)>, DraftError> {
        let date = parse_entry_date(&self.date_text, fy)?;
        if date < books_begin {
            return Err(VoucherError::BeforeBooksBegin { date, books_begin }.into());
        }
        let mut lines = Vec::new();
        for (i, row) in self.built_rows() {
            match self.line_for(masters, fy, i, row)? {
                Outcome::Value(line) => lines.push(line),
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        }
        if lines.is_empty() {
            return Err(VoucherError::Empty.into());
        }
        Ok(Outcome::Value((date, lines)))
    }

    /// The model line for the non-blank row `index`.
    fn line_for(
        &self,
        masters: &Masters,
        fy: FinancialYear,
        index: usize,
        row: &DraftRow,
    ) -> Result<Outcome<LedgerLine>, DraftError> {
        let line = self.shown_line(index);
        let (Some(ledger_ref), Some(amount)) = (row.ledger.as_ref(), self.line_amount(index)?)
        else {
            return Err(DraftError::IncompleteLine { line });
        };
        let id = match ledger_ref {
            LedgerRef::Chosen(id) => *id,
            LedgerRef::Pending(name) => {
                return Err(DraftError::PendingLedger {
                    line,
                    name: name.clone(),
                });
            }
        };
        let ledger = masters
            .ledgers
            .get(&id)
            .ok_or(VoucherError::UnknownLedger(id))?;
        if amount.is_zero() {
            return Err(DraftError::ZeroAmount { line });
        }
        let bills = if ledger.bill_wise.is_some() && !(index == 0 && self.is_single_entry()) {
            Self::bill_allocations(row, amount, line)?
        } else {
            Vec::new()
        };
        Ok(Outcome::Value(LedgerLine {
            rare: ledgerly_model::LineRareFields {
                bank: self.bank_allocation(ledger, fy, index, row)?,
                ..ledgerly_model::LineRareFields::EMPTY
            }
            .into(),
            ledger: id,
            amount: SignedAmount {
                amount,
                side: row.side,
            },
            bills: bills.into(),
            cost: if ledger.cost_centres_applicable && !(index == 0 && self.is_single_entry()) {
                (super::cost::cost_allocations(masters, row, line)?).into()
            } else {
                Vec::new().into()
            },
        }))
    }

    /// The bill references of a line of a bill-wise ledger: each typed amount against its open
    /// bill and each reference typed by hand, or, with the details accepted and none typed, the
    /// whole amount On Account.
    fn bill_allocations(
        row: &DraftRow,
        amount: Paise,
        line: usize,
    ) -> Result<Vec<BillAllocation>, DraftError> {
        if !row.bills_done {
            return Err(DraftError::BillsNeeded { line });
        }
        let side = row.side;
        let mut out = Vec::new();
        let mut settled = Paise::ZERO;
        for bill in row
            .bills
            .iter()
            .filter(|b| !b.amount_text.trim().is_empty())
        {
            let part = eval_amount(&bill.amount_text)
                .map_err(|source| DraftError::Amount { line, source })?;
            settled = settled.checked_add(part)?;
            out.push(BillAllocation {
                kind: BillRefKind::Against,
                name: bill.name.clone(),
                due_date: None,
                credit_days: None,
                amount: SignedAmount { amount: part, side },
            });
        }
        for r in super::refs::typed_refs(row) {
            let allocation = super::refs::ref_allocation(r, side, line)?;
            settled = settled.checked_add(allocation.amount.amount)?;
            out.push(allocation);
        }
        if out.is_empty() {
            return Ok(vec![BillAllocation {
                kind: BillRefKind::OnAccount,
                name: String::new(),
                due_date: None,
                credit_days: None,
                amount: SignedAmount { amount, side },
            }]);
        }
        if settled != amount {
            return Err(DraftError::BillsMismatch {
                line,
                settled,
                amount,
            });
        }
        Ok(out)
    }

    /// The bank details of line `index`: on a bank ledger the transaction type is required and
    /// the Inst No. and Inst date are kept as typed (blank for none); on any other ledger a typed
    /// transaction type is refused. The single-entry account's are typed in the head.
    fn bank_allocation(
        &self,
        ledger: &Ledger,
        fy: FinancialYear,
        index: usize,
        row: &DraftRow,
    ) -> Result<Option<BankAllocation>, DraftError> {
        let (mode, number, date) = if index == 0 && self.is_single_entry() {
            (
                self.mode_text.as_str(),
                self.inst_no_text.as_str(),
                self.inst_date_text.as_str(),
            )
        } else {
            (
                row.bank.mode.as_str(),
                row.bank.inst_no.as_str(),
                row.bank.inst_date.as_str(),
            )
        };
        if ledger.bank.is_none() {
            if mode.trim().is_empty() {
                return Ok(None);
            }
            return Err(DraftError::ModeNeedsBank);
        }
        if mode.trim().is_empty() {
            return Err(DraftError::ModeMissing(ledger.name.clone()));
        }
        let instrument =
            parse_mode(mode).ok_or_else(|| DraftError::Mode(mode.trim().to_owned()))?;
        Ok(Some(BankAllocation {
            instrument,
            instrument_number: inst_number(number),
            instrument_date: inst_date(date, fy)?,
            bank_date: None,
            favouring: None,
        }))
    }

    /// The number typed in the Voucher no. box: none when blank or still the prefilled number.
    fn typed_number(&self) -> Option<String> {
        let typed = self.number_text.trim();
        if typed.is_empty() || self.number_prefill.as_deref() == Some(typed) {
            return None;
        }
        Some(typed.to_owned())
    }

    fn voucher_with(&self, date: Date, ledger_lines: Vec<LedgerLine>) -> Voucher {
        Voucher {
            id: UNASSIGNED_VOUCHER_ID,
            type_id: self.type_id,
            number: self.typed_number().map(Into::into),
            rare: ledgerly_model::VoucherRare::new(),
            date,
            status: self.status,
            mode: VoucherMode::AsVoucher,
            party: None,
            place_of_supply: None,
            reverse_charge: false,
            reference: None,
            reference_date: None,
            narration: self.narration.trim().to_owned().into(),
            ledger_lines: ledger_lines.into(),
            inventory_lines: Vec::new().into(),
            gst: None,
            tally: None,
        }
    }
}

/// A typed Inst No.: `None` when blank.
pub(super) fn inst_number(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

/// A typed Inst date: `None` when blank; a date with no year falls in the financial year, as the
/// voucher date does.
///
/// # Errors
/// [`DraftError::InstDate`] when the text does not read as a date.
pub(super) fn inst_date(text: &str, fy: FinancialYear) -> Result<Option<Date>, DraftError> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    parse_entry_date(t, fy)
        .map(Some)
        .map_err(|_| DraftError::InstDate(t.to_owned()))
}

/// The words shown for `kind` in the Mode field.
#[must_use]
pub fn mode_label(kind: InstrumentKind) -> &'static str {
    match kind {
        InstrumentKind::Cheque => "Cheque",
        InstrumentKind::Neft => "NEFT",
        InstrumentKind::Rtgs => "RTGS",
        InstrumentKind::Imps => "IMPS",
        InstrumentKind::Upi => "UPI",
        InstrumentKind::Card => "Card",
        InstrumentKind::Other => "Other",
    }
}

/// The instruments a mode can be, in the order the chooser lists them.
pub const MODES: [InstrumentKind; 7] = [
    InstrumentKind::Cheque,
    InstrumentKind::Neft,
    InstrumentKind::Rtgs,
    InstrumentKind::Imps,
    InstrumentKind::Upi,
    InstrumentKind::Card,
    InstrumentKind::Other,
];

/// Reads a typed mode: any start of the seven labels, in any case; `None` when it is empty or
/// names none of them.
#[must_use]
pub fn parse_mode(text: &str) -> Option<InstrumentKind> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return None;
    }
    MODES
        .into_iter()
        .find(|k| mode_label(*k).to_lowercase().starts_with(&t))
}
