//! The Price List screen (round s25, mock `price-list.*`): the rates and discounts by quantity of
//! one Price Level from one Applicable From date, for the items of a stock group.
//!
//! Sources, read 2026-11-29: the set up price list page
//! (<https://help.tallysolutions.com/set-up-price-list/>): Price Lists (Stock Group), reached from
//! Create Master; a stock group, a Price Level and an Applicable From date; for each item rows of
//! From, Less than, Rate and Disc. %. The price list page
//! (<https://help.tallysolutions.com/price-list/>).
//!
//! What is ours: "All items" as a choice beside the stock groups; a stock group taking the items
//! of its sub-groups too; the rows prefilled from the list with exactly that level and date (an
//! earlier list is not copied forward). The screen works out no rate. It reads what was typed,
//! refuses a row it cannot read before anything is sent, and alters each changed item in turn
//! (there is no command that alters several at once); the engine checks each list
//! (`ledgerly_stock::prices::check_item`), and its refusal is the notice, naming the item and the
//! items saved before it.

mod draw;

use std::collections::BTreeSet;
use std::str::FromStr;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, Decimal, FinancialYear, Outcome, Qty, Rate, StockGroupId, StockItemId};
use ledgerly_model::{Books, Masters, PriceList, PriceSlab, StockItem};

use crate::i18n::Tr;
use crate::screens::price_levels::PriceLevels;
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date};
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::{AppCtx, Screen, ScreenAction};

/// Which items the screen lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Every stock item (ours; the help page has only stock groups).
    AllItems,
    /// The items of a stock group and its sub-groups.
    Group(StockGroupId),
}

/// One slab row as typed: From, Less Than, Rate and Disc %. A row with every cell blank is left
/// out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SlabRow {
    /// From quantity; blank is no lower bound.
    pub from: String,
    /// Less Than quantity; blank is no upper bound.
    pub less_than: String,
    /// Rate per the item's unit.
    pub rate: String,
    /// Disc %; blank is none.
    pub discount: String,
}

impl SlabRow {
    /// A row with these four cells.
    #[must_use]
    pub fn new(from: &str, less_than: &str, rate: &str, discount: &str) -> Self {
        Self {
            from: from.to_owned(),
            less_than: less_than.to_owned(),
            rate: rate.to_owned(),
            discount: discount.to_owned(),
        }
    }

    fn is_blank(&self) -> bool {
        self.from.trim().is_empty()
            && self.less_than.trim().is_empty()
            && self.rate.trim().is_empty()
            && self.discount.trim().is_empty()
    }

    /// The row as the engine holds a slab, shown exactly as stored.
    fn of(slab: &PriceSlab) -> Self {
        let text = |d: Option<Decimal>| d.map_or_else(String::new, |d| d.to_string());
        Self {
            from: text(slab.from.map(|q| q.0)),
            less_than: text(slab.less_than.map(|q| q.0)),
            rate: slab.rate.0.to_string(),
            discount: text(slab.discount_percent.map(|r| r.0)),
        }
    }
}

/// One item's block of rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemBlock {
    /// The item.
    pub item: StockItemId,
    /// Its name.
    pub name: String,
    /// The symbol of its unit, the unit the rates are per.
    pub unit: String,
    /// The rows as typed.
    pub rows: Vec<SlabRow>,
    /// The slabs of the item's list with this level and date when it was read; `None` when it
    /// has none.
    existing: Option<Vec<PriceSlab>>,
}

/// One item whose list changes: its new slabs, or none to remove the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceChange {
    /// The item.
    pub item: StockItemId,
    /// Its name, for the notice.
    pub name: String,
    /// The new slabs; empty removes the item's list of this level and date.
    pub slabs: Vec<PriceSlab>,
}

/// Puts `slabs` as `item`'s list of `level` from `from`, replacing the list of that level and
/// date it has; empty `slabs` removes that list. Every other list is kept.
pub fn replace_list(item: &mut StockItem, level: &str, from: Date, slabs: Vec<PriceSlab>) {
    let at = item
        .prices
        .iter()
        .position(|p| p.level == level && p.applicable_from == from);
    match (at, slabs.is_empty()) {
        (Some(i), true) => {
            item.prices.remove(i);
        }
        (Some(i), false) => {
            if let Some(list) = item.prices.get_mut(i) {
                list.slabs = slabs;
            }
        }
        (None, true) => {}
        (None, false) => item.prices.push(PriceList {
            level: level.to_owned(),
            applicable_from: from,
            slabs,
        }),
    }
}

