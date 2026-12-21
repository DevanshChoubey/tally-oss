//! Live details for the palette's Recent rows (`design/mock-v2/index.html:1115`): a recent
//! balance sheet says the date it opens at, a recent ledger its group and its balance, and the
//! GST returns the GSTR-1 sections of the period the screen opens with.
//!
//! Runs on the API thread. Every figure comes from an engine report (the ledger's vouchers, run
//! with the parameters the ledger would open with); nothing here adds or rounds a figure. A
//! report the engine cannot compute shows its reason, never a figure.

use ledgerly_api::{Api, Books, ReportKind, ReportRow};
use ledgerly_core::Outcome;

use super::PaletteTarget;
use crate::screens::report_view::engine_cell_text;
use crate::shell::navigate::{default_params, report_from_key};
use crate::ui::format;

/// The live detail of each target that has one, in the order given. Targets with no live
/// detail (commands, vouchers, settings, other reports) are left out, so their rows keep the
/// detail they had when chosen. With no books loaded, nothing has a live detail.
pub(super) fn live_details(api: &Api, targets: &[PaletteTarget]) -> Vec<(PaletteTarget, String)> {
    let Ok(Outcome::Value(books)) = api.books() else {
        return Vec::new();
    };
    targets
        .iter()
        .filter_map(|target| live_detail(api, &books, target).map(|d| (target.clone(), d)))
        .collect()
}

fn live_detail(api: &Api, books: &Books, target: &PaletteTarget) -> Option<String> {
    match target {
        PaletteTarget::Report(key) if key == crate::shell::navigate::GST_KEY => {
            gst_detail(api, books)
        }
        PaletteTarget::Report(key) => match report_from_key(key)? {
            ReportKind::BalanceSheet => {
                let params = default_params(ReportKind::BalanceSheet, books).ok()?;
                Some(format!("As at {}", format::date(params.as_of)))
            }
            ReportKind::TrialBalance
            | ReportKind::ProfitAndLoss
            | ReportKind::GroupSummary(_)
            | ReportKind::GroupLedgers(_)
            | ReportKind::LedgerVouchers(_)
            | ReportKind::DayBook
            | ReportKind::Register(_)
            | ReportKind::Outstanding { .. }
            | ReportKind::StockSummary
            | ReportKind::GodownSummary
            | ReportKind::BatchSummary
            | ReportKind::CostCategorySummary
            | ReportKind::CostCentreBreakup(_)
            | ReportKind::CostLedgerBreakup(_)
            | ReportKind::ChequeRegister
            | ReportKind::Analysis(_)
            | ReportKind::Forex(_)
            | ReportKind::Audit(_) => None,
        },
        PaletteTarget::Master(key) => match report_from_key(key)? {
            ReportKind::LedgerVouchers(id) => {
                let ledger = books.masters.ledgers.get(&id)?;
                let group = crate::screens::masters::ledger_group_name(&books.masters, ledger)?;
                let params = default_params(ReportKind::LedgerVouchers(id), books).ok()?;
                let balance = match api.report(&params) {
                    Ok(Outcome::Value(report)) => closing_text(&report.rows),
                    Ok(Outcome::Unsupported(u)) => format!("not computed: {}", u.reason),
                    Err(e) => format!("not computed: {e}"),
                };
                Some(format!("Ledger \u{00B7} {group} \u{00B7} {balance}"))
            }
            ReportKind::TrialBalance
            | ReportKind::BalanceSheet
            | ReportKind::ProfitAndLoss
            | ReportKind::GroupSummary(_)
            | ReportKind::GroupLedgers(_)
            | ReportKind::DayBook
            | ReportKind::Register(_)
            | ReportKind::Outstanding { .. }
            | ReportKind::StockSummary
            | ReportKind::GodownSummary
            | ReportKind::BatchSummary
            | ReportKind::CostCategorySummary
            | ReportKind::CostCentreBreakup(_)
            | ReportKind::CostLedgerBreakup(_)
            | ReportKind::ChequeRegister
            | ReportKind::Analysis(_)
            | ReportKind::Forex(_)
            | ReportKind::Audit(_) => None,
        },
        PaletteTarget::Command(_)
        | PaletteTarget::Run(_)
        | PaletteTarget::Voucher(_)
        | PaletteTarget::Setting(_)
        | PaletteTarget::AiIntent(_)
        | PaletteTarget::Fill(_) => None,
    }
}

