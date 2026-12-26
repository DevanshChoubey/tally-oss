//! The Order No(s) list in a delivery or receipt note's head (round s44, mock
//! `stock-note.order-nos`).
//!
//! Sources, read 2026-12-07: the delivery note page (<https://help.tallysolutions.com/delivery-note/>):
//! under Order Details, the sales order number is selected under Order No(s), otherwise the field
//! is left blank; in the Stock Item Allocation screen the Order No. is then prefilled along with
//! the stock item details. The receipt note page (<https://help.tallysolutions.com/receipt-note/>):
//! Order No(s) is selected from the List of Orders when a purchase order exists for the supplier,
//! and the stock item details are prefilled.
//!
//! The list is the party's orders the engine lists as pending (`Api::order_outstanding`), after
//! End of List. Neither page says how several orders are picked: here Enter on an order picks it,
//! and adds a line for each item the engine lists as pending on it, with its Order No. and the
//! tracking number a typed line takes; Enter on it again unpicks it, and its lines with nothing
//! typed go. End of List leaves the list for the first line. The per-line Order No. pick stays as
//! it was.
//!
//! The rate and quantity (round s111). Read 2026-12-25: "The Quantity and Rate will be filled based
//! on the purchase order number" (<https://help.tallysolutions.com/receipt-notes/>), and "The
//! quantity and rate will be filled based on the sales order number", then "Enter the Quantity
//! delivered" (<https://help.tallysolutions.com/pre-close-sales-order/>). A line filled from an
//! order, or whose Order No. is picked while its quantity and rate are blank, takes:
//!
//! - the order's **rate**, when the order has one rate for the item and no discount, which a note's
//!   line has no box for (an order number holds an item once, so it has one rate);
//! - the **quantity** when nothing of the order has moved or been pre-closed: ordered and pending
//!   are then one figure. No page says which of the two is filled once they differ, so the
//!   quantity of a part-delivered order stays to be typed; the list shows what is pending.
//!
//! Both are the engine's figures (`Api::order_terms`), and stay open to change.
//!
//! An alteration shows the orders its stored lines are against and keeps them: the engine's
//! pending list already counts the note being altered (as the invoice's head pick, round s33).

use ledgerly_api::{OrderOutstanding, OrderTerms};
use ledgerly_core::StockItemId;
use ledgerly_model::Masters;

use super::{NoteField, NoteRow, StockNoteScreen, draft};

/// The first entry of the Order No(s) list: leaves the list for the lines.
pub const END_OF_LIST: &str = "End of List";

impl StockNoteScreen {
    /// `true` when the head shows the Order No(s) list: a delivery or receipt note whose party
    /// has an order the engine lists as pending, or with an order picked.
    #[must_use]
    pub fn shows_order_nos(&self) -> bool {
        self.draft.kind.fulfils_orders() && (self.shows_order() || !self.order_nos.is_empty())
    }

    /// The orders picked under Order No(s), in the order they were picked.
    #[must_use]
    pub fn order_nos(&self) -> &[String] {
        &self.order_nos
    }

    /// What the Order No(s) list offers: End of List, then the party's orders the engine lists
    /// as pending, each once, in the engine's order.
    #[must_use]
    pub fn order_nos_offer(&self) -> Vec<String> {
        let mut out = vec![END_OF_LIST.to_owned()];
        for o in self.party_orders() {
            if !out.contains(&o.order) {
                out.push(o.order.clone());
            }
        }
        out
    }

    /// What a click on entry `j` of the list under the box that has the keyboard does: picks it,
    /// as Enter on it would.
    pub fn pick_listed(&mut self, masters: &Masters, j: usize) {
        self.pick = j;
        let at = self.focus;
        self.submit(masters, at);
    }

    /// Forgets the picked party, the orders picked for it and their lines with nothing typed.
    pub fn forget_party(&mut self) {
        for number in std::mem::take(&mut self.order_nos) {
            self.drop_untouched(&number);
        }
        self.draft.party = None;
        self.draft.keep_tail();
    }

