//! Stock Item Allocations: the godown split of one stock line (round s25).
//!
//! # What the accounting product documents (read 2026-11-29)
//!
//! * Without more godowns all stock sits in the default godown, Main Location, and voucher entry
//!   shows no godown list (godowns FAQ,
//!   <https://help.tallysolutions.com/tally-prime/godowns-locations/godowns-locations-faq-tally/>).
//!   So a company with one godown keeps the line as it is and the whole quantity goes there.
//! * With more godowns, Enter on the stock item of a sales or purchase line opens the Stock Item
//!   Allocations screen: choose the godown and enter the quantity, then Ctrl+A
//!   (<https://help.tallysolutions.com/tally/inventory-storage-using-godowns-locations-tally/>).
//!   Several godowns can be chosen for one item, each with its quantity, and End of List (Enter
//!   on the first blank field) accepts the allocations and goes back to the invoice (the same
//!   FAQ). The quantities and amounts of the allocations are the line's.
//!
//! # What Ledgerly does
//!
//! * The panel has one row per godown: Godown and Quantity. Enter on a blank godown closes it,
//!   the line's quantity becomes the sum of the rows (exact decimal arithmetic on what was typed)
//!   and the keyboard goes on to the rate.
//! * The line keeps one rate. An allocation's amount is its quantity x the line rate less the
//!   line discount, which must come to whole paise; a line amount typed by hand is not split
//!   across godowns, because no source gives a rule for splitting it (refused, not guessed).
//! * Nothing here defaults a godown when the company has several: a line with no allocation is
//!   refused with "choose a godown".

use super::draft::InvoiceRow;
use super::{InvoiceError, parse_decimal};
use ledgerly_core::{
    Decimal, GodownId, MoneyError, Paise, Qty, RoundingRule, round_rupees_to_paise,
};
use ledgerly_model::{GodownAllocation, Masters};

/// One godown row of a line's allocations, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AllocRow {
    /// The godown, once picked.
    pub godown: Option<GodownId>,
    /// The text in the godown field (the query, or the picked godown's name).
    pub godown_text: String,
    /// Quantity in the item's unit.
    pub qty_text: String,
}

impl AllocRow {
    /// `true` when nothing is typed in the row.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.godown.is_none()
            && self.godown_text.trim().is_empty()
            && self.qty_text.trim().is_empty()
    }
}

/// Which box of an allocation row has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocColumn {
    /// The godown.
    Godown,
    /// The quantity.
    Qty,
}

/// The open Stock Item Allocations panel: the line it belongs to and where the keyboard is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocPanel {
    /// The stock line (0-based).
    pub line: usize,
    /// The allocation row (0-based).
    pub row: usize,
    /// The box in that row.
    pub column: AllocColumn,
    /// The highlighted entry of the godown list.
    pub pick: usize,
}

/// `true` when the company has more than one godown, so a stock line asks for its godowns.
#[must_use]
pub fn asks_godowns(masters: &Masters) -> bool {
    masters.godowns.len() > 1
}

/// A godown offered by the list: its id and name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GodownHit {
    /// The godown.
    pub id: GodownId,
    /// Its name.
    pub name: String,
}

/// Godowns whose name contains `query` (case-insensitive), names starting with it first, then by
/// name. An empty query lists every godown.
#[must_use]
pub fn search_godowns(masters: &Masters, query: &str) -> Vec<GodownHit> {
    let q = query.trim().to_lowercase();
    let mut found: Vec<(bool, String, GodownHit)> = masters
        .godowns
        .values()
        .filter_map(|g| {
            let lower = g.name.to_lowercase();
            if q.is_empty() || lower.contains(&q) {
                Some((
                    !lower.starts_with(&q),
                    lower,
                    GodownHit {
                        id: g.id,
                        name: g.name.clone(),
                    },
                ))
            } else {
                None
            }
        })
        .collect();
    found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    found.into_iter().map(|(_, _, hit)| hit).collect()
}

