//! The cost centres of an item line (round s47; mock `sales-invoice.cost-centres`). When the
//! invoice's sales or purchase ledger has cost centres applicable, Enter at the end of a line opens
//! Cost centres for the line's value: a centre and its part per row, Enter on an empty centre
//! accepts, Esc goes back to the line. This is the item invoice's Cost Centre Allocations, made
//! for each item after its sales ledger (help.tallysolutions.com/tally-prime/sales-process/salesperson-details-collection-commission-tally/,
//! read 2026-12-07), with the rules of the voucher entry screen's popup (`voucher_entry/cost.rs`):
//! the parts are typed, at least one is given, and the engine refuses a line whose parts do not
//! add up to it.
//!
//! The parts go in the company's first cost category, as a company with one category allocates.
//! The voucher entry screen's Cost category box is not on this popup (`design/PARITY-GAPS.md`).

use egui::{Area, Frame, Id, Key, Margin, Order, RichText, Stroke, Ui, pos2};
use ledgerly_core::Paise;
use ledgerly_model::{CostAllocation, CostCategory, Masters};

use super::InvoiceError;
use super::draft::{InvoiceRow, line_amount};
use super::{Field, ItemInvoiceScreen, Step};
use crate::screens::voucher_entry::eval_amount;
use crate::screens::voucher_sheet::{self as sheet, InputSpec, Look};
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_META, border_width, shadow_2};
use crate::ui::keycap::keycap;
use crate::ui::{bold_font, kind, para_text, tokens};

/// The width of the popup, as the mock's (`width:460px`).
const WIDTH: f32 = 460.0;

/// One part of a line given to a cost centre, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CostPart {
    /// The cost centre's name as typed.
    pub centre_text: String,
    /// The part of the line, in rupees as typed.
    pub amount_text: String,
}

/// Which box of the popup has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostBox {
    /// The centre of part `k`.
    Centre(usize),
    /// The amount of part `k`.
    Amount(usize),
}

/// The open popup: the line and the box with the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostPanel {
    /// The stock line, 0-based.
    pub line: usize,
    /// The box with the keyboard.
    pub at: CostBox,
}

/// The category the item invoice allocates to: the company's first (the one with the lowest id;
/// a new company's is Primary Cost Category), as the voucher entry screen's one-category case.
pub(super) fn cost_category(masters: &Masters) -> Option<&CostCategory> {
    masters.cost_categories.values().next()
}

/// The centre of `category` named `name` (case does not matter).
fn find_centre<'m>(
    masters: &'m Masters,
    category: &CostCategory,
    name: &str,
) -> Option<&'m ledgerly_model::CostCentre> {
    let name = name.trim();
    masters
        .cost_centres
        .values()
        .find(|c| c.category == category.id && c.name.eq_ignore_ascii_case(name))
}

/// The cost allocations of stock line `line` (1-based) from its typed parts.
///
/// # Errors
/// [`InvoiceError::Line`] when the line has no part, the company has no cost category, a name is
/// not a centre of the category, or a part does not read.
pub(super) fn line_cost(
    masters: &Masters,
    row: &InvoiceRow,
    line: usize,
) -> Result<Vec<CostAllocation>, InvoiceError> {
    let bad = |reason: String| InvoiceError::Line { line, reason };
    let parts: Vec<&CostPart> = row
        .cost
        .iter()
        .filter(|p| !p.centre_text.trim().is_empty())
        .collect();
    if parts.is_empty() {
        return Err(bad(
            "the sales or purchase ledger takes cost centres: Enter at the end of the line opens \
             them"
                .to_owned(),
        ));
    }
    let category = cost_category(masters).ok_or_else(|| {
        bad("the company has no cost category. Create one in the masters first".to_owned())
    })?;
    let mut out = Vec::new();
    for part in parts {
        let centre = find_centre(masters, category, &part.centre_text).ok_or_else(|| {
            bad(format!(
                "no cost centre '{}' in {}",
                part.centre_text.trim(),
                category.name
            ))
        })?;
        let amount = eval_amount(&part.amount_text)
            .map_err(|e| bad(format!("the part for {}: {e}", centre.name)))?;
        out.push(CostAllocation {
            category: category.id,
            centre: centre.id,
            amount,
        });
    }
    Ok(out)
}

