//! The words for bank details that are missing, and where to enter them (round s110).

use ledgerly_api::{BankDetail, IncompleteBank};

use crate::i18n::Tr;

/// Which details `bank` lacks and where they are entered.
pub(crate) fn missing_words(bank: &IncompleteBank, tr: &Tr) -> String {
    let missing: Vec<String> = bank
        .missing
        .iter()
        .map(|detail| {
            tr.t(match detail {
                BankDetail::AccountNumber => "bank.details.account_number",
                BankDetail::IfsCode => "bank.details.ifsc",
                BankDetail::BankName => "bank.details.bank_name",
            })
        })
        .collect();
    tr.tf(
        "bank.details.missing",
        &[
            ("ledger", bank.name.as_str()),
            ("missing", &missing.join(", ")),
        ],
    )
}
