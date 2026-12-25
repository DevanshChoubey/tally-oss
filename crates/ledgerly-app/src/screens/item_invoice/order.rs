//! The Order No. of a sales or purchase invoice against an order (round s25, mock
//! `sales-invoice.against-order`).
//!
//! Sources, read 2026-11-29: the sales order page (<https://help.tallysolutions.com/sales-order-tally/>):
//! an order stays partly open until the rest is billed or closed; the Sales Order Outstandings
//! page (<https://help.tallysolutions.com/sales-order-outstandings/>) tracks what is pending.
//! When the party has orders still pending in the engine's order outstandings, the head offers
//! their Order Nos.; the one picked goes on the stock lines of the items the engine lists as
//! pending on that order ([`super::InvoiceDraft::order`]). The screen shows the engine's pending
//! quantities and works out nothing itself. A line may carry both a tracking number and an Order
//! No. when the note under the number is against that order (round s111,
//! `ledgerly_stock::order_tracking`); the engine refuses any other, and its reason is the notice
//! shown.

use egui::Ui;
use ledgerly_api::{OrderOutstanding, TrackingSide};
use ledgerly_core::{Date, Outcome};
use ledgerly_model::Masters;

use super::{InvoiceKind, InvoiceMode, ItemInvoiceScreen, OrderPick};
use crate::AppCtx;
use crate::screens::voucher_entry::parse_entry_date;
use crate::screens::voucher_sheet as sheet;
use crate::worker::{Poll, Ticket};

/// The engine's answer for one side and date.
type OrdersReply = Result<Outcome<Vec<OrderOutstanding>>, String>;

/// What the screen knows of the order outstandings.
#[derive(Default)]
pub(super) struct OrderState {
    /// The list, with the side and date it is for.
    rows: Option<((TrackingSide, Date), Vec<OrderOutstanding>)>,
    /// The call out, with the side and date it is for.
    ticket: Option<((TrackingSide, Date), Ticket<OrdersReply>)>,
}

impl std::fmt::Debug for OrderState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OrderState")
            .field("rows", &self.rows)
            .finish_non_exhaustive()
    }
}

/// The side of an invoice kind that bills an order.
fn side_of(kind: InvoiceKind) -> Option<TrackingSide> {
    match kind {
        InvoiceKind::Sales => Some(TrackingSide::Sales),
        InvoiceKind::Purchase => Some(TrackingSide::Purchase),
        InvoiceKind::CreditNote | InvoiceKind::DebitNote => None,
    }
}

/// What the box shows when the invoice bills no order.
const NOT_APPLICABLE: &str = "Not Applicable";

impl ItemInvoiceScreen {
    /// Sets the engine's order outstandings of the invoice's side as on `date` (as its answer
    /// does; for tests without a worker).
    pub fn set_order_outstanding(&mut self, date: Date, rows: Vec<OrderOutstanding>) {
        if let Some(side) = side_of(self.draft.kind) {
            self.order.rows = Some(((side, date), rows));
        }
    }

    /// The party's lines of the engine's order outstandings still pending.
    fn order_lines(&self) -> Vec<&OrderOutstanding> {
        let (Some(party), Some((_, rows))) = (self.draft.party, self.order.rows.as_ref()) else {
            return Vec::new();
        };
        rows.iter()
            .filter(|o| {
                o.party == party && o.pending.0.is_sign_positive() && !o.pending.0.is_zero()
            })
            .collect()
    }

    /// The Order Nos. of the party's orders still pending, each once, as the engine lists them.
    #[must_use]
    pub fn order_choices(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for o in self.order_lines() {
            if !out.contains(&o.order) {
                out.push(o.order.clone());
            }
        }
        out
    }

    /// Picks `number` as the order the invoice bills, or none. The lines of the items the engine
    /// lists as pending on it carry the Order No.; an Order No. the list does not hold is not
    /// picked.
    ///
    /// An alteration keeps the stored Order No. (round s33): the engine's pending list already
    /// counts the invoice being altered, so the items it lists for the order would leave out the
    /// ones this invoice billed in full, and their lines would lose the Order No.
    pub fn set_order(&mut self, number: Option<String>) {
        if self.alteration.is_some() {
            return;
        }
        self.draft.order = number.and_then(|number| {
            let items: Vec<_> = self
                .order_lines()
                .into_iter()
                .filter(|o| o.order == number)
                .map(|o| o.item)
                .collect();
            (!items.is_empty()).then_some(OrderPick { number, items })
        });
    }