/// The stock groups `group` and every group under it.
fn group_and_below(masters: &Masters, group: StockGroupId) -> BTreeSet<StockGroupId> {
    let mut out = BTreeSet::from([group]);
    // Each pass adds the children of what is in; a tree is done within as many passes as it has
    // groups (a cycle the engine refuses cannot loop here either).
    for _ in 0..masters.stock_groups.len() {
        let before = out.len();
        for g in masters.stock_groups.values() {
            if g.parent.is_some_and(|p| out.contains(&p)) {
                out.insert(g.id);
            }
        }
        if out.len() == before {
            break;
        }
    }
    out
}

/// What the screen holds as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceListDraft {
    /// Which items.
    pub scope: Scope,
    /// The Price Level as typed (an existing one or a new name).
    pub level: String,
    /// Applicable From as typed.
    pub from_text: String,
    /// One block per item, by name.
    pub blocks: Vec<ItemBlock>,
}

/// Reads a typed number: digits, one decimal point and a leading minus (a figure below zero is
/// the engine's to refuse). Blank is `None`.
fn number(field: &str, text: &str) -> Result<Option<Decimal>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let plain = t
        .strip_prefix('-')
        .unwrap_or(t)
        .bytes()
        .all(|b| b.is_ascii_digit() || b == b'.');
    Decimal::from_str(t)
        .ok()
        .filter(|_| plain)
        .map(Some)
        .ok_or_else(|| format!("{field}: '{t}' is not a number"))
}

impl PriceListDraft {
    /// The blocks of the items in `scope`, by name, each with the rows of its `level` list from
    /// `from` (none when it has no such list).
    #[must_use]
    pub fn load(
        masters: &Masters,
        scope: Scope,
        level: &str,
        from: Option<Date>,
    ) -> Vec<ItemBlock> {
        let groups = match scope {
            Scope::AllItems => None,
            Scope::Group(g) => Some(group_and_below(masters, g)),
        };
        let level = level.trim();
        let mut blocks: Vec<ItemBlock> = masters
            .stock_items
            .values()
            .filter(|it| {
                groups
                    .as_ref()
                    .is_none_or(|gs| it.group.is_some_and(|g| gs.contains(&g)))
            })
            .map(|it| {
                let existing = from.and_then(|d| {
                    it.prices
                        .iter()
                        .find(|p| p.level == level && p.applicable_from == d)
                        .map(|p| p.slabs.clone())
                });
                ItemBlock {
                    item: it.id,
                    name: it.name.clone(),
                    unit: masters
                        .units
                        .get(&it.unit)
                        .map_or_else(String::new, |u| u.symbol.clone()),
                    rows: existing
                        .as_ref()
                        .map_or_else(Vec::new, |s| s.iter().map(SlabRow::of).collect()),
                    existing,
                }
            })
            .collect();
        blocks.sort_by_cached_key(|b| (b.name.to_lowercase(), b.item));
        blocks
    }

    /// The items whose list differs from what was read, with their new slabs, in the order
    /// shown.
    ///
    /// # Errors
    /// The first row that cannot be read, naming the item and the row; nothing is to be sent then.
    pub fn changes(&self) -> Result<Vec<PriceChange>, String> {
        let mut out = Vec::new();
        for block in &self.blocks {
            let mut slabs = Vec::new();
            for (i, row) in block.rows.iter().enumerate() {
                if row.is_blank() {
                    continue;
                }
                let at = |e: String| format!("{}, row {}: {e}", block.name, i.saturating_add(1));
                let rate = number("Rate", &row.rate)
                    .map_err(at)?
                    .ok_or_else(|| at("Rate: type the rate".to_owned()))?;
                slabs.push(PriceSlab {
                    from: number("From", &row.from).map_err(at)?.map(Qty),
                    less_than: number("Less Than", &row.less_than).map_err(at)?.map(Qty),
                    rate: Rate(rate),
                    discount_percent: number("Disc %", &row.discount).map_err(at)?.map(Rate),
                });
            }
            let before = block.existing.as_deref().unwrap_or_default();
            if slabs != before {
                out.push(PriceChange {
                    item: block.item,
                    name: block.name.clone(),
                    slabs,
                });
            }
        }
        Ok(out)
    }
}

/// What the save job answers: the items saved, then the item the engine refused and why.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SaveReply {
    saved: Vec<(StockItemId, Vec<PriceSlab>)>,
    saved_names: Vec<String>,
    failed: Option<(String, String)>,
}

