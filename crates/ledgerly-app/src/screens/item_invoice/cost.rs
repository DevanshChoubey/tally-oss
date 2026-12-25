//! The cost centres of an item line (round s47; mock `sales-invoice.cost-centres`). When the
//! invoice's sales or purchase ledger has cost centres applicable, Enter at the end of a line opens
//! Cost centres for the line's value: a centre and its part per row, Enter on an empty centre
//! accepts, Esc goes back to the line. This is the item invoice's Cost Centre Allocations, made
//! for each item after its sales ledger (help.tallysolutions.com/tally-prime/sales-process/salesperson-details-collection-commission-tally/,
//! read 2026-12-07), with the rules of the voucher entry screen's popup (`voucher_entry/cost.rs`):
//! the parts are typed, at least one is given, and the engine refuses a line whose parts do not
//! add up to it.
//!
//! A company with one cost category allocates to it. With more than one, the popup opens on its
//! Cost category box, typed and picked, as the voucher entry screen's does (round s49, mock
//! `sales-invoice.cost-category-pick`; the allocation selects the Cost Category, then its centres
//! and amounts: help.tallysolutions.com/allocate-payments-to-cost-centre/, "Record Transactions
//! Using Cost Category for Parallel Allocation", read 2026-12-06). Shift+Enter from a part's
//! centre goes back to the box for that part, and a part typed under another takes the category
//! of the part above it, so a line may be allocated in parallel.

use egui::{Area, Frame, Id, Key, Margin, Order, RichText, Stroke, Ui, pos2};
use ledgerly_core::CostCategoryId;
use ledgerly_core::Paise;
use ledgerly_model::{CostAllocation, CostCategory, Masters};

use super::InvoiceError;
use super::draft::{line_amount, typed_amount};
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
    /// The category of the part: `None` takes the category of the part above it, or the
    /// company's first category for the first part (round s49).
    pub category: Option<CostCategoryId>,
    /// The cost centre's name as typed.
    pub centre_text: String,
    /// The part of the line, in rupees as typed.
    pub amount_text: String,
}

/// Which box of the popup has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostBox {
    /// The Cost category box, for part `k` (round s49).
    Category(usize),
    /// The centre of part `k`.
    Centre(usize),
    /// The amount of part `k`.
    Amount(usize),
}

/// The open popup: the line and the box with the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostPanel {
    /// The stock line, 0-based; the particular when [`CostPanel::particular`] is set.
    pub line: usize,
    /// The line is a particular of an accounting invoice or an invoice as voucher (round s49),
    /// not a stock line.
    pub particular: bool,
    /// The box with the keyboard.
    pub at: CostBox,
}

/// The category the item invoice allocates to: the company's first (the one with the lowest id;
/// a new company's is Primary Cost Category), as the voucher entry screen's one-category case.
pub(super) fn cost_category(masters: &Masters) -> Option<&CostCategory> {
    masters.cost_categories.values().next()
}

/// The category part `k` of `parts` allocates to: its own, else the one of the part above it,
/// else the company's first category ([`cost_category`]).
fn part_category<'m>(
    masters: &'m Masters,
    parts: &[CostPart],
    k: usize,
) -> Option<&'m CostCategory> {
    let own = parts
        .iter()
        .take(k.saturating_add(1))
        .rev()
        .find_map(|p| p.category);
    match own {
        Some(id) => masters.cost_categories.get(&id),
        None => cost_category(masters),
    }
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