impl ItemInvoiceScreen {
    /// The open cost centres popup, if any.
    #[must_use]
    pub fn cost_panel(&self) -> Option<CostPanel> {
        self.cost
    }

    /// Whether the invoice's sales or purchase ledger takes cost centres.
    pub(super) fn account_takes_cost(&self, masters: &Masters) -> bool {
        self.draft
            .account
            .and_then(|id| masters.ledgers.get(&id))
            .is_some_and(|l| l.cost_centres_applicable)
    }

    /// Opens the cost centres of stock line `line` when the ledger takes them; else the keyboard
    /// goes on as before.
    pub(super) fn open_cost(&mut self, masters: &Masters, line: usize) -> Step {
        if !self.account_takes_cost(masters) {
            return Step::Next;
        }
        let Some(row) = self.draft.rows.get_mut(line) else {
            return Step::Next;
        };
        if row.cost.is_empty() {
            row.cost.push(CostPart::default());
        }
        self.cost = Some(CostPanel {
            line,
            at: CostBox::Centre(0),
        });
        self.focus_pending = true;
        Step::Stay
    }

    /// Esc in the popup: back to the line, the parts kept as typed.
    pub fn close_cost(&mut self) {
        self.cost = None;
        self.focus_pending = true;
    }

    fn cost_part_mut(&mut self, k: usize) -> Option<&mut CostPart> {
        let line = self.cost?.line;
        let row = self.draft.rows.get_mut(line)?;
        while row.cost.len() <= k {
            row.cost.push(CostPart::default());
        }
        row.cost.get_mut(k)
    }

    /// Sets the text of part `k`'s centre (tests and the drawing).
    pub fn set_cost_centre_text(&mut self, k: usize, text: &str) {
        if let Some(part) = self.cost_part_mut(k) {
            text.clone_into(&mut part.centre_text);
        }
    }

    /// Sets the text of part `k`'s amount (tests and the drawing).
    pub fn set_cost_amount_text(&mut self, k: usize, text: &str) {
        if let Some(part) = self.cost_part_mut(k) {
            text.clone_into(&mut part.amount_text);
        }
    }

    fn go_cost(&mut self, at: CostBox) {
        if let Some(panel) = self.cost.as_mut() {
            panel.at = at;
        }
        self.focus_pending = true;
    }

    /// Enter in the popup.
    pub(super) fn submit_cost(&mut self, masters: &Masters) {
        let Some(panel) = self.cost else {
            return;
        };
        match panel.at {
            CostBox::Centre(k) => self.submit_cost_centre(masters, k),
            CostBox::Amount(k) => self.submit_cost_amount(k),
        }
    }

    /// Enter on a centre: an empty one accepts the parts; a known one goes to its amount, filled
    /// with what the parts above leave of the line when it is empty.
    fn submit_cost_centre(&mut self, masters: &Masters, k: usize) {
        let typed = self
            .cost_part_mut(k)
            .map_or_else(String::new, |p| p.centre_text.trim().to_owned());
        if typed.is_empty() {
            return self.accept_cost(masters);
        }
        let Some(category) = cost_category(masters) else {
            return self.fail(
                "The company has no cost category. Create one in the masters first.".to_owned(),
            );
        };
        let Some(centre) = find_centre(masters, category, &typed) else {
            return self.fail(format!("No cost centre '{typed}' in {}.", category.name));
        };
        let name = centre.name.clone();
        let left = self.cost_left(masters, k);
        if let Some(part) = self.cost_part_mut(k) {
            part.centre_text = name;
            if part.amount_text.trim().is_empty()
                && let Some(left) = left.filter(|l| l.get() > 0)
            {
                part.amount_text = left.to_rupees().to_string();
            }
        }
        self.go_cost(CostBox::Amount(k));
    }

