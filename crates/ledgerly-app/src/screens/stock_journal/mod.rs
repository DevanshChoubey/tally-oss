//! The stock journal (round s25): stock moved between godowns, consumed or produced, with no
//! account changed.
//!
//! Source: the stock journal page (<https://help.tallysolutions.com/stock-journal/>, read
//! 2026-11-29): a Source (Consumption) side and a Destination (Production) side, each line an item,
//! its godown, quantity, rate and amount; a transfer "affects only your inventory". The screen is
//! drawn to the mock's `stock-journal.*` states (`design/mock-v2/index.html`).
//!
//! The screen holds no stock logic (rule C4). The engine refuses the shapes it cannot value (a
//! quantity lost in transfer, a different amount on each side, production at no value or at last
//! purchase cost), and the screen shows its reason. Ctrl+H turns the journal into a manufacturing
//! journal ([`manufacture`]), whose every amount is the engine's.

mod alter;
mod draft;
mod draw;
mod draw_mfg;
pub mod manufacture;

pub(crate) use draft::number;
pub use draft::{JournalDraft, JournalError, JournalRow, asks_godown, row_amount, side_label};

use egui::Ui;
use ledgerly_core::{Date, FinancialYear, Outcome, Qty, StockItemId, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Books, JournalSide, Masters, NumberingMethod};

use crate::i18n::Tr;
use crate::keymap::{self, Action, Keymap};
use crate::screen::KeyHint;
use crate::screens::batch_line::{self, BatchChoice};
use crate::screens::create_on_top::{CreateOnTop, OnTop};
use crate::screens::item_invoice::extras::Extras;
use crate::screens::number_box::NumberBox;
use crate::screens::stock_alter::{self, StockAlteration};
use crate::screens::voucher_entry::{OpenError, format_entry_date, parse_entry_date};
use crate::screens::wire::{Done, Latest};
use crate::shell::stand::Saving;
use crate::shell::submit::{self, CommandReply};
use crate::worker::Ticket;
use crate::{AppCtx, Screen, ScreenAction};
use manufacture::{MfgDraft, MfgField, MfgInputs, MfgReply, Worked};

/// The box that has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalField {
    /// The date.
    Date,
    /// The Voucher no. box of a Manual or Automatic (Manual Override) type (round s40).
    Number,
    /// The item of a row.
    Item(JournalSide, usize),
    /// The godown of a row (a company with more than one godown).
    Godown(JournalSide, usize),
    /// The batch of a row of an item kept in batches (round s27).
    Batch(JournalSide, usize),
    /// A new batch's manufacturing date (an item that tracks it).
    BatchMfg(JournalSide, usize),
    /// A new batch's expiry date (an item that uses expiry dates).
    BatchExpiry(JournalSide, usize),
    /// The quantity of a row.
    Qty(JournalSide, usize),
    /// The rate of a row.
    Rate(JournalSide, usize),
    /// The % of Cost of a Destination row of a manufacturing journal in alteration (round s34).
    Cost(JournalSide, usize),
    /// The godown of further allocation `k` of a row's line (round s34).
    SpreadGodown(JournalSide, usize, usize),
    /// The quantity of further allocation `k` of a row's line (round s34).
    SpreadQty(JournalSide, usize, usize),
    /// The rate of further allocation `k` of a row's line, empty for the line's rate (round s34).
    SpreadRate(JournalSide, usize, usize),
    /// The ledger of additional cost row `i` of a manufacturing journal in alteration (round s34).
    AddLedger(usize),
    /// The amount of additional cost row `i` of a manufacturing journal in alteration (round s34).
    AddAmount(usize),
    /// The narration.
    Narration,
    /// A box of the manufacturing journal (Ctrl+H).
    Mfg(MfgField),
}

/// The note under the lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JournalNotice {
    /// What happened.
    Info(String),
    /// Why nothing was saved.
    Error(String),
}

/// The stock journal entry screen.
pub struct StockJournalScreen {
    tr: Tr,
    keymap: Keymap,
    type_name: String,
    fy: FinancialYear,
    /// The journal as typed.
    pub draft: JournalDraft,
    focus: JournalField,
    focus_pending: bool,
    /// Keys typed while the keyboard moves to the next field (UX review F-23).
    type_ahead: crate::ui::form::TypeAhead,
    /// Alt+C on an item: the stock item's own form on top of the voucher.
    create: Option<Box<CreateOnTop>>,
    /// The field that had the keyboard when the last frame drew it.
    keyboard_on: Option<JournalField>,
    pick: usize,
    notice: Option<JournalNotice>,
    confirm_discard: bool,
    outbox: Option<ledgerly_model::Voucher>,
    /// An altered manufacturing journal's inputs to work out and save (round s34).
    worked_outbox: Option<ledgerly_model::Voucher>,
    new_batches: Vec<ledgerly_model::Batch>,
    posting: Option<Ticket<CommandReply>>,
    extras: Extras,
    mfg: Option<MfgState>,
    mfg_outbox: Option<MfgInputs>,
    /// The saved journal this screen alters (round s33), with the draft it opened as.
    alteration: Option<Box<StockAlteration<JournalDraft>>>,
    /// The Voucher no. box (round s40, the `number_box` module).
    number: NumberBox,
}

