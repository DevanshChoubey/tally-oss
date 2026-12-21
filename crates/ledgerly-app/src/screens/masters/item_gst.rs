//! The GST rate history of a stock item: the rows of its form, the check that turns them into the
//! item's [`GstHistory`], and their drawing.
//!
//! An item's GST details are dated, and a voucher takes the entry in force at its time of supply
//! (`ledgerly_gst::classify`). So a changed rate is a new row with its own date, never a new
//! figure in an old row: the entries already saved are shown but not edited, unless the user turns
//! on "Correct a past entry" to put a mistake right. That is how the accounting product keeps
//! them: details changed on the item with their effective date make "a new entry" in "GST Rate &
//! Related Details (History)", and an exempted item's rate is left empty
//! (<https://help.tallysolutions.com/set-up-stock-items-for-gst/>, last updated 2026-11-18, read
//! 2026-12-21). No date is assumed for a row, as in the spreadsheet import of items.

use egui::{FontId, RichText, Ui, vec2};
use ledgerly_core::FinancialYear;
use ledgerly_model::{Books, GstHistory, StockItem, Taxability};

use super::MasterError;
use super::check::invalid;
use super::draft::{StockItemDraft, parse_percent};
use super::form_ui::{
    COLUMNS, FIELD_HEIGHT, GAP_X, TAXABILITIES, choose_one_bare, fld, named, one_line, span_width,
    switch_row, taxability_label,
};
use crate::theme::{TEXT_INPUT, TEXT_META};
use crate::ui::tokens;

/// The name of the rows in a refusal.
const FIELD: &str = "GST rate";

/// One GST entry of a stock item as typed: from when it applies, its taxability and, when it is
/// taxable, its rate. A row with no date, no rate and "Taxable" untouched is left out when saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemGstRow {
    /// Applicable From, as typed, with its year (day-month-year).
    pub from: String,
    /// Taxability.
    pub taxability: Taxability,
    /// The whole GST rate in percent (IGST, or CGST and SGST together); empty when not taxable.
    pub rate_percent: String,
    /// The entry is one the item was saved with.
    pub stored: bool,
}

impl Default for ItemGstRow {
    fn default() -> Self {
        ItemGstRow {
            from: String::new(),
            taxability: Taxability::Taxable,
            rate_percent: String::new(),
            stored: false,
        }
    }
}

/// The entries of `item` as the form shows them, each rate exactly as stored.
pub(super) fn rows_of(item: &StockItem) -> Vec<ItemGstRow> {
    item.gst_history
        .iter()
        .map(|h| ItemGstRow {
            from: crate::screens::voucher_entry::format_entry_date(h.effective_from),
            taxability: h.taxability,
            rate_percent: h.rate_percent.map_or_default(|r| r.0.to_string()),
            stored: true,
        })
        .collect()
}

/// The rows as the item holds them, in date order. Half a row, a date with no year, a date typed
/// twice, a taxable row with no rate and a rate on a row that is not taxable are refused, and so
/// is a changed or missing entry of `orig` while "Correct a past entry" is off.
pub(super) fn build(
    d: &StockItemDraft,
    books: &Books,
    orig: Option<&StockItem>,
) -> Result<Vec<GstHistory>, MasterError> {
    let fy = FinancialYear::containing(books.company.fy_start)
        .map_err(|e| invalid(FIELD, e.to_string()))?;
    let mut out: Vec<GstHistory> = Vec::new();
    for row in &d.gst {
        let from = row.from.trim();
        let rate_percent = parse_percent(FIELD, &row.rate_percent)?;
        let taxable = row.taxability == Taxability::Taxable;
        if from.is_empty() {
            // A blank row, or a past entry cleared to remove it. A taxability chosen in a new row
            // is never dropped silently.
            if (taxable || row.stored) && rate_percent.is_none() {
                continue;
            }
            return Err(invalid(
                FIELD,
                "enter the date the rate or taxability applies from (or choose Taxable with no \
                 rate to leave the row out)",
            ));
        }
        if taxable && rate_percent.is_none() {
            return Err(invalid(
                FIELD,
                format!("the taxable row from {from} has no rate"),
            ));
        }
        if !taxable && rate_percent.is_some() {
            return Err(invalid(
                FIELD,
                format!("the row from {from} is not taxable, so it carries no rate; clear it"),
            ));
        }
        if !row.stored && rate_percent.is_some_and(|r| r.0.is_zero()) {
            return Err(invalid(
                FIELD,
                format!("the row from {from} has a rate of 0%; choose Nil rated instead"),
            ));
        }
        // Rates run over many years, so a day and month alone would be put in the first one.
        if from.split(['-', '/']).count() == 2 {
            return Err(invalid(
                FIELD,
                format!("{from} has no year; enter the date with its year"),
            ));
        }
        let effective_from = crate::screens::voucher_entry::parse_entry_date(from, fy)
            .map_err(|e| invalid(FIELD, e.to_string()))?;
        if out.iter().any(|h| h.effective_from == effective_from) {
            return Err(invalid(
                FIELD,
                format!("{from} is entered twice; keep one row for a date"),
            ));
        }
        out.push(GstHistory {
            effective_from,
            taxability: row.taxability,
            rate_percent,
        });
    }
    out.sort_by_key(|h| h.effective_from);
    if !d.gst_correcting
        && orig.is_some_and(|o| o.gst_history.iter().any(|stored| !out.contains(stored)))
    {
        return Err(invalid(
            FIELD,
            "a past entry was changed; add a row from the date the rate changed, or turn on \
             Correct a past entry",
        ));
    }
    Ok(out)
}