    /// What the parts other than `k` leave of the open line, when the line and every other part
    /// read.
    fn cost_left(&self, masters: &Masters, k: usize) -> Option<Paise> {
        let line = self.cost?.line;
        let row = self.draft.rows.get(line)?;
        let mut left = line_amount(masters, row, line.saturating_add(1)).ok()?;
        for (j, part) in row.cost.iter().enumerate() {
            if j == k || part.centre_text.trim().is_empty() {
                continue;
            }
            left = left
                .checked_sub(eval_amount(&part.amount_text).ok()?)
                .ok()?;
        }
        Some(left)
    }

    /// Enter on a part's amount: the next centre.
    fn submit_cost_amount(&mut self, k: usize) {
        let text = self
            .cost_part_mut(k)
            .map_or_else(String::new, |p| p.amount_text.clone());
        let amount = match eval_amount(&text) {
            Ok(amount) => amount,
            Err(e) => return self.fail(e.to_string()),
        };
        if amount.is_zero() {
            return self.fail("An amount of zero allocates nothing.".to_owned());
        }
        if let Some(part) = self.cost_part_mut(k) {
            part.amount_text = amount.to_rupees().to_string();
        }
        let next = k.saturating_add(1);
        // Makes room for the next centre.
        let _ = self.cost_part_mut(next);
        self.go_cost(CostBox::Centre(next));
    }

    /// Accepts the parts of the open line and goes on to the next line.
    fn accept_cost(&mut self, masters: &Masters) {
        let Some(panel) = self.cost else {
            return;
        };
        let Some(row) = self.draft.rows.get(panel.line) else {
            self.cost = None;
            return;
        };
        if let Some(part) = row
            .cost
            .iter()
            .find(|p| !p.centre_text.trim().is_empty() && p.amount_text.trim().is_empty())
        {
            let name = part.centre_text.clone();
            return self.fail(format!("Type the part of the line for {name}."));
        }
        if row.cost.iter().all(|p| p.centre_text.trim().is_empty()) {
            // The ledger takes cost centres: the whole line goes to them (the popup says so).
            let line = line_amount(masters, row, panel.line.saturating_add(1))
                .map_or_else(|_| String::new(), crate::ui::format::amount);
            return self.fail(format!(
                "Give the line to at least one cost centre; the parts must add up to {line}."
            ));
        }
        if let Some(row) = self.draft.rows.get_mut(panel.line) {
            row.cost.retain(|p| !p.centre_text.trim().is_empty());
        }
        self.cost = None;
        // The line is done: on to the next line, as Enter at its end does.
        self.move_to(self.line_end(panel.line));
        self.advance();
    }

    /// The last box of stock line `line` in the Enter order.
    pub(super) fn line_end(&self, line: usize) -> Field {
        if self.discount_columns() {
            Field::Discount(line)
        } else {
            Field::Rate(line)
        }
    }

