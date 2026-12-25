//! The words of a stock summary's refused figures (round s96): the item whose value the engine
//! does not show keeps its quantities, and its value cells and the totals that include it say
//! "Not shown". The reason is in the amber note over the table, as a cell is too narrow for it.
//!
//! A refused cell is recognised by the marker the engine puts at the start of the `what` of every
//! `Unsupported` cell of the stock summary ([`ledgerly_api::STOCK_UNSHOWN`]), never by the words
//! of its reason. Other reports keep their cells as they are.

use super::model::{ViewCell, ViewReport};

/// Names longer than this, together, are cut to the first and a count of the others.
const NAMES_FIT: usize = 40;

/// Whether `cell` is a stock figure the engine does not show.
#[must_use]
pub(super) fn is_unshown(cell: &ViewCell) -> bool {
    matches!(cell, ViewCell::Unsupported(u) if u.what.starts_with(ledgerly_api::STOCK_UNSHOWN))
}

/// The words drawn in a refused figure's cell, in the current language.
#[must_use]
pub(super) fn cell_words() -> String {
    crate::i18n::t("report.stock_unshown")
}

/// The rows with a refused figure: the item's name and each reason its cells give, once.
fn refused_items(report: &ViewReport) -> Vec<(String, Vec<&str>)> {
    let mut out = Vec::new();
    for row in &report.rows {
        let mut reasons: Vec<&str> = Vec::new();
        for cell in &row.cells {
            if let ViewCell::Unsupported(u) = cell
                && is_unshown(cell)
                && !reasons.contains(&u.reason.as_str())
            {
                reasons.push(&u.reason);
            }
        }
        if !reasons.is_empty() {
            out.push((row.label.trim().to_owned(), reasons));
        }
    }
    out
}

