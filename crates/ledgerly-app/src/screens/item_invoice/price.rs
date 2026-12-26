//! The Price Level of a sales invoice and the rates the engine gives for it (round s25, mock
//! `sales-invoice.price-level`).
//!
//! Sources, read 2026-11-29: the sales with price list page
//! (<https://help.tallysolutions.com/sales-with-price-list/>): "The Price Level appears
//! automatically as defined in the party ledger", it can be changed, and the rate and discount
//! come by price level, stock item, voucher date and quantity. The sales with standard price page
//! (<https://help.tallysolutions.com/sales-with-standard-price/>): without a price level, the
//! item's standard selling price of the voucher date.
//!
//! The screen works out no rate. A line whose rate is blank asks the engine
//! ([`ledgerly_api::Api::price_for`]) and takes its answer; a rate the engine put there is asked
//! again when the item, quantity, level or date changes, and a rate the user typed is never
//! replaced. When the engine has no rate the line is left blank (and an engine rate for an
//! earlier key is cleared, since it no longer applies). Lines are always in the item's own unit,
//! the unit the lists are kept in, so no conversion is involved. Purchase invoices and notes take
//! no level: price lists are selling rates.

use egui::Ui;
use ledgerly_api::{ListedPrice, PriceSource};
use ledgerly_core::{Date, Decimal, Outcome};
use ledgerly_model::Masters;

use super::{InvoiceKind, InvoiceMode, InvoiceRow, ItemInvoiceScreen, ListedFill, PriceKey};
use crate::AppCtx;
use crate::screens::price_levels::PriceLevels;
use crate::screens::voucher_entry::parse_entry_date;
use crate::screens::voucher_sheet as sheet;
use crate::worker::{Poll, Ticket};

/// The engine's answer for one line.
pub(super) type PriceReply = Result<Outcome<Option<ListedPrice>>, String>;

/// The invoice's party as the Price Level was taken from it (`PartySeen(None)`: no party yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PartySeen(Option<ledgerly_core::LedgerId>);

/// What the screen knows of the price levels and the rate asked of the engine.
#[derive(Default)]
pub(super) struct PriceState {
    /// The levels the price lists name.
    levels: PriceLevels,
    /// The party the Price Level was last taken from; `None` before the first frame.
    level_for: Option<PartySeen>,
    /// The call out: the line, what it asked, and the ticket.
    ticket: Option<(usize, PriceKey, Ticket<PriceReply>)>,
    /// Whether nothing is out and no line wants a rate (as of the last frame).
    settled: bool,
}

impl std::fmt::Debug for PriceState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PriceState")
            .field("levels", &self.levels)
            .field("level_for", &self.level_for)
            .field("settled", &self.settled)
            .finish_non_exhaustive()
    }
}

/// Whether the invoice takes a Price Level: a sales invoice entered by item.
fn takes_level(kind: InvoiceKind, mode: InvoiceMode) -> bool {
    let sales = match kind {
        InvoiceKind::Sales => true,
        InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => false,
    };
    sales && mode == InvoiceMode::Item
}

/// What `row` would ask the engine on `date` at `level`: its item and a quantity above zero.
fn key_of(row: &InvoiceRow, level: Option<&str>, date: Date) -> Option<PriceKey> {
    let item = row.item?;
    let qty = super::parse_decimal(&row.qty_text).ok()?;
    let billed = row.billed(qty).ok()?;
    (qty > Decimal::ZERO).then(|| PriceKey {
        item,
        qty,
        billed,
        level: level.map(str::to_owned),
        date,
    })
}

/// Whether the line still shows the rate the engine last left in it. A discount typed since
/// does not make the rate the user's ([`take`] keeps that discount).
fn untouched(row: &InvoiceRow, fill: &ListedFill) -> bool {
    row.rate_text == fill.rate_text
}

/// Whether `row` wants the engine's rate for `key`: its rate is blank, or still the engine's
/// for another key. A rate the user typed is never asked over.
fn wants(row: &InvoiceRow, key: &PriceKey) -> bool {
    let blank = row.rate_text.trim().is_empty();
    match &row.listed {
        None => blank,
        Some(fill) => fill.key != *key && (blank || untouched(row, fill)),
    }
}

/// A rate as the line shows it: as the engine holds it, with at least two decimals.
fn rate_text(rate: Decimal) -> String {
    let mut shown = rate;
    if shown.scale() < 2 {
        shown.rescale(2);
    }
    shown.to_string()
}