/// Alters each item of `changes` in turn, each taken from the books as they are at that moment so
/// nothing saved meanwhile is lost; stops at the first the engine refuses.
fn save_job(api: &mut Api, level: &str, from: Date, changes: Vec<PriceChange>) -> SaveReply {
    let mut reply = SaveReply {
        saved: Vec::new(),
        saved_names: Vec::new(),
        failed: None,
    };
    for change in changes {
        let outcome = api
            .books()
            .map_err(|e| e.to_string())
            .and_then(|b| match b {
                Outcome::Value(books) => books
                    .masters
                    .stock_items
                    .get(&change.item)
                    .cloned()
                    .ok_or_else(|| "the item no longer exists".to_owned()),
                Outcome::Unsupported(u) => Err(unsupported_text(&u)),
            });
        let mut item = match outcome {
            Ok(item) => item,
            Err(reason) => {
                reply.failed = Some((change.name, reason));
                break;
            }
        };
        replace_list(&mut item, level, from, change.slabs.clone());
        match api.execute(Command::AlterStockItem(item)) {
            Ok(Outcome::Value(_)) => {
                reply.saved.push((change.item, change.slabs));
                reply.saved_names.push(change.name);
            }
            Ok(Outcome::Unsupported(u)) => {
                reply.failed = Some((change.name, unsupported_text(&u)));
                break;
            }
            Err(e) => {
                reply.failed = Some((change.name, e.to_string()));
                break;
            }
        }
    }
    if !reply.saved.is_empty() {
        crate::shell::submit::note_changed();
    }
    reply
}

/// The notice under the rows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Notice {
    Saved(String),
    Failed(String),
}

/// The Price List screen.
pub struct PriceListScreen {
    draft: PriceListDraft,
    /// What the blocks were read for: the scope, the level and the date.
    loaded: Option<(Scope, String, Option<Date>)>,
    fy: Option<FinancialYear>,
    levels: PriceLevels,
    save: Latest<SaveReply>,
    /// The level and date the save out is for.
    saving: Option<(String, Date)>,
    notice: Option<Notice>,
    tr: Tr,
}

impl std::fmt::Debug for PriceListScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PriceListScreen")
            .field("draft", &self.draft)
            .field("notice", &self.notice)
            .finish_non_exhaustive()
    }
}

impl PriceListScreen {
    /// The screen over all items, with no level yet and Applicable From `today`.
    #[must_use]
    pub fn new(today: Date) -> Self {
        Self {
            draft: PriceListDraft {
                scope: Scope::AllItems,
                level: String::new(),
                from_text: format_entry_date(today),
                blocks: Vec::new(),
            },
            loaded: None,
            fy: None,
            levels: PriceLevels::new(),
            save: Latest::default(),
            saving: None,
            notice: None,
            tr: crate::i18n::current(),
        }
    }

    /// What is typed.
    #[must_use]
    pub fn draft(&self) -> &PriceListDraft {
        &self.draft
    }

    /// What is typed, to change it (the blocks are read again when the scope, level or date
    /// changes).
    pub fn draft_mut(&mut self) -> &mut PriceListDraft {
        &mut self.draft
    }

    /// The rows of `item`'s block, to type in.
    pub fn rows_mut(&mut self, item: StockItemId) -> Option<&mut Vec<SlabRow>> {
        self.draft
            .blocks
            .iter_mut()
            .find(|b| b.item == item)
            .map(|b| &mut b.rows)
    }

    /// The price levels from the engine, once it answered.
    #[must_use]
    pub fn levels(&self) -> &[String] {
        self.levels.levels()
    }

    /// Whether the engine has answered with the levels.
    #[must_use]
    pub fn levels_loaded(&self) -> bool {
        self.levels.is_loaded()
    }

    /// Whether the typed level is one no list names yet (a new level).
    #[must_use]
    pub fn is_new_level(&self) -> bool {
        let level = self.draft.level.trim();
        !level.is_empty()
            && self.levels.is_loaded()
            && !self.levels.levels().iter().any(|l| l == level)
    }

    /// The Applicable From date typed, when it reads as one.
    fn applicable_from(&self) -> Option<Date> {
        parse_entry_date(&self.draft.from_text, self.fy?).ok()
    }

    /// Reads the blocks again when the scope, level or date changed since they were read. Rows
    /// typed for the earlier choice go with it.
    pub fn follow(&mut self, books: &Books) {
        if self.fy.is_none() {
            self.fy = FinancialYear::containing(books.company.fy_start).ok();
        }
        let key = (
            self.draft.scope,
            self.draft.level.trim().to_owned(),
            self.applicable_from(),
        );
        if self.loaded.as_ref() != Some(&key) {
            self.draft.blocks = PriceListDraft::load(&books.masters, key.0, &key.1, key.2);
            self.loaded = Some(key);
        }
    }