    /// Asks the engine for the order outstandings of an item sale or purchase as on its date.
    pub(super) fn drive_order(&mut self, ui: &Ui, ctx: &AppCtx) {
        if let Some((key, mut ticket)) = self.order.ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => {
                    self.order.ticket = Some((key, ticket));
                    crate::ui::skeleton::poll_repaint(ui.ctx());
                }
                Poll::Ready(reply) => {
                    // No list offers no order; nothing is shown as a figure.
                    let rows = match reply {
                        Ok(Outcome::Value(rows)) => rows,
                        Ok(Outcome::Unsupported(_)) | Err(_) => Vec::new(),
                    };
                    self.order.rows = Some((key, rows));
                    ui.ctx().request_repaint();
                }
                Poll::Lost => self.order.rows = Some((key, Vec::new())),
            }
        }
        let Some(side) = side_of(self.draft.kind) else {
            return;
        };
        if self.draft.mode != InvoiceMode::Item || self.order.ticket.is_some() {
            return;
        }
        let (Some(worker), Ok(date)) = (
            ctx.api.as_ref(),
            parse_entry_date(&self.draft.date_text, self.fy),
        ) else {
            return;
        };
        let key = (side, date);
        if self.order.rows.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let ticket = worker.run(move |api: &mut ledgerly_api::Api| {
            api.order_outstanding(side, date).map_err(|e| e.to_string())
        });
        self.order.ticket = Some((key, ticket));
        ui.ctx().request_repaint();
    }

    /// The hint beside the picked order: each item the engine lists as pending on it, with the
    /// quantity pending and the Due on date.
    fn order_hint(&self, masters: &Masters, number: &str) -> String {
        self.order_lines()
            .into_iter()
            .filter(|o| o.order == number)
            .map(|o| {
                let item = masters.stock_items.get(&o.item);
                let name = item.map_or("", |it| it.name.as_str());
                let unit = item
                    .and_then(|it| masters.units.get(&it.unit))
                    .map_or("", |u| u.symbol.as_str());
                let due = o.due.map_or_else(String::new, |d| {
                    format!(", due {}", crate::ui::format::date(d))
                });
                format!(
                    "{name}: {} {unit} pending on {}{due}",
                    o.pending.0.normalize(),
                    o.order
                )
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// The Order No. row under the head, when the party has orders pending or one is picked.
    pub(super) fn draw_order(&mut self, ui: &mut Ui, masters: &Masters) {
        if self.draft.mode != InvoiceMode::Item || side_of(self.draft.kind).is_none() {
            return;
        }
        let choices = self.order_choices();
        if choices.is_empty() && self.draft.order.is_none() {
            return;
        }
        let tr = crate::i18n::current();
        let picked_number = self.draft.order.as_ref().map(|p| p.number.clone());
        let shown = picked_number
            .clone()
            .unwrap_or_else(|| tr.lit(NOT_APPLICABLE));
        let mut picked: Option<Option<String>> = None;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(sheet::PAD);
            sheet::caption(ui, &tr.lit("Order No."), None);
            ui.add_space(8.0);
            let combo = egui::ComboBox::from_id_salt("invoice-order")
                .selected_text(shown)
                .width(180.0)
                .show_ui(ui, |ui| {
                    for number in &choices {
                        if ui
                            .selectable_label(picked_number.as_ref() == Some(number), number)
                            .clicked()
                        {
                            picked = Some(Some(number.clone()));
                        }
                    }
                    if ui
                        .selectable_label(picked_number.is_none(), tr.lit(NOT_APPLICABLE))
                        .clicked()
                    {
                        picked = Some(None);
                    }
                });
            crate::ui::a11y::name(
                ui,
                &combo.response,
                egui::Role::ComboBox,
                &tr.lit("Order No."),
            );
            if let Some(number) = picked_number.as_deref() {
                let hint = self.order_hint(masters, number);
                if !hint.is_empty() {
                    ui.add_space(8.0);
                    sheet::hint(ui, &hint);
                }
            }
        });
        if let Some(number) = picked {
            self.set_order(number);
        }
    }
}