/// The sum of the typed allocation quantities, or what is wrong with them.
///
/// # Errors
/// A reason in words when a row has no godown, no quantity, a quantity that is not a number or
/// is zero.
pub(super) fn allocated_qty(
    masters: &Masters,
    rows: &[AllocRow],
) -> Result<Option<Decimal>, String> {
    let mut sum: Option<Decimal> = None;
    for (n, row) in rows.iter().enumerate().filter(|(_, r)| !r.is_blank()) {
        let at = n.saturating_add(1);
        if !row.godown.is_some_and(|g| masters.godowns.contains_key(&g)) {
            return Err(format!("godown row {at}: choose a godown"));
        }
        if row.qty_text.trim().is_empty() {
            return Err(format!("godown row {at}: quantity is missing"));
        }
        let qty = parse_decimal(&row.qty_text).map_err(|e| format!("godown row {at}: {e}"))?;
        if qty.is_zero() {
            return Err(format!("godown row {at}: quantity must be more than zero"));
        }
        sum = Some(
            sum.unwrap_or(Decimal::ZERO)
                .checked_add(qty)
                .ok_or_else(|| "quantity overflow".to_owned())?,
        );
    }
    Ok(sum)
}

/// The godown allocations of a stock line whose quantity is `qty` and amount `amount`.
///
/// One godown: the whole line goes there. None: no allocation (the store refuses it on save, as
/// before). Several: the typed rows, each worth its quantity x `rate` less `discount` percent.
///
/// # Errors
/// [`InvoiceError::Line`] when a company with several godowns has no allocation on the line,
/// when the rows do not add up to the line quantity, when a typed line amount would have to be
/// split, or when an allocation's amount is not whole paise.
pub(super) fn line_allocations(
    masters: &Masters,
    row: &InvoiceRow,
    line: usize,
    qty: Decimal,
    rate: Decimal,
    discount: Decimal,
    amount: Paise,
) -> Result<Vec<GodownAllocation>, InvoiceError> {
    let bad = |reason: String| InvoiceError::Line { line, reason };
    if !asks_godowns(masters) {
        return Ok(masters
            .godowns
            .keys()
            .next()
            .map(|&godown| GodownAllocation {
                godown,
                batch: None,
                qty: Qty(qty),
                amount,
            })
            .into_iter()
            .collect());
    }
    let typed: Vec<&AllocRow> = row.allocations.iter().filter(|r| !r.is_blank()).collect();
    let Some(sum) = allocated_qty(masters, &row.allocations).map_err(&bad)? else {
        return Err(bad(
            "choose a godown: press Enter on the item to open Stock Item Allocations".to_owned(),
        ));
    };
    if sum != qty {
        return Err(bad(format!(
            "the godown quantities add up to {sum} but the line quantity is {qty}"
        )));
    }
    let mut out = Vec::with_capacity(typed.len());
    for alloc in &typed {
        let godown = alloc
            .godown
            .ok_or_else(|| bad("choose a godown".to_owned()))?;
        let part = parse_decimal(&alloc.qty_text).map_err(&bad)?;
        let part_amount = if typed.len() == 1 {
            amount
        } else {
            if !row.amount_text.trim().is_empty() {
                return Err(bad(
                    "a typed line amount cannot be split across godowns; clear it, or enter one line per godown"
                        .to_owned(),
                ));
            }
            let exact = Decimal::ONE_HUNDRED
                .checked_sub(discount)
                .and_then(|factor| part.checked_mul(rate)?.checked_mul(factor))
                .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))
                .ok_or(InvoiceError::Money(MoneyError::Overflow))?;
            if exact.normalize().scale() > 2 {
                return Err(bad(format!(
                    "{part} x the rate gives a fraction of a paisa in one godown; enter one line per godown with its own amount"
                )));
            }
            round_rupees_to_paise(exact, RoundingRule::HalfUpToPaise)?
        };
        out.push(GodownAllocation {
            godown,
            batch: None,
            qty: Qty(part),
            amount: part_amount,
        });
    }
    let mut total = Paise::ZERO;
    for a in &out {
        total = total.checked_add(a.amount)?;
    }
    if total != amount {
        return Err(bad(format!(
            "the godown amounts add up to {} paise but the line amount is {} paise",
            total.get(),
            amount.get()
        )));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// The panel on the screen
// ---------------------------------------------------------------------------------------------

use super::{Field, ItemInvoiceScreen, Step};
use crate::screens::voucher_sheet::{self as sheet, InputSpec, Look};
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_META, border_width, shadow_2};
use crate::ui::keycap::keycap;
use crate::ui::{bold_font, kind, para_text, tokens};
use egui::{Area, Frame, Id, Key, Margin, Order, RichText, Stroke, Ui, pos2};

