//! The cost centres of a line whose ledger has cost centres applicable: each centre and the part
//! of the line it takes (the popup of `design/mock-v2/index.html`, state `payment.cost-centres`).
//! It opens by itself when the amount of such a line is accepted, as the accounting product's
//! cost allocation screen does (read 2026-11-29:
//! `help.tallysolutions.com/tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/`).
//!
//! The parts are typed; nothing here adds them up for display. The engine refuses the voucher
//! on save when the parts of a category do not add up to the line (`ledgerly-model`
//! `validate.rs`, `check_cost`). A company with one cost category allocates to it. With more than
//! one, the popup opens on its Cost category box, typed and picked (round s34, mock
//! `payment.cost-category-pick`); Shift+Enter from a part's centre goes back to the box for that
//! part. A saved line allocated to several categories in parallel
//! (help.tallysolutions.com/cost-categories/, read 2026-12-06) opens with each part's category,
//! and a part typed under another takes the category of the part above it (round s33, mock
//! `payment.alter-cost-categories`).

use egui::{Area, Frame, Margin, Order, RichText, Stroke, Ui, pos2};
use ledgerly_core::Paise;
use ledgerly_model::{CostAllocation, CostCategory, Masters};

use super::amount::eval_amount;
use super::display::format_amount;
use super::draft::{DraftError, DraftRow, LedgerRef};
use super::draw::{Cx, FieldSpec, text_field};
use super::state::{Field, VoucherEntryScreen};
use crate::screens::voucher_sheet::Look;
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_CAP, border_width, shadow_2};
use crate::ui::{bold_font, kind, para_text, tokens};

/// The width of the popup, as the mock's (`width:460px`).
const WIDTH: f32 = 460.0;

/// One part of a line given to a cost centre, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CostDraft {
    /// The category of the part: `None` takes the category of the part above it, or the
    /// company's first category for the first part (round s33).
    pub category: Option<ledgerly_core::CostCategoryId>,
    /// The cost centre's name as typed.
    pub centre_text: String,
    /// The part of the line, in rupees as typed.
    pub amount_text: String,
}

/// The category the entry screen allocates to: the company's first cost category (the one with
/// the lowest id; a new company's is Primary Cost Category).
pub(super) fn cost_category(masters: &Masters) -> Option<&CostCategory> {
    masters.cost_categories.values().next()
}

/// The category part `k` of `row` allocates to: its own, else the one of the part above it, else
/// the company's first category ([`cost_category`]).
fn part_category<'m>(masters: &'m Masters, row: &DraftRow, k: usize) -> Option<&'m CostCategory> {
    let own = row
        .cost
        .iter()
        .take(k.saturating_add(1))
        .rev()
        .find_map(|c| c.category);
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

/// The cost allocations of line `line` (1-based) from its accepted parts.
///
/// # Errors
/// [`DraftError::CostNeeded`] when the parts were not accepted, [`DraftError::NoCostCategory`]
/// when the company has no category, [`DraftError::UnknownCostCentre`] for a name that is not a
/// centre of the category, and [`DraftError::Amount`] for a part that does not read.
pub(super) fn cost_allocations(
    masters: &Masters,
    row: &DraftRow,
    line: usize,
) -> Result<Vec<CostAllocation>, DraftError> {
    if !row.cost_done {
        return Err(DraftError::CostNeeded { line });
    }
    let parts: Vec<(usize, &CostDraft)> = row
        .cost
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.centre_text.trim().is_empty())
        .collect();
    if parts.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for (k, part) in parts {
        let category = part_category(masters, row, k).ok_or(DraftError::NoCostCategory { line })?;
        let centre = find_centre(masters, category, &part.centre_text).ok_or_else(|| {
            DraftError::UnknownCostCentre {
                line,
                name: part.centre_text.trim().to_owned(),
                category: category.name.clone(),
            }
        })?;
        let amount =
            eval_amount(&part.amount_text).map_err(|source| DraftError::Amount { line, source })?;
        out.push(CostAllocation {
            category: category.id,
            centre: centre.id,
            amount,
        });
    }
    Ok(out)
}

