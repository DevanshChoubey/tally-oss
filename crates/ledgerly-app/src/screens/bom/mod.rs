//! The Bill of materials screen (round s25, mock `bom.*`): one stock item's BOM, a Name of BOM
//! and a Unit of manufacture, with its lines of components, co-products, by-products and scrap.
//!
//! Source: the manage inventory in manufacturing page
//! (<https://help.tallysolutions.com/manage-inventory-in-manufacturing-tally/>, read 2026-11-29):
//! a BOM has a Name of BOM and a Unit of manufacture; each line is an item, its godown, its Type
//! of Item (Component, Co-Product, By-Product or Scrap), its quantity for the unit of manufacture
//! and, for a line made, its Rate (%) of the cost.
//!
//! What is ours: the BOM is edited on its own screen from the palette rather than inside the
//! stock item form. The screen works out no figure. It reads what was typed, refuses a line it
//! cannot read before anything is sent, and saves by altering the item on the worker from the
//! books as they are then (`Command::AlterStockItem`), so the item's other fields are never
//! overwritten from an old copy; the engine checks the BOM
//! (`ledgerly_stock::manufacture::check_boms`) and its refusal is the notice.

mod draw;

use ledgerly_api::{Api, Command};
use ledgerly_core::{GodownId, Outcome, Qty, Rate, StockItemId};
use ledgerly_model::{Bom, BomLine, BomLineKind, Books, Masters};

use crate::i18n::Tr;
use crate::screens::stock_journal::number;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::{AppCtx, Screen, ScreenAction};

/// A line's Type of Item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineType {
    /// Consumed.
    Component,
    /// Made, with its Rate (%) of the cost.
    CoProduct,
    /// Made, with its Rate (%) of the cost.
    ByProduct,
    /// Made, with its Rate (%) of the cost.
    Scrap,
}

/// Every Type of Item, in the order a prefix is matched.
pub const LINE_TYPES: [LineType; 4] = [
    LineType::Component,
    LineType::CoProduct,
    LineType::ByProduct,
    LineType::Scrap,
];

impl LineType {
    /// The name the screen writes.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Component => "Component",
            Self::CoProduct => "Co-Product",
            Self::ByProduct => "By-Product",
            Self::Scrap => "Scrap",
        }
    }
}

/// One line as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BomRow {
    /// The item, once picked.
    pub item: Option<StockItemId>,
    /// The text in the item box.
    pub item_text: String,
    /// The godown, once picked.
    pub godown: Option<GodownId>,
    /// The text in the godown box.
    pub godown_text: String,
    /// The Type of Item as typed.
    pub kind_text: String,
    /// The quantity for the unit of manufacture.
    pub qty_text: String,
    /// The Rate (%) of the cost, for a line made.
    pub rate_text: String,
}

impl BomRow {
    /// `true` when nothing is typed in the row.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.item.is_none()
            && self.godown.is_none()
            && [
                &self.item_text,
                &self.godown_text,
                &self.kind_text,
                &self.qty_text,
                &self.rate_text,
            ]
            .iter()
            .all(|t| t.trim().is_empty())
    }

    fn of(masters: &Masters, line: &BomLine) -> Self {
        let (kind, rate) = match line.kind {
            BomLineKind::Component => ("Component", None),
            BomLineKind::CoProduct { cost_percent } => ("Co-Product", Some(cost_percent)),
            BomLineKind::ByProduct { cost_percent } => ("By-Product", Some(cost_percent)),
            BomLineKind::Scrap { cost_percent } => ("Scrap", Some(cost_percent)),
        };
        Self {
            item: Some(line.item),
            item_text: masters
                .stock_items
                .get(&line.item)
                .map_or_else(String::new, |i| i.name.clone()),
            godown: Some(line.godown),
            godown_text: masters
                .godowns
                .get(&line.godown)
                .map_or_else(String::new, |g| g.name.clone()),
            kind_text: kind.to_owned(),
            qty_text: line.qty.0.normalize().to_string(),
            rate_text: rate.map_or_else(String::new, |r| r.0.normalize().to_string()),
        }
    }
}

