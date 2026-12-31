//! Counting the rows of a table that was not read.

use super::columns::{Kind, kind_of};
use super::layout::{Layout, Segment};
use super::table::Tables;

/// A table is there when three different headings the reader knows stand near one height, whether
/// or not its rows could be put together. One that was not read is counted, by the figures under
/// the heading that has the most: rather a row too many than one passed over.
pub(super) fn count_unread(layout: &Layout, out: &mut Tables) {
    let mut pages: Vec<u32> = layout.rows.iter().map(|r| r.page).collect();
    pages.dedup();
    for page in pages {
        let heads: Vec<(Kind, &Segment)> = layout
            .segments
            .iter()
            .enumerate()
            .filter(|(i, s)| s.page == page && s.placed && !out.covered.contains(i))
            .filter_map(|(_, s)| kind_of(&s.text).map(|k| (k, s)))
            .collect();
        let most = heads
            .iter()
            .filter(|(kind, _)| is_figure_heading(*kind))
            .filter(|(_, head)| {
                let mut kinds: Vec<Kind> = Vec::new();
                for (kind, other) in &heads {
                    let lean = (other.x0 - head.x0).abs() * MAX_LEAN / 1000;
                    let near = (other.y - head.y).abs() <= head.height + lean;
                    let head = matches!(kind, Kind::HeadTax(_) | Kind::StateTax);
                    if near && !head && !kinds.contains(kind) {
                        kinds.push(*kind);
                    }
                }
                kinds.len() >= 3
            })
            .map(|(_, head)| {
                layout
                    .segments
                    .iter()
                    .enumerate()
                    .filter(|(i, s)| {
                        s.page == page
                            && s.y > head.y
                            && s.x1.min(head.x1) > s.x0.max(head.x0)
                            && s.text.chars().any(|c| c.is_ascii_digit())
                            && !out.covered.contains(i)
                    })
                    .count()
            })
            .max()
            .unwrap_or(0);
        if most > 0 {
            out.found = true;
            out.unread += most;
            out.passed_over = true;
        }
    }
}

/// The steepest page allowed for, in thousandths.
const MAX_LEAN: i64 = 60;

fn is_figure_heading(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Quantity
            | Kind::Price
            | Kind::Taxable
            | Kind::Amount
            | Kind::LineTotal
            | Kind::WithTax
            | Kind::PricePer
            | Kind::Part
            | Kind::Free
    )
}
