//! The words the analysis reports' engine writes itself (round s26): row labels, explanations,
//! headings and the reasons of their unsupported cells. They are the report's own text, so they
//! read in the screen's language; group and ledger names stay the company's data.

use super::ViewCell;

/// Labels and texts the ratio analysis engine writes (`ledgerly_reports::ratios`).
const ANALYSIS_WORDS: &[&str] = &[
    "Principal Groups",
    "Principal Ratios",
    "Working Capital",
    "Sundry Debtors (due till today)",
    "Sundry Creditors (due till today)",
    "Nett Profit",
    "Wkg. Capital Turnover",
    "Inventory Turnover",
    "Current Ratio",
    "Quick Ratio",
    "Debt/Equity Ratio",
    "Gross Profit %",
    "Nett Profit %",
    "Operating Cost %",
    "Recv. Turnover in days",
    "Return on Investment %",
    "Return on Wkg. Capital %",
    "(Current Assets - Current Liabilities)",
    "(Current Assets - Stock-in-Hand : Current Liabilities)",
    "(Current Assets : Current Liabilities)",
    "(Gross Profit / Sales Accounts)",
    "(Loans (Liability) : Capital Account + Nett Profit)",
    "(Nett Profit / Capital Account + Nett Profit)",
    "(Nett Profit / Sales Accounts)",
    "(Nett Profit / Working Capital)",
    "(Sales Accounts / Closing Stock)",
    "(Sales Accounts / Working Capital)",
    "(Sundry Debtors / Sales Accounts x days in the period)",
    "(as a percentage of Sales Accounts)",
    "(as on the report date)",
    "(balance as on the report date)",
    "(for the period)",
    "(from the Profit & Loss A/c)",
    "Balances are as on the report date; sales, purchases and profit are for the period.",
];

/// The subject the ratio engine puts before each unsupported ratio's name.
const RATIO_SUBJECT: &str = "ratio analysis: ";

/// The reasons the ratio engine gives for an unsupported ratio.
const RATIO_REASONS: &[&str] = &[
    "its divisor is zero for this period",
    "the help pages give it as a percentage of the Sales Accounts but do not define operating cost",
];

/// `text` in the current language when the analysis engine wrote it.
pub(super) fn words(text: &str) -> Option<String> {
    ANALYSIS_WORDS
        .contains(&text)
        .then(|| crate::i18n::lit(text))
}

/// The text of an unsupported ratio cell in the current language, when the ratio engine wrote
/// both its subject and its reason.
pub(super) fn unsupported(cell: &ViewCell) -> Option<String> {
    let ViewCell::Unsupported(u) = cell else {
        return None;
    };
    let name = u.what.strip_prefix(RATIO_SUBJECT)?;
    let name = words(name)?;
    if !RATIO_REASONS.contains(&u.reason.as_str()) {
        return None;
    }
    Some(crate::i18n::tf(
        "report.ratio_unsupported",
        &[("name", &name), ("reason", &crate::i18n::lit(&u.reason))],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledgerly_core::Unsupported;

    #[test]
    fn a_reason_the_ratio_engine_did_not_write_is_left_alone() {
        // provenance: derived; only the engine's own reasons are known words.
        let cell = ViewCell::Unsupported(Unsupported {
            what: "ratio analysis: Current Ratio".to_owned(),
            reason: "some other reason".to_owned(),
        });
        assert_eq!(unsupported(&cell), None);
    }
}