/// The Type of Item a typed text names: the first of [`LINE_TYPES`] it starts, ignoring case;
/// blank is a Component.
#[must_use]
pub fn line_type(text: &str) -> Option<LineType> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return Some(LineType::Component);
    }
    LINE_TYPES
        .iter()
        .find(|n| n.name().to_lowercase() == t)
        .or_else(|| {
            LINE_TYPES
                .iter()
                .find(|n| n.name().to_lowercase().starts_with(&t))
        })
        .copied()
}

/// What the screen holds as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BomDraft {
    /// The stock item, once picked.
    pub item: Option<StockItemId>,
    /// The text in the stock item box.
    pub item_text: String,
    /// The Name of BOM.
    pub name: String,
    /// The Unit of manufacture.
    pub unit_text: String,
    /// The lines; the last is always blank.
    pub rows: Vec<BomRow>,
}

impl BomDraft {
    /// Keeps exactly one blank line at the end.
    pub fn keep_tail(&mut self) {
        while self.rows.len() > 1 && self.rows.iter().rev().take(2).all(BomRow::is_blank) {
            self.rows.pop();
        }
        if self.rows.last().is_none_or(|r| !r.is_blank()) {
            self.rows.push(BomRow::default());
        }
    }

    /// Fills the Name of BOM, the Unit of manufacture and the lines from the item's BOM named
    /// `name` (its first BOM when `name` is blank); a name the item has no BOM for keeps the name
    /// with no lines.
    pub fn load(&mut self, masters: &Masters) {
        let Some(item) = self.item.and_then(|id| masters.stock_items.get(&id)) else {
            return;
        };
        let wanted = self.name.trim().to_lowercase();
        let bom = item
            .boms
            .iter()
            .find(|b| wanted.is_empty() || b.name.trim().to_lowercase() == wanted);
        if let Some(b) = bom {
            self.name.clone_from(&b.name);
            self.unit_text = b.unit_of_manufacture.0.normalize().to_string();
            self.rows = b.lines.iter().map(|l| BomRow::of(masters, l)).collect();
        } else {
            "1".clone_into(&mut self.unit_text);
            self.rows = Vec::new();
        }
        self.keep_tail();
    }

    /// The BOM as typed.
    ///
    /// # Errors
    /// What does not read, naming the line.
    pub fn build(&self) -> Result<(StockItemId, Bom), String> {
        let item = self
            .item
            .ok_or_else(|| "choose the stock item the BOM is for".to_owned())?;
        let unit = number("Unit of manufacture", &self.unit_text)?;
        let mut lines = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            if row.is_blank() {
                continue;
            }
            let at = |why: String| format!("line {}: {why}", i.saturating_add(1));
            lines.push(row_line(row).map_err(at)?);
        }
        Ok((
            item,
            Bom {
                name: self.name.trim().to_owned(),
                unit_of_manufacture: Qty(unit),
                lines,
            },
        ))
    }
}

fn row_line(row: &BomRow) -> Result<BomLine, String> {
    let item = row.item.ok_or_else(|| match row.item_text.trim() {
        "" => "choose an item".to_owned(),
        t => format!("no item named \"{t}\""),
    })?;
    let godown = row.godown.ok_or_else(|| match row.godown_text.trim() {
        "" => "choose a godown".to_owned(),
        t => format!("no godown named \"{t}\""),
    })?;
    let kind = line_type(&row.kind_text).ok_or_else(|| {
        format!(
            "the Type of Item \"{}\" is none of {}",
            row.kind_text.trim(),
            LINE_TYPES.map(LineType::name).join(", ")
        )
    })?;
    let qty = Qty(number("quantity", &row.qty_text)?);
    let rate = || number("Rate (%)", &row.rate_text).map(|d| Rate(d.normalize()));
    let kind = match kind {
        LineType::CoProduct => BomLineKind::CoProduct {
            cost_percent: rate()?,
        },
        LineType::ByProduct => BomLineKind::ByProduct {
            cost_percent: rate()?,
        },
        LineType::Scrap => BomLineKind::Scrap {
            cost_percent: rate()?,
        },
        LineType::Component => {
            if !row.rate_text.trim().is_empty() {
                return Err("a component takes no Rate (%)".to_owned());
            }
            BomLineKind::Component
        }
    };
    Ok(BomLine {
        item,
        godown,
        qty,
        kind,
    })
}

