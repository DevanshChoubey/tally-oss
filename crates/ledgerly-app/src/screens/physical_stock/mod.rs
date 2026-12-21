//! The physical stock voucher (round s25): the quantity counted of each item in each godown, to
//! which the books are adjusted.
//!
//! Sources, read 2026-11-29: the physical stock page (<https://help.tallysolutions.com/physical-stock/>):
//! the item, its godown and batch and the quantity counted, and the inventory in the books is
//! adjusted to the count. Key Ctrl+F7: the keyboard shortcut page, read 2026-11-23
//! (`docs/research/02-ux-keyboard.md` section 3.2). The screen is drawn to the mock's
//! `physical-stock.*` states (`design/mock-v2/index.html`).
//!
//! The screen holds no stock logic (rule C4). The Book column is the engine's quantity held for
//! the item and godown before the count's date (`Api::stock_positions`); the screen works out no
//! difference. The engine takes a shortage out at the item's costing method and refuses an
//! excess, whose value no page gives, and the screen shows its reason.

mod alter;
mod draft;
mod draw;

pub use draft::{CountDraft, CountError, CountRow};

use egui::Ui;
use ledgerly_api::StockPosition;
use ledgerly_core::{Date, Decimal, FinancialYear, Outcome, Qty, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Books, Masters, NumberingMethod};

use crate::i18n::Tr;
use crate::keymap::{self, Action, Keymap};
use crate::screen::KeyHint;
use crate::screens::create_on_top::{CreateOnTop, OnTop};
use crate::screens::item_invoice::extras::Extras;
use crate::screens::number_box::NumberBox;
use crate::screens::stock_alter::{self, StockAlteration};
use crate::screens::stock_journal::asks_godown;
use crate::screens::voucher_entry::{OpenError, format_entry_date, parse_entry_date};
use crate::shell::submit::{self, CommandReply};
use crate::worker::{Poll, Ticket};
use crate::{AppCtx, Screen, ScreenAction};

/// The box that has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountField {
    /// The date.
    Date,
    /// The Voucher no. box of a Manual or Automatic (Manual Override) type (round s40).
    Number,
    /// The item of a row.
    Item(usize),
    /// The godown of a row (a company with more than one godown).
    Godown(usize),
    /// The batch of a row whose item is kept in batches (round s27).
    Batch(usize),
    /// The quantity counted of a row.
    Counted(usize),
    /// The godown of further allocation `k` of a row's line (round s34).
    SpreadGodown(usize, usize),
    /// The count of further allocation `k` of a row's line (round s34).
    SpreadQty(usize, usize),
    /// The narration.
    Narration,
}

/// The note under the lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CountNotice {
    /// What happened.
    Info(String),
    /// Why nothing was saved.
    Error(String),
}

/// What the Book column shows for a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Book {
    /// The engine has not answered yet.
    Asking,
    /// The engine's quantity held, in the item's unit; zero when the engine lists no holding.
    Held(Qty),
    /// The engine gives no quantity, and why.
    Missing(String),
}

/// The worker's answer for the quantities held.
type HeldReply = Result<Outcome<Vec<StockPosition>>, String>;

/// The physical stock entry screen.
pub struct PhysicalStockScreen {
    tr: Tr,
    keymap: Keymap,
    type_name: String,
    fy: FinancialYear,
    /// The count as typed.
    pub draft: CountDraft,
    focus: CountField,
    focus_pending: bool,
    /// Keys typed while the keyboard moves to the next field (UX review F-23).
    type_ahead: crate::ui::form::TypeAhead,
    /// Alt+C on an item: the stock item's own form on top of the voucher.
    create: Option<Box<CreateOnTop>>,
    /// The field that had the keyboard when the last frame drew it.
    keyboard_on: Option<CountField>,
    pick: usize,
    notice: Option<CountNotice>,
    confirm_discard: bool,
    outbox: Option<ledgerly_model::Voucher>,
    posting: Option<Ticket<CommandReply>>,
    extras: Extras,
    /// The engine's quantities held on the day before the count, as asked for that count date.
    held: Option<(Date, Result<Vec<StockPosition>, String>)>,
    held_ticket: Option<(Date, Ticket<HeldReply>)>,
    /// The saved count this screen alters (round s33), with the draft it opened as.
    alteration: Option<Box<StockAlteration<CountDraft>>>,
    /// The Voucher no. box (round s40, the `number_box` module).
    number: NumberBox,
}