    /// The party's lines of the engine's order outstandings still pending.
    fn party_orders(&self) -> Vec<&OrderOutstanding> {
        let (Some(party), Some((_, rows))) = (self.draft.party, self.orders.as_ref()) else {
            return Vec::new();
        };
        rows.iter()
            .filter(|o| {
                o.party == party && o.pending.0.is_sign_positive() && !o.pending.0.is_zero()
            })
            .collect()
    }

    /// Sets the engine's rate and value of the pending orders (as its answer does; for tests
    /// without a worker).
    pub fn set_order_terms(&mut self, terms: Vec<OrderTerms>) {
        self.order_terms = terms;
    }

    /// The quantity and rate texts a line of `item` against order `number` is filled with; empty
    /// where the order does not settle one (module docs).
    fn order_fill(&self, number: &str, item: StockItemId) -> (String, String) {
        let mut out = (String::new(), String::new());
        let Some(party) = self.draft.party else {
            return out;
        };
        if let Some(o) = self
            .party_orders()
            .into_iter()
            .find(|o| o.order == number && o.item == item)
            && o.pending == o.ordered
        {
            out.0 = o.pending.0.normalize().to_string();
        }
        if let Some(t) = self
            .order_terms
            .iter()
            .find(|t| t.party == party && t.order == number && t.item == item)
            && t.discount_percent.is_none_or(|d| d.0.is_zero())
            && let Some(rate) = t.rate
        {
            out.1 = rate.0.normalize().to_string();
        }
        out
    }

    /// Fills row `i` of a new note from the order it is against, when nothing is typed in its
    /// quantity and rate. An alteration keeps its lines as stored.
    pub(super) fn fill_from_order(&mut self, i: usize) {
        if self.alteration.is_some() || !self.draft.kind.fulfils_orders() {
            return;
        }
        let Some(row) = self.draft.rows.get(i) else {
            return;
        };
        let (Some(item), Some(number)) = (row.item, draft::order_of(&row.order_text)) else {
            return;
        };
        if !row.qty_text.trim().is_empty() || !row.rate_text.trim().is_empty() {
            return;
        }
        let (mut qty, rate) = self.order_fill(&number, item);
        // A second line of the item against the order: the first already has the quantity.
        let elsewhere = self.draft.rows.iter().enumerate().any(|(j, r)| {
            j != i
                && r.item == Some(item)
                && draft::order_of(&r.order_text).as_deref() == Some(number.as_str())
        });
        if elsewhere {
            qty.clear();
        }
        if let Some(row) = self.draft.rows.get_mut(i) {
            row.qty_text = qty;
            row.rate_text = rate;
        }
    }

    /// The list's labels: an order's number, whether it is picked, and each item the engine lists
    /// as pending on it with the quantity pending and the Due on date.
    pub(super) fn order_nos_labels(&self, masters: &Masters) -> Vec<String> {
        let tr = crate::i18n::current();
        self.order_nos_offer()
            .into_iter()
            .map(|number| {
                if number == END_OF_LIST {
                    return tr.lit(END_OF_LIST);
                }
                let mut label = number.clone();
                if self.order_nos.contains(&number) {
                    label.push_str(" \u{b7} ");
                    label.push_str(&tr.lit("picked"));
                }
                let items: Vec<String> = self
                    .party_orders()
                    .into_iter()
                    .filter(|o| o.order == number)
                    .map(|o| {
                        let item = masters.stock_items.get(&o.item);
                        let name = item.map_or("", |it| it.name.as_str());
                        let unit = item
                            .and_then(|it| masters.units.get(&it.unit))
                            .map_or("", |u| u.symbol.as_str());
                        let due = o.due.map_or_else(String::new, |d| {
                            format!(" \u{b7} due {}", crate::ui::format::date(d))
                        });
                        format!("{name} {} {unit} pending{due}", o.pending.0.normalize())
                    })
                    .collect();
                if !items.is_empty() {
                    label.push_str(" \u{b7} ");
                    label.push_str(&items.join("; "));
                }
                label
            })
            .collect()
    }