/// Puts `bom` on the item as it is in the books now, replacing its BOM of the same name, and
/// saves it. `Err` is the reason nothing was saved.
fn save_job(api: &mut Api, item: StockItemId, bom: Bom) -> Result<String, String> {
    let books = match api.books() {
        Ok(Outcome::Value(b)) => b,
        Ok(Outcome::Unsupported(u)) => return Err(unsupported_text(&u)),
        Err(e) => return Err(e.to_string()),
    };
    let mut it = books
        .masters
        .stock_items
        .get(&item)
        .cloned()
        .ok_or_else(|| format!("there is no stock item {}", item.0))?;
    let opened = ledgerly_model::MasterSnapshot::StockItem(it.clone());
    let key = bom.name.trim().to_lowercase();
    let name = bom.name.clone();
    match it
        .boms
        .iter_mut()
        .find(|b| b.name.trim().to_lowercase() == key)
    {
        Some(old) => *old = bom,
        None => it.boms.push(bom),
    }
    let item_name = it.name.clone();
    match api.execute_alteration(&opened, &Command::AlterStockItem(it)) {
        Ok(Outcome::Value(_)) => {
            crate::shell::submit::note_changed();
            Ok(format!("Saved the BOM {name} of {item_name}."))
        }
        Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
        Err(e) => Err(e.to_string()),
    }
}

/// Which box has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BomField {
    /// The stock item.
    Item,
    /// The Name of BOM.
    Name,
    /// The Unit of manufacture.
    Unit,
    /// A line's item.
    LineItem(usize),
    /// A line's godown.
    LineGodown(usize),
    /// A line's Type of Item.
    LineKind(usize),
    /// A line's quantity.
    LineQty(usize),
    /// A line's Rate (%).
    LineRate(usize),
}

/// The notice under the lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BomNotice {
    /// What was saved.
    Saved(String),
    /// Why nothing was saved.
    Failed(String),
}

/// The Bill of materials screen.
pub struct BomScreen {
    /// Esc on typed text asks first.
    typed: crate::ui::leave::Typed,
    /// What is typed.
    pub draft: BomDraft,
    focus: BomField,
    focus_pending: bool,
    /// Keys typed while the keyboard moves to the next field (UX review F-23).
    type_ahead: crate::ui::form::TypeAhead,
    /// The field that had the keyboard when the last frame drew it.
    keyboard_on: Option<BomField>,
    notice: Option<BomNotice>,
    save: Latest<Result<String, String>>,
    tr: Tr,
}

impl std::fmt::Debug for BomScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BomScreen")
            .field("draft", &self.draft)
            .field("notice", &self.notice)
            .finish_non_exhaustive()
    }
}

impl Default for BomScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl BomScreen {
    /// An empty screen, the keyboard on the stock item.
    #[must_use]
    pub fn new() -> Self {
        let mut draft = BomDraft::default();
        draft.keep_tail();
        Self {
            typed: crate::ui::leave::Typed::default(),
            draft,
            focus: BomField::Item,
            focus_pending: true,
            type_ahead: crate::ui::form::TypeAhead::default(),
            keyboard_on: None,
            notice: None,
            save: Latest::default(),
            tr: crate::i18n::current(),
        }
    }

    /// The box that has the keyboard.
    #[must_use]
    pub fn focus(&self) -> BomField {
        self.focus
    }

    /// The notice.
    #[must_use]
    pub fn notice(&self) -> Option<&BomNotice> {
        self.notice.as_ref()
    }

    /// Whether a save is out.
    #[must_use]
    pub fn is_saving(&self) -> bool {
        self.save.is_pending()
    }

    /// Puts the keyboard on `field`.
    pub fn go(&mut self, field: BomField) {
        self.focus = field;
        self.focus_pending = true;
    }