impl ItemInvoiceScreen {
    /// The open Stock Item Allocations panel, if any.
    #[must_use]
    pub fn allocating(&self) -> Option<AllocPanel> {
        self.alloc
    }

    /// Opens the panel for stock line `line` when the company has more than one godown; else the
    /// keyboard goes on as before.
    pub(super) fn open_allocation(&mut self, masters: &Masters, line: usize) -> Step {
        if !asks_godowns(masters) {
            return Step::Next;
        }
        let Some(row) = self.draft.rows.get_mut(line) else {
            return Step::Stay;
        };
        if row.allocations.last().is_none_or(|r| !r.is_blank()) {
            row.allocations.push(AllocRow::default());
        }
        self.alloc = Some(AllocPanel {
            line,
            row: 0,
            column: AllocColumn::Godown,
            pick: 0,
        });
        self.focus_pending = true;
        Step::Stay
    }

    /// Enter in the panel: picks the godown, takes the quantity, or ends the list on a blank
    /// godown. Returns where the invoice's keyboard goes when the panel closes.
    pub(super) fn submit_alloc(&mut self, masters: &Masters) -> Step {
        let Some(panel) = self.alloc else {
            return Step::Stay;
        };
        let Some(row) = self.draft.rows.get_mut(panel.line) else {
            self.alloc = None;
            return Step::Stay;
        };
        let Some(alloc) = row.allocations.get(panel.row).cloned() else {
            self.alloc = None;
            return Step::Stay;
        };
        match panel.column {
            AllocColumn::Godown if alloc.is_blank() => self.alloc_end_of_list(masters, panel),
            AllocColumn::Godown => {
                let picked = alloc
                    .godown
                    .filter(|g| {
                        masters
                            .godowns
                            .get(g)
                            .is_some_and(|m| m.name == alloc.godown_text)
                    })
                    .map(|id| GodownHit {
                        id,
                        name: alloc.godown_text.clone(),
                    })
                    .or_else(|| {
                        search_godowns(masters, &alloc.godown_text)
                            .into_iter()
                            .nth(panel.pick)
                    });
                let Some(hit) = picked else {
                    self.fail("No godown matches; create it on the masters screen.".to_owned());
                    return Step::Stay;
                };
                if let Some(a) = row.allocations.get_mut(panel.row) {
                    a.godown = Some(hit.id);
                    a.godown_text = hit.name;
                }
                self.alloc = Some(AllocPanel {
                    column: AllocColumn::Qty,
                    pick: 0,
                    ..panel
                });
                self.focus_pending = true;
                Step::Stay
            }
            AllocColumn::Qty => {
                if let Err(e) = parse_decimal(&alloc.qty_text) {
                    self.fail(format!("Quantity: {e}."));
                    return Step::Stay;
                }
                let next = panel.row.saturating_add(1);
                if next >= row.allocations.len() {
                    row.allocations.push(AllocRow::default());
                }
                self.alloc = Some(AllocPanel {
                    row: next,
                    column: AllocColumn::Godown,
                    pick: 0,
                    ..panel
                });
                self.focus_pending = true;
                Step::Stay
            }
        }
    }

    /// Enter on a blank godown (End of List): the line's quantity becomes the sum of the rows and
    /// the keyboard goes on to the rate, or the screen says what is wrong.
    fn alloc_end_of_list(&mut self, masters: &Masters, panel: AllocPanel) -> Step {
        let Some(row) = self.draft.rows.get_mut(panel.line) else {
            self.alloc = None;
            return Step::Stay;
        };
        match allocated_qty(masters, &row.allocations) {
            Err(reason) => {
                self.fail(format!("Line {}: {reason}.", panel.line.saturating_add(1)));
                Step::Stay
            }
            Ok(None) => {
                self.fail("Choose at least one godown, or press Esc.".to_owned());
                Step::Stay
            }
            Ok(Some(sum)) => {
                row.allocations.retain(|r| !r.is_blank());
                row.qty_text = sum.normalize().to_string();
                self.alloc = None;
                Step::Goto(Field::Rate(panel.line))
            }
        }
    }

