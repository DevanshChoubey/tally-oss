//! The item rows of a bill: the stock item, the quantity and its unit, the rate and the amount.

use crate::ui::note::{NoteKind, note};
use ledgerly_api::{DraftItem, SourceRef};

use super::{
    Bill, ButtonKind, DraftDiscount, DraftField, Grid, Id, NUMBER_WIDTH, Pick, ProvKind, RichText,
    StockItemId, TEXT_BODY, TEXT_META, Tr, Ui, button, caption, choose, confirm_button, format,
    hint, number, prov, tokens,
};

/// The item rows, or the choice to enter the bill by its rows after all.
pub(crate) fn item_rows(
    ui: &mut Ui,
    bill: &Bill<'_>,
    review: &[DraftField],
    tr: &Tr,
) -> Option<Pick> {
    if !bill.has_rows() {
        if bill.open {
            ui.add_space(8.0);
            hint(ui, &tr.t("s112.no_table"));
        }
        return None;
    }
    let read = bill.draft.items.len();
    let seen = bill.draft.item_rows_seen.unwrap_or_default();
    if bill.open && bill.by_items() && usize::try_from(seen).is_ok_and(|seen| seen > read) {
        ui.add_space(8.0);
        let words = [("seen", seen.to_string()), ("read", read.to_string())];
        let words = words.each_ref().map(|(name, n)| (*name, n.as_str()));
        note(ui, NoteKind::Warn, &tr.tf("s112.rows_unread", &words));
    }
    let mut pick = None;
    ui.add_enabled_ui(bill.open, |ui| {
        // With no row read there is nothing to choose: the checks say what to do.
        if bill.by_items() && !bill.draft.items.is_empty() {
            ui.add_space(10.0);
            ui.label(RichText::new(tr.t("s112.rows")).size(TEXT_BODY).strong());
            pick = rows_table(ui, bill, review, tr);
            ui.add_space(8.0);
            let label = tr.t("s112.purchase_ledger");
            ui.horizontal_wrapped(|ui| {
                caption(ui, &label);
                let shown = bill
                    .lists
                    .accounts
                    .iter()
                    .find(|(id, _)| Some(*id) == bill.edits.bill.account)
                    .map_or_else(|| tr.lit("Choose a ledger"), |(_, name)| name.clone());
                let id = Id::unique(("bill-account", bill.id));
                pick = choose(ui, (id, &label), &shown, 200.0, &bill.lists.accounts)
                    .map(Pick::Account)
                    .or(pick.take());
            });
        }
        ui.add_space(6.0);
        let mut by_ledger = bill.edits.bill.by_ledger;
        if ui
            .checkbox(&mut by_ledger, tr.t("s112.by_ledger"))
            .changed()
        {
            pick = Some(Pick::ByLedger(by_ledger));
        }
    });
    pick
}

/// What the quantity, the rate and the amount leave for the item.
#[expect(
    clippy::float_arithmetic,
    reason = "layout: the card's width less the other columns"
)]
fn item_width(ui: &Ui) -> f32 {
    (ui.available_width() - 3.0 * NUMBER_WIDTH - 60.0).clamp(170.0, 330.0)
}

/// The room for a quantity's cut-out: what a narrow card leaves of its columns.
#[expect(
    clippy::float_arithmetic,
    reason = "layout: the card's width less the other columns"
)]
fn quantity_width(ui: &Ui, item_width: f32) -> f32 {
    (ui.available_width() - item_width - 2.0 * NUMBER_WIDTH - 48.0).clamp(40.0, NUMBER_WIDTH)
}

fn rows_table(ui: &mut Ui, bill: &Bill<'_>, review: &[DraftField], tr: &Tr) -> Option<Pick> {
    let mut pick = None;
    let first_open = bill.row_without_item();
    let item_width = item_width(ui);
    let quantity_width = quantity_width(ui, item_width);
    Grid::new(("bill-rows", bill.id))
        .num_columns(4)
        .spacing([14.0, 8.0])
        .show(ui, |ui| {
            caption(ui, &tr.t("s112.item"));
            caption(ui, &tr.t("s112.qty"));
            let faint = tokens(ui).text_3;
            for key in ["s112.rate", "s112.amount"] {
                number(ui, RichText::new(tr.t(key)).size(TEXT_META).color(faint));
            }
            ui.end_row();
            for (n, row) in bill.draft.items.iter().enumerate() {
                let held = bill.item_of(n);
                let waits = bill.open
                    && review.contains(&DraftField::Item(n))
                    && !bill.edits.confirmed.contains(&DraftField::Item(n));
                // Beside each value of a row that waits: the row is confirmed as a whole.
                let cut = |ui: &mut Ui, source: Option<&SourceRef>, width: f32| {
                    if let Some(source) = source.filter(|_| waits) {
                        bill.cuts.show(ui, source, width);
                    }
                };
                ui.vertical(|ui| {
                    ui.set_width(item_width);
                    pick = row_item(ui, bill, n, first_open, tr).or(pick.take());
                    ui.horizontal_wrapped(|ui| {
                        let field = DraftField::Item(n);
                        if !review.contains(&field) {
                            let _ = prov(ui, ProvKind::FromBill);
                        } else if bill.edits.confirmed.contains(&field) {
                            let _ = prov(ui, ProvKind::YouConfirmed);
                        } else {
                            let _ = prov(ui, ProvKind::NeedsReview);
                            if bill.open {
                                pick = confirm_button(ui, field, tr).or(pick.take());
                            }
                        }
                    });
                    // Under its tag: the name read can be longer than the column.
                    hint(ui, &tr.tf("s112.read_as", &[("name", &row.name.value)]));
                    cut(ui, Some(&row.name.source), item_width);
                    if let Some(hsn) = &row.hsn {
                        hint(ui, &format!("HSN/SAC {}", hsn.value));
                        cut(ui, Some(&hsn.source), NUMBER_WIDTH);
                    }
                });
                ui.vertical(|ui| {
                    pick = quantity(ui, bill, n, held, tr).or(pick.take());
                    let qty = row.qty.as_ref().map(|q| &q.source);
                    cut(ui, qty, quantity_width);
                    let unit = row.unit.as_ref().map(|u| &u.source);
                    cut(ui, unit.filter(|u| Some(*u) != qty), quantity_width);
                });
                let unread = || tr.lit("Not read");
                ui.vertical(|ui| rate_cell(ui, row, &cut, tr));
                ui.vertical(|ui| {
                    let amount = row.amount.as_ref();
                    let words = amount.map_or_else(unread, |a| format::amount(a.value));
                    number(ui, RichText::new(words));
                    cut(ui, amount.map(|a| &a.source), NUMBER_WIDTH);
                });
                ui.end_row();
            }
        });
    pick
}