    /// Enter on `field`: picks the first item or godown matching what is typed, writes out the
    /// Type of Item, then moves to the next box. Picking the stock item fills its first BOM;
    /// Enter on the Name of BOM fills the BOM of that name.
    pub fn submit(&mut self, masters: &Masters, field: BomField) {
        let next = match field {
            BomField::Item => {
                if !self.pick_item(masters) {
                    return;
                }
                self.draft.name.clear();
                self.draft.load(masters);
                BomField::Name
            }
            BomField::Name => {
                self.draft.load(masters);
                BomField::Unit
            }
            BomField::Unit => BomField::LineItem(0),
            BomField::LineItem(i) => {
                let blank = self.draft.rows.get(i).is_none_or(BomRow::is_blank);
                if blank {
                    self.go(BomField::LineItem(i));
                    return;
                }
                if !self.pick_line_item(masters, i) {
                    return;
                }
                BomField::LineGodown(i)
            }
            BomField::LineGodown(i) => {
                if !self.pick_godown(masters, i) {
                    return;
                }
                BomField::LineKind(i)
            }
            BomField::LineKind(i) => {
                if let Some(row) = self.draft.rows.get_mut(i)
                    && let Some(name) = line_type(&row.kind_text)
                {
                    name.name().clone_into(&mut row.kind_text);
                }
                BomField::LineQty(i)
            }
            BomField::LineQty(i) => BomField::LineRate(i),
            BomField::LineRate(i) => BomField::LineItem(i.saturating_add(1)),
        };
        self.draft.keep_tail();
        self.go(next);
    }

    fn pick_item(&mut self, masters: &Masters) -> bool {
        if self.draft.item.is_some() {
            return true;
        }
        let hits = crate::screens::item_invoice::search_items(masters, &self.draft.item_text);
        let Some(hit) = hits.first() else {
            self.notice = Some(BomNotice::Failed(format!(
                "No item named \"{}\".",
                self.draft.item_text.trim()
            )));
            return false;
        };
        self.draft.item = Some(hit.id);
        self.draft.item_text.clone_from(&hit.name);
        true
    }

    fn pick_line_item(&mut self, masters: &Masters, i: usize) -> bool {
        let Some(row) = self.draft.rows.get_mut(i) else {
            return false;
        };
        if row.item.is_some() {
            return true;
        }
        let hits = crate::screens::item_invoice::search_items(masters, &row.item_text);
        let Some(hit) = hits.first() else {
            self.notice = Some(BomNotice::Failed(format!(
                "No item named \"{}\".",
                row.item_text.trim()
            )));
            return false;
        };
        row.item = Some(hit.id);
        row.item_text.clone_from(&hit.name);
        if row.godown.is_none()
            && row.godown_text.trim().is_empty()
            && let [(id, g)] = masters.godowns.iter().collect::<Vec<_>>().as_slice()
        {
            row.godown = Some(**id);
            row.godown_text.clone_from(&g.name);
        }
        true
    }

    fn pick_godown(&mut self, masters: &Masters, i: usize) -> bool {
        let Some(row) = self.draft.rows.get_mut(i) else {
            return false;
        };
        if row.godown.is_some() {
            return true;
        }
        let hits = crate::screens::item_invoice::search_godowns(masters, &row.godown_text);
        let Some(hit) = hits.first() else {
            self.notice = Some(BomNotice::Failed(format!(
                "No godown named \"{}\".",
                row.godown_text.trim()
            )));
            return false;
        };
        row.godown = Some(hit.id);
        row.godown_text.clone_from(&hit.name);
        true
    }

    /// Typing in a box forgets what was picked there.
    pub fn typed(&mut self, field: BomField) {
        match field {
            BomField::Item => self.draft.item = None,
            BomField::LineItem(i) => {
                if let Some(r) = self.draft.rows.get_mut(i) {
                    r.item = None;
                }
            }
            BomField::LineGodown(i) => {
                if let Some(r) = self.draft.rows.get_mut(i) {
                    r.godown = None;
                }
            }
            BomField::Name
            | BomField::Unit
            | BomField::LineKind(_)
            | BomField::LineQty(_)
            | BomField::LineRate(_) => {}
        }
        self.draft.keep_tail();
    }