/// Puts the engine's `reply` for `key` in `row`.
fn take(row: &mut InvoiceRow, key: PriceKey, reply: PriceReply) {
    let engine_discount = row
        .listed
        .as_ref()
        .is_some_and(|f| f.discount_listed && row.discount_text == f.discount_text);
    // A discount the user typed stays; one the engine gave goes with its rate.
    let discount_free = row.discount_text.trim().is_empty() || engine_discount;
    let (from, refused) = match reply {
        Ok(Outcome::Value(Some(price))) => {
            row.rate_text = rate_text(price.rate.0);
            if discount_free {
                row.discount_text = price
                    .discount_percent
                    .map_or_else(String::new, |d| d.0.to_string());
            }
            (Some((price.source, price.applicable_from)), None)
        }
        Ok(Outcome::Value(None)) => (None, None),
        Ok(Outcome::Unsupported(u)) => (None, Some(u.reason)),
        Err(e) => (None, Some(e)),
    };
    if from.is_none() {
        // No rate for this key: an engine rate for an earlier one no longer applies.
        row.rate_text.clear();
        if discount_free {
            row.discount_text.clear();
        }
    }
    row.listed = Some(ListedFill {
        key,
        rate_text: row.rate_text.clone(),
        discount_text: row.discount_text.clone(),
        discount_listed: discount_free,
        from,
        refused,
    });
}

impl ItemInvoiceScreen {
    /// The Price Level the invoice's rates are asked by; `None` is Not Applicable.
    #[must_use]
    pub fn price_level(&self) -> Option<&str> {
        self.draft.price_level.as_deref()
    }

    /// Picks the Price Level (a sales invoice only; anything else takes none).
    pub fn set_price_level(&mut self, level: Option<String>) {
        if takes_level(self.draft.kind, self.draft.mode) {
            self.draft.price_level = level.filter(|l| !l.trim().is_empty());
        }
    }

    /// Sets the engine's price levels (as its answer does; for tests without a worker).
    pub fn set_price_levels(&mut self, levels: Vec<String>) {
        self.prices.levels.set(levels);
    }

    /// What the Price Level box offers: the engine's levels, then Not Applicable. Empty on
    /// anything but a sales invoice entered by item.
    #[must_use]
    pub fn price_level_offer(&self) -> Vec<String> {
        if !takes_level(self.draft.kind, self.draft.mode) {
            return Vec::new();
        }
        let mut offer = self.prices.levels.levels().to_vec();
        offer.push(crate::i18n::t("masters.field.level_none"));
        offer
    }

    /// Whether the engine has answered for every line that wants a rate (as of the last frame).
    #[must_use]
    pub fn prices_settled(&self) -> bool {
        self.prices.settled
    }