    /// Draws the popup over the sheet and takes its keys. Does nothing when it is closed.
    pub(super) fn draw_cost(&mut self, ui: &Ui, masters: &Masters) {
        let Some(panel) = self.cost else {
            return;
        };
        let Some(row) = self.draft.rows.get(panel.line) else {
            self.cost = None;
            return;
        };
        let tr = &crate::i18n::current();
        let item = row
            .item
            .and_then(|id| masters.stock_items.get(&id))
            .map_or_else(|| row.item_text.clone(), |i| i.name.clone());
        let ledger = self
            .draft
            .account
            .and_then(|id| masters.ledgers.get(&id))
            .map_or_else(String::new, |l| l.name.clone());
        let line = line_amount(masters, row, panel.line.saturating_add(1))
            .map_or_else(|_| String::new(), crate::ui::format::amount);
        let category = cost_category(masters).map_or_else(String::new, |c| c.name.clone());
        let parts = row.cost.len();
        let anchor = self.shown.sheet.map_or(pos2(320.0, 220.0), |s| {
            pos2(s.right() - WIDTH - 40.0, s.top() + 150.0)
        });
        let want_focus = std::mem::take(&mut self.focus_pending);
        let base = Id::unique("item-cost-centres");
        let tok = tokens(ui);
        let look = kind(ui);
        let mut submit = false;
        let mut focus_to: Option<CostBox> = None;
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
                        ui.set_width(WIDTH);
                        cost_heading(ui, &ledger, &item);
                        ui.label(para_text(
                            &crate::i18n::tf("invoice.cost.help", &[("amount", &line)]),
                            TEXT_META,
                            tok.text_2,
                        ));
                        ui.add_space(8.0);
                        ui.label(para_text(&tr.lit("Cost category"), TEXT_META, tok.text_2));
                        ui.label(para_text(&category, TEXT_BODY, tok.text));
                        ui.add_space(8.0);
                        let (sub, to) = self.cost_rows(ui, base, panel, parts, want_focus);
                        submit |= sub;
                        focus_to = focus_to.or(to);
                        ui.add_space(6.0);
                        ui.label(para_text(
                            &tr.lit("Next centre, or Enter on empty to finish."),
                            TEXT_META,
                            tok.text_3,
                        ));
                    });
            });
        self.cost_settle(ui, masters, focus_to, submit);
    }
    /// Applies what happened in the popup this frame: the box that took the keyboard, Esc and
    /// Enter.
    fn cost_settle(&mut self, ui: &Ui, masters: &Masters, focus_to: Option<CostBox>, submit: bool) {
        if let Some(at) = focus_to
            && let Some(open) = self.cost.as_mut()
        {
            open.at = at;
        }
        if ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.close_cost();
            return;
        }
        if submit {
            self.notice = None;
            self.submit_cost(masters);
        }
        ui.ctx().request_repaint();
    }

    /// The popup's grid of parts; whether Enter was pressed in a box, and the box that took the
    /// keyboard.
    fn cost_rows(
        &mut self,
        ui: &mut Ui,
        base: Id,
        panel: CostPanel,
        parts: usize,
        want_focus: bool,
    ) -> (bool, Option<CostBox>) {
        let tr = &crate::i18n::current();
        let tok = tokens(ui);
        let mut submit = false;
        let mut focus_to: Option<CostBox> = None;
        egui::Grid::new(base.with("grid"))
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(para_text(&tr.lit("Cost centre"), TEXT_META, tok.text_2));
                ui.label(para_text(&tr.lit("Amount"), TEXT_META, tok.text_2));
                ui.end_row();
                for k in 0..parts {
                    for at in [CostBox::Centre(k), CostBox::Amount(k)] {
                        let Some(part) = self
                            .draft
                            .rows
                            .get_mut(panel.line)
                            .and_then(|r| r.cost.get_mut(k))
                        else {
                            continue;
                        };
                        let (text, label, numeric, width) = match at {
                            CostBox::Centre(_) => {
                                (&mut part.centre_text, "Cost centre", false, 280.0)
                            }
                            CostBox::Amount(_) => (&mut part.amount_text, "Amount", true, 140.0),
                        };
                        let resp = sheet::input(
                            ui,
                            text,
                            &InputSpec {
                                id: base.with((label, k)),
                                hint: "",
                                look: Look::Boxed,
                                numeric,
                                invalid: false,
                                bad_ink: false,
                                width: Some(width),
                            },
                        );
                        crate::ui::a11y::name(
                            ui,
                            &resp,
                            egui::Role::TextInput,
                            &format!("{label} {}", k.saturating_add(1)),
                        );
                        if want_focus && at == panel.at {
                            resp.request_focus();
                        }
                        if resp.gained_focus() {
                            focus_to = Some(at);
                        }
                        let enter = ui.ctx().input(|i| i.key_pressed(Key::Enter));
                        if resp.lost_focus() && enter {
                            submit = true;
                        }
                    }
                    ui.end_row();
                }
            });
        (submit, focus_to)
    }
}

/// The popup's title with its Esc key.
fn cost_heading(ui: &mut Ui, ledger: &str, item: &str) {
    let tok = tokens(ui);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(crate::i18n::tf(
                "invoice.cost.title",
                &[("ledger", ledger), ("item", item)],
            ))
            .font(bold_font(ui, TEXT_BODY))
            .color(tok.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            keycap(ui, "Esc");
        });
    });
}