/// The names of the items with a refused figure, in row order.
#[must_use]
pub(super) fn refused_names(report: &ViewReport) -> Vec<String> {
    refused_items(report)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// `names` as one phrase: all of them when they fit, otherwise the first and how many more.
fn names_text(names: &[String]) -> String {
    let joined = names.join(", ");
    match names.split_first() {
        Some((first, rest)) if !rest.is_empty() && joined.chars().count() > NAMES_FIT => {
            crate::i18n::tf(
                "report.stock_names_more",
                &[("first", first), ("n", &rest.len().to_string())],
            )
        }
        Some(_) | None => joined,
    }
}

/// The total's words when it would include the items `names`.
#[must_use]
pub(super) fn total_words(names: &[String]) -> String {
    if names.is_empty() {
        return cell_words();
    }
    crate::i18n::tf(
        "report.stock_total_unshown",
        &[("names", &names_text(names))],
    )
}

/// One sentence of the note: the item and why, as the engine words it.
fn sentence(name: &str, reasons: &[&str]) -> String {
    let why = reasons.join("; ");
    let why = why.trim_end_matches('.');
    if why.starts_with(name) {
        format!("{why}.")
    } else {
        format!("{name}: {why}.")
    }
}

/// The amber note over a stock summary with refused figures, as the lead (drawn bold) and the
/// rest: one sentence per item with the engine's reason, then what the screen does. `None` when
/// no figure is refused.
#[must_use]
pub(super) fn banner(report: &ViewReport) -> Option<(String, String)> {
    let items = refused_items(report);
    if items.is_empty() {
        return None;
    }
    let names: Vec<String> = items.iter().map(|(name, _)| name.clone()).collect();
    let lead = crate::i18n::tf(
        "report.stock_unshown_lead",
        &[("items", &names_text(&names))],
    );
    let sentences: Vec<String> = items
        .iter()
        .map(|(name, reasons)| sentence(name, reasons))
        .collect();
    let rest = format!(
        "{} {}",
        sentences.join(" "),
        crate::i18n::t("report.stock_unshown_tail")
    );
    Some((lead, rest))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "test code: the fixture is known to build"
    )]

    use super::*;
    use crate::screens::report_view::{
        ReportToken, ViewDetail, ViewKey, ViewParams, ViewRow, ViewRowKind,
    };
    use ledgerly_core::{StockItemId, Unsupported};
    use time::macros::date;

    const DN: &str = "debit note DN/7 returns goods at a rate other than their cost";

    fn refused(what: &str, reason: &str) -> ViewCell {
        ViewCell::Unsupported(Unsupported {
            what: what.to_owned(),
            reason: reason.to_owned(),
        })
    }

    fn row(label: &str, cells: Vec<ViewCell>) -> ViewRow {
        ViewRow {
            key: Some(ViewKey::Item(StockItemId(1))),
            label: label.to_owned(),
            depth: 0,
            kind: ViewRowKind::Item,
            cells,
        }
    }

    fn report(rows: Vec<ViewRow>) -> ViewReport {
        ViewReport {
            token: ReportToken("t".to_owned()),
            title: "Stock Summary".to_owned(),
            params: ViewParams {
                period: ledgerly_core::Period::new(date!(2026 - 04 - 01), date!(2026 - 04 - 30))
                    .unwrap(),
                detail: ViewDetail::Detailed,
            },
            columns: vec!["Closing value".to_owned(), "Closing rate".to_owned()],
            rows,
            totals: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn bad_row(label: &str, reason: &str) -> ViewRow {
        row(
            label,
            vec![
                refused(&format!("stock summary: closing value of {label}"), reason),
                refused(&format!("stock summary: closing rate of {label}"), reason),
            ],
        )
    }

    #[test]
    fn a_refused_cell_is_known_by_the_engines_marker_and_not_by_its_words() {
        // provenance: derived (round s96): the marker is the start of the engine's `what`; a
        // budget cell, a ratio cell and an amount are not refused stock figures.
        assert!(is_unshown(&refused("stock summary: total", "any words")));
        assert!(!is_unshown(&refused("budget columns on this row", DN)));
        assert!(!is_unshown(&refused("ratio analysis: Current Ratio", DN)));
        assert!(!is_unshown(&ViewCell::Empty));
        assert_eq!(cell_words(), "Not shown");
    }

    #[test]
    fn the_note_has_one_sentence_per_item_with_the_engines_reason() {
        // provenance: derived (round s96): each item's two cells give one reason, told once; the
        // lead names the item.
        let one = report(vec![bad_row("Drip lateral", DN)]);
        let (lead, rest) = banner(&one).unwrap();
        assert_eq!(lead, "Value is not shown for Drip lateral.");
        assert!(
            rest.starts_with(&format!("Drip lateral: {DN}. The quantity is shown.")),
            "{rest}"
        );
        let two = report(vec![
            bad_row("Drip lateral", DN),
            bad_row("Valve", "tracking number T/1 is unknown"),
        ]);
        let (lead, rest) = banner(&two).unwrap();
        assert_eq!(lead, "Value is not shown for Drip lateral, Valve.");
        assert!(
            rest.starts_with(&format!(
                "Drip lateral: {DN}. Valve: tracking number T/1 is unknown. "
            )),
            "{rest}"
        );
    }

    #[test]
    fn a_reason_that_starts_with_the_item_is_not_prefixed_with_it_again() {
        // provenance: derived (round s96): the sentence is the engine's own when it names the item.
        let r = report(vec![bad_row(
            "Valve",
            "Valve has a stock journal with no cost",
        )]);
        let (_, rest) = banner(&r).unwrap();
        assert!(
            rest.starts_with("Valve has a stock journal with no cost. "),
            "{rest}"
        );
    }

    #[test]
    fn no_refused_figure_gives_no_note() {
        // provenance: derived (round s96).
        let r = report(vec![row("Valve", vec![ViewCell::Empty, ViewCell::Empty])]);
        assert_eq!(banner(&r), None);
        assert_eq!(refused_names(&r), Vec::<String>::new());
    }

    #[test]
    fn the_total_names_the_items_when_they_fit_and_counts_the_rest_when_not() {
        // provenance: derived (round s96): "Drip lateral, Valve" is 19 characters, under the
        // limit; three long names are over it, so the first and a count of the other two.
        let names = vec!["Drip lateral".to_owned(), "Valve".to_owned()];
        assert_eq!(
            total_words(&names),
            "Not shown: no value for Drip lateral, Valve"
        );
        let long = vec![
            "Stainless steel pickaxe".to_owned(),
            "Galvanised pipe fitting".to_owned(),
            "Drip lateral".to_owned(),
        ];
        assert_eq!(
            total_words(&long),
            "Not shown: no value for Stainless steel pickaxe and 2 more"
        );
        assert_eq!(total_words(&[]), "Not shown");
    }

    #[test]
    fn the_note_for_many_items_names_the_first_and_counts_the_rest() {
        // provenance: derived (round s96): the same rule as the total's.
        let r = report(vec![
            bad_row("Stainless steel pickaxe", DN),
            bad_row("Galvanised pipe fitting", DN),
            bad_row("Drip lateral", DN),
        ]);
        let (lead, _) = banner(&r).unwrap();
        assert_eq!(
            lead,
            "Value is not shown for Stainless steel pickaxe and 2 more."
        );
    }

    #[test]
    fn a_batch_summary_keeps_the_refused_figures_of_an_item_and_not_of_its_batches() {
        // provenance: derived (round s111): the item's own row says its value is not shown and the
        // note says why; its batches never had a value of their own to draw, so theirs stay blank.
        let refused_line = |label: &str, depth: u8| ViewRow {
            depth,
            ..row(
                label,
                vec![
                    ViewCell::Empty,
                    ViewCell::Empty,
                    ViewCell::Empty,
                    refused("stock summary: closing value of Valve", DN),
                    refused("stock summary: closing rate of Valve", DN),
                ],
            )
        };
        let mut engine = report(vec![refused_line("Valve", 0), refused_line("V-0301", 1)]);
        engine.columns = [
            "Inwards quantity",
            "Outwards quantity",
            "Closing quantity",
            "Closing value",
            "Closing rate",
        ]
        .map(str::to_owned)
        .to_vec();
        let shown = super::super::mock::batch_summary(engine, &|_| None);
        assert_eq!(refused_names(&shown), vec!["Valve".to_owned()]);
        assert_eq!(
            shown.rows[0].cells.iter().filter(|c| is_unshown(c)).count(),
            2
        );
    }
}