    /// Whether a save is out.
    #[must_use]
    pub fn is_saving(&self) -> bool {
        self.save.is_pending()
    }

    /// The notice: what was saved, or why not.
    #[must_use]
    pub fn notice_text(&self) -> Option<&str> {
        match &self.notice {
            Some(Notice::Saved(s) | Notice::Failed(s)) => Some(s),
            None => None,
        }
    }

    /// Whether the notice is a refusal.
    #[must_use]
    pub fn notice_is_error(&self) -> bool {
        matches!(self.notice, Some(Notice::Failed(_)))
    }

    /// Ctrl+A: reads every row, then alters each changed item on the worker. A row that cannot
    /// be read, a blank level or an unreadable date sends nothing.
    pub fn ask_save(&mut self, api: Option<&crate::worker::ApiWorker>) {
        if self.save.is_pending() {
            return;
        }
        let level = self.draft.level.trim().to_owned();
        let not_saved =
            |tr: &Tr, why: &str| Notice::Failed(tr.tf("price_list.not_saved", &[("reason", why)]));
        if level.is_empty() {
            self.notice = Some(not_saved(&self.tr, &self.tr.t("price_list.no_level")));
            return;
        }
        let Some(from) = self.applicable_from() else {
            let why = match self.fy {
                Some(fy) => parse_entry_date(&self.draft.from_text, fy)
                    .err()
                    .map_or_else(String::new, |e| e.to_string()),
                None => self.tr.t("price_list.no_company"),
            };
            self.notice = Some(not_saved(&self.tr, &why));
            return;
        };
        let changes = match self.draft.changes() {
            Ok(c) => c,
            Err(why) => {
                self.notice = Some(not_saved(&self.tr, &why));
                return;
            }
        };
        if changes.is_empty() {
            self.notice = Some(Notice::Saved(self.tr.t("price_list.nothing_changed")));
            return;
        }
        let Some(worker) = api else {
            self.notice = Some(not_saved(&self.tr, &self.tr.t("price_list.no_company")));
            return;
        };
        self.notice = None;
        self.saving = Some((level.clone(), from));
        self.save
            .start(worker, move |api| save_job(api, &level, from, changes));
    }

    /// Takes the save's answer: the items saved now hold their new list (their rows stay as
    /// typed); a refusal is the notice, with the items saved before it.
    fn take_save(&mut self, reply: SaveReply) {
        let (level, from) = match self.saving.take() {
            Some((level, from)) => (level, Some(from)),
            None => (String::new(), None),
        };
        for (item, slabs) in &reply.saved {
            if let Some(block) = self.draft.blocks.iter_mut().find(|b| b.item == *item) {
                block.existing = (!slabs.is_empty()).then(|| slabs.clone());
            }
        }
        let names = reply.saved_names.join(", ");
        self.notice = Some(match reply.failed {
            Some((item, reason)) => {
                let mut text = self.tr.tf(
                    "price_list.not_saved",
                    &[("reason", &format!("{item}: {reason}"))],
                );
                if !reply.saved_names.is_empty() {
                    text.push(' ');
                    text.push_str(&self.tr.tf("price_list.saved_before", &[("items", &names)]));
                }
                Notice::Failed(text)
            }
            None => Notice::Saved(self.tr.tf(
                "price_list.saved",
                &[
                    ("level", &level),
                    (
                        "date",
                        &from.map_or_else(String::new, crate::ui::format::date),
                    ),
                    ("items", &names),
                ],
            )),
        });
    }

    fn tick(&mut self, ui: &egui::Ui, ctx: &AppCtx) {
        if let Some(books) = ctx.books.as_ref() {
            if self.levels.tick(books, ctx.api.as_ref()) {
                ui.ctx().request_repaint();
            }
            self.follow(books);
        }
        match self.save.poll() {
            Some(Done::Ready(reply)) => self.take_save(reply),
            Some(Done::Lost) => {
                self.saving = None;
                self.notice = Some(Notice::Failed(self.tr.tf(
                    "price_list.not_saved",
                    &[("reason", &self.tr.t("price_list.lost"))],
                )));
            }
            None => {}
        }
        if self.save.is_pending() {
            ui.ctx().request_repaint();
        }
    }
}

impl Screen for PriceListScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("price_list.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(tr.t("price_list.subtitle"))
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        tr.t("price_list.key_bar")
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        vec![
            KeyHint::new("Ctrl+A", tr.t("price_list.save")),
            KeyHint::new("Esc", tr.t("chrome.back")),
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        self.tick(ui, ctx);
        let (save, back) = ui.ctx().input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::A),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        let clicked = self.draw(ui, ctx.books.as_ref().map(|b| &b.masters));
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