    /// Enter on the party: picks it, then the Order No(s) list when the head shows it, otherwise
    /// the first line. `None` when no party is picked.
    pub(super) fn after_party(&mut self, masters: &Masters) -> Option<NoteField> {
        if !self.pick_party(masters) {
            return None;
        }
        Some(if self.shows_order_nos() {
            NoteField::OrderNos
        } else {
            NoteField::Item(0)
        })
    }

    /// Enter on the list: End of List goes to the first line; an order is picked or unpicked and
    /// the list stays. `None` when there is nothing to pick.
    pub(super) fn submit_order_nos(&mut self, masters: &Masters) -> Option<NoteField> {
        let offer = self.order_nos_offer();
        let number = offer.get(self.pick)?.clone();
        if number == END_OF_LIST {
            return Some(NoteField::Item(0));
        }
        self.toggle_order_no(masters, &number);
        Some(NoteField::OrderNos)
    }

    /// Picks order `number`, adding a line for each item the engine lists as pending on it that
    /// no line holds against it yet, or unpicks it, dropping its lines with nothing typed. An
    /// alteration keeps its orders and lines.
    fn toggle_order_no(&mut self, masters: &Masters, number: &str) {
        if self.alteration.is_some() {
            return;
        }
        if let Some(at) = self.order_nos.iter().position(|n| n == number) {
            self.order_nos.remove(at);
            self.drop_untouched(number);
            self.draft.keep_tail();
            return;
        }
        self.order_nos.push(number.to_owned());
        let items: Vec<_> = self
            .party_orders()
            .into_iter()
            .filter(|o| o.order == number)
            .map(|o| o.item)
            .collect();
        for item in items {
            let held = self.draft.rows.iter().any(|r| {
                r.item == Some(item) && draft::order_of(&r.order_text).as_deref() == Some(number)
            });
            if held {
                continue;
            }
            let Some(it) = masters.stock_items.get(&item) else {
                continue;
            };
            // Before the blank row at the end.
            let at = self
                .draft
                .rows
                .iter()
                .rposition(|r| !r.is_blank())
                .map_or(0, |i| i + 1);
            self.draft.rows.insert(
                at,
                NoteRow {
                    item: Some(item),
                    item_text: it.name.clone(),
                    order_text: number.to_owned(),
                    ..NoteRow::default()
                },
            );
            // The tracking number a typed line takes.
            self.fill_own_number(at);
            self.fill_from_order(at);
        }
        self.draft.keep_tail();
    }

    /// Drops the lines against `number` that have nothing typed beyond what picking it filled.
    fn drop_untouched(&mut self, number: &str) {
        let fills: Vec<(String, String)> = self
            .draft
            .rows
            .iter()
            .map(|r| {
                r.item
                    .map_or_else(Default::default, |item| self.order_fill(number, item))
            })
            .collect();
        let mut fills = fills.into_iter();
        self.draft.rows.retain(|r| {
            let (qty, rate) = fills.next().unwrap_or_default();
            let as_filled = |text: &str, filled: &str| text.trim().is_empty() || text == filled;
            let filled_only = draft::order_of(&r.order_text).as_deref() == Some(number)
                && as_filled(&r.qty_text, &qty)
                && as_filled(&r.rate_text, &rate)
                && r.godown.is_none()
                && r.godown_text.trim().is_empty()
                && r.batch.is_none()
                && r.batch_text.trim().is_empty()
                && r.preclose_text.trim().is_empty()
                && r.more.is_empty();
            !filled_only
        });
    }

    /// The orders the stored lines of an alteration are against, each once.
    pub(super) fn stored_order_nos(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for r in &self.draft.rows {
            if let Some(n) = draft::order_of(&r.order_text)
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
        out
    }
}