/// A cell of an entry that is shown, not edited.
fn shown(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(RichText::new(text).size(TEXT_INPUT).color(t.text));
}

/// The dated GST rows, then one blank row; typing in the blank row adds it to the draft. Saved
/// entries are text until "Correct a past entry" is on.
pub(super) fn draw(ui: &mut Ui, d: &mut StockItemDraft) {
    let title = crate::i18n::t("masters.field.item_gst");
    let from_label = crate::i18n::t("masters.field.applicable_from");
    let taxability_title = crate::i18n::t("masters.field.taxability");
    let rate_label = crate::i18n::t("masters.field.gst_rate_percent");
    let any_stored = d.gst.iter().any(|r| r.stored);
    let correcting = d.gst_correcting;
    fld(ui, COLUMNS, "", |ui| {
        let t = tokens(ui);
        ui.label(
            RichText::new(&title)
                .size(TEXT_INPUT)
                .strong()
                .color(t.text),
        );
        ui.label(
            RichText::new(crate::i18n::t(if correcting {
                "masters.note.item_gst_correcting"
            } else {
                "masters.note.item_gst"
            }))
            .size(TEXT_META)
            .color(t.text_3),
        );
        let width = span_width(ui, 1);
        let mut spare = ItemGstRow::default();
        egui::Grid::new("i-gst-rows")
            .num_columns(3)
            .min_col_width(width)
            .spacing(vec2(GAP_X, 6.0))
            .show(ui, |ui| {
                for label in [&from_label, &taxability_title, &rate_label] {
                    ui.label(RichText::new(label).size(TEXT_META).color(t.text_2));
                }
                ui.end_row();
                let rows = d.gst.iter_mut().chain(std::iter::once(&mut spare));
                for (i, row) in rows.enumerate() {
                    if row.stored && !correcting {
                        shown(ui, &row.from);
                        shown(ui, &taxability_label(row.taxability));
                        shown(ui, &row.rate_percent);
                    } else {
                        draw_row(
                            ui,
                            i,
                            row,
                            width,
                            [&from_label, &taxability_title, &rate_label],
                        );
                    }
                    ui.end_row();
                }
            });
        if spare != ItemGstRow::default() {
            d.gst.push(spare);
        }
    });
    ui.end_row();
    if any_stored {
        switch_row(
            ui,
            2,
            &crate::i18n::t("masters.field.item_gst_correct"),
            &mut d.gst_correcting,
        );
        ui.end_row();
    }
}

/// The three cells of row `i`, for typing.
fn draw_row(ui: &mut Ui, i: usize, row: &mut ItemGstRow, width: f32, labels: [&str; 3]) {
    let [from_label, taxability_title, rate_label] = labels;
    one_line(
        ui,
        from_label,
        egui::TextEdit::singleline(&mut row.from)
            .font(FontId::proportional(TEXT_INPUT))
            .min_size(vec2(0.0, FIELD_HEIGHT))
            .desired_width(width),
    );
    choose_one_bare(
        ui,
        &format!("i-gst-tax-{i}"),
        taxability_title,
        width,
        &mut row.taxability,
        &named(&TAXABILITIES, taxability_label),
    );
    one_line(
        ui,
        rate_label,
        egui::TextEdit::singleline(&mut row.rate_percent)
            .font(FontId::proportional(TEXT_INPUT))
            .align(egui::Align2::RIGHT_CENTER)
            .min_size(vec2(0.0, FIELD_HEIGHT))
            .desired_width(width),
    );
}
