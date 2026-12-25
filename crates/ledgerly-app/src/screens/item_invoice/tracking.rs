//! The Tracking No. of a sales or purchase invoice against a delivery or receipt note (round s25,
//! mock `sales-invoice.tracking`).
//!
//! Source: the delivery note page (<https://help.tallysolutions.com/delivery-note/>, read
//! 2026-11-29): an invoice and a delivery note with the same tracking number are linked, and the
//! stock moved with the note; the receipt note page says the same of a purchase. When the party
//! has numbers still pending in the engine's bills pending list, the head offers them; the one
//! picked goes on the stock lines of the invoice ([`super::InvoiceDraft::tracking`]), which then
//! move no stock. The screen shows the engine's pending quantity and works out nothing itself.
//!
//! Round s111: an invoice may bill a note and more. The receipt note page
//! (<https://help.tallysolutions.com/receipt-notes/>, read 2026-12-25) picks the Tracking No. in
//! each line's Item Allocations and says "Update the Quantity and Rate, if required" and "If it is
//! partially closed, the details appear in the Purchase Bill Pending report". So with a number
//! picked and more than one line typed, each line has a tick: ticked, it is under the number;
//! cleared ([`super::InvoiceRow::off_note`]), it carries none and moves its own stock. A quantity
//! beyond the note's is a second line of the item with its tick cleared.
//!
//! A debit note offers the numbers of which more is billed than was kept, which is what a
//! rejection out after the bill leaves (`ledgerly_stock::tracking` has the source).

use egui::Ui;
use ledgerly_api::{TrackingPending, TrackingSide};
use ledgerly_core::{Date, Outcome};
use ledgerly_model::Masters;

use super::{InvoiceKind, InvoiceMode, ItemInvoiceScreen};
use crate::AppCtx;
use crate::screens::voucher_entry::parse_entry_date;
use crate::screens::voucher_sheet as sheet;
use crate::worker::{Poll, Ticket};

/// The engine's answer for one side and date.
type PendingReply = Result<Outcome<Vec<TrackingPending>>, String>;

/// What the screen knows of the bills pending list.
#[derive(Default)]
pub(super) struct TrackingState {
    /// The list, with the side and date it is for.
    rows: Option<((TrackingSide, Date), Vec<TrackingPending>)>,
    /// The call out, with the side and date it is for.
    ticket: Option<((TrackingSide, Date), Ticket<PendingReply>)>,
}

impl std::fmt::Debug for TrackingState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrackingState")
            .field("rows", &self.rows)
            .finish_non_exhaustive()
    }
}

/// The side of an invoice kind that carries a tracking number.
fn side_of(kind: InvoiceKind) -> Option<TrackingSide> {
    match kind {
        InvoiceKind::Sales => Some(TrackingSide::Sales),
        InvoiceKind::Purchase | InvoiceKind::DebitNote => Some(TrackingSide::Purchase),
        InvoiceKind::CreditNote => None,
    }
}

/// What the box shows when the invoice bills no note.
const NOT_APPLICABLE: &str = "Not Applicable";

impl ItemInvoiceScreen {
    /// Sets the engine's bills pending list of the invoice's side as on `date` (as its answer
    /// does; for tests without a worker).
    pub fn set_tracking_pending(&mut self, date: Date, rows: Vec<TrackingPending>) {
        if let Some(side) = side_of(self.draft.kind) {
            self.tracking.rows = Some(((side, date), rows));
        }
    }

    /// The party's tracking numbers still pending, from the engine's list.
    #[must_use]
    pub fn tracking_choices(&self) -> Vec<&TrackingPending> {
        let (Some(party), Some((_, rows))) = (self.draft.party, self.tracking.rows.as_ref()) else {
            return Vec::new();
        };
        let debit = self.draft.kind == InvoiceKind::DebitNote;
        rows.iter()
            .filter(|p| p.party == party && !p.pending.0.is_zero())
            .filter(|p| !debit || (p.pending.0.is_sign_negative() && !p.noted.0.is_zero()))
            .collect()
    }

    /// Picks `number` as the invoice's tracking number, or none.
    pub fn set_tracking(&mut self, number: Option<String>) {
        self.draft.tracking = number;
    }

    /// Whether stock line `i` is under the invoice's tracking number, when it has one.
    #[must_use]
    pub fn line_is_under_note(&self, i: usize) -> bool {
        self.draft.tracking.is_some()
            && self
                .draft
                .rows
                .get(i)
                .is_some_and(|r| !r.is_blank() && !r.off_note)
    }

    /// Puts stock line `i` under the invoice's tracking number, or takes it off.
    pub fn set_line_under_note(&mut self, i: usize, under: bool) {
        if let Some(row) = self.draft.rows.get_mut(i) {
            row.off_note = !under;
        }
    }