/// The ledger's closing balance as the engine's report shows it: the last cell of its
/// `Closing Balance` row.
fn closing_text(rows: &[ReportRow]) -> String {
    rows.iter()
        .rev()
        .find(|row| row.label == "Closing Balance")
        .and_then(|row| row.cells.last())
        .map_or_else(
            || "not computed: the ledger report has no closing balance".to_owned(),
            engine_cell_text,
        )
}

/// The detail of a recent GST returns row: the return period the screen opens with and how many
/// of its GSTR-1 sections are ready, need correction or do not agree, counted as the GST screen's
/// tiles count them (the mock's "3 sections ready, 1 needs correction").
#[must_use]
pub fn gstr1_recent_detail(period_label: &str, sections: &[ledgerly_api::Gstr1Section]) -> String {
    use ledgerly_api::Bucket;
    let count = |b: Bucket| sections.iter().filter(|s| s.status == b).count();
    let (ready, correction, mismatch) = (
        count(Bucket::Ready),
        count(Bucket::NeedsCorrection),
        count(Bucket::Mismatch),
    );
    let mut parts = Vec::new();
    if ready > 0 {
        let noun = if ready == 1 { "section" } else { "sections" };
        parts.push(format!("{ready} {noun} ready"));
    }
    if correction > 0 {
        let verb = if correction == 1 { "needs" } else { "need" };
        parts.push(format!("{correction} {verb} correction"));
    }
    if mismatch > 0 {
        let verb = if mismatch == 1 {
            "does not agree"
        } else {
            "do not agree"
        };
        parts.push(format!("{mismatch} {verb}"));
    }
    let counts = if parts.is_empty() {
        "no section has records".to_owned()
    } else {
        parts.join(", ")
    };
    format!("GSTR-1, {period_label} \u{b7} {counts}")
}

/// The live detail of the GST returns row: the GSTR-1 of the period the GST screen opens with,
/// for the company's one regular GST registration. `None` (the row keeps its words) when the
/// company has no single regular registration; the engine's reason when it cannot work the return out.
fn gst_detail(api: &Api, books: &Books) -> Option<String> {
    // A composition dealer files CMP-08, not GSTR-1 (CGST Act s.10); the screen opens that.
    let [only] = books.company.registrations.as_slice() else {
        return None;
    };
    let period =
        crate::shell::navigate::gst_return_period(books, crate::shell::navigate::today()).ok()?;
    if only.type_over(period) == ledgerly_model::TypeOver::Composition {
        return None;
    }
    let label = crate::shell::navigate::return_label(period);
    let split = match api.gstr1_hsn_split(&only.gstin, period) {
        Ok(split) => split,
        Err(e) => return Some(format!("GSTR-1, {label} \u{b7} not worked out: {e}")),
    };
    Some(match api.gstr1(&only.gstin, period) {
        Ok(Outcome::Value(ret)) => match ret.sections_with_hsn_split(&split) {
            Ok(sections) => gstr1_recent_detail(&label, &sections),
            Err(e) => format!("GSTR-1, {label} \u{b7} not worked out: {e}"),
        },
        Ok(Outcome::Unsupported(u)) => {
            format!("GSTR-1, {label} \u{b7} not worked out: {}", u.reason)
        }
        Err(e) => format!("GSTR-1, {label} \u{b7} not worked out: {e}"),
    })
}