    /// Esc in the panel: closes it and keeps what was typed; the keyboard goes back to the item.
    pub(super) fn close_alloc(&mut self) {
        if let Some(panel) = self.alloc.take() {
            self.move_to(Field::Item(panel.line));
        }
    }

    /// Typing in the godown box un-picks the godown.
    fn alloc_typed_godown(&mut self, panel: AllocPanel) {
        if let Some(a) = self
            .draft
            .rows
            .get_mut(panel.line)
            .and_then(|r| r.allocations.get_mut(panel.row))
        {
            a.godown = None;
        }
        self.alloc = Some(AllocPanel { pick: 0, ..panel });
    }

    /// Draws the panel over the sheet and takes its keys. Nothing else on the screen takes keys
    /// while it is open (`draw` checks [`ItemInvoiceScreen::allocating`]).
    pub(super) fn draw_allocation(&mut self, ui: &Ui, masters: &Masters) {
        let Some(panel) = self.alloc else {
            return;
        };
        let tr = &crate::i18n::current();
        let item = self
            .draft
            .rows
            .get(panel.line)
            .and_then(|r| r.item)
            .and_then(|id| masters.stock_items.get(&id));
        let item_name = item.map_or_else(String::new, |i| i.name.clone());
        let unit = item
            .and_then(|i| masters.units.get(&i.unit))
            .map_or_else(String::new, |u| u.symbol.clone());
        let anchor = self.shown.sheet.map_or(pos2(320.0, 220.0), |s| {
            pos2(s.right() - 520.0, s.top() + 150.0)
        });
        let hits = self.alloc_hits(masters, panel);
        self.alloc_arrows(ui, panel, hits.len());
        let panel = self.alloc.unwrap_or(panel);
        let want_focus = std::mem::take(&mut self.focus_pending);
        let base = Id::unique("stock-item-allocations");
        let mut events = GridEvents::default();
        let tok = tokens(ui);
        let look = kind(ui);
        Area::new(base)
            .order(Order::Foreground)
            .fade_in(false)
            .fixed_pos(anchor)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::new()
                    .fill(tok.surface)
                    .stroke(Stroke::new(border_width(look), tok.border_strong))
                    .corner_radius(RADIUS_M)
                    .shadow(shadow_2(look))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(480.0);
                        alloc_heading(ui, &item_name);
                        ui.label(para_text(
                            &tr.t("invoice.alloc.help"),
                            TEXT_META,
                            tok.text_2,
                        ));
                        ui.add_space(8.0);
                        egui::Grid::new(base.with("grid"))
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                ui.label(para_text(&tr.lit("Godown"), TEXT_META, tok.text_2));
                                ui.label(para_text(
                                    &format!("{} ({unit})", tr.lit("Quantity")),
                                    TEXT_META,
                                    tok.text_2,
                                ));
                                ui.end_row();
                                self.alloc_rows(ui, base, panel, want_focus, &mut events);
                            });
                        ui.add_space(6.0);
                        ui.label(para_text(&tr.t("invoice.alloc.end"), TEXT_META, tok.text_3));
                    });
            });
        self.alloc_settle(ui, masters, panel, base, &hits, events);
    }

    /// The godowns the list offers for the row being typed (none while the quantity is typed).
    fn alloc_hits(&self, masters: &Masters, panel: AllocPanel) -> Vec<GodownHit> {
        match panel.column {
            AllocColumn::Godown => self
                .draft
                .rows
                .get(panel.line)
                .and_then(|r| r.allocations.get(panel.row))
                .filter(|a| a.godown.is_none())
                .map_or_else(Vec::new, |a| search_godowns(masters, &a.godown_text)),
            AllocColumn::Qty => Vec::new(),
        }
    }

    /// Up and Down move the highlight in the godown list.
    fn alloc_arrows(&mut self, ui: &Ui, panel: AllocPanel, hits: usize) {
        let (down, up) = ui.ctx().input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
            )
        });
        if down || up {
            let last = hits.saturating_sub(1);
            let pick = if down {
                panel.pick.saturating_add(1).min(last)
            } else {
                panel.pick.saturating_sub(1)
            };
            self.alloc = Some(AllocPanel { pick, ..panel });
        }
    }

    /// The input rows of the panel, one per allocation.
    fn alloc_rows(
        &mut self,
        ui: &mut Ui,
        base: Id,
        panel: AllocPanel,
        want_focus: bool,
        events: &mut GridEvents,
    ) {
        let rows_len = self
            .draft
            .rows
            .get(panel.line)
            .map_or(0, |r| r.allocations.len());
        for n in 0..rows_len {
            let Some(alloc) = self
                .draft
                .rows
                .get_mut(panel.line)
                .and_then(|r| r.allocations.get_mut(n))
            else {
                continue;
            };
            let godown = alloc_input(ui, base.with(("godown", n)), &mut alloc.godown_text, false);
            crate::ui::a11y::name(
                ui,
                &godown,
                egui::Role::TextInput,
                &format!("Godown {}", n.saturating_add(1)),
            );
            let qty = alloc_input(ui, base.with(("qty", n)), &mut alloc.qty_text, true);
            crate::ui::a11y::name(
                ui,
                &qty,
                egui::Role::TextInput,
                &format!("Quantity {}", n.saturating_add(1)),
            );
            let here = n == panel.row;
            if want_focus && here {
                match panel.column {
                    AllocColumn::Godown => godown.request_focus(),
                    AllocColumn::Qty => qty.request_focus(),
                }
            }
            if here && panel.column == AllocColumn::Godown {
                events.godown_rect = Some(godown.rect);
            }
            events.typed_godown |= godown.changed();
            if godown.gained_focus() {
                events.focus_to = Some((n, AllocColumn::Godown));
            }
            if qty.gained_focus() {
                events.focus_to = Some((n, AllocColumn::Qty));
            }
            let enter = ui.ctx().input(|i| i.key_pressed(Key::Enter));
            if (godown.lost_focus() || qty.lost_focus()) && enter {
                events.submit = true;
            }
            ui.end_row();
        }
    }

    /// Applies what happened in the panel this frame: focus moves, the godown list, Esc and Enter.
    fn alloc_settle(
        &mut self,
        ui: &Ui,
        masters: &Masters,
        panel: AllocPanel,
        base: Id,
        hits: &[GodownHit],
        mut events: GridEvents,
    ) {
        let tr = &crate::i18n::current();
        if let Some((row, column)) = events.focus_to {
            self.alloc = Some(AllocPanel {
                row,
                column,
                ..panel
            });
        }
        if events.typed_godown
            && let Some(open) = self.alloc
        {
            self.alloc_typed_godown(open);
        }
        if let (Some(rect), false) = (events.godown_rect, hits.is_empty()) {
            let labels: Vec<String> = hits.iter().map(|h| h.name.clone()).collect();
            let pick = self.alloc.map_or(0, |open| open.pick);
            let (_, clicked) = sheet::type_ahead(
                ui,
                base.with("list"),
                rect,
                &tr.lit("Godowns"),
                &labels,
                pick,
            );
            if let (Some(j), Some(open)) = (clicked, self.alloc) {
                self.alloc = Some(AllocPanel { pick: j, ..open });
                events.submit = true;
            }
        }
        if ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.close_alloc();
            return;
        }
        if events.submit {
            self.notice = None;
            if let Step::Goto(field) = self.submit_alloc(masters) {
                self.move_to(field);
            }
        }
        ui.ctx().request_repaint();
    }
}

/// What the panel's rows reported this frame.
#[derive(Default)]
struct GridEvents {
    submit: bool,
    typed_godown: bool,
    focus_to: Option<(usize, AllocColumn)>,
    godown_rect: Option<egui::Rect>,
}

/// The panel's title with its Esc key.
fn alloc_heading(ui: &mut Ui, item_name: &str) {
    let tok = tokens(ui);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(crate::i18n::tf(
                "invoice.alloc.title",
                &[("item", item_name)],
            ))
            .font(bold_font(ui, TEXT_BODY))
            .color(tok.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            keycap(ui, "Esc");
        });
    });
}

/// One boxed input of the panel: 300 px for a name, 140 px for a quantity.
fn alloc_input(ui: &mut Ui, id: Id, text: &mut String, numeric: bool) -> egui::Response {
    sheet::input(
        ui,
        text,
        &InputSpec {
            id,
            hint: "",
            look: Look::Boxed,
            numeric,
            invalid: false,
            bad_ink: false,
            width: Some(if numeric { 140.0 } else { 300.0 }),
        },
    )
}