impl std::fmt::Debug for PhysicalStockScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhysicalStockScreen")
            .field("draft", &self.draft)
            .field("focus", &self.focus)
            .field("notice", &self.notice)
            .finish_non_exhaustive()
    }
}

impl PhysicalStockScreen {
    /// A new count of the company's first active physical stock voucher type, dated `today`, in
    /// financial year `fy`.
    ///
    /// Returns `Unsupported` when the company has no such voucher type, or does not keep
    /// inventory.
    ///
    /// # Errors
    /// [`OpenError`] is kept for the shape the other entry screens share; none is raised today.
    pub fn open(books: &Books, fy: FinancialYear, today: Date) -> Result<Outcome<Self>, OpenError> {
        let what = "a physical stock voucher";
        if !books.company.features.inventory {
            return Ok(Outcome::unsupported(
                what,
                "the company does not keep inventory (F11)",
            ));
        }
        let Some(vt) = books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::PhysicalStock && t.active)
        else {
            return Ok(Outcome::unsupported(
                what,
                "the company has no active Physical Stock voucher type",
            ));
        };
        Ok(Outcome::Value(
            Self::for_type(vt.id, vt.name.clone(), fy, today).numbered(vt.numbering.method),
        ))
    }

    /// A new count of voucher type `type_id`, called `type_name`.
    #[must_use]
    pub fn for_type(
        type_id: VoucherTypeId,
        type_name: String,
        fy: FinancialYear,
        today: Date,
    ) -> Self {
        Self {
            tr: Tr::default(),
            keymap: keymap::classic(),
            type_name,
            fy,
            draft: CountDraft::new(type_id, format_entry_date(today)),
            focus: CountField::Item(0),
            focus_pending: true,
            type_ahead: crate::ui::form::TypeAhead::default(),
            create: None,
            keyboard_on: None,
            pick: 0,
            notice: None,
            confirm_discard: false,
            outbox: None,
            posting: None,
            extras: Extras::default(),
            held: None,
            held_ticket: None,
            alteration: None,
            number: NumberBox::new(NumberingMethod::Automatic),
        }
    }

    /// Opens saved physical stock voucher `id` for alteration (round s33; the rules are in the `stock_alter` module): the
    /// draft holds its date, counts and narration, and saving sends `AlterVoucher` for the same
    /// id.
    ///
    /// `Unsupported` when the rows cannot hold the voucher without changing it; the caller shows
    /// the voucher for display instead.
    ///
    /// # Errors
    /// [`OpenError`] when the voucher or its type is missing, or the type is inactive.
    pub fn alter(
        books: &Books,
        id: ledgerly_core::VoucherId,
        fy: FinancialYear,
    ) -> Result<Outcome<Self>, OpenError> {
        let stored = books
            .vouchers
            .get(&id)
            .ok_or(OpenError::UnknownVoucher(id))?;
        let vt = books
            .masters
            .voucher_types
            .get(&stored.type_id)
            .ok_or(OpenError::UnknownVoucherType(stored.type_id))?;
        if !vt.active {
            return Err(OpenError::Inactive(vt.name.clone()));
        }
        if vt.base != BaseVoucherKind::PhysicalStock {
            return Ok(Outcome::unsupported(
                alter::WHAT,
                format!("'{}' is not a physical stock voucher type", vt.name),
            ));
        }
        let masters = &books.masters;
        let draft =
            match stock_alter::checked(alter::WHAT, stored, alter::draft_of(stored, masters), |d| {
                d.build(masters, fy).map_err(|e| e.to_string())
            }) {
                Outcome::Value(d) => d,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
        let mut screen = Self::for_type(vt.id, vt.name.clone(), fy, stored.date);
        screen.draft = draft.clone();
        screen.alteration = Some(Box::new(StockAlteration {
            stored: stored.clone(),
            opened: draft,
            saved: false,
        }));
        Ok(Outcome::Value(screen))
    }

    /// The saved count this screen alters, if it alters one.
    #[must_use]
    pub fn altering(&self) -> Option<&ledgerly_model::Voucher> {
        self.alteration.as_ref().map(|a| &a.stored)
    }

    /// Whether anything is typed: in alteration, whether the draft differs from the one it
    /// opened as.
    #[must_use]
    pub fn is_typed(&self) -> bool {
        match &self.alteration {
            Some(a) => self.draft != a.opened,
            None => !self.draft.is_blank(),
        }
    }

    /// Replaces the key map the screen reads its keys from.
    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
    }

    /// The box that has the keyboard.
    #[must_use]
    pub fn focus(&self) -> CountField {
        self.focus
    }

    /// The note under the lines.
    #[must_use]
    pub fn notice(&self) -> Option<&CountNotice> {
        self.notice.as_ref()
    }

    /// The number the engine predicts for the voucher, once it has answered.
    #[must_use]
    pub fn predicted_number(&self) -> Option<&str> {
        self.extras.number.as_deref()
    }

    /// Sets the engine's quantities held for a count dated `date` (as its answer does; for tests
    /// and captures without a worker).
    pub fn set_held(&mut self, date: Date, rows: Vec<StockPosition>) {
        self.held = Some((date, Ok(rows)));
    }

    /// Sets the number the engine predicts (as its answer does; for captures without a worker).
    pub fn set_predicted_number(&mut self, number: Option<String>) {
        self.extras.number = number;
    }

    /// What the Book column shows for row `i`: `None` while the row names no item and godown.
    #[must_use]
    pub fn book(&self, masters: &Masters, i: usize) -> Option<Book> {
        let row = self.draft.rows.get(i)?;
        let item = match row.stock_item(masters) {
            Ok(item) => item,
            Err(reason) => return row.item.map(|_| Book::Missing(reason)),
        };
        let godown = row.godown_of(masters).ok()?;
        let Ok(batch) = row.batch_of(masters, item) else {
            return None;
        };
        let Ok(date) = parse_entry_date(&self.draft.date_text, self.fy) else {
            return Some(Book::Missing("the date does not read".to_owned()));
        };
        let Some((_, held)) = self.held.as_ref().filter(|(d, _)| *d == date) else {
            return Some(Book::Asking);
        };
        match held {
            Ok(rows) => {
                let qty = rows
                    .iter()
                    .find(|p| p.item == item.id && p.godown == godown && p.batch == batch)
                    .map_or(Qty(Decimal::ZERO), |p| p.qty);
                Some(Book::Held(qty))
            }
            Err(reason) => Some(Book::Missing(reason.clone())),
        }
    }

    /// Puts the keyboard on `field`.
    pub fn go(&mut self, field: CountField) {
        self.focus = field;
        self.focus_pending = true;
        self.pick = 0;
    }

    /// Ctrl+A: checks the count and, when it builds, leaves it for posting
    /// ([`Self::take_save_request`]).
    pub fn save(&mut self, masters: &Masters) {
        // Nothing is saved while "Discard?" waits for its answer, whatever asked for the save.
        if self.confirm_discard {
            return;
        }
        match self.draft.build(masters, self.fy) {
            Ok(mut v) => {
                // A number typed in the box is the voucher's; an untouched prefill is left to
                // the engine (round s40).
                v.number = self.number.typed(self.alteration.is_some()).map(Into::into);
                self.outbox = Some(match &self.alteration {
                    Some(a) => stock_alter::merged(&a.stored, &v),
                    None => v,
                });
                self.notice = Some(CountNotice::Info(crate::i18n::lit(
                    "Checking with the engine...",
                )));
            }
            Err(e) => self.notice = Some(CountNotice::Error(e.to_string())),
        }
    }

    /// Numbers the voucher as its type does (round s40): call with the type's numbering method.
    #[must_use]
    pub fn numbered(mut self, method: NumberingMethod) -> Self {
        self.number = NumberBox::new(method);
        if self.number.shows(false) && method == NumberingMethod::Manual {
            self.focus = CountField::Number;
        }
        self
    }

    /// Whether the head has a Voucher no. box: a new voucher of a Manual or Automatic (Manual
    /// Override) type (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-07).
    #[must_use]
    pub fn shows_number_box(&self) -> bool {
        self.number.shows(self.alteration.is_some())
    }

    /// The line under the Voucher no. box of an Automatic (Manual Override) type, naming the
    /// prefilled number.
    #[must_use]
    pub fn number_hint(&self) -> Option<String> {
        self.number.hint(&self.type_name, self.alteration.is_some())
    }

    /// The page head's bold title and the number drawn after it in the lighter span. An
    /// alteration's head is "{type} alteration" and its number (mock `physical-stock.alter`, round s52); a new
    /// voucher's is the title and [`Self::number_heading`].
    #[must_use]
    pub fn heading(&self, tr: &crate::i18n::Tr) -> (String, Option<String>) {
        match &self.alteration {
            Some(a) => crate::ui::page_head::alteration_head(
                tr,
                &tr.lit(&self.type_name),
                a.stored.number.as_deref(),
            ),
            None => (crate::Screen::page_title(self, tr), self.number_heading()),
        }
    }

    /// The number the page heading shows for a new voucher: `N<Auto>` for Multi-user Auto, the
    /// box's number for a type with the box, the engine's next number otherwise. `None` when
    /// altering (the title names the number then).
    #[must_use]
    pub fn number_heading(&self) -> Option<String> {
        if self.alteration.is_some() {
            return None;
        }
        self.number.heading(self.extras.number.as_deref())
    }

    /// The Voucher no. box as typed.
    #[must_use]
    pub fn number_text(&self) -> &str {
        &self.number.text
    }

    /// Types `text` into the Voucher no. box.
    pub fn set_number_text(&mut self, text: &str) {
        text.clone_into(&mut self.number.text);
    }

    /// The voucher the user asked to save, once.
    pub fn take_save_request(&mut self) -> Option<ledgerly_model::Voucher> {
        self.outbox.take()
    }

    /// Shows the engine's answer: a posted count starts a fresh one with the same date and asks
    /// the engine for the quantities held again; anything else keeps the count and says why
    /// nothing was saved.
    pub fn finish_post(&mut self, reply: CommandReply) {
        match reply {
            CommandReply::Booked(_) if self.alteration.is_some() => {
                if let Some(a) = self.alteration.as_mut() {
                    a.saved = true;
                }
            }
            CommandReply::Booked(_) => {
                self.draft = CountDraft::new(self.draft.type_id, self.draft.date_text.clone());
                self.extras.forget_number();
                self.number.clear();
                self.held = None;
                self.notice = Some(CountNotice::Info(
                    "Saved. Next physical stock voucher.".to_owned(),
                ));
                self.go(CountField::Item(0));
            }
            CommandReply::Unsupported(u) => {
                self.notice = Some(CountNotice::Error(format!(
                    "Not saved: not supported yet: {} ({})",
                    u.what, u.reason
                )));
            }
            CommandReply::Failed(reason) => {
                // The number may be taken: the screen asks for the next one again.
                self.extras.forget_number();
                self.notice = Some(CountNotice::Error(crate::i18n::tf(
                    "s110.say.not_saved",
                    &[("reason", &reason)],
                )));
            }
        }
    }

    /// Enter on `field`: picks the highlighted entry of the list, then moves to the next box.
    /// Enter on an empty item ends the list (End of List).
    pub fn submit(&mut self, masters: &Masters, field: CountField) {
        self.focus = field;
        let next = match field {
            CountField::Date if self.shows_number_box() => CountField::Number,
            CountField::Date | CountField::Number => CountField::Item(0),
            CountField::Item(i) => {
                if self.pick_item(masters, i) {
                    if asks_godown(masters) {
                        CountField::Godown(i)
                    } else {
                        self.after_godown(masters, i)
                    }
                } else {
                    let empty = self
                        .draft
                        .rows
                        .get(i)
                        .is_none_or(|r| r.item.is_none() && r.item_text.trim().is_empty());
                    if !empty {
                        return;
                    }
                    CountField::Narration
                }
            }
            CountField::Godown(i) => {
                if !self.pick_godown(masters, i) {
                    return;
                }
                self.after_godown(masters, i)
            }
            CountField::Batch(i) => {
                if !self.pick_batch(masters, i) {
                    return;
                }
                CountField::Counted(i)
            }
            CountField::Counted(i) => self.after_allocation(masters, i, 0),
            CountField::SpreadGodown(i, k) => CountField::SpreadQty(i, k),
            CountField::SpreadQty(i, k) => self.after_allocation(masters, i, k.saturating_add(1)),
            CountField::Narration => CountField::Narration,
        };
        self.draft.keep_tail();
        self.go(next);
    }

    /// Picks the highlighted item for row `i`, or keeps the one already picked. `false` when the
    /// row has no item.
    fn pick_item(&mut self, masters: &Masters, i: usize) -> bool {
        let pick = self.pick;
        let Some(row) = self.draft.rows.get_mut(i) else {
            return false;
        };
        if row.item.is_some() {
            return true;
        }
        if row.item_text.trim().is_empty() {
            return false;
        }
        let hits = crate::screens::item_invoice::search_items(masters, &row.item_text);
        let Some(hit) = hits.get(pick).or_else(|| hits.first()) else {
            self.notice = Some(CountNotice::Error(format!(
                "No item named \"{}\". Pick one from the list or create it in Masters.",
                row.item_text.trim()
            )));
            return false;
        };
        row.item = Some(hit.id);
        row.item_text.clone_from(&hit.name);
        true
    }

    /// As [`Self::pick_item`] for the godown.
    fn pick_godown(&mut self, masters: &Masters, i: usize) -> bool {
        let pick = self.pick;
        let Some(row) = self.draft.rows.get_mut(i) else {
            return false;
        };
        if row.godown.is_some() {
            return true;
        }
        let hits = crate::screens::item_invoice::search_godowns(masters, &row.godown_text);
        let Some(hit) = hits.get(pick).or_else(|| hits.first()) else {
            self.notice = Some(CountNotice::Error(format!(
                "No godown named \"{}\".",
                row.godown_text.trim()
            )));
            return false;
        };
        row.godown = Some(hit.id);
        row.godown_text.clone_from(&hit.name);
        true
    }

    /// The item of row `i` when it is kept in batches.
    fn batch_item<'m>(
        &self,
        masters: &'m Masters,
        i: usize,
    ) -> Option<&'m ledgerly_model::StockItem> {
        self.draft
            .rows
            .get(i)
            .and_then(|r| r.item)
            .and_then(|id| masters.stock_items.get(&id))
            .filter(|it| it.batches_enabled)
    }

    /// The box after the godown: the batch for an item kept in batches, else the count.
    /// The box after the count or a further allocation of row `i`: further allocation `k`'s
    /// first box when the line has one, otherwise the next row's item.
    fn after_allocation(&mut self, masters: &Masters, i: usize, k: usize) -> CountField {
        let spread = self.draft.rows.get(i).map_or(0, |r| r.more.len());
        if k < spread {
            if crate::screens::stock_journal::asks_godown(masters) {
                CountField::SpreadGodown(i, k)
            } else {
                CountField::SpreadQty(i, k)
            }
        } else {
            self.draft.keep_tail();
            CountField::Item(i.saturating_add(1))
        }
    }

    fn after_godown(&self, masters: &Masters, i: usize) -> CountField {
        if self.batch_item(masters, i).is_some() {
            CountField::Batch(i)
        } else {
            CountField::Counted(i)
        }
    }

    /// The item's batches whose name contains what is typed in row `i`'s batch box (names
    /// starting with it first), as (id, name). A count names a batch that exists, so there is no
    /// New Number.
    fn batch_hits(&self, masters: &Masters, i: usize) -> Vec<(ledgerly_core::BatchId, String)> {
        let (Some(item), Some(row)) = (self.batch_item(masters, i), self.draft.rows.get(i)) else {
            return Vec::new();
        };
        crate::screens::item_invoice::search_batches(masters, item, &row.batch_text)
            .into_iter()
            .filter_map(|hit| match hit {
                crate::screens::item_invoice::BatchHit::Existing(id, name) => Some((id, name)),
                crate::screens::item_invoice::BatchHit::NewNumber => None,
            })
            .collect()
    }

    /// Picks the highlighted batch for row `i`, or keeps the one already picked. `false` (with
    /// the reason shown) when no batch of the item fits what is typed.
    fn pick_batch(&mut self, masters: &Masters, i: usize) -> bool {
        if self.draft.rows.get(i).is_some_and(|r| r.batch.is_some()) {
            return true;
        }
        let hits = self.batch_hits(masters, i);
        let Some((id, name)) = hits.get(self.pick).or_else(|| hits.first()).cloned() else {
            let typed = self
                .draft
                .rows
                .get(i)
                .map_or("", |r| r.batch_text.trim())
                .to_owned();
            self.notice = Some(CountNotice::Error(if typed.is_empty() {
                crate::i18n::lit("The item has no batch to count.")
            } else {
                format!("No batch named \"{typed}\". Pick one from the list.")
            }));
            return false;
        };
        if let Some(row) = self.draft.rows.get_mut(i) {
            row.batch = Some(id);
            row.batch_text = name;
        }
        true
    }

    /// Ctrl+D: removes the row the keyboard is on.
    pub fn delete_line(&mut self) {
        if let CountField::SpreadGodown(i, k) | CountField::SpreadQty(i, k) = self.focus {
            // Ctrl+D on a further allocation takes that godown off the line.
            if let Some(row) = self.draft.rows.get_mut(i)
                && k < row.more.len()
            {
                row.more.remove(k);
            }
            self.go(CountField::Counted(i));
            return;
        }
        let (CountField::Item(i)
        | CountField::Godown(i)
        | CountField::Batch(i)
        | CountField::Counted(i)) = self.focus
        else {
            return;
        };
        if i < self.draft.rows.len() {
            self.draft.rows.remove(i);
        }
        self.draft.keep_tail();
        let last = self.draft.rows.len().saturating_sub(1);
        self.go(CountField::Item(i.min(last)));
    }

    /// The list under the box that has the keyboard: items or godowns matching what is typed.
    fn picker_labels(&self, masters: &Masters) -> Vec<String> {
        match self.focus {
            CountField::Item(i) => match self.draft.rows.get(i) {
                Some(row) if row.item.is_none() && !row.item_text.trim().is_empty() => {
                    crate::screens::item_invoice::search_items(masters, &row.item_text)
                        .into_iter()
                        .map(|h| match h.unit {
                            Some(unit) => format!("{}   {unit}", h.name),
                            None => h.name,
                        })
                        .collect()
                }
                Some(_) | None => Vec::new(),
            },
            CountField::Godown(i) => match self.draft.rows.get(i) {
                Some(row) if row.godown.is_none() => {
                    crate::screens::item_invoice::search_godowns(masters, &row.godown_text)
                        .into_iter()
                        .map(|h| h.name)
                        .collect()
                }
                Some(_) | None => Vec::new(),
            },
            CountField::Batch(i) => match self.draft.rows.get(i) {
                Some(row) if row.batch.is_none() => self
                    .batch_hits(masters, i)
                    .into_iter()
                    .map(|(_, name)| name)
                    .collect(),
                Some(_) | None => Vec::new(),
            },
            CountField::Date
            | CountField::Number
            | CountField::Counted(..)
            | CountField::SpreadGodown(..)
            | CountField::SpreadQty(..)
            | CountField::Narration => Vec::new(),
        }
    }

    /// Asks the engine whether the voucher as it stands could be saved.
    fn drive_gate(&mut self, ui: &Ui, ctx: &AppCtx) {
        let Some(books) = ctx.books.as_ref() else {
            return;
        };
        let draft = self
            .draft
            .build(&books.masters, self.fy)
            .map(|v| match &self.alteration {
                Some(a) => stock_alter::merged(&a.stored, &v),
                None => v,
            })
            .map_err(|e| e.to_string());
        let worker = ctx.api.as_ref();
        if self.extras.gate.drive(worker, draft) {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// Asks the engine for the number the voucher will get.
    fn drive_number(&mut self, ui: &Ui, ctx: &AppCtx) {
        self.drive_gate(ui, ctx);
        // An alteration keeps its number.
        if self.alteration.is_some() {
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let date = parse_entry_date(&self.draft.date_text, self.fy).ok();
        if self
            .extras
            .drive_number(worker, date.map(|d| (self.draft.type_id, d, None)))
        {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.number
            .prefill(self.extras.number.as_deref(), self.alteration.is_some());
    }

    /// Asks the engine for the quantities held at the end of the day before the count's date:
    /// the book the count replaces (a movement on the count's own date is refused by the engine,
    /// since no page says which comes first).
    fn drive_held(&mut self, ui: &Ui, ctx: &AppCtx) {
        if let Some((date, mut ticket)) = self.held_ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => {
                    self.held_ticket = Some((date, ticket));
                    crate::ui::skeleton::poll_repaint(ui.ctx());
                }
                Poll::Ready(reply) => {
                    let held = match reply {
                        Ok(Outcome::Value(rows)) => Ok(rows),
                        Ok(Outcome::Unsupported(u)) => Err(format!("{} ({})", u.what, u.reason)),
                        Err(e) => Err(e),
                    };
                    self.held = Some((date, held));
                    ui.ctx().request_repaint();
                }
                Poll::Lost => {
                    self.held = Some((date, Err("the engine did not answer".to_owned())));
                }
            }
        }
        if self.held_ticket.is_some() {
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let Ok(date) = parse_entry_date(&self.draft.date_text, self.fy) else {
            return;
        };
        if self.held.as_ref().is_some_and(|(d, _)| *d == date) {
            return;
        }
        let Some(before) = date.previous_day() else {
            self.held = Some((date, Ok(Vec::new())));
            return;
        };
        let ticket = worker.run(move |api: &mut ledgerly_api::Api| {
            api.stock_positions(before).map_err(|e| e.to_string())
        });
        self.held_ticket = Some((date, ticket));
        ui.ctx().request_repaint();
    }

    /// Sends a save request to the worker, and polls the one out.
    fn drive_post(&mut self, ui: &Ui, ctx: &AppCtx) {
        if let Some(ticket) = self.posting.as_mut() {
            if let Some(reply) = submit::settle(ticket) {
                self.posting = None;
                self.finish_post(reply);
            } else {
                crate::ui::skeleton::poll_repaint(ui.ctx());
            }
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        if let Some(v) = self.take_save_request() {
            self.posting = Some(if self.alteration.is_some() {
                submit::send_alteration_from(worker, Vec::new(), v, self.extras.gate.stand())
            } else {
                let shown = self.extras.number_shown(&v);
                submit::send_voucher_from(worker, Vec::new(), v, shown, self.extras.gate.stand())
            });
            ui.ctx().request_repaint();
        }
    }
}

impl Screen for PhysicalStockScreen {
    fn enters_vouchers(&self) -> bool {
        true
    }

    fn title(&self, tr: &Tr) -> String {
        if let Some(a) = &self.alteration {
            // Mock `physical-stock.alter`: "Physical Stock alteration 1", named by the type.
            return tr.tf(
                "voucher.alter.title",
                &[
                    ("type", &tr.lit(&self.type_name)),
                    ("number", a.stored.number.as_deref().unwrap_or_default()),
                ],
            );
        }
        self.type_name.clone()
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        if let Some(a) = &self.alteration {
            return Some(tr.tf(
                "voucher.alter.subtitle",
                &[("date", &format_entry_date(a.stored.date))],
            ));
        }
        let text = tr
            .lit("the quantity counted in each godown \u{b7} the books are adjusted to the count");
        Some(match self.keymap.shortcut_label(Action::NewPhysicalStock) {
            Some(key) => format!("{key} \u{b7} {text}"),
            None => text,
        })
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        if let Some(form) = &self.create {
            return form.keys(tr);
        }
        if self.confirm_discard {
            return vec![
                KeyHint::new("Y", tr.t("voucher.discard")),
                KeyHint::new("N", tr.t("invoice.keep_editing")),
            ];
        }
        let mut hints = vec![KeyHint::new("Enter", tr.t("voucher.key.next_field"))];
        for (action, label) in [
            (Action::CreateMaster, tr.lit("Create master")),
            (Action::DeleteLine, tr.t("voucher.key.delete_line")),
            (Action::Save, tr.t("voucher.save")),
            (Action::Back, tr.t("voucher.discard")),
        ] {
            if let Some(keys) = self.keymap.shortcut_label(action) {
                hints.push(KeyHint::new(keys, label));
            }
        }
        hints
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        crate::keymap::follow_company(&mut self.keymap, ctx.books.as_ref());
        self.tr = ctx.tr.clone();
        let on_top = self.confirm_discard || self.create.is_some();
        if self.type_ahead.lost_keyboard(ui.ctx(), on_top) {
            self.focus_pending = true;
        }
        let settled = on_top || (!self.focus_pending && self.keyboard_on == Some(self.focus));
        self.type_ahead.begin(ui.ctx(), settled);
        if self.extras.follow_books(ctx) {
            // The book quantities are asked for again.
            (self.held, self.held_ticket) = (None, None);
        }
        if self.create_ui(ui, ctx) {
            return ScreenAction::Stay;
        }
        self.drive_post(ui, ctx);
        self.drive_number(ui, ctx);
        self.drive_held(ui, ctx);
        let action = if let Some(books) = ctx.books.as_ref() {
            self.draw(ui, &books.masters)
        } else {
            crate::ui::skeleton::waiting_for_books(
                ui,
                ctx.api.is_some(),
                &self.title(&self.tr),
                &crate::screens::voucher_entry::no_books_text(ctx, &self.tr),
            );
            ScreenAction::Stay
        };
        self.drive_post(ui, ctx);
        action
    }
}

impl PhysicalStockScreen {
    /// Alt+C on an item or a godown field: the master's own form on top of the voucher; what it
    /// creates goes in the field. `true` while the form takes the screen.
    fn create_ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> bool {
        if self.create.is_none() {
            let Some(form) = self.master_to_create(ui) else {
                return false;
            };
            self.create = Some(Box::new(form));
        }
        let Some(form) = self.create.as_mut() else {
            return false;
        };
        let answer = form.show(ui, ctx);
        if matches!(answer, OnTop::Open) {
            return true;
        }
        self.create = None;
        self.focus_pending = true;
        ui.ctx().request_repaint();
        match answer {
            OnTop::Item(id, name) => {
                if let CountField::Item(i) = self.focus
                    && let Some(row) = self.draft.rows.get_mut(i)
                {
                    row.item = Some(id);
                    row.item_text = name;
                }
                if let Some(books) = ctx.books.as_ref() {
                    self.submit(&books.masters, self.focus);
                }
            }
            OnTop::Closed(Some(why)) => self.notice = Some(CountNotice::Error(why)),
            OnTop::Godown(id, name) => {
                if let CountField::Godown(i) = self.focus
                    && let Some(row) = self.draft.rows.get_mut(i)
                {
                    row.godown = Some(id);
                    row.godown_text = name;
                } else if let CountField::SpreadGodown(i, k) = self.focus
                    && let Some(a) = self.draft.rows.get_mut(i).and_then(|r| r.more.get_mut(k))
                {
                    a.godown = Some(id);
                    a.godown_text = name;
                }
                if let Some(books) = ctx.books.as_ref() {
                    self.submit(&books.masters, self.focus);
                }
            }
            OnTop::Open | OnTop::Ledger(..) | OnTop::Closed(None) => {}
        }
        true
    }

    /// The form of the master the field with the keyboard takes, once Alt+C is pressed on it while
    /// it holds none; the text typed there is the name.
    fn master_to_create(&self, ui: &Ui) -> Option<CreateOnTop> {
        let form = if let CountField::Item(i) = self.focus {
            self.draft
                .rows
                .get(i)
                .filter(|r| r.item.is_none())
                .map(|r| CreateOnTop::item(r.item_text.trim()))
        } else if let CountField::Godown(i) = self.focus {
            self.draft
                .rows
                .get(i)
                .filter(|r| r.godown.is_none())
                .map(|r| CreateOnTop::godown(r.godown_text.trim()))
        } else if let CountField::SpreadGodown(i, k) = self.focus {
            self.draft
                .rows
                .get(i)
                .and_then(|r| r.more.get(k))
                .filter(|a| a.godown.is_none())
                .map(|a| CreateOnTop::godown(a.godown_text.trim()))
        } else {
            None
        }?;
        let pressed = !self.confirm_discard
            && ui.input_mut(|i| self.keymap.consume_action(i, Action::CreateMaster));
        pressed.then_some(form)
    }
}
