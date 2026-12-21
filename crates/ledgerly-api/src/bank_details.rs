//! The bank accounts whose bank details are missing (round s110).
//!
//! A ledger under Bank Accounts or Bank OD A/c reconciles only when it has bank details: the product
//! keeps them on the ledger, under "Bank Account Details" (account number, IFS code, bank name and
//! branch; <https://help.tallysolutions.com/set-up-bank-ledger/>, read 2026-12-21). An imported
//! ledger often has none, and the bank screens say which are missing instead of leaving the account
//! out without a word.

use ledgerly_core::LedgerId;
use ledgerly_model::{Books, Ledger, ReservedGroup};

/// A bank detail the reconciliation needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BankDetail {
    /// The account number.
    AccountNumber,
    /// The IFS code.
    IfsCode,
    /// The bank's name.
    BankName,
}

/// A bank account with details missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncompleteBank {
    /// The ledger.
    pub ledger: LedgerId,
    /// The ledger's name.
    pub name: String,
    /// The details it lacks.
    pub missing: Vec<BankDetail>,
    /// Whether it has no bank details at all, so its reconciliation cannot open.
    pub closed: bool,
}

/// The ledgers of `books` under Bank Accounts or Bank OD A/c, and the others with bank details, that
/// lack a bank detail, in ledger id order.
#[must_use]
pub fn incomplete_banks(books: &Books) -> Vec<IncompleteBank> {
    books
        .masters
        .ledgers
        .values()
        .filter(|l| l.bank.is_some() || is_bank(books, l))
        .filter_map(|l| {
            let missing = missing_details(l);
            (!missing.is_empty()).then(|| IncompleteBank {
                ledger: l.id,
                name: l.name.clone(),
                missing,
                closed: l.bank.is_none(),
            })
        })
        .collect()
}

fn missing_details(ledger: &Ledger) -> Vec<BankDetail> {
    let bank = ledger.bank.as_ref();
    let empty = |text: Option<&str>| text.is_none_or(|t| t.trim().is_empty());
    [
        (
            BankDetail::AccountNumber,
            empty(bank.map(|b| b.account_number.as_str())),
        ),
        (BankDetail::IfsCode, empty(bank.map(|b| b.ifsc.as_str()))),
        (
            BankDetail::BankName,
            empty(bank.map(|b| b.bank_name.as_str())),
        ),
    ]
    .into_iter()
    .filter_map(|(detail, missing)| missing.then_some(detail))
    .collect()
}

/// Whether `ledger` is under Bank Accounts or Bank OD A/c, at any depth.
fn is_bank(books: &Books, ledger: &Ledger) -> bool {
    let mut next = ledger.group;
    for _ in 0..=books.masters.groups.len() {
        let Some(group) = next.and_then(|g| books.masters.groups.get(&g)) else {
            return false;
        };
        if matches!(
            group.reserved,
            Some(ReservedGroup::BankAccounts | ReservedGroup::BankOd)
        ) {
            return true;
        }
        next = group.parent;
    }
    false
}