/// The rate of a row, with the discount and the GST rate the bill prints beside it. `cut` shows the
/// place of a value on the picture.
fn rate_cell(
    ui: &mut Ui,
    row: &DraftItem,
    cut: &dyn Fn(&mut Ui, Option<&SourceRef>, f32),
    tr: &Tr,
) {
    let unread = || tr.lit("Not read");
    let rate = row.rate.as_ref();
    let rate = rate.map_or_else(unread, |r| rate_text(r.value.0));
    number(ui, RichText::new(rate));
    cut(ui, row.rate.as_ref().map(|r| &r.source), NUMBER_WIDTH);
    if let Some(less) = &row.discount {
        let off = match less.value {
            DraftDiscount::Percent(p) => format!("{}%", p.0.normalize()),
            DraftDiscount::Amount(a) => format::amount(a),
        };
        hint(ui, &tr.tf("s112.less", &[("discount", &off)]));
        cut(ui, Some(&less.source), NUMBER_WIDTH);
    }
    if let Some(gst) = &row.gst_rate {
        let rate = gst.value.0.normalize().to_string();
        hint(ui, &tr.tf("s112.gst_rate", &[("rate", &rate)]));
        cut(ui, Some(&gst.source), NUMBER_WIDTH);
    }
}

/// The stock item of a row, with the button that creates it. Alt+C is for the first row without one.
fn row_item(
    ui: &mut Ui,
    bill: &Bill<'_>,
    n: usize,
    first_open: Option<usize>,
    tr: &Tr,
) -> Option<Pick> {
    let held = bill.item_of(n);
    let shown = bill
        .lists
        .items
        .iter()
        .find(|(id, _)| Some(*id) == held)
        .map_or_else(|| tr.t("s112.choose_item"), |(_, name)| name.clone());
    let number = n.saturating_add(1).to_string();
    let label = tr.tf("s112.item_of_row", &[("row", &number)]);
    let id = Id::unique(("bill-item", bill.id, n));
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        pick = choose(ui, (id, &label), &shown, 160.0, &bill.lists.items)
            .map(|item| Pick::Item(n, item));
        if held.is_none() {
            let key = (first_open == Some(n)).then_some("Alt+C");
            if button(ui, &tr.t("s112.create_item"), key, ButtonKind::Secondary).clicked() {
                pick = Some(Pick::NewItem(n));
            }
        }
    });
    pick
}

/// A rate as the bill has it: to the paisa, or with the more decimals it is printed with.
fn rate_text(rate: ledgerly_core::Decimal) -> String {
    ledgerly_core::round_rupees_to_paise(rate, ledgerly_core::RoundingRule::HalfUpToPaise)
        .ok()
        .filter(|p| p.to_rupees() == rate)
        .map_or_else(|| rate.normalize().to_string(), format::amount)
}

/// A quantity and its unit, never broken in two.
fn one_line(ui: &mut Ui, text: String) {
    ui.add(egui::Label::new(text).extend());
}

/// The quantity with the unit the bill prints, or the question whether it is in the item's.
fn quantity(
    ui: &mut Ui,
    bill: &Bill<'_>,
    n: usize,
    held: Option<StockItemId>,
    tr: &Tr,
) -> Option<Pick> {
    let row = bill.draft.items.get(n)?;
    let qty = row
        .qty
        .as_ref()
        .map_or_else(|| tr.lit("Not read"), |q| q.value.0.normalize().to_string());
    if let Some(unit) = &row.unit {
        one_line(ui, format!("{qty} {}", unit.value));
        return None;
    }
    let unit = bill
        .lists
        .units
        .iter()
        .find(|(id, _)| Some(*id) == held)
        .map(|(_, unit)| unit.clone());
    let Some(unit) = unit else {
        one_line(ui, qty);
        return None;
    };
    if bill.edits.bill.units_checked.contains(&n) {
        one_line(ui, format!("{qty} {unit}"));
        let _ = prov(ui, ProvKind::YouConfirmed);
        return None;
    }
    one_line(ui, qty);
    let label = tr.tf("s112.unit_is", &[("unit", &unit)]);
    button(ui, &label, None, ButtonKind::Secondary)
        .clicked()
        .then_some(Pick::UnitChecked(n))
}