    /// The foot's line saying where each rate the engine gave came from, while the line still
    /// shows it; `None` when no line has one.
    #[must_use]
    pub fn rate_source_text(&self, _masters: &Masters) -> Option<String> {
        let tr = crate::i18n::current();
        let parts: Vec<String> = self
            .draft
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                let fill = row.listed.as_ref()?;
                let line = i.saturating_add(1).to_string();
                if row.item != Some(fill.key.item) {
                    return None;
                }
                match (&fill.from, &fill.refused) {
                    (Some((source, from)), _) if row.rate_text == fill.rate_text => {
                        let date = crate::ui::format::date(*from);
                        Some(match source {
                            PriceSource::PriceList => tr.tf(
                                "invoice.price.from_list",
                                &[
                                    ("line", &line),
                                    ("level", fill.key.level.as_deref().unwrap_or_default()),
                                    ("date", &date),
                                ],
                            ),
                            PriceSource::StandardPrice => tr.tf(
                                "invoice.price.from_standard",
                                &[("line", &line), ("date", &date)],
                            ),
                        })
                    }
                    (None, Some(reason)) if row.rate_text.trim().is_empty() => Some(tr.tf(
                        "invoice.price.refused",
                        &[("line", &line), ("reason", reason)],
                    )),
                    // A rate the user typed over the engine's, or no rate and no refusal: the
                    // line is the user's, as on any invoice without price lists.
                    (Some(_) | None, _) => None,
                }
            })
            .collect();
        (!parts.is_empty()).then(|| tr.tf("invoice.price.sources", &[("parts", &parts.join("; "))]))
    }

    /// Asks the engine for the levels and for the rate of the first line that wants one, and
    /// takes the answers. The Price Level follows the party's ledger when the party changes.
    pub(super) fn drive_prices(&mut self, ui: &Ui, ctx: &AppCtx) {
        let Some(books) = ctx.books.as_ref() else {
            self.prices.settled = true;
            return;
        };
        if !takes_level(self.draft.kind, self.draft.mode) {
            self.draft.price_level = None;
            self.prices.settled = true;
            return;
        }
        let mut busy = self.prices.levels.tick(books, ctx.api.as_ref());
        let seen = PartySeen(self.draft.party);
        if self.prices.level_for != Some(seen) {
            self.prices.level_for = Some(seen);
            self.draft.price_level = self
                .draft
                .party
                .and_then(|p| books.masters.ledgers.get(&p))
                .and_then(|l| l.party.as_ref())
                .and_then(|p| p.price_level.clone())
                .filter(|l| !l.trim().is_empty());
        }
        let date = parse_entry_date(&self.draft.date_text, self.fy).ok();
        if let Some((at, key, mut ticket)) = self.prices.ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => {
                    self.prices.ticket = Some((at, key, ticket));
                    busy = true;
                }
                Poll::Ready(reply) => self.take_price(at, key, date, reply),
                Poll::Lost => self.take_price(
                    at,
                    key,
                    date,
                    Err("the engine's worker stopped before it answered".to_owned()),
                ),
            }
        }
        if self.prices.ticket.is_none()
            && let (Some(worker), Some(date)) = (ctx.api.as_ref(), date)
        {
            let level = self.draft.price_level.clone();
            let wanted = self.draft.rows.iter().enumerate().find_map(|(i, row)| {
                key_of(row, level.as_deref(), date)
                    .filter(|key| wants(row, key))
                    .map(|key| (i, key))
            });
            if let Some((at, key)) = wanted {
                let asked = key.clone();
                let ticket = worker.run(move |api: &mut ledgerly_api::Api| {
                    super::billed::price(&asked, |qty| {
                        api.price_for(asked.item, asked.level.as_deref(), asked.date, qty)
                            .map_err(|e| e.to_string())
                    })
                });
                self.prices.ticket = Some((at, key, ticket));
                busy = true;
            }
        }
        self.prices.settled = !busy;
        if busy {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// Takes the engine's answer for line `at`, when the line still asks what was asked.
    fn take_price(&mut self, at: usize, key: PriceKey, date: Option<Date>, reply: PriceReply) {
        let level = self.draft.price_level.clone();
        let Some(row) = self.draft.rows.get_mut(at) else {
            return;
        };
        let current = date.and_then(|d| key_of(row, level.as_deref(), d));
        if current.as_ref() == Some(&key) && wants(row, &key) {
            take(row, key, reply);
        }
    }

    /// The Price Level row under the head (a sales invoice entered by item): the engine's
    /// levels or Not Applicable, with where the level came from.
    pub(super) fn draw_price_level(&mut self, ui: &mut Ui, masters: &Masters) {
        // A company with no price lists shows no box (the screen is as before); a level the
        // party's ledger names still shows.
        if !takes_level(self.draft.kind, self.draft.mode)
            || (self.prices.levels.levels().is_empty() && self.draft.price_level.is_none())
        {
            return;
        }
        let tr = crate::i18n::current();
        let none = tr.t("masters.field.level_none");
        let label = tr.t("invoice.price.level");
        let current = self.draft.price_level.clone();
        let shown = current.clone().unwrap_or_else(|| none.clone());
        let party = self.draft.party.and_then(|p| masters.ledgers.get(&p));
        let party_level = party
            .and_then(|l| l.party.as_ref())
            .and_then(|p| p.price_level.as_deref());
        let hint = match (party, current.as_deref()) {
            (Some(l), Some(level)) if party_level == Some(level) => {
                tr.tf("invoice.price.level_hint", &[("party", &l.name)])
            }
            (Some(_) | None, Some(_) | None) => tr.t("invoice.price.level_hint_plain"),
        };
        let levels = self.prices.levels.levels().to_vec();
        let mut picked: Option<Option<String>> = None;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(sheet::PAD);
            sheet::caption(ui, &label, None);
            ui.add_space(8.0);
            let combo = egui::ComboBox::from_id_salt("invoice-price-level")
                .selected_text(shown)
                .width(180.0)
                .show_ui(ui, |ui| {
                    for level in &levels {
                        if ui
                            .selectable_label(current.as_ref() == Some(level), level)
                            .clicked()
                        {
                            picked = Some(Some(level.clone()));
                        }
                    }
                    if ui.selectable_label(current.is_none(), &none).clicked() {
                        picked = Some(None);
                    }
                });
            crate::ui::a11y::name(ui, &combo.response, egui::Role::ComboBox, &label);
            ui.add_space(8.0);
            sheet::hint(ui, &hint);
        });
        if let Some(level) = picked {
            self.set_price_level(level);
        }
    }
}