impl VoucherEntryScreen {
    /// Whether the ledger of line `i` takes cost centres (the account line of a payment or
    /// receipt never does: it is the cash or bank account).
    pub(super) fn line_takes_cost(&self, masters: &Masters, i: usize) -> bool {
        if i == 0 && self.draft.is_single_entry() {
            return false;
        }
        match self.draft.rows.get(i).and_then(|r| r.ledger.as_ref()) {
            Some(LedgerRef::Chosen(id)) => masters
                .ledgers
                .get(id)
                .is_some_and(|l| l.cost_centres_applicable),
            Some(LedgerRef::Pending(_)) | None => false,
        }
    }

    /// Opens the cost centres of line `i`: on the Cost category box when the company has more
    /// than one category, as the allocation selects the Cost Category before its centres
    /// (help.tallysolutions.com/allocate-payments-to-cost-centre/, "Record Transactions Using Cost
    /// Category for Parallel Allocation", read 2026-12-06; round s34), otherwise on the first
    /// centre.
    pub(super) fn open_cost(&mut self, masters: &Masters, i: usize) {
        if let Some(r) = self.draft.rows.get_mut(i) {
            r.cost_done = false;
            if r.cost.is_empty() {
                r.cost.push(CostDraft::default());
            }
        }
        self.cost_panel = Some(i);
        self.cost_category_asked = masters.cost_categories.len() > 1;
        self.cost_category_part = 0;
        if self.cost_category_asked {
            self.go(Field::CostCategory);
        } else {
            self.go(Field::CostCentre(0));
        }
    }

    /// Types `text` into the Cost category box (round s34).
    pub fn set_cost_category_text(&mut self, text: &str) {
        self.cost_category_text = Some(text.to_owned());
        self.pick_index = 0;
    }

    /// What the Cost category box shows: what is typed, else the category of its part.
    #[must_use]
    pub fn cost_category_box(&self, masters: &Masters) -> String {
        if let Some(t) = &self.cost_category_text {
            return t.clone();
        }
        self.cost_panel
            .and_then(|i| self.draft.rows.get(i))
            .and_then(|r| part_category(masters, r, self.cost_category_part))
            .map_or_else(String::new, |c| c.name.clone())
    }

