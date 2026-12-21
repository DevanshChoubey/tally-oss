//! Printing a cheque for a saved payment (round s25), on a layout the user defines in millimetres
//! (`ledgerly_print::cheque`). No bank format is built in: the accounting product downloads them
//! online (`help.tallysolutions.com/cheque-payments-set-up/`, read
//! 2026-11-29). A bank account's layout is kept as TOML text in a `SettingChanged` event under
//! `cheque.layout.<ledger id>`; the last one is in force, empty for none.
//!
//! Every printed value comes from the voucher: the cheque is the voucher's one credit line on a
//! bank account by cheque; the date is that cheque's instrument date; the amount is the line's.
//! The payee is the favouring name stored with the cheque, or else the name of the voucher's one
//! debit ledger (our choice: the pages read do not say where the payee comes from when no
//! favouring name was typed). Anything else is `Unsupported`, never a guess.

use ledgerly_core::{DrCr, LedgerId, Outcome, VoucherId};
use ledgerly_model::{Books, InstrumentKind, ReservedGroup, VoucherStatus};
use ledgerly_print::cheque::{ChequeFields, ChequeLayout, render_cheque};
use ledgerly_print::pdf::PrintedDocument;
use ledgerly_print::template::PrintError;
use ledgerly_store::Event;

use crate::error::ApiError;
use crate::facade::Api;

fn layout_key(bank: LedgerId) -> String {
    format!("cheque.layout.{}", bank.0)
}

/// `true` when `ledger` is under Bank Accounts or Bank OD (at any depth).
pub(crate) fn is_bank(books: &Books, ledger: LedgerId) -> bool {
    let mut next = books.masters.ledgers.get(&ledger).and_then(|l| l.group);
    for _ in 0..=books.masters.groups.len() {
        let Some(group) = next.and_then(|g| books.masters.groups.get(&g)) else {
            return false;
        };
        match group.reserved {
            Some(ReservedGroup::BankAccounts | ReservedGroup::BankOd) => return true,
            Some(_) | None => next = group.parent,
        }
    }
    false
}

/// The cheque a voucher pays by: its bank ledger and the printed values, or why there is none.
fn cheque_of(
    books: &Books,
    id: VoucherId,
) -> Result<Result<(LedgerId, ChequeFields), String>, ApiError> {
    let v = books
        .vouchers
        .get(&id)
        .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
    match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => {}
        VoucherStatus::Optional | VoucherStatus::Cancelled => {
            return Ok(Err(
                "the voucher is optional or cancelled, so it pays no cheque".to_owned(),
            ));
        }
    }
    let cheques: Vec<_> = v
        .ledger_lines
        .iter()
        .filter(|l| {
            l.amount.side == DrCr::Cr
                && l.rare
                    .bank
                    .as_ref()
                    .is_some_and(|b| b.instrument == InstrumentKind::Cheque)
                && is_bank(books, l.ledger)
        })
        .collect();
    let line = match cheques.as_slice() {
        [line] => *line,
        [] => {
            return Ok(Err(
                "the voucher pays nothing by cheque from a bank account".to_owned(),
            ));
        }
        [_, _, ..] => {
            return Ok(Err(
                "the voucher pays more than one cheque; print each from its own voucher".to_owned(),
            ));
        }
    };
    let Some(bank) = line.rare.bank.as_ref() else {
        return Ok(Err("the cheque line has no bank details".to_owned()));
    };
    let Some(date) = bank.instrument_date else {
        return Ok(Err("the cheque has no date".to_owned()));
    };
    let payee = match bank.favouring.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => name.to_owned(),
        Some(_) | None => {
            let debits: Vec<_> = v
                .ledger_lines
                .iter()
                .filter(|l| l.amount.side == DrCr::Dr)
                .collect();
            match debits.as_slice() {
                [one] => match books.masters.ledgers.get(&one.ledger) {
                    Some(l) => l.name.clone(),
                    None => return Ok(Err("the payee's ledger is not in the books".to_owned())),
                },
                [] | [_, _, ..] => {
                    return Ok(Err(
                        "the cheque has no favouring name and the voucher pays more than one ledger, so the payee is not known"
                            .to_owned(),
                    ));
                }
            }
        }
    };
    Ok(Ok((
        line.ledger,
        ChequeFields {
            date,
            payee,
            amount: line.amount.amount,
        },
    )))
}