/// The product, BOM and quantity a fill is for.
type FillKey = (StockItemId, String, Qty);

/// A BOM fill, or why there is none.
type FillAnswer = Result<Vec<manufacture::BomFill>, String>;

/// The manufacturing journal's state (Ctrl+H): what is typed, the fill and the work-out last
/// answered, and the call out.
#[derive(Debug, Default)]
pub struct MfgState {
    /// What is typed.
    pub draft: MfgDraft,
    /// The fill last answered, with the product, BOM and quantity it is for.
    fill: Option<(FillKey, FillAnswer)>,
    /// The work-out last answered, with the inputs it is for.
    shown: Option<(MfgInputs, Worked)>,
    /// The inputs of the call out, with the books' change count it was asked at.
    asked: Option<(MfgInputs, u64)>,
    /// The books' change count the fill and work-out shown were made at.
    seen: u64,
    call: Latest<(MfgInputs, u64, MfgReply)>,
}

impl MfgState {
    /// The BOM fill for `inputs`, when the worker has answered for its product, BOM and quantity.
    #[must_use]
    pub fn fill_for(
        &self,
        inputs: Option<&MfgInputs>,
    ) -> Option<&Result<Vec<manufacture::BomFill>, String>> {
        let key = inputs?.fill_key();
        self.fill
            .as_ref()
            .filter(|(k, _)| *k == key)
            .map(|(_, f)| f)
    }

    /// The work-out for exactly `inputs`, when the worker has answered for them.
    #[must_use]
    pub fn worked_for(&self, inputs: Option<&MfgInputs>) -> Option<&Worked> {
        let inputs = inputs?;
        self.shown
            .as_ref()
            .filter(|(i, _)| i == inputs)
            .map(|(_, w)| w)
    }

    /// Whether a call is out.
    #[must_use]
    pub fn is_working(&self) -> bool {
        self.call.is_pending()
    }

    /// The component lines of the fill for `inputs`, in order.
    #[must_use]
    pub fn components(&self, inputs: Option<&MfgInputs>) -> Vec<manufacture::BomFill> {
        match self.fill_for(inputs) {
            Some(Ok(f)) => f
                .iter()
                .filter(|l| matches!(l.kind, ledgerly_model::BomLineKind::Component))
                .copied()
                .collect(),
            Some(Err(_)) | None => Vec::new(),
        }
    }
}

impl std::fmt::Debug for StockJournalScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StockJournalScreen")
            .field("draft", &self.draft)
            .field("focus", &self.focus)
            .field("notice", &self.notice)
            .finish_non_exhaustive()
    }
}

