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
    // The cash flow projection (`ledgerly_reports::cash_flow_projection`).
    "Cash Flow Projection",
    "Current Balance",
    "Receivables",
    "Payables",
    "Overdue Receivables",
    "Overdue Payables",
    "Nett Balance",
    // The cash flow and funds flow engines (`ledgerly_reports::cash_flow`, `funds_flow`).
    "Cash Flow",
    "Cash Flow Summary",
    "Funds Flow",
    "Funds Flow Summary",
    "Inflow",
    "Outflow",
    "Nett Flow",
    "Opening Balance",
    "Closing Balance",
    "Sources",
    "Applications",
    "Nett Loss",
    "Cash is the cash and bank balances. A transfer between them is neither inflow nor outflow; each other line of a voucher is a flow of its group.",
    // The rate's period in a ledger's interest (`ledgerly_reports::interest`).
    "30-day month",
    "Calendar month",
    "365-day year",
    "Calendar year",
    "Working capital is Current Assets less Current Liabilities. A positive funds flow means the sources were more than the applications.",
];

/// The subject the ratio engine puts before each unsupported ratio's name.
const RATIO_SUBJECT: &str = "ratio analysis: ";

/// The reasons the ratio engine gives for an unsupported ratio.
const RATIO_REASONS: &[&str] = &[
    "its divisor is zero for this period",
    "the help pages give it as a percentage of the Sales Accounts but do not define operating cost",
];

/// `text` in the current language when the analysis engine wrote it: one of its words, or a
/// month row of the cash or funds flow ("Apr 2026").
pub(super) fn words(text: &str) -> Option<String> {
    if ANALYSIS_WORDS.contains(&text) || schedule3(text) {
        return Some(crate::i18n::lit(text));
    }
    month_label(text)
}

/// Whether `text` is a line of the Schedule III statements (`ledgerly_reports::schedule3`), whose
/// words are all kept under `schedule3.line.` and `schedule3.head.`.
fn schedule3(text: &str) -> bool {
    crate::i18n::phrase_key(text)
        .is_some_and(|k| k.starts_with("schedule3.line.") || k.starts_with("schedule3.head."))
}

/// A month label as the engine writes it ("Apr 2026"), in the current language.
fn month_label(text: &str) -> Option<String> {
    let (month, year) = text.split_once(' ')?;
    let month = crate::ui::format::month_from_abbrev(month)?;
    let year: i32 = year.parse().ok()?;
    Some(format!(
        "{} {year}",
        crate::ui::format::month_abbrev_in(month, &crate::i18n::current())
    ))
}

/// The words of a budget column whose figure the engine does not show
/// (`ledgerly_reports::budget_columns`): the reason is in the report's note, as the cell is too
/// narrow for it.
pub(super) fn budget_unshown(cell: &ViewCell) -> Option<String> {
    let ViewCell::Unsupported(u) = cell else {
        return None;
    };
    u.what
        .starts_with(ledgerly_api::BUDGET_UNSHOWN)
        .then(|| crate::i18n::t("report.budget_unshown"))
}

/// The text of an unsupported ratio cell in the current language, when the ratio engine wrote
/// both its subject and its reason.
pub(super) fn unsupported(cell: &ViewCell) -> Option<String> {
    let ViewCell::Unsupported(u) = cell else {
        return None;
    };
    // The amounts that keep the statement back are the report's own rows.
    if u.what == ledgerly_api::schedule3_form::NOT_SHOWN {
        return Some(crate::i18n::t("schedule3.not_shown_cell"));
    }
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

    #[test]
    fn only_a_month_and_a_year_read_as_a_month_row() {
        // provenance: derived; the flow engines label a month "Apr 2026".
        assert_eq!(month_label("Apr 2026").as_deref(), Some("Apr 2026"));
        assert_eq!(month_label("Apr twenty"), None);
        assert_eq!(month_label("Cash 2026"), None);
    }
}