    /// The list under the Cost category box while it has the keyboard (round s34): the
    /// categories matching what is typed, best match first; every category while nothing is
    /// typed.
    #[must_use]
    pub fn cost_category_labels(&self, masters: &Masters) -> Vec<String> {
        if self.focus != Field::CostCategory {
            return Vec::new();
        }
        let query = self
            .cost_category_text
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

    /// Enter on the Cost category box: the highlighted category of the list becomes the category
    /// of the box's part, whose group the parts under it join, and the keyboard goes to that
    /// part's centre. Untouched, the box keeps the part's category.
    pub(super) fn submit_cost_category(&mut self, masters: &Masters) {
        let k = self.cost_category_part;
        let chosen = if self.cost_category_text.is_some() {
            let labels = self.cost_category_labels(masters);
            let Some(name) = labels.get(self.pick_index).or_else(|| labels.first()) else {
                let typed = self.cost_category_text.clone().unwrap_or_default();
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
            self.cost_panel
                .and_then(|i| self.draft.rows.get(i))
                .and_then(|r| part_category(masters, r, k))
                .map(|c| c.id)
        };
        let Some(id) = chosen else {
            return self.fail(crate::i18n::t("s111.cost.none"));
        };
        if let Some(part) = self.cost_part_mut(k) {
            part.category = Some(id);
        }
        self.go(Field::CostCentre(k));
    }

    /// The name of the category the cost centres allocate to, when the company has one.
    #[must_use]
    pub fn cost_category_name(&self, masters: &Masters) -> Option<String> {
        cost_category(masters).map(|c| c.name.clone())
    }

    /// Types `text` into the cost centre of part `k` of the open line.
    pub fn set_cost_centre_text(&mut self, k: usize, text: &str) {
        if let Some(part) = self.cost_part_mut(k) {
            text.clone_into(&mut part.centre_text);
        }
    }

    /// Types `text` into the amount of part `k` of the open line.
    pub fn set_cost_amount_text(&mut self, k: usize, text: &str) {
        if let Some(part) = self.cost_part_mut(k) {
            text.clone_into(&mut part.amount_text);
        }
    }

    /// Esc in the cost centres: back to the amount, with the parts not accepted.
    pub fn close_cost(&mut self) {
        if let Some(row) = self.cost_panel.take() {
            self.go(Field::Amount(row));
        }
    }

    fn cost_part_mut(&mut self, k: usize) -> Option<&mut CostDraft> {
        let row = self.cost_panel?;
        let r = self.draft.rows.get_mut(row)?;
        while r.cost.len() <= k {
            r.cost.push(CostDraft::default());
        }
        r.cost.get_mut(k)
    }

    /// Enter on a centre: an empty one accepts the parts; a known one goes to its amount.
    pub(super) fn submit_cost_centre(&mut self, masters: &Masters, k: usize) {
        let typed = self
            .cost_part_mut(k)
            .map_or_else(String::new, |p| p.centre_text.trim().to_owned());
        if typed.is_empty() {
            return self.accept_cost(masters);
        }
        let category = self
            .cost_panel
            .and_then(|i| self.draft.rows.get(i))
            .and_then(|r| part_category(masters, r, k));
        let Some(category) = category else {
            return self.fail(crate::i18n::t("s111.cost.none"));
        };
        let Some(centre) = find_centre(masters, category, &typed) else {
            // The name of a cost centre class splits the whole line by it (round s111).
            if let Some(class) = self.cost_class_named(&typed) {
                return self.split_line_by(masters, &class);
            }
            return self.fail(crate::i18n::tf(
                "s111.cost.no_centre",
                &[("name", typed.as_ref()), ("category", &category.name)],
            ));
        };
        let name = centre.name.clone();
        if let Some(part) = self.cost_part_mut(k) {
            part.centre_text = name;
        }
        self.go(Field::CostAmount(k));
    }

    /// Enter on a part's amount: the next centre.
    pub(super) fn submit_cost_amount(&mut self, k: usize) {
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
        self.go(Field::CostCentre(next));
    }

    /// Accepts the parts of the open line and goes on to its bills or the next line.
    pub(super) fn accept_cost(&mut self, masters: &Masters) {
        let Some(i) = self.cost_panel else {
            return;
        };
        if let Some(r) = self.draft.rows.get(i)
            && let Some(part) = r
                .cost
                .iter()
                .find(|c| !c.centre_text.trim().is_empty() && c.amount_text.trim().is_empty())
        {
            let name = part.centre_text.clone();
            return self.fail(crate::i18n::tf(
                "s111.cost.type_part",
                &[("name", name.as_ref())],
            ));
        }
        let none = self
            .draft
            .rows
            .get(i)
            .is_none_or(|r| r.cost.iter().all(|c| c.centre_text.trim().is_empty()));
        if none {
            // The ledger takes cost centres: the whole line goes to them (the popup says so).
            let line = self
                .draft
                .line_amount(i)
                .ok()
                .flatten()
                .map_or_else(String::new, format_amount);
            return self.fail(crate::i18n::tf(
                "s111.cost.at_least_one",
                &[("line", line.as_ref())],
            ));
        }
        if let Some(r) = self.draft.rows.get_mut(i) {
            r.cost.retain(|c| !c.centre_text.trim().is_empty());
            r.cost_done = true;
        }
        self.cost_panel = None;
        self.after_cost(masters, i);
    }

    /// The category of the part on the cursor, for the popup's Cost category box, and each part's
    /// category for the table's Category column, empty when the line allocates to one only (round
    /// s33: a saved line may allocate to several).
    fn categories_shown(&self, masters: &Masters, row: usize) -> (String, Vec<String>) {
        let on_part = if let Field::CostCentre(k) | Field::CostAmount(k) = self.focus {
            k
        } else {
            self.cost_category_part
        };
        let Some(r) = self.draft.rows.get(row) else {
            return (String::new(), Vec::new());
        };
        let name =
            |k: usize| part_category(masters, r, k).map_or_else(String::new, |c| c.name.clone());
        let mut cats: Vec<String> = (0..r.cost.len()).map(name).collect();
        if cats.iter().all(|c| cats.first() == Some(c)) {
            cats.clear();
        }
        (name(on_part), cats)
    }

    /// Draws the cost centres when they are open. Does nothing otherwise.
    pub(super) fn draw_cost_panel(
        &mut self,
        ui: &mut Ui,
        base: egui::Id,
        masters: &Masters,
        cx: &mut Cx<'_>,
    ) {
        let Some(row) = self.cost_panel else {
            return;
        };
        let name = self
            .draft
            .rows
            .get(row)
            .map_or_else(String::new, |r| r.ledger_text.clone());
        let line: Option<Paise> = self.draft.line_amount(row).ok().flatten();
        let (category, cats) = self.categories_shown(masters, row);
        let t = tokens(ui);
        let k = kind(ui);
        let at = pos2(
            ui.max_rect().right().min(ui.ctx().content_rect().right()) - 40.0 - WIDTH,
            ui.max_rect().top() + 250.0,
        );
        Area::new(base.with("cost-panel"))
            .order(Order::Foreground)
            .fade_in(false)
            .fixed_pos(at)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::new()
                    .fill(t.surface_3)
                    .stroke(Stroke::new(border_width(k), t.border_strong))
                    .corner_radius(RADIUS_M)
                    .shadow(shadow_2(k))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(WIDTH - 28.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(crate::i18n::tf(
                                    "s111.cost.title",
                                    &[("name", &name)],
                                ))
                                .font(bold_font(ui, TEXT_BODY + 1.0))
                                .color(t.text),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new("Esc")
                                            .font(bold_font(ui, TEXT_CAP))
                                            .color(t.text_3),
                                    );
                                },
                            );
                        });
                        ui.label(para_text(
                            &crate::i18n::tf(
                                "s111.cost.why",
                                &[("line", &line.map_or_else(String::new, format_amount))],
                            ),
                            TEXT_CAP,
                            t.text_3,
                        ));
                        ui.add_space(6.0);
                        ui.label(para_text("Cost category", TEXT_CAP, t.text_2));
                        // Typed and picked from the categories matching it (round s34, mock
                        // `payment.cost-category-pick`); it shows the category of its part
                        // until typed in.
                        let mut shown = self.cost_category_text.clone().unwrap_or(category);
                        let spec = FieldSpec {
                            id: base.with("cost-category"),
                            field: Field::CostCategory,
                            name: "Cost category",
                            hint: "Type to search the cost categories",
                        };
                        if text_field(ui, cx, &spec, &mut shown, Look::Boxed, false, None).changed()
                        {
                            self.cost_category_text = Some(shown);
                            cx.events.push(super::keys::UiEvent::LedgerTyped);
                        }
                        ui.add_space(8.0);
                        self.draw_cost_classes(ui, masters);
                        self.draw_cost_rows(ui, base, cx, (row, &cats));
                    });
            });
    }

    /// The table of parts drawn as the mock's `table.t`: Cost centre and Amount, one selected
    /// line per part, then the quiet line for the next centre.
    #[expect(
        clippy::too_many_lines,
        reason = "one table drawn row by row; splitting would only pass the same borrows around"
    )]
    fn draw_cost_rows(
        &mut self,
        ui: &mut Ui,
        base: egui::Id,
        cx: &mut Cx<'_>,
        (row, cats): (usize, &[String]),
    ) {
        use crate::ui::table::{
            CELL_PAD_X, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT, paint_head_rule, paint_row,
        };
        use egui::{Align, Align2, FontId, Layout, Rect, UiBuilder, vec2};
        let t = tokens(ui);
        let total = ui.available_width();
        let amount_w = 120.0_f32;
        // The Category column of the mock's `payment.alter-cost-categories`, when there is one.
        let cat_w = if cats.is_empty() { 0.0 } else { 130.0_f32 };
        let centre_w = total - amount_w - cat_w;
        let (head, _) = ui.allocate_exact_size(vec2(total, T_HEAD_HEIGHT), egui::Sense::hover());
        if !cats.is_empty() {
            ui.painter().text(
                egui::pos2(head.left() + CELL_PAD_X, head.center().y),
                Align2::LEFT_CENTER,
                "Category",
                bold_font(ui, TEXT_CAP),
                t.text_3,
            );
        }
        ui.painter().text(
            egui::pos2(head.left() + cat_w + CELL_PAD_X, head.center().y),
            Align2::LEFT_CENTER,
            "Cost centre",
            bold_font(ui, TEXT_CAP),
            t.text_3,
        );
        ui.painter().text(
            egui::pos2(head.right() - CELL_PAD_X, head.center().y),
            Align2::RIGHT_CENTER,
            "Amount",
            bold_font(ui, TEXT_CAP),
            t.text_3,
        );
        paint_head_rule(ui, head);
        let count = self.draft.rows.get(row).map_or(0, |r| r.cost.len());
        for k in 0..count {
            let filled = self
                .draft
                .rows
                .get(row)
                .and_then(|r| r.cost.get(k))
                .is_some_and(|c| !c.centre_text.trim().is_empty());
            let on_it = matches!(cx.focus, Field::CostCentre(j) | Field::CostAmount(j) if j == k);
            if !filled && !on_it {
                continue;
            }
            let (line, _) = ui.allocate_exact_size(vec2(total, T_ROW_HEIGHT), egui::Sense::hover());
            paint_row(
                ui,
                line,
                RowState {
                    selected: filled,
                    hovered: false,
                    sub: false,
                },
            );
            let Some(part) = self.draft.rows.get_mut(row).and_then(|r| r.cost.get_mut(k)) else {
                return;
            };
            if let Some(cat) = cats.get(k) {
                ui.painter().text(
                    egui::pos2(line.left() + CELL_PAD_X, line.center().y),
                    Align2::LEFT_CENTER,
                    cat,
                    FontId::proportional(TEXT_CAP),
                    t.text_2,
                );
            }
            let centre_cell = Rect::from_min_size(
                egui::pos2(line.left() + cat_w + 2.0, line.top() + 2.0),
                vec2(centre_w - 8.0, T_ROW_HEIGHT - 5.0),
            );
            let amount_cell = Rect::from_min_size(
                egui::pos2(line.left() + cat_w + centre_w, line.top() + 2.0),
                vec2(amount_w - 4.0, T_ROW_HEIGHT - 5.0),
            );
            let centre_spec = FieldSpec {
                id: base.with(("cost-centre", k)),
                field: Field::CostCentre(k),
                name: "Cost centre",
                hint: "Next centre, or Enter on empty to finish",
            };
            let amount_spec = FieldSpec {
                id: base.with(("cost-amount", k)),
                field: Field::CostAmount(k),
                name: "Cost centre amount",
                hint: "",
            };
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(centre_cell)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    text_field(
                        ui,
                        cx,
                        &centre_spec,
                        &mut part.centre_text,
                        Look::Cell,
                        false,
                        Some(centre_cell.width()),
                    );
                },
            );
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(amount_cell)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    // An accepted part reads with Indian grouping; what is being typed stays.
                    let plain = !part.amount_text.trim().is_empty()
                        && part
                            .amount_text
                            .chars()
                            .all(|c| c.is_ascii_digit() || c == '.');
                    let shown = eval_amount(&part.amount_text)
                        .ok()
                        .filter(|_| plain && cx.focus != amount_spec.field);
                    if let Some(paise) = shown {
                        let mut grouped = format_amount(paise);
                        text_field(
                            ui,
                            cx,
                            &amount_spec,
                            &mut grouped,
                            Look::Cell,
                            true,
                            Some(amount_cell.width()),
                        );
                    } else {
                        text_field(
                            ui,
                            cx,
                            &amount_spec,
                            &mut part.amount_text,
                            Look::Cell,
                            true,
                            Some(amount_cell.width()),
                        );
                    }
                },
            );
        }
        let waiting = matches!(cx.focus, Field::CostCentre(j) if self
            .draft
            .rows
            .get(row)
            .and_then(|r| r.cost.get(j))
            .is_some_and(|c| c.centre_text.trim().is_empty()));
        if !waiting {
            let (quiet, _) =
                ui.allocate_exact_size(vec2(total, T_ROW_HEIGHT), egui::Sense::hover());
            paint_row(
                ui,
                quiet,
                RowState {
                    selected: false,
                    hovered: false,
                    sub: false,
                },
            );
            ui.painter().text(
                egui::pos2(quiet.left() + CELL_PAD_X, quiet.center().y),
                Align2::LEFT_CENTER,
                "Next centre, or Enter on empty to finish",
                FontId::proportional(TEXT_BODY),
                t.text_2,
            );
        }
    }
}