/// The cost allocations of line `line` (1-based; a stock line, or a particular when
/// `particular`) from its typed parts `typed`.
///
/// # Errors
/// [`InvoiceError::Line`] when the line has no part, the company has no cost category, a name is
/// not a centre of the category, or a part does not read.
pub(super) fn line_cost(
    masters: &Masters,
    typed: &[CostPart],
    line: usize,
    particular: bool,
) -> Result<Vec<CostAllocation>, InvoiceError> {
    let bad = |reason: String| InvoiceError::Line { line, reason };
    let parts: Vec<(usize, &CostPart)> = typed
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.centre_text.trim().is_empty())
        .collect();
    if parts.is_empty() {
        return Err(bad(if particular {
            "the ledger takes cost centres: Enter on its amount opens them".to_owned()
        } else {
            "the sales or purchase ledger takes cost centres: Enter at the end of the line opens \
             them"
                .to_owned()
        }));
    }
    let mut out = Vec::new();
    for (k, part) in parts {
        let category = part_category(masters, typed, k).ok_or_else(|| {
            bad("the company has no cost category. Create one in the masters first".to_owned())
        })?;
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
        self.open_cost_on(masters, line, false)
    }

    /// Opens the cost centres of particular `line` when its ledger takes them (round s49); else
    /// the keyboard goes on as before.
    pub(super) fn open_particular_cost(&mut self, masters: &Masters, line: usize) -> Step {
        let takes = self
            .draft
            .particulars
            .get(line)
            .and_then(|r| r.ledger)
            .and_then(|id| masters.ledgers.get(&id))
            .is_some_and(|l| l.cost_centres_applicable);
        if !takes {
            return Step::Next;
        }
        self.open_cost_on(masters, line, true)
    }

    /// Opens the popup on line `line` (a particular when `particular`): on the Cost category box
    /// when the company has more than one category, otherwise on the first centre.
    fn open_cost_on(&mut self, masters: &Masters, line: usize, particular: bool) -> Step {
        let at = if masters.cost_categories.len() > 1 {
            CostBox::Category(0)
        } else {
            CostBox::Centre(0)
        };
        self.cost = Some(CostPanel {
            line,
            particular,
            at,
        });
        let Some(parts) = self.cost_parts_mut() else {
            self.cost = None;
            return Step::Next;
        };
        if parts.is_empty() {
            parts.push(CostPart::default());
        }
        self.cost_typed = None;
        self.cost_pick = 0;
        self.focus_pending = true;
        Step::Stay
    }

    /// The typed parts of the open popup's line.
    fn cost_parts(&self) -> Option<&Vec<CostPart>> {
        let panel = self.cost?;
        if panel.particular {
            self.draft.particulars.get(panel.line).map(|r| &r.cost)
        } else {
            self.draft.rows.get(panel.line).map(|r| &r.cost)
        }
    }

    /// The typed parts of the open popup's line, to change.
    fn cost_parts_mut(&mut self) -> Option<&mut Vec<CostPart>> {
        let panel = self.cost?;
        if panel.particular {
            self.draft
                .particulars
                .get_mut(panel.line)
                .map(|r| &mut r.cost)
        } else {
            self.draft.rows.get_mut(panel.line).map(|r| &mut r.cost)
        }
    }

    /// The value of the open popup's line, when it reads.
    fn cost_line_value(&self, masters: &Masters) -> Option<Paise> {
        let panel = self.cost?;
        if panel.particular {
            typed_amount(&self.draft.particulars.get(panel.line)?.amount_text).ok()
        } else {
            let row = self.draft.rows.get(panel.line)?;
            line_amount(masters, row, panel.line.saturating_add(1)).ok()
        }
    }

    /// Types `text` into the Cost category box (round s49).
    pub fn set_cost_category_text(&mut self, text: &str) {
        self.cost_typed = Some(text.to_owned());
        self.cost_pick = 0;
    }

    /// What the Cost category box shows: what is typed, else the category of the part on the
    /// cursor.
    #[must_use]
    pub fn cost_category_box(&self, masters: &Masters) -> String {
        if let Some(typed) = &self.cost_typed {
            return typed.clone();
        }
        self.cost_part_category(masters)
            .map_or_else(String::new, |c| c.name.clone())
    }

    /// The category of the part the cursor is on in the open popup.
    fn cost_part_category<'m>(&self, masters: &'m Masters) -> Option<&'m CostCategory> {
        let panel = self.cost?;
        let k = match panel.at {
            CostBox::Category(k) | CostBox::Centre(k) | CostBox::Amount(k) => k,
        };
        part_category(masters, self.cost_parts()?, k)
    }

    /// The list under the Cost category box while it has the keyboard (round s49): the
    /// categories matching what is typed, best match first; every category while nothing is
    /// typed.
    #[must_use]
    pub fn cost_category_labels(&self, masters: &Masters) -> Vec<String> {
        if !matches!(self.cost.map(|p| p.at), Some(CostBox::Category(_))) {
            return Vec::new();
        }
        let query = self
            .cost_typed
            .as_deref()
            .map_or("", str::trim)
            .to_lowercase();
        let mut hits: Vec<(u8, &str)> = masters
            .cost_categories
            .values()
            .filter_map(|c| {
                if query.is_empty() {
                    return Some((0, c.name.as_str()));
                }
                crate::ui::rank::match_rank(&c.name.to_lowercase(), &query)
                    .map(|r| (r.number(), c.name.as_str()))
            })
            .collect();
        hits.sort_by_key(|h| h.0);
        hits.into_iter().map(|(_, n)| n.to_owned()).collect()
    }

    /// Enter on the Cost category box: the highlighted category becomes the category of the box's
    /// part, whose group the parts under it join, and the keyboard goes to that part's centre.
    /// Untouched, the box keeps the part's category.
    fn submit_cost_category(&mut self, masters: &Masters, k: usize) {
        let chosen = if let Some(typed) = self.cost_typed.clone() {
            let labels = self.cost_category_labels(masters);
            let Some(name) = labels.get(self.cost_pick).or_else(|| labels.first()) else {
                return self.fail(crate::i18n::tf(
                    "s111.cost.no_category",
                    &[("name", typed.trim())],
                ));
            };
            masters
                .cost_categories
                .values()
                .find(|c| &c.name == name)
                .map(|c| c.id)
        } else {
            self.cost_part_category(masters).map(|c| c.id)
        };
        let Some(id) = chosen else {
            return self.fail(crate::i18n::t("s111.cost.none"));
        };
        if let Some(part) = self.cost_part_mut(k) {
            part.category = Some(id);
        }
        self.cost_typed = None;
        self.go_cost(CostBox::Centre(k));
    }

    /// Moves the highlight of the Cost category box's list by `step` rows.
    fn move_cost_pick(&mut self, masters: &Masters, down: bool) {
        let last = self.cost_category_labels(masters).len().saturating_sub(1);
        self.cost_pick = if down {
            self.cost_pick.saturating_add(1).min(last)
        } else {
            self.cost_pick.saturating_sub(1)
        };
    }

    /// Shift+Enter in the popup: back one box. With more than one category, back from a centre
    /// is its part's Cost category box (round s49, as the voucher entry screen's popup).
    pub fn cost_back(&mut self, masters: &Masters) {
        let Some(panel) = self.cost else {
            return;
        };
        let asked = masters.cost_categories.len() > 1;
        let to = match panel.at {
            CostBox::Centre(k) if asked => CostBox::Category(k),
            CostBox::Centre(k) | CostBox::Category(k) if k > 0 => {
                CostBox::Amount(k.saturating_sub(1))
            }
            CostBox::Centre(_) | CostBox::Category(_) => return,
            CostBox::Amount(k) => CostBox::Centre(k),
        };
        self.cost_typed = None;
        self.cost_pick = 0;
        self.go_cost(to);
    }

    /// Esc in the popup: back to the line, the parts kept as typed.
    pub fn close_cost(&mut self) {
        self.cost = None;
        self.focus_pending = true;
    }

    fn cost_part_mut(&mut self, k: usize) -> Option<&mut CostPart> {
        let parts = self.cost_parts_mut()?;
        while parts.len() <= k {
            parts.push(CostPart::default());
        }
        parts.get_mut(k)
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
            CostBox::Category(k) => self.submit_cost_category(masters, k),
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
        let category = self
            .cost_parts()
            .and_then(|parts| part_category(masters, parts, k));
        let Some(category) = category else {
            return self.fail(crate::i18n::t("s111.cost.none"));
        };
        let Some(centre) = find_centre(masters, category, &typed) else {
            return self.fail(crate::i18n::tf(
                "s111.cost.no_centre",
                &[("name", typed.as_ref()), ("category", &category.name)],
            ));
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

    /// What the parts other than `k` in `k`'s category leave of the open line, when the line and
    /// every such part read (each category's parts add up to the line).
    fn cost_left(&self, masters: &Masters, k: usize) -> Option<Paise> {
        let parts = self.cost_parts()?;
        let category = part_category(masters, parts, k).map(|c| c.id);
        let mut left = self.cost_line_value(masters)?;
        for (j, part) in parts.iter().enumerate() {
            if j == k
                || part.centre_text.trim().is_empty()
                || part_category(masters, parts, j).map(|c| c.id) != category
            {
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
            return self.fail(crate::i18n::lit("An amount of zero allocates nothing."));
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
        let Some(parts) = self.cost_parts() else {
            self.cost = None;
            return;
        };
        if let Some(part) = parts
            .iter()
            .find(|p| !p.centre_text.trim().is_empty() && p.amount_text.trim().is_empty())
        {
            let name = part.centre_text.clone();
            return self.fail(crate::i18n::tf(
                "s111.cost.type_part",
                &[("name", name.as_ref())],
            ));
        }
        if parts.iter().all(|p| p.centre_text.trim().is_empty()) {
            // The ledger takes cost centres: the whole line goes to them (the popup says so).
            let line = self
                .cost_line_value(masters)
                .map_or_else(String::new, crate::ui::format::amount);
            return self.fail(crate::i18n::tf(
                "s111.cost.at_least_one",
                &[("line", line.as_ref())],
            ));
        }
        if let Some(parts) = self.cost_parts_mut() {
            parts.retain(|p| !p.centre_text.trim().is_empty());
        }
        self.cost = None;
        // The line is done: on to the next line, as Enter at its end (or on a particular's
        // amount) does.
        self.move_to(if panel.particular {
            Field::LedgerAmount(panel.line)
        } else {
            self.line_end(panel.line)
        });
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

    /// The popup's title: the ledger and the item of a stock line, the ledger of a particular.
    fn cost_title(&self, masters: &Masters, panel: CostPanel) -> String {
        let ledger_name = |id: Option<ledgerly_core::LedgerId>| {
            id.and_then(|id| masters.ledgers.get(&id))
                .map_or_else(String::new, |l| l.name.clone())
        };
        if panel.particular {
            let ledger = self
                .draft
                .particulars
                .get(panel.line)
                .map_or_else(String::new, |r| ledger_name(r.ledger));
            return crate::i18n::tf("invoice.cost.title_ledger", &[("ledger", &ledger)]);
        }
        let item = self
            .draft
            .rows
            .get(panel.line)
            .map_or_else(String::new, |row| {
                row.item
                    .and_then(|id| masters.stock_items.get(&id))
                    .map_or_else(|| row.item_text.clone(), |i| i.name.clone())
            });
        let ledger = ledger_name(self.draft.account);
        crate::i18n::tf(
            "invoice.cost.title",
            &[("ledger", &ledger), ("item", &item)],
        )
    }

    /// Draws the popup over the sheet and takes its keys. Does nothing when it is closed.
    pub(super) fn draw_cost(&mut self, ui: &Ui, masters: &Masters) {
        let Some(panel) = self.cost else {
            return;
        };
        let Some(parts) = self.cost_parts() else {
            self.cost = None;
            return;
        };
        let tr = &crate::i18n::current();
        let cats = categories_beside(masters, parts);
        let parts = parts.len();
        let title = self.cost_title(masters, panel);
        let line = self
            .cost_line_value(masters)
            .map_or_else(String::new, crate::ui::format::amount);
        let category = self.cost_category_box(masters);
        let labels = self.cost_category_labels(masters);
        let anchor = self.shown.sheet.map_or(pos2(320.0, 220.0), |s| {
            pos2(s.right() - WIDTH - 40.0, s.top() + 150.0)
        });
        let want_focus = std::mem::take(&mut self.focus_pending);
        let base = Id::unique("item-cost-centres");
        let tok = tokens(ui);
        let look = kind(ui);
        let mut submit: Option<bool> = None;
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
                        cost_heading(ui, &title);
                        ui.label(para_text(
                            &crate::i18n::tf(
                                if panel.particular {
                                    "invoice.cost.help_ledger"
                                } else {
                                    "invoice.cost.help"
                                },
                                &[("amount", &line)],
                            ),
                            TEXT_META,
                            tok.text_2,
                        ));
                        ui.add_space(8.0);
                        ui.label(para_text(&tr.lit("Cost category"), TEXT_META, tok.text_2));
                        let (sub, to) = self.cost_category_input(
                            ui,
                            base,
                            panel,
                            (category, &labels, masters.cost_categories.len()),
                            want_focus,
                        );
                        submit = submit.or(sub);
                        focus_to = focus_to.or(to);
                        ui.add_space(8.0);
                        let (sub, to) = self.cost_rows(ui, base, panel, (parts, &cats), want_focus);
                        submit = submit.or(sub);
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
    fn cost_settle(
        &mut self,
        ui: &Ui,
        masters: &Masters,
        focus_to: Option<CostBox>,
        submit: Option<bool>,
    ) {
        if let Some(at) = focus_to
            && let Some(open) = self.cost.as_mut()
        {
            open.at = at;
        }
        if matches!(self.cost.map(|p| p.at), Some(CostBox::Category(_))) {
            for (key, down) in [(Key::ArrowDown, true), (Key::ArrowUp, false)] {
                if ui
                    .ctx()
                    .input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
                {
                    self.move_cost_pick(masters, down);
                }
            }
        }
        if ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.close_cost();
            return;
        }
        match submit {
            Some(true) => self.cost_back(masters),
            Some(false) => {
                self.notice = None;
                self.submit_cost(masters);
            }
            None => {}
        }
        ui.ctx().request_repaint();
    }

    /// The Cost category box: typed while it has the keyboard, with the categories matching what
    /// is typed under it (round s49, mock `sales-invoice.cost-category-pick`); otherwise it shows
    /// the category of the part on the cursor. Whether Enter (`false`) or Shift+Enter (`true`)
    /// was pressed in it, and whether it took the keyboard.
    fn cost_category_input(
        &mut self,
        ui: &mut Ui,
        base: Id,
        panel: CostPanel,
        (shown, labels, all): (String, &[String], usize),
        want_focus: bool,
    ) -> (Option<bool>, Option<CostBox>) {
        let tok = tokens(ui);
        let (CostBox::Category(k) | CostBox::Centre(k) | CostBox::Amount(k)) = panel.at;
        let at = CostBox::Category(k);
        // While the box has the keyboard and nothing is typed, the part's category is its hint,
        // so what is typed replaces it.
        let asking = panel.at == at && self.cost_typed.is_none();
        let before = if asking { String::new() } else { shown.clone() };
        let mut text = before.clone();
        let resp = sheet::input(
            ui,
            &mut text,
            &InputSpec {
                id: base.with("cost-category"),
                hint: if asking { &shown } else { "" },
                look: Look::Boxed,
                numeric: false,
                invalid: false,
                bad_ink: false,
                width: Some(280.0),
            },
        );
        crate::ui::a11y::name(ui, &resp, egui::Role::TextInput, "Cost category");
        if text != before {
            self.set_cost_category_text(&text);
        }
        if want_focus && panel.at == at {
            resp.request_focus();
        }
        let focus_to = resp.gained_focus().then_some(at);
        let submit = (resp.lost_focus() && ui.ctx().input(|i| i.key_pressed(Key::Enter)))
            .then(|| ui.ctx().input(|i| i.modifiers.shift));
        if panel.at == at && !labels.is_empty() {
            ui.add_space(4.0);
            ui.label(para_text(
                &crate::i18n::tf(
                    "invoice.cost.categories",
                    &[
                        ("shown", &labels.len().to_string()),
                        ("all", &all.to_string()),
                    ],
                ),
                TEXT_META,
                tok.text_3,
            ));
            for (i, name) in labels.iter().enumerate() {
                let hi = i == self.cost_pick.min(labels.len().saturating_sub(1));
                let ink = if hi { tok.text } else { tok.text_2 };
                let text = RichText::new(name).size(TEXT_BODY).color(ink);
                let text = if hi { text.strong() } else { text };
                ui.label(text);
            }
        }
        (submit, focus_to)
    }

    /// The popup's grid of parts, each with its category when the line is allocated in more than
    /// one; whether Enter (`false`) or Shift+Enter (`true`) was pressed in a box, and the box that
    /// took the keyboard.
    fn cost_rows(
        &mut self,
        ui: &mut Ui,
        base: Id,
        panel: CostPanel,
        (parts, cats): (usize, &[String]),
        want_focus: bool,
    ) -> (Option<bool>, Option<CostBox>) {
        let tr = &crate::i18n::current();
        let tok = tokens(ui);
        let mut submit: Option<bool> = None;
        let mut focus_to: Option<CostBox> = None;
        let columns = if cats.is_empty() { 2 } else { 3 };
        egui::Grid::new(base.with("grid"))
            .num_columns(columns)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                if !cats.is_empty() {
                    ui.label(para_text(&tr.lit("Category"), TEXT_META, tok.text_2));
                }
                ui.label(para_text(&tr.lit("Cost centre"), TEXT_META, tok.text_2));
                ui.label(para_text(&tr.lit("Amount"), TEXT_META, tok.text_2));
                ui.end_row();
                for k in 0..parts {
                    if let Some(cat) = cats.get(k) {
                        ui.label(para_text(cat, TEXT_META, tok.text_2));
                    }
                    for at in [CostBox::Centre(k), CostBox::Amount(k)] {
                        let Some(part) = self.cost_parts_mut().and_then(|p| p.get_mut(k)) else {
                            continue;
                        };
                        let (text, label, numeric, width) = match at {
                            CostBox::Centre(_) => (
                                &mut part.centre_text,
                                "Cost centre",
                                false,
                                if cats.is_empty() { 280.0 } else { 180.0 },
                            ),
                            CostBox::Amount(_) | CostBox::Category(_) => {
                                (&mut part.amount_text, "Amount", true, 140.0)
                            }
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
                            submit = Some(ui.ctx().input(|i| i.modifiers.shift));
                        }
                    }
                    ui.end_row();
                }
            });
        (submit, focus_to)
    }
}

/// Each part's category, to show beside it when the line is allocated in more than one; empty
/// when all its parts are in one.
fn categories_beside(masters: &Masters, parts: &[CostPart]) -> Vec<String> {
    let cats: Vec<String> = (0..parts.len())
        .map(|k| part_category(masters, parts, k).map_or_else(String::new, |c| c.name.clone()))
        .collect();
    if cats.iter().all(|c| cats.first() == Some(c)) {
        Vec::new()
    } else {
        cats
    }
}

/// The popup's title with its Esc key.
fn cost_heading(ui: &mut Ui, title: &str) {
    let tok = tokens(ui);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .font(bold_font(ui, TEXT_BODY))
                .color(tok.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            keycap(ui, "Esc");
        });
    });
}
