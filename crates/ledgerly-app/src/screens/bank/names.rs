//! What the bank screens call a voucher: its type, number and date, never the book's own id (round
//! s110).

use ledgerly_api::{VoucherFacts, VoucherTitle};
use ledgerly_core::VoucherId;

/// A voucher as a suggestion names it: its number when that stands on its own ("RC/0215", as the
/// mock), otherwise its type, number and date. Never the book's own id.
pub(super) fn voucher_name(id: VoucherId, known: &VoucherFacts) -> String {
    let own = known
        .get(&id)
        .and_then(|title| title.number.as_deref())
        .filter(|n| n.chars().any(|c| !c.is_ascii_digit()));
    own.map_or_else(|| voucher_title(id, known), str::to_owned)
}

/// A voucher by its type, number and date.
pub(super) fn voucher_title(id: VoucherId, known: &VoucherFacts) -> String {
    known
        .get(&id)
        .map_or_else(|| crate::i18n::t("bank.voucher_title.unknown"), title_words)
}

/// The type, number and date of a voucher in the language chosen: "Payment 3 of 5 Oct 2026".
pub(super) fn title_words(title: &VoucherTitle) -> String {
    let date = crate::ui::format::date_in(title.date, &crate::i18n::current());
    let kind = title.kind.as_str();
    match title.number.as_deref().filter(|n| !n.is_empty()) {
        Some(number) => crate::i18n::tf(
            "bank.voucher_title",
            &[("type", kind), ("number", number), ("date", &date)],
        ),
        None => crate::i18n::tf(
            "bank.voucher_title.no_number",
            &[("type", kind), ("date", &date)],
        ),
    }
}

/// What a finished save calls a voucher: "Payment PY/0316", or its type and date when it has no
/// number.
pub(super) fn saved_name(api: &ledgerly_api::Api, id: VoucherId) -> Result<String, String> {
    let known = api.voucher_facts(&[id]).map_err(|e| e.to_string())?;
    Ok(match known.get(&id) {
        Some(VoucherTitle {
            kind,
            number: Some(number),
            ..
        }) if !number.is_empty() => format!("{kind} {number}"),
        Some(_) | None => voucher_title(id, &known),
    })
}
