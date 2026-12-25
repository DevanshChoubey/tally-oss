//! A payment made from a bank statement line that TDS was taken off (round s111).
//!
//! The bank shows only what left the account, so the sum before tax cannot be read from the line,
//! and working it back from the rate would guess at the year's limit. The person gives it, with the
//! nature of payment, as Alt+J asks them on a payment paid in advance of the bill. The tax is worked
//! out on that sum exactly as there ([`crate::tds::voucher::AdvanceTds`]), and the payment is saved
//! only when what is left for the bank is the statement's amount to the paisa. Nothing is adjusted
//! to make it so: a difference is refused with both amounts.
//!
//! Both Acts deduct at credit or payment, whichever is earlier (1961 s.194C(1), s.194J(1); 2025
//! s.393(1)(c)), so only a payment made before the bill carries the tax. One against a bill already
//! in the books pays what the bill left owing after its tax, and is made from the line with no
//! question asked.

use ledgerly_core::{BankStatementId, Gstin, Outcome, Paise, SignedAmount};
use ledgerly_model::{BaseVoucherKind, BillAllocation, BillRefKind, Voucher};

use crate::bank_voucher::{BankLineVoucher, match_with, of_gstin};
use crate::command::{Command, CommandResult};
use crate::error::ApiError;
use crate::facade::Api;
use crate::tds::masters::TdsLedgerRole;
use crate::tds::voucher::{ADVANCE_TDS_KEY, AdvanceTds};

/// What the refusals here say they were for.
const WHAT: &str = "a payment with TDS from a bank line";

/// What the person says about a bank line that is a payment with TDS taken off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankLineTds {
    /// The nature of payment, and whether the sum includes GST.
    pub answers: AdvanceTds,
    /// The GST in the sum that the agreement shows separately, when it includes GST.
    pub gst: Option<Paise>,
    /// The sum before TDS.
    pub gross: Paise,
    /// The name of the Advance reference the bill will be set against.
    pub reference: String,
}

impl Api {
    /// Posts a payment for statement line `entry.row` whose party is debited with `tds.gross` as an
    /// Advance, the TDS duty ledger credited with the tax on it and the bank with the line's
    /// amount, and matches it to the line, in one commit. `another` when the person said that a
    /// line like one in the books is another transaction, as in
    /// [`Api::voucher_from_repeated_bank_line`].
    ///
    /// `Unsupported`, with nothing written, where [`Api::voucher_from_bank_line`] is; for a
    /// deposit; for a ledger that is not a deductee or keeps no bills; where the tax cannot be
    /// worked out; and when the sum less its tax is not the statement's amount.
    ///
    /// # Errors
    /// As [`Api::voucher_from_bank_line`].
    pub fn voucher_from_bank_line_with_tds(
        &mut self,
        statement: BankStatementId,
        entry: &BankLineVoucher,
        tds: &BankLineTds,
        another: bool,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        self.voucher_from_bank_line_with_tds_of(statement, entry, tds, None, another)
    }

    /// As [`Api::voucher_from_bank_line_with_tds`], the voucher being of `gstin` when it needs one
    /// of the company's several GSTINs.
    ///
    /// # Errors
    /// As [`Api::voucher_from_bank_line`].
    pub fn voucher_from_bank_line_with_tds_of(
        &mut self,
        statement: BankStatementId,
        entry: &BankLineVoucher,
        tds: &BankLineTds,
        gstin: Option<&Gstin>,
        another: bool,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        let mut made = match self.draft_bank_voucher(statement, entry, another)? {
            Outcome::Value(made) => made,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let base = books
            .masters
            .voucher_types
            .get(&made.voucher.type_id)
            .map(|t| t.base);
        if base != Some(BaseVoucherKind::Payment) {
            return refused("TDS is taken off a payment, and this line is money received");
        }
        let party = books.masters.ledgers.get(&entry.ledger);
        let name = party.map_or("", |l| l.name.as_str());
        if party.is_none_or(|l| l.bill_wise.is_none()) {
            return refused(format!(
                "the later bill is set against this payment by its reference, and '{name}' keeps \
                 no bill references; turn on bill-by-bill for it first"
            ));
        }
        if !matches!(
            self.tds_ledger_roles()?.get(&entry.ledger),
            Some(TdsLedgerRole::Deductee { .. })
        ) {
            return refused(format!(
                "'{name}' is not a TDS deductee; make it one on the TDS and TCS screen first"
            ));
        }
        let reference = tds.reference.trim();
        if reference.is_empty() {
            return refused("give the advance a reference, for the bill to be set against");
        }
        let Some(shown) = bank_amount(&made.voucher, made.bank) else {
            return refused("the payment has no bank line");
        };
        if tds.gross < shown {
            return refused(format!(
                "the amount before TDS, {}, is less than the bank paid, {}",
                tds.gross.to_rupees(),
                shown.to_rupees()
            ));
        }
        gross_up(&mut made.voucher, made.bank, tds.gross, reference);
        made.voucher.rare.extra.insert(
            ADVANCE_TDS_KEY.to_owned(),
            tds.answers.to_text_with_gst(tds.gst)?,
        );
        made.voucher = match of_gstin(books, made.voucher, gstin)? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        made.voucher = match self.apply_tax_at_source(made.voucher)? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let paid = bank_amount(&made.voucher, made.bank).unwrap_or(Paise::ZERO);
        if paid != shown {
            return refused(format!(
                "TDS on {} leaves {} for the bank, and the statement shows {}; check the amount \
                 before TDS and the nature of payment, or enter the payment on its own screen",
                tds.gross.to_rupees(),
                paid.to_rupees(),
                shown.to_rupees()
            ));
        }
        let matched = match_with(statement, &made);
        self.execute_with(Command::PostVoucher(made.voucher.clone()), None, matched)
    }
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "returned straight from a function that answers a Result"
)]
fn refused<T>(reason: impl Into<String>) -> Result<Outcome<T>, ApiError> {
    Ok(Outcome::unsupported(WHAT, reason))
}

/// What the line on `bank` holds.
fn bank_amount(v: &Voucher, bank: ledgerly_core::LedgerId) -> Option<Paise> {
    v.ledger_lines
        .iter()
        .find(|l| l.ledger == bank)
        .map(|l| l.amount.amount)
}

/// Puts `gross` on both lines, the party's as an Advance named `reference`; the tax then comes off
/// the bank's.
fn gross_up(v: &mut Voucher, bank: ledgerly_core::LedgerId, gross: Paise, reference: &str) {
    for line in &mut v.ledger_lines {
        line.amount.amount = gross;
        if line.ledger != bank {
            line.bills = vec![BillAllocation {
                kind: BillRefKind::Advance,
                name: reference.to_owned(),
                due_date: None,
                credit_days: None,
                amount: SignedAmount::dr(gross),
            }]
            .into();
        }
    }
}