    /// Ctrl+D: removes the line the keyboard is on.
    pub fn delete_line(&mut self) {
        let (BomField::LineItem(i)
        | BomField::LineGodown(i)
        | BomField::LineKind(i)
        | BomField::LineQty(i)
        | BomField::LineRate(i)) = self.focus
        else {
            return;
        };
        if i < self.draft.rows.len() {
            self.draft.rows.remove(i);
        }
        self.draft.keep_tail();
        let last = self.draft.rows.len().saturating_sub(1);
        self.go(BomField::LineItem(i.min(last)));
    }

    /// Ctrl+A: reads the BOM, then saves it on the worker. A line that cannot be read sends
    /// nothing.
    pub fn ask_save(&mut self, api: Option<&crate::worker::ApiWorker>) {
        if self.save.is_pending() {
            return;
        }
        let (item, bom) = match self.draft.build() {
            Ok(b) => b,
            Err(why) => {
                self.notice = Some(BomNotice::Failed(crate::i18n::tf(
                    "s110.say.not_saved",
                    &[("reason", &why)],
                )));
                return;
            }
        };
        let Some(worker) = api else {
            self.notice = Some(BomNotice::Failed(
                "Not saved: no company is open".to_owned(),
            ));
            return;
        };
        self.notice = None;
        self.save.start(worker, move |api| save_job(api, item, bom));
    }

    fn tick(&mut self, ui: &egui::Ui) {
        match self.save.poll() {
            Some(Done::Ready(Ok(saved))) => {
                self.typed.saved();
                self.notice = Some(BomNotice::Saved(saved));
            }
            Some(Done::Ready(Err(why))) => {
                self.notice = Some(BomNotice::Failed(crate::i18n::tf(
                    "s110.say.not_saved",
                    &[("reason", &why)],
                )));
            }
            Some(Done::Lost) => {
                self.notice = Some(BomNotice::Failed(
                    "Not saved: the engine stopped before the save ran".to_owned(),
                ));
            }
            None => {}
        }
        if self.save.is_pending() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }
}

/// The stock items with a BOM, for the hint under the stock item box.
#[must_use]
pub fn items_with_boms(books: &Books) -> Vec<String> {
    books
        .masters
        .stock_items
        .values()
        .filter(|i| !i.boms.is_empty())
        .map(|i| i.name.clone())
        .collect()
}

impl Screen for BomScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.lit("Bill of materials")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(
            tr.lit("A stock item's components and what else it makes, for one unit of manufacture"),
        )
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        vec![
            KeyHint::new("Enter", tr.t("voucher.key.next_field")),
            KeyHint::new("Ctrl+D", tr.t("voucher.key.delete_line")),
            KeyHint::new("Ctrl+A", tr.t("voucher.save")),
            KeyHint::new("Esc", tr.t("chrome.back")),
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        if self.type_ahead.lost_keyboard(ui.ctx(), false) {
            self.focus_pending = true;
        }
        let settled = !self.focus_pending && self.keyboard_on == Some(self.focus);
        self.type_ahead.begin(ui.ctx(), settled);
        self.tick(ui);
        self.typed.guard(ui, true);
        let busy = self.save.is_pending();
        let (save, delete, back) = ui.ctx().input_mut(|i| {
            if busy {
                return (false, false, false);
            }
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::A),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::D),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if delete {
            self.delete_line();
        }
        let Some(books) = ctx.books.as_ref() else {
            crate::ui::skeleton::waiting_for_books(
                ui,
                ctx.api.is_some(),
                &self.title(&self.tr),
                &crate::screens::voucher_entry::no_books_text(ctx, &self.tr),
            );
            return ScreenAction::Stay;
        };
        let masters = books.masters.clone();
        let clicked = self.draw(ui, &masters, &items_with_boms(books));
        if save || clicked {
            self.ask_save(ctx.api.as_ref());
        }
        if back {
            ScreenAction::Pop
        } else {
            ScreenAction::Stay
        }
    }
}