impl StockJournalScreen {
    /// A new stock journal of the company's first active Stock Journal voucher type, dated
    /// `today`, in financial year `fy`.
    ///
    /// Returns `Unsupported` when the company has no stock journal voucher type, or does not keep
    /// inventory.
    ///
    /// # Errors
    /// [`OpenError`] when the voucher type is inactive.
    pub fn open(books: &Books, fy: FinancialYear, today: Date) -> Result<Outcome<Self>, OpenError> {
        if !books.company.features.inventory {
            return Ok(Outcome::unsupported(
                "a stock journal",
                "the company does not keep inventory (F11)",
            ));
        }
        let Some(vt) = books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::StockJournal && t.active)
        else {
            return Ok(Outcome::unsupported(
                "a stock journal",
                "the company has no active Stock Journal voucher type",
            ));
        };
        Ok(Outcome::Value(
            Self::for_type(vt.id, vt.name.clone(), fy, today).numbered(vt.numbering.method),
        ))
    }

    /// A new stock journal of voucher type `type_id`, called `type_name`.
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
            draft: JournalDraft::new(type_id, format_entry_date(today)),
            focus: JournalField::Item(JournalSide::Source, 0),
            focus_pending: true,
            type_ahead: crate::ui::form::TypeAhead::default(),
            create: None,
            keyboard_on: None,
            pick: 0,
            notice: None,
            confirm_discard: false,
            outbox: None,
            worked_outbox: None,
            new_batches: Vec::new(),
            posting: None,
            extras: Extras::default(),
            mfg: None,
            mfg_outbox: None,
            alteration: None,
            number: NumberBox::new(NumberingMethod::Automatic),
        }
    }

    /// Opens saved stock journal `id` for alteration (round s33; the rules are in the `stock_alter` module): the draft
    /// holds its date, rows and narration, and saving sends `AlterVoucher` for the same id.
    ///
    /// `Unsupported` when the rows cannot hold the journal without changing it; the caller shows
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
        if vt.base != BaseVoucherKind::StockJournal {
            return Ok(Outcome::unsupported(
                alter::WHAT,
                format!("'{}' is not a stock journal voucher type", vt.name),
            ));
        }
        let masters = &books.masters;
        let draft_of = alter::draft_of(stored, masters);
        let expected = if draft_of.as_ref().is_ok_and(|d| d.worked_out) {
            alter::inputs_of(stored)
        } else {
            stored.clone()
        };
        let draft =
            match stock_alter::checked_against(alter::WHAT, stored, &expected, draft_of, |d| {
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

    /// The saved journal this screen alters, if it alters one.
    #[must_use]
    pub fn altering(&self) -> Option<&ledgerly_model::Voucher> {
        self.alteration.as_ref().map(|a| &a.stored)
    }

    /// The manufacturing journal's state, when Ctrl+H turned it on.
    #[must_use]
    pub fn manufacture(&self) -> Option<&MfgState> {
        self.mfg.as_ref()
    }

    /// The manufacturing journal's state, to type into.
    pub fn manufacture_mut(&mut self) -> Option<&mut MfgState> {
        self.mfg.as_mut()
    }

    /// The manufacturing journal's inputs as typed: `Ok(None)` when it is off or incomplete.
    ///
    /// # Errors
    /// What does not read.
    pub fn manufacture_inputs(&self, masters: &Masters) -> Result<Option<MfgInputs>, String> {
        match &self.mfg {
            Some(m) => m.draft.inputs(masters, &self.draft.date_text, self.fy),
            None => Ok(None),
        }
    }

    /// Ctrl+H: Use for Manufacturing Journal, or back to a plain stock journal. Either way the
    /// lines typed go, so nothing typed for one becomes part of the other; the date stays.
    pub fn toggle_manufacture(&mut self) {
        // A saved journal stays the kind it was saved as (mock `stock-journal.alter` has no
        // Ctrl+H).
        if self.alteration.is_some() {
            self.notice = Some(JournalNotice::Error(
                "A saved stock journal stays a stock journal in alteration".to_owned(),
            ));
            return;
        }
        self.draft = JournalDraft::new(self.draft.type_id, self.draft.date_text.clone());
        self.notice = None;
        if self.mfg.take().is_none() {
            let mut state = MfgState::default();
            state.draft.keep_tail();
            self.mfg = Some(state);
            self.go(JournalField::Mfg(MfgField::Product));
        } else {
            self.go(JournalField::Item(JournalSide::Source, 0));
        }
    }

    /// Whether anything is typed: the plain journal's lines and narration, or the manufacturing
    /// journal's boxes.
    #[must_use]
    pub fn is_typed(&self) -> bool {
        if let Some(a) = &self.alteration {
            return self.draft != a.opened;
        }
        !self.draft.is_blank() || self.mfg.as_ref().is_some_and(|m| m.draft.is_typed())
    }

    /// Replaces the key map the screen reads its keys from.
    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
    }

    /// The box that has the keyboard.
    #[must_use]
    pub fn focus(&self) -> JournalField {
        self.focus
    }

    /// The note under the lines.
    #[must_use]
    pub fn notice(&self) -> Option<&JournalNotice> {
        self.notice.as_ref()
    }

    /// Puts the keyboard on `field`.
    pub fn go(&mut self, field: JournalField) {
        self.focus = field;
        self.focus_pending = true;
        self.pick = 0;
    }

    /// Ctrl+A: checks the journal and, when it builds, leaves it for posting
    /// ([`Self::take_save_request`]).
    pub fn save(&mut self, masters: &Masters) {
        // Nothing is saved while "Discard?" waits for its answer, whatever asked for the save.
        if self.confirm_discard {
            return;
        }
        if self.mfg.is_some() {
            match self.manufacture_inputs(masters) {
                Ok(Some(inputs)) => {
                    let refused =
                        self.mfg
                            .as_ref()
                            .and_then(|m| match m.worked_for(Some(&inputs)) {
                                Some(Worked::Unsupported(reason)) => {
                                    Some(format!("the journal is not worked out: {reason}"))
                                }
                                Some(Worked::Failed(reason)) => Some(reason.clone()),
                                Some(Worked::Made(_) | Worked::Waiting) | None => None,
                            });
                    if let Some(why) = refused {
                        self.notice = Some(JournalNotice::Error(crate::i18n::tf(
                            "s110.say.not_saved",
                            &[("reason", &why)],
                        )));
                        return;
                    }
                    self.mfg_outbox = Some(inputs);
                    self.notice = Some(JournalNotice::Info(
                        "Checking with the engine...".to_owned(),
                    ));
                }
                Ok(None) => {
                    self.notice = Some(JournalNotice::Error(
                        "Not saved: enter the Name of Product, the Name of BOM and the Quantity"
                            .to_owned(),
                    ));
                }
                Err(e) => {
                    self.notice = Some(JournalNotice::Error(crate::i18n::tf(
                        "s110.say.not_saved",
                        &[("reason", &e)],
                    )));
                }
            }
            return;
        }
        let built = self
            .draft
            .planned_batches(masters)
            .and_then(|batches| Ok((batches, self.draft.build(masters, self.fy)?)));
        match built {
            Ok((batches, mut v)) => {
                self.new_batches = batches;
                // A number typed in the box is the journal's; an untouched prefill is left to the
                // engine (round s40).
                v.number = self.number.typed(self.alteration.is_some()).map(Into::into);
                match &self.alteration {
                    // The engine works the Destination out again on saving (round s34).
                    Some(a) if self.draft.worked_out => {
                        self.worked_outbox = Some(stock_alter::merged(&a.stored, &v));
                    }
                    Some(a) => self.outbox = Some(stock_alter::merged(&a.stored, &v)),
                    None => self.outbox = Some(v),
                }
                self.notice = Some(JournalNotice::Info(
                    "Checking with the engine...".to_owned(),
                ));
            }
            Err(e) => self.notice = Some(JournalNotice::Error(e.to_string())),
        }
    }

    /// The number the engine predicts for the journal, once it has answered.
    #[must_use]
    pub fn predicted_number(&self) -> Option<&str> {
        self.extras.number.as_deref()
    }

    /// Numbers the voucher as its type does (round s40): call with the type's numbering method.
    #[must_use]
    pub fn numbered(mut self, method: NumberingMethod) -> Self {
        self.number = NumberBox::new(method);
        if self.number.shows(false) && method == NumberingMethod::Manual {
            self.focus = JournalField::Number;
        }
        self
    }

    /// Whether the head has a Voucher no. box: a new voucher of a Manual or Automatic (Manual
    /// Override) type (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-07).
    #[must_use]
    pub fn shows_number_box(&self) -> bool {
        // The manufacturing journal (Ctrl+H) is built and numbered by the engine from its
        // inputs, so it has no box.
        self.mfg.is_none() && self.number.shows(self.alteration.is_some())
    }

    /// The line under the Voucher no. box of an Automatic (Manual Override) type, naming the
    /// prefilled number.
    #[must_use]
    pub fn number_hint(&self) -> Option<String> {
        self.number.hint(&self.type_name, self.alteration.is_some())
    }

    /// The page head's bold title and the number drawn after it in the lighter span. An
    /// alteration's head is "{type} alteration" and its number (mock `stock-journal.alter`, round s52); a new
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

    /// The new batch numbers of the journal taken by [`Self::take_save_request`], once: they are
    /// created before it is posted (round s27).
    pub fn take_new_batches(&mut self) -> Vec<ledgerly_model::Batch> {
        std::mem::take(&mut self.new_batches)
    }

    /// Shows the engine's answer: a posted journal starts a fresh one with the same date; anything
    /// else keeps the journal and says why nothing was saved.
    pub fn finish_post(&mut self, reply: CommandReply) {
        match reply {
            CommandReply::Booked(_) if self.alteration.is_some() => {
                if let Some(a) = self.alteration.as_mut() {
                    a.saved = true;
                }
            }
            CommandReply::Booked(_) => {
                self.draft = JournalDraft::new(self.draft.type_id, self.draft.date_text.clone());
                self.extras.forget_number();
                self.number.clear();
                self.notice = Some(JournalNotice::Info(crate::i18n::lit(
                    "Saved. Next stock journal.",
                )));
                if let Some(m) = self.mfg.as_mut() {
                    *m = MfgState::default();
                    m.draft.keep_tail();
                    self.go(JournalField::Mfg(MfgField::Product));
                } else {
                    self.go(JournalField::Item(JournalSide::Source, 0));
                }
            }
            CommandReply::Unsupported(u) => {
                self.notice = Some(JournalNotice::Error(format!(
                    "Not saved: not supported yet: {} ({})",
                    u.what, u.reason
                )));
            }
            CommandReply::Failed(reason) => {
                // The number may be taken: the screen asks for the next one again.
                self.extras.forget_number();
                self.notice = Some(JournalNotice::Error(crate::i18n::tf(
                    "s110.say.not_saved",
                    &[("reason", &reason)],
                )));
            }
        }
    }

    /// Enter on `field`: picks the highlighted entry of the list, then moves to the next box. Enter
    /// on an empty item ends that side's list (End of List).
    pub fn submit(&mut self, masters: &Masters, field: JournalField) {
        self.focus = field;
        let next = match field {
            JournalField::Date if self.shows_number_box() => JournalField::Number,
            JournalField::Date | JournalField::Number => {
                if self.mfg.is_some() {
                    JournalField::Mfg(MfgField::Product)
                } else {
                    JournalField::Item(JournalSide::Source, 0)
                }
            }
            JournalField::Item(side, i) => {
                if !self.pick_item(masters, side, i) {
                    let empty = self
                        .draft
                        .rows(side)
                        .get(i)
                        .is_none_or(|r| r.item.is_none() && r.item_text.trim().is_empty());
                    if !empty {
                        return;
                    }
                    match side {
                        // A manufacturing journal in alteration: its additional costs come
                        // between the Source and the Destination (round s34).
                        JournalSide::Source if self.draft.worked_out => JournalField::AddLedger(0),
                        JournalSide::Source => JournalField::Item(JournalSide::Destination, 0),
                        JournalSide::Destination => JournalField::Narration,
                    }
                } else if asks_godown(masters) {
                    JournalField::Godown(side, i)
                } else {
                    self.after_godown(masters, side, i)
                }
            }
            JournalField::Godown(side, i) => {
                if !self.pick_godown(masters, side, i) {
                    return;
                }
                self.after_godown(masters, side, i)
            }
            JournalField::Batch(side, i) => {
                if !self.pick_batch(masters, side, i) {
                    return;
                }
                self.after_batch(masters, field)
            }
            JournalField::BatchMfg(..) => self.after_batch(masters, field),
            JournalField::BatchExpiry(side, i) => self.after_expiry(side, i),
            JournalField::Qty(side, i)
                if self.draft.worked_out && side == JournalSide::Destination =>
            {
                JournalField::Cost(side, i)
            }
            JournalField::Qty(side, i) => JournalField::Rate(side, i),
            JournalField::Cost(side, i) | JournalField::Rate(side, i) => {
                self.after_allocation(masters, side, i, 0)
            }
            JournalField::SpreadGodown(side, i, k) => JournalField::SpreadQty(side, i, k),
            JournalField::SpreadQty(side, i, k)
                if !(self.draft.worked_out && side == JournalSide::Destination) =>
            {
                JournalField::SpreadRate(side, i, k)
            }
            JournalField::SpreadQty(side, i, k) | JournalField::SpreadRate(side, i, k) => {
                self.after_allocation(masters, side, i, k.saturating_add(1))
            }
            JournalField::AddLedger(i) => {
                let Some(next) = self.after_cost_ledger(masters, i) else {
                    return;
                };
                next
            }
            JournalField::AddAmount(i) => JournalField::AddLedger(i.saturating_add(1)),
            JournalField::Narration => JournalField::Narration,
            JournalField::Mfg(f) => {
                let Some(next) = self.submit_mfg(masters, f) else {
                    return;
                };
                next
            }
        };
        self.draft.keep_tails();
        self.go(next);
    }

    /// Enter on additional cost row `i`'s ledger (round s34): its amount once a ledger is picked,
    /// `None` to stay when none matches; on an empty row the list ends (End of List), on to the
    /// Destination.
    fn after_cost_ledger(&mut self, masters: &Masters, i: usize) -> Option<JournalField> {
        let pick = self.pick;
        match self.draft.additional.get_mut(i) {
            Some(row) if !row.is_blank() => {
                if let Err(why) = manufacture::pick_cost_ledger(row, masters, pick) {
                    self.notice = Some(JournalNotice::Error(why));
                    return None;
                }
                Some(JournalField::AddAmount(i))
            }
            Some(_) | None => Some(JournalField::Item(JournalSide::Destination, 0)),
        }
    }

    /// The box after the rate or a further allocation of row `i`: further allocation `k`'s
    /// first box when the line has one, otherwise the next row's item.
    fn after_allocation(
        &mut self,
        masters: &Masters,
        side: JournalSide,
        i: usize,
        k: usize,
    ) -> JournalField {
        let spread = self.draft.rows(side).get(i).map_or(0, |r| r.more.len());
        if k < spread {
            if asks_godown(masters) {
                JournalField::SpreadGodown(side, i, k)
            } else {
                JournalField::SpreadQty(side, i, k)
            }
        } else {
            self.draft.keep_tails();
            JournalField::Item(side, i.saturating_add(1))
        }
    }

    /// Picks the highlighted item for row `i` of `side`, or keeps the one already picked.
    /// `false` when the row has no item.
    fn pick_item(&mut self, masters: &Masters, side: JournalSide, i: usize) -> bool {
        let pick = self.pick;
        let Some(row) = self.draft.rows_mut(side).get_mut(i) else {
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
            self.notice = Some(JournalNotice::Error(format!(
                "No item named \"{}\". Pick one from the list or create it in Masters.",
                row.item_text.trim()
            )));
            return false;
        };
        row.item = Some(hit.id);
        row.item_text.clone_from(&hit.name);
        true
    }

    /// The item of row `i` of `side` when it is kept in batches.
    fn batch_item<'m>(
        &self,
        masters: &'m Masters,
        side: JournalSide,
        i: usize,
    ) -> Option<&'m ledgerly_model::StockItem> {
        self.draft
            .rows(side)
            .get(i)
            .and_then(|r| draft::batch_item(masters, r))
    }

    /// The box after the godown: the batch for an item kept in batches, else the quantity.
    fn after_godown(&self, masters: &Masters, side: JournalSide, i: usize) -> JournalField {
        if self.batch_item(masters, side, i).is_some() {
            JournalField::Batch(side, i)
        } else {
            JournalField::Qty(side, i)
        }
    }

    /// The box after `from` (the batch or a new batch's Mfg date): the dates a new batch's item
    /// tracks, then the quantity. An existing batch's dates are its master's, not typed here.
    fn after_batch(&self, masters: &Masters, from: JournalField) -> JournalField {
        let (JournalField::Batch(side, i)
        | JournalField::BatchMfg(side, i)
        | JournalField::BatchExpiry(side, i)) = from
        else {
            return from;
        };
        let Some(item) = self.batch_item(masters, side, i) else {
            return JournalField::Qty(side, i);
        };
        let new =
            self.draft.rows(side).get(i).is_some_and(|r| {
                batch_line::existing(masters, item, r.batch, &r.batch_text).is_none()
            });
        if !new {
            return JournalField::Qty(side, i);
        }
        if from == JournalField::Batch(side, i) && item.track_mfg_date {
            return JournalField::BatchMfg(side, i);
        }
        if from != JournalField::BatchExpiry(side, i) && item.use_expiry_dates {
            return JournalField::BatchExpiry(side, i);
        }
        JournalField::Qty(side, i)
    }

    /// The batches row `i` of `side` may take, filtered by what is typed; New Number only on the
    /// Destination, as goods leave a batch that exists ([`batch_line::choices`]).
    fn batch_choices(&self, masters: &Masters, side: JournalSide, i: usize) -> Vec<BatchChoice> {
        let (Some(item), Some(row)) = (
            self.batch_item(masters, side, i),
            self.draft.rows(side).get(i),
        ) else {
            return Vec::new();
        };
        batch_line::choices(
            masters,
            item,
            &row.batch_text,
            side == JournalSide::Destination,
        )
    }

    /// Enter on a new batch's expiry: a period becomes the date it comes to (round s111), and the
    /// keyboard goes on to the quantity.
    fn after_expiry(&mut self, side: JournalSide, i: usize) -> JournalField {
        if let Some(row) = self.draft.rows_mut(side).get_mut(i) {
            crate::screens::batch_expiry::settle(&row.mfg_text, &mut row.expiry_text);
        }
        JournalField::Qty(side, i)
    }

    /// Picks the highlighted batch for row `i` of `side`, or keeps the one already picked.
    /// `false` (with the reason shown) when nothing fits.
    fn pick_batch(&mut self, masters: &Masters, side: JournalSide, i: usize) -> bool {
        if self
            .draft
            .rows(side)
            .get(i)
            .is_some_and(|r| r.batch.is_some())
        {
            return true;
        }
        let choices = self.batch_choices(masters, side, i);
        let Some(choice) = choices.get(self.pick).or_else(|| choices.first()).cloned() else {
            let typed = self
                .draft
                .rows(side)
                .get(i)
                .map_or("", |r| r.batch_text.as_str());
            self.notice = Some(JournalNotice::Error(batch_line::no_choice(typed)));
            return false;
        };
        if let Some(row) = self.draft.rows_mut(side).get_mut(i) {
            row.batch = choice.id;
            row.batch_text = choice.name;
        }
        true
    }

    /// As [`Self::pick_item`] for the godown.
    fn pick_godown(&mut self, masters: &Masters, side: JournalSide, i: usize) -> bool {
        let pick = self.pick;
        let Some(row) = self.draft.rows_mut(side).get_mut(i) else {
            return false;
        };
        if row.godown.is_some() {
            return true;
        }
        let hits = crate::screens::item_invoice::search_godowns(masters, &row.godown_text);
        let Some(hit) = hits.get(pick).or_else(|| hits.first()) else {
            self.notice = Some(JournalNotice::Error(format!(
                "No godown named \"{}\".",
                row.godown_text.trim()
            )));
            return false;
        };
        row.godown = Some(hit.id);
        row.godown_text.clone_from(&hit.name);
        true
    }

    /// Ctrl+D: removes the row the keyboard is on.
    pub fn delete_line(&mut self) {
        if let JournalField::Mfg(MfgField::AddLedger(i) | MfgField::AddAmount(i)) = self.focus {
            let Some(m) = self.mfg.as_mut() else {
                return;
            };
            if i < m.draft.additional.len() {
                m.draft.additional.remove(i);
            }
            m.draft.keep_tail();
            let last = m.draft.additional.len().saturating_sub(1);
            self.go(JournalField::Mfg(MfgField::AddLedger(i.min(last))));
            return;
        }
        if let JournalField::AddLedger(i) | JournalField::AddAmount(i) = self.focus {
            // Ctrl+D on an additional cost row takes it off the journal (round s34).
            if i < self.draft.additional.len() {
                self.draft.additional.remove(i);
            }
            self.draft.keep_tails();
            let last = self.draft.additional.len().saturating_sub(1);
            self.go(JournalField::AddLedger(i.min(last)));
            return;
        }
        if let JournalField::SpreadGodown(side, i, k)
        | JournalField::SpreadQty(side, i, k)
        | JournalField::SpreadRate(side, i, k) = self.focus
        {
            // Ctrl+D on a further allocation takes that godown off the line.
            if let Some(row) = self.draft.rows_mut(side).get_mut(i)
                && k < row.more.len()
            {
                row.more.remove(k);
            }
            self.go(JournalField::Qty(side, i));
            return;
        }
        let (JournalField::Item(side, i)
        | JournalField::Godown(side, i)
        | JournalField::Batch(side, i)
        | JournalField::BatchMfg(side, i)
        | JournalField::BatchExpiry(side, i)
        | JournalField::Qty(side, i)
        | JournalField::Rate(side, i)
        | JournalField::Cost(side, i)) = self.focus
        else {
            return;
        };
        let rows = self.draft.rows_mut(side);
        if i < rows.len() {
            rows.remove(i);
        }
        self.draft.keep_tails();
        let last = self.draft.rows(side).len().saturating_sub(1);
        self.go(JournalField::Item(side, i.min(last)));
    }

    /// The list under the box that has the keyboard: items or godowns matching what is typed.
    fn picker_labels(&self, masters: &Masters) -> Vec<String> {
        match self.focus {
            JournalField::Item(side, i) => match self.draft.rows(side).get(i) {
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
            JournalField::Godown(side, i) => match self.draft.rows(side).get(i) {
                Some(row) if row.godown.is_none() => {
                    crate::screens::item_invoice::search_godowns(masters, &row.godown_text)
                        .into_iter()
                        .map(|h| h.name)
                        .collect()
                }
                Some(_) | None => Vec::new(),
            },
            JournalField::Batch(side, i) => match self.draft.rows(side).get(i) {
                Some(row) if row.batch.is_none() => self
                    .batch_choices(masters, side, i)
                    .into_iter()
                    .map(|c| c.label)
                    .collect(),
                Some(_) | None => Vec::new(),
            },
            JournalField::Mfg(f) => self.mfg_labels(masters, f),
            JournalField::AddLedger(i) => {
                manufacture::cost_ledger_labels(self.draft.additional.get(i), masters)
            }
            JournalField::AddAmount(_)
            | JournalField::Date
            | JournalField::Number
            | JournalField::BatchMfg(..)
            | JournalField::BatchExpiry(..)
            | JournalField::Qty(..)
            | JournalField::Rate(..)
            | JournalField::Cost(..)
            | JournalField::SpreadGodown(..)
            | JournalField::SpreadQty(..)
            | JournalField::SpreadRate(..)
            | JournalField::Narration => Vec::new(),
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
        // The engine cannot know a batch this voucher is about to create.
        let new_batches = self
            .draft
            .planned_batches(&books.masters)
            .is_ok_and(|batches| !batches.is_empty());
        let worker = ctx.api.as_ref().filter(|_| !new_batches);
        // A manufacturing journal in alteration is worked out again on saving (round s34), so
        // the engine is asked about its working, not the inputs with the stored Destination.
        let asking = if self.alteration.is_some() && self.draft.worked_out {
            self.extras.gate.drive_manufactured(worker, draft)
        } else {
            self.extras.gate.drive(worker, draft)
        };
        if asking {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// Asks the engine for the number the journal will get.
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
            // The new batch numbers the Destination names are created first, then the journal.
            let batches = self
                .take_new_batches()
                .into_iter()
                .map(ledgerly_api::Command::CreateBatch)
                .collect();
            self.posting = Some(if self.alteration.is_some() {
                submit::send_alteration_from(worker, batches, v, self.extras.gate.stand())
            } else {
                let shown = self.extras.number_shown(&v);
                submit::send_voucher_from(worker, batches, v, shown, self.extras.gate.stand())
            });
            ui.ctx().request_repaint();
        }
        if let Some(inputs) = self.worked_outbox.take()
            && let Some(stored) = self.alteration.as_ref().map(|a| a.stored.clone())
        {
            let mut batches = self
                .take_new_batches()
                .into_iter()
                .map(ledgerly_api::Command::CreateBatch)
                .collect();
            let saving = Saving::new(self.extras.gate.stand());
            self.posting = Some(crate::shell::credit_question::run_asking(
                worker,
                move |api| alter::save_worked(api, &stored, &inputs, &mut batches, &saving),
            ));
            ui.ctx().request_repaint();
        }
        if let Some(inputs) = self.mfg_outbox.take() {
            let narration = self.draft.narration.trim().to_owned();
            // The work-out on screen is what is posted, or nothing is.
            let shown =
                self.mfg
                    .as_ref()
                    .and_then(|m| match m.worked_for(Some(&inputs)) {
                        Some(Worked::Made(made)) => Some(made.voucher.clone()),
                        Some(Worked::Waiting | Worked::Unsupported(_) | Worked::Failed(_))
                        | None => None,
                    });
            self.posting = Some(crate::shell::credit_question::run_asking(
                worker,
                move |api| manufacture::save(api, &inputs, narration.clone(), shown.as_ref()),
            ));
            ui.ctx().request_repaint();
        }
    }

    /// Asks the worker for the fill and the work-out of the inputs on the screen, when they are
    /// not the ones last asked, and takes its answer.
    fn drive_mfg(&mut self, ui: &Ui, ctx: &AppCtx) {
        let Some(masters) = ctx.books.as_ref().map(|b| &b.masters) else {
            return;
        };
        let inputs = self.manufacture_inputs(masters).ok().flatten();
        let Some(m) = self.mfg.as_mut() else {
            return;
        };
        // A change to the books (a BOM altered, a voucher saved) makes what is shown stale: it is
        // dropped and asked again.
        let now = submit::change_count();
        if m.seen != now {
            m.seen = now;
            m.fill = None;
            m.shown = None;
            m.asked = None;
        }
        match m.call.poll() {
            Some(Done::Ready((asked, at, reply))) => {
                if at == now {
                    m.fill = Some((asked.fill_key(), reply.fill));
                    m.shown = Some((asked, reply.worked));
                }
            }
            Some(Done::Lost) => m.asked = None,
            None => {}
        }
        if let (Some(worker), Some(inputs)) = (ctx.api.as_ref(), inputs)
            && m.asked.as_ref() != Some(&(inputs.clone(), now))
        {
            m.asked = Some((inputs.clone(), now));
            m.call.start(worker, move |api| {
                let reply = manufacture::work(api, &inputs);
                (inputs, now, reply)
            });
        }
        if m.call.is_pending() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }
}

impl Screen for StockJournalScreen {
    fn enters_vouchers(&self) -> bool {
        true
    }

    fn title(&self, tr: &Tr) -> String {
        if let Some(a) = &self.alteration {
            // Mock `stock-journal.alter`: "Stock journal alteration SJ/0001", named by the type.
            return tr.tf(
                "voucher.alter.title",
                &[
                    ("type", &tr.lit(&self.type_name)),
                    ("number", a.stored.number.as_deref().unwrap_or_default()),
                ],
            );
        }
        tr.lit(&self.type_name)
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        if let Some(a) = &self.alteration {
            return Some(tr.tf(
                "voucher.alter.subtitle",
                &[("date", &format_entry_date(a.stored.date))],
            ));
        }
        if self.mfg.is_some() {
            return Some(tr.lit(
                "Ctrl+H \u{b7} Use for Manufacturing Journal \u{b7} the BOM fills the components; \
                 the engine works out the cost of what is made",
            ));
        }
        let text =
            tr.lit("stock moved between godowns, consumed or produced \u{b7} no account changes");
        Some(match self.keymap.shortcut_label(Action::NewStockJournal) {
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
        // Mock `stock-journal.alter`: no Ctrl+H, since the kind stays.
        if self.alteration.is_none() {
            hints.push(KeyHint::new(
                "Ctrl+H",
                tr.lit("Use for Manufacturing Journal"),
            ));
        }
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
        let _changed = self.extras.follow_books(ctx);
        if self.create_ui(ui, ctx) {
            return ScreenAction::Stay;
        }
        self.drive_post(ui, ctx);
        self.drive_mfg(ui, ctx);
        self.drive_number(ui, ctx);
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

impl StockJournalScreen {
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
                if let JournalField::Item(side, i) = self.focus
                    && let Some(row) = self.draft.rows_mut(side).get_mut(i)
                {
                    row.item = Some(id);
                    row.item_text = name;
                }
                if let Some(books) = ctx.books.as_ref() {
                    self.submit(&books.masters, self.focus);
                }
            }
            OnTop::Closed(Some(why)) => self.notice = Some(JournalNotice::Error(why)),
            OnTop::Godown(id, name) => {
                if let JournalField::Godown(side, i) = self.focus
                    && let Some(row) = self.draft.rows_mut(side).get_mut(i)
                {
                    row.godown = Some(id);
                    row.godown_text = name;
                } else if let JournalField::SpreadGodown(side, i, k) = self.focus
                    && let Some(a) = self
                        .draft
                        .rows_mut(side)
                        .get_mut(i)
                        .and_then(|r| r.more.get_mut(k))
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
        let form = if let JournalField::Item(side, i) = self.focus {
            self.draft
                .rows(side)
                .get(i)
                .filter(|r| r.item.is_none())
                .map(|r| CreateOnTop::item(r.item_text.trim()))
        } else if let JournalField::Godown(side, i) = self.focus {
            self.draft
                .rows(side)
                .get(i)
                .filter(|r| r.godown.is_none())
                .map(|r| CreateOnTop::godown(r.godown_text.trim()))
        } else if let JournalField::SpreadGodown(side, i, k) = self.focus {
            self.draft
                .rows(side)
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