    /// Asks the engine for the bills pending list of an item sale or purchase as on its date.
    pub(super) fn drive_tracking(&mut self, ui: &Ui, ctx: &AppCtx) {
        if let Some((key, mut ticket)) = self.tracking.ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => {
                    self.tracking.ticket = Some((key, ticket));
                    crate::ui::skeleton::poll_repaint(ui.ctx());
                }
                Poll::Ready(reply) => {
                    let rows = match reply {
                        Ok(Outcome::Value(rows)) => rows,
                        Ok(Outcome::Unsupported(_)) | Err(_) => Vec::new(),
                    };
                    self.tracking.rows = Some((key, rows));
                }
                Poll::Lost => self.tracking.rows = Some((key, Vec::new())),
            }
        }
        let Some(side) = side_of(self.draft.kind) else {
            return;
        };
        if self.draft.mode != InvoiceMode::Item || self.tracking.ticket.is_some() {
            return;
        }
        let (Some(worker), Ok(date)) = (
            ctx.api.as_ref(),
            parse_entry_date(&self.draft.date_text, self.fy),
        ) else {
            return;
        };
        let key = (side, date);
        if self.tracking.rows.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let ticket = worker.run(move |api: &mut ledgerly_api::Api| {
            api.tracking_pending(side, date).map_err(|e| e.to_string())
        });
        self.tracking.ticket = Some((key, ticket));
        ui.ctx().request_repaint();
    }

    /// Each of the party's numbers pending with the hint shown beside it once picked.
    fn tracking_hints(&self, masters: &Masters) -> Vec<(String, String)> {
        let tr = crate::i18n::current();
        self
            .tracking_choices()
            .into_iter()
            .map(|p| {
                let unit = masters
                    .stock_items
                    .get(&p.item)
                    .and_then(|it| masters.units.get(&it.unit))
                    .map_or("", |u| u.symbol.as_str());
                if self.draft.kind == InvoiceKind::DebitNote {
                    let qty = format!("{} {unit}", p.pending.0.abs().normalize());
                    return (
                        p.tracking.clone(),
                        tr.tf(
                            "s111.debit_note_hint",
                            &[("qty", qty.trim_end()), ("number", &p.tracking)],
                        ),
                    );
                }
                let moved = match self.draft.kind {
                    InvoiceKind::Sales => "delivered",
                    InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => {
                        "received"
                    }
                };
                (
                    p.tracking.clone(),
                    format!(
                        "{} {unit} {moved} on {}, not yet billed \u{b7} the stock moved with the note",
                        p.pending.0.normalize(),
                        p.tracking
                    ),
                )
            })
            .collect()
    }

    /// The Tracking No. row under the head, when the party has numbers pending or one is picked.
    pub(super) fn draw_tracking(&mut self, ui: &mut Ui, masters: &Masters) {
        if self.draft.mode != InvoiceMode::Item || side_of(self.draft.kind).is_none() {
            return;
        }
        let choices = self.tracking_hints(masters);
        if (choices.is_empty() || self.draft.customer_debit()) && self.draft.tracking.is_none() {
            return;
        }
        let tr = crate::i18n::current();
        let shown = self
            .draft
            .tracking
            .clone()
            .unwrap_or_else(|| NOT_APPLICABLE.to_owned());
        let mut picked: Option<Option<String>> = None;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(sheet::PAD);
            sheet::caption(ui, &tr.lit("Tracking No."), None);
            ui.add_space(8.0);
            let combo = egui::ComboBox::from_id_salt("invoice-tracking")
                .selected_text(shown.clone())
                .width(180.0)
                .show_ui(ui, |ui| {
                    for (number, _) in &choices {
                        if ui
                            .selectable_label(self.draft.tracking.as_ref() == Some(number), number)
                            .clicked()
                        {
                            picked = Some(Some(number.clone()));
                        }
                    }
                    if ui
                        .selectable_label(self.draft.tracking.is_none(), tr.lit(NOT_APPLICABLE))
                        .clicked()
                    {
                        picked = Some(None);
                    }
                });
            crate::ui::a11y::name(
                ui,
                &combo.response,
                egui::Role::ComboBox,
                &tr.lit("Tracking No."),
            );
            if let Some((_, hint)) = self
                .draft
                .tracking
                .as_ref()
                .and_then(|n| choices.iter().find(|(c, _)| c == n))
            {
                ui.add_space(8.0);
                sheet::hint(ui, hint);
            }
        });
        if let Some(number) = picked {
            self.set_tracking(number);
        }
        self.draw_lines_under_note(ui);
    }

    /// A tick for each stock line, when the invoice has a tracking number and more than one line,
    /// or a line already off it.
    fn draw_lines_under_note(&mut self, ui: &mut Ui) {
        let typed: Vec<usize> = self
            .draft
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.is_blank())
            .map(|(i, _)| i)
            .collect();
        let any_off = self.draft.rows.iter().any(|r| r.off_note);
        if self.draft.tracking.is_none() || (typed.len() < 2 && !any_off) {
            return;
        }
        let tr = crate::i18n::current();
        let caption = tr.t("s111.lines_under_note");
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(sheet::PAD);
            sheet::caption(ui, &caption, None);
            ui.add_space(8.0);
            for i in typed {
                let Some(row) = self.draft.rows.get_mut(i) else {
                    continue;
                };
                let label = format!(
                    "{}. {} {}",
                    i.saturating_add(1),
                    row.item_text.trim(),
                    row.qty_text.trim()
                );
                let mut under = !row.off_note;
                let response = ui.checkbox(&mut under, label.trim_end());
                crate::ui::a11y::name(
                    ui,
                    &response,
                    egui::Role::CheckBox,
                    &format!("{caption}: {label}"),
                );
                row.off_note = !under;
            }
        });
        if any_off {
            ui.horizontal(|ui| {
                ui.add_space(sheet::PAD);
                sheet::hint(ui, &tr.t("s111.line_off_note"));
            });
        }
    }
}