impl Api {
    /// The cheque layout stored for bank account `bank`, as TOML text, or `None`.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn cheque_layout(&self, bank: LedgerId) -> Result<Option<String>, ApiError> {
        let key = layout_key(bank);
        let records = self.journal()?;
        let last = records.iter().rev().find_map(|r| {
            if let Event::SettingChanged { key: k, after, .. } = &r.event
                && *k == key
            {
                Some(after.clone())
            } else {
                None
            }
        });
        Ok(last.filter(|t| !t.trim().is_empty()))
    }

    /// Stores (or, with `None`, clears) the cheque layout of bank account `bank`, as an audited
    /// setting change. `Unsupported` when the ledger is not a bank account or the layout cannot
    /// be read.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed.
    pub fn set_cheque_layout(
        &mut self,
        bank: LedgerId,
        layout: Option<&str>,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !is_bank(&books, bank) {
            return Ok(Outcome::unsupported(
                "cheque layout",
                crate::cheque_ranges::not_a_bank(&books, bank),
            ));
        }
        let after = layout.map_or_else(String::new, str::to_owned);
        if !after.trim().is_empty()
            && let Err(e) = ChequeLayout::from_toml(&after)
        {
            return Ok(Outcome::unsupported("cheque layout", e.to_string()));
        }
        let before = self.cheque_layout(bank)?.unwrap_or_default();
        if before == after {
            return Ok(Outcome::Value(()));
        }
        let event = Event::SettingChanged {
            key: layout_key(bank),
            before,
            after,
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }

    /// Prints the cheque of saved voucher `id` on `layout`, or, with `None`, on the layout
    /// stored for the cheque's bank account. `Unsupported` with the reason when the voucher pays
    /// no single cheque, the cheque has no date, the payee is not known, no layout is stored, or
    /// a value cannot be printed.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`] when the voucher is not in the books; [`ApiError::Store`]
    /// when the log cannot be read; [`ApiError::Print`] when the renderer fails otherwise.
    pub fn print_cheque(
        &self,
        id: VoucherId,
        layout: Option<&ChequeLayout>,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        self.guard_voucher_print(id)?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let what = books
            .vouchers
            .get(&id)
            .and_then(|v| v.number.as_deref())
            .map_or_else(|| "cheque".to_owned(), |n| format!("cheque of {n}"));
        let (bank, fields) = match cheque_of(books, id)? {
            Ok(found) => found,
            Err(reason) => return Ok(Outcome::unsupported(what, reason)),
        };
        let stored;
        let layout = if let Some(l) = layout {
            l
        } else {
            let name = books
                .masters
                .ledgers
                .get(&bank)
                .map_or_else(|| format!("ledger {}", bank.0), |l| l.name.clone());
            let Some(text) = self.cheque_layout(bank)? else {
                return Ok(Outcome::unsupported(
                    what,
                    format!("no cheque layout is set for {name}"),
                ));
            };
            stored = match ChequeLayout::from_toml(&text) {
                Ok(l) => l,
                Err(e) => return Ok(Outcome::unsupported(what, e.to_string())),
            };
            &stored
        };
        match render_cheque(layout, &fields) {
            Ok(doc) => Ok(Outcome::Value(doc)),
            Err(PrintError::Unsupported { reason } | PrintError::Render { reason }) => {
                Ok(Outcome::unsupported(what, reason))
            }
            Err(e) => Err(ApiError::Print(e)),
        }
    }
}
