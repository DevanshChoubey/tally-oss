//! Delivery notes, receipt notes and rejections (round s25): goods moved under a tracking number,
//! with no account changed.
//!
//! Sources, read 2026-11-29: the delivery note page (<https://help.tallysolutions.com/delivery-note/>)
//! and the receipt note page (<https://help.tallysolutions.com/receipt-note/>): the party, then
//! each item line with its godown, quantity, rate and amount, and a Tracking No. (a New Number,
//! or Not Applicable); the stock moves when the note is recorded and the invoice against the
//! number is accounted for. The purchases FAQ (<https://help.tallysolutions.com/purchases-faq/>):
//! a Rejection Out returns goods against a receipt note; the delivery note page names Rejections
//! In for customer returns. The screen is drawn to the mock's `stock-note.*` states
//! (`design/mock-v2/index.html`).
//!
//! The screen holds no stock logic (rule C4): a note's own tracking number is the number the
//! engine predicts for it, a rejection offers the party's numbers from the engine's bills pending
//! list, and the engine refuses a number of another side or party, and the screen shows its
//! reason.
//!
//! The screen also enters sales and purchase orders (Ctrl+F8, Ctrl+F9; the sales order page,
//! <https://help.tallysolutions.com/sales-order-tally/>, read 2026-11-29): a row's Order No.
//! starts as the number the engine predicts for the order, and its Due on date is typed. A
//! delivery or receipt note offers, on each row, the party's orders the engine lists as still
//! pending for the row's item (`Api::order_outstanding`), or Not Applicable; the Order No. column
//! shows only when the party has such an order. The engine refuses a line against an order of
//! another party or item, and the screen shows its reason. Round s44: the head's Order No(s) list
//! picks the party's orders and fills a line per item pending on each (the `order_nos` module).

mod alter;
mod draft;
mod draw;
mod order_nos;

pub use draft::{
    NOT_APPLICABLE, NoteDraft, NoteError, NoteKind, NoteRow, existing_batch, order_of, tracking_of,
};
pub use order_nos::END_OF_LIST;

use crate::screens::create_on_top::{CreateOnTop, OnTop};
use crate::screens::gstin_choice::GstinChoice;
use crate::worker::Poll;

use egui::Ui;
use ledgerly_api::{OrderOutstanding, TrackingPending as Pending, TrackingSide};
use ledgerly_core::{Date, FinancialYear, Outcome, VoucherTypeId};
use ledgerly_model::{Books, Masters, NumberingMethod};

use crate::i18n::Tr;
use crate::keymap::{self, Action, Keymap};
use crate::screen::KeyHint;
use crate::screens::batch_line::{self, BatchChoice};
use crate::screens::item_invoice::extras::Extras;
use crate::screens::number_box::NumberBox;
use crate::screens::stock_alter::{self, StockAlteration};
use crate::screens::voucher_entry::{
    OpenError, PickerItem, format_entry_date, parse_entry_date, search_ledgers,
};
use crate::shell::submit::{self, CommandReply};
use crate::worker::Ticket;
use crate::{AppCtx, Screen, ScreenAction};

/// The box that has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteField {
    /// The date.
    Date,
    /// The Voucher no. box of a Manual or Automatic (Manual Override) type (round s40).
    Number,
    /// The party.
    Party,
    /// The Order No(s) list in the head of a delivery or receipt note (round s44).
    OrderNos,
    /// The item of a row.
    Item(usize),
    /// The Order No. of a row: an order's own, or the order a note's row is against.
    Order(usize),
    /// The Due on date of an order's row.
    Due(usize),
    /// The tracking number of a row.
    Tracking(usize),
    /// The godown of a row (a company with more than one godown).
    Godown(usize),
    /// The batch of a row whose item is kept in batches (round s27).
    Batch(usize),
    /// A new batch's manufacturing date, when the item tracks it (round s27).
    Mfg(usize),
    /// A new batch's expiry date, when the item uses expiry dates (round s27).
    Expiry(usize),
    /// The quantity of a row.
    Qty(usize),
    /// The Pre-Close Qty of a delivery note row against an order (round s27).
    Preclose(usize),
    /// The Reason for Pre-Close of that row (round s27).
    Reason(usize),
    /// The rate of a row.
    Rate(usize),
    /// The godown of further allocation `k` of a row's line (round s34).
    SpreadGodown(usize, usize),
    /// The quantity of further allocation `k` of a row's line (round s34).
    SpreadQty(usize, usize),
    /// The rate of further allocation `k` of a row's line, empty for the line's rate (round s34).
    SpreadRate(usize, usize),
    /// The narration.
    Narration,
}

/// The note under the lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteNotice {
    /// What happened.
    Info(String),
    /// Why nothing was saved.
    Error(String),
}

/// One entry of the list under the box: what it shows and what picking it puts in the box.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    label: String,
    value: String,
}

/// The pending list asked of the engine, and the date it was asked for.
type PendingTicket = Ticket<Result<Outcome<Vec<Pending>>, String>>;

/// The order outstandings asked of the engine.
type OrdersTicket = Ticket<(
    Result<Outcome<Vec<OrderOutstanding>>, String>,
    Vec<ledgerly_api::OrderTerms>,
)>;

/// The delivery note, receipt note and rejection entry screen.
pub struct StockNoteScreen {
    tr: Tr,
    keymap: Keymap,
    type_name: String,
    fy: FinancialYear,
    /// The note as typed.
    pub draft: NoteDraft,
    focus: NoteField,
    focus_pending: bool,
    /// Keys typed while the keyboard moves to the next field (UX review F-23).
    type_ahead: crate::ui::form::TypeAhead,
    /// Alt+C on the party, an item or a godown: the master's own form on top of the voucher.
    create: Option<Box<CreateOnTop>>,
    /// The field that had the keyboard when the last frame drew it.
    keyboard_on: Option<NoteField>,
    pick: usize,
    notice: Option<NoteNotice>,
    confirm_discard: bool,
    outbox: Option<ledgerly_model::Voucher>,
    /// The new batch numbers the note in the outbox names, created before it is posted.
    new_batches: Vec<ledgerly_model::Batch>,
    posting: Option<Ticket<CommandReply>>,
    extras: Extras,
    /// The engine's bills pending list of the note's side, as on the date it was asked for.
    pending: Option<(Date, Vec<Pending>)>,
    pending_ticket: Option<(Date, PendingTicket)>,
    /// The engine's order outstandings of a delivery or receipt note's side, as on the date they
    /// were asked for.
    orders: Option<(Date, Vec<OrderOutstanding>)>,
    /// The rate and value of those orders, from the same answer (round s111).
    order_terms: Vec<ledgerly_api::OrderTerms>,
    orders_ticket: Option<(Date, OrdersTicket)>,
    /// The saved note or order this screen alters (round s33), with the draft it opened as.
    alteration: Option<Box<StockAlteration<NoteDraft>>>,
    /// The Voucher no. box (round s40, the `number_box` module).
    number: NumberBox,
    /// The orders picked under Order No(s) in the head (round s44).
    order_nos: Vec<String>,
}

impl std::fmt::Debug for StockNoteScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StockNoteScreen")
            .field("draft", &self.draft)
            .field("focus", &self.focus)
            .field("notice", &self.notice)
            .finish_non_exhaustive()
    }
}

impl StockNoteScreen {
    /// A new note of `kind` of the company's first active voucher type of that kind, dated
    /// `today`, in financial year `fy`.
    ///
    /// Returns `Unsupported` when the company has no such voucher type, or does not keep
    /// inventory.
    ///
    /// # Errors
    /// [`OpenError`] is kept for the shape the other entry screens share; none is raised today.
    pub fn open(
        books: &Books,
        kind: NoteKind,
        fy: FinancialYear,
        today: Date,
    ) -> Result<Outcome<Self>, OpenError> {
        let what = format!("a {}", kind.title().to_lowercase());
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
            .find(|t| t.base == kind.base() && t.active)
        else {
            return Ok(Outcome::unsupported(
                what,
                format!("the company has no active {} voucher type", kind.title()),
            ));
        };
        Ok(Outcome::Value(
            Self::for_type(kind, vt.id, vt.name.clone(), fy, today)
                .numbered(vt.numbering.method)
                .for_company(&books.company),
        ))
    }

    /// A new note of `kind` of voucher type `type_id`, called `type_name`.
    #[must_use]
    pub fn for_type(
        kind: NoteKind,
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
            draft: NoteDraft::new(kind, type_id, format_entry_date(today)),
            focus: NoteField::Party,
            focus_pending: true,
            type_ahead: crate::ui::form::TypeAhead::default(),
            create: None,
            keyboard_on: None,
            pick: 0,
            notice: None,
            confirm_discard: false,
            outbox: None,
            new_batches: Vec::new(),
            posting: None,
            extras: Extras::default(),
            pending: None,
            pending_ticket: None,
            orders: None,
            order_terms: Vec::new(),
            orders_ticket: None,
            alteration: None,
            number: NumberBox::new(NumberingMethod::Automatic),
            order_nos: Vec::new(),
        }
    }

    /// The same screen asking which of `company`'s GSTINs a delivery note belongs to, when it has
    /// several: its challan has a serial number of that registration (CGST Rule 55(1)). The other
    /// kinds carry no GST and are asked nothing.
    #[must_use]
    pub fn for_company(mut self, company: &ledgerly_model::Company) -> Self {
        if self.draft.kind == NoteKind::DeliveryNote {
            self.draft.registration = GstinChoice::of(company);
        }
        self
    }

    /// The choice of GSTIN on the note.
    pub fn registration_mut(&mut self) -> &mut GstinChoice {
        &mut self.draft.registration
    }

    /// Opens saved note or order `id` for alteration (round s33; the rules are in the `stock_alter` module): the draft
    /// holds its date, party, rows and narration, and saving sends `AlterVoucher` for the same id.
    ///
    /// `Unsupported` when the screen does not enter the voucher's kind, or its rows cannot hold
    /// the voucher without changing it; the caller shows the voucher for display instead.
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
        let Some(kind) = alter::kind_of(vt.base) else {
            return Ok(Outcome::unsupported(
                alter::WHAT,
                format!("'{}' is not a note or order voucher type", vt.name),
            ));
        };
        let masters = &books.masters;
        let draft = match stock_alter::checked(
            alter::WHAT,
            stored,
            alter::draft_of(stored, kind, masters),
            |d| d.build(masters, fy).map_err(|e| e.to_string()),
        ) {
            Outcome::Value(d) => d,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut screen = Self::for_type(kind, vt.id, vt.name.clone(), fy, stored.date);
        let mut draft = draft;
        if kind == NoteKind::DeliveryNote {
            draft.registration = GstinChoice::recorded(&books.company, stored);
        }
        screen.draft = draft.clone();
        if kind.fulfils_orders() {
            screen.order_nos = screen.stored_order_nos();
        }
        screen.alteration = Some(Box::new(StockAlteration {
            stored: stored.clone(),
            opened: draft,
            saved: false,
        }));
        Ok(Outcome::Value(screen))
    }

    /// The saved note or order this screen alters, if it alters one.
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

    /// Picks what the goods of a delivery note move for, or clears the choice with `None` (round
    /// s94, mock `stock-note.purpose`). Any other kind of note takes no purpose, so the pick is
    /// ignored there.
    pub fn pick_purpose(&mut self, purpose: Option<ledgerly_model::DeliveryPurpose>) {
        if self.draft.kind == NoteKind::DeliveryNote {
            self.draft.purpose = purpose;
        }
    }

    /// Replaces the key map the screen reads its keys from.
    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
    }

    /// The box that has the keyboard.
    #[must_use]
    pub fn focus(&self) -> NoteField {
        self.focus
    }

    /// The note under the lines.
    #[must_use]
    pub fn notice(&self) -> Option<&NoteNotice> {
        self.notice.as_ref()
    }

    /// The number the engine predicts for the note, once it has answered.
    #[must_use]
    pub fn predicted_number(&self) -> Option<&str> {
        self.extras.number.as_deref()
    }

    /// Sets the number the engine predicts (as its answer does; for tests without a worker).
    pub fn set_predicted_number(&mut self, number: Option<String>) {
        self.extras.number = number;
    }

    /// Sets the engine's bills pending list as on `date` (as its answer does; for tests without
    /// a worker).
    pub fn set_pending(&mut self, date: Date, rows: Vec<Pending>) {
        self.pending = Some((date, rows));
    }

    /// Sets the engine's order outstandings as on `date` (as its answer does; for tests without
    /// a worker).
    pub fn set_orders(&mut self, date: Date, rows: Vec<OrderOutstanding>) {
        self.orders = Some((date, rows));
    }

    /// `true` when the rows show the Pre-Close Qty and Reason for Pre-Close columns (round s27,
    /// mock `stock-note.preclose`): a delivery note with a row against an order.
    #[must_use]
    pub fn shows_preclose(&self) -> bool {
        self.draft.kind.takes_preclose()
            && self
                .draft
                .rows
                .iter()
                .any(|r| draft::order_of(&r.order_text).is_some())
    }

    /// `true` when row `i` is against an order on a note that takes a pre-close.
    fn row_takes_preclose(&self, i: usize) -> bool {
        self.draft.kind.takes_preclose()
            && self
                .draft
                .rows
                .get(i)
                .is_some_and(|r| draft::order_of(&r.order_text).is_some())
    }

    /// `true` when the rows show the Order No. column: always on an order; on a delivery or
    /// receipt note, when the engine lists an order of the note's party still pending.
    #[must_use]
    pub fn shows_order(&self) -> bool {
        if self.draft.kind.is_order() {
            return true;
        }
        if !self.draft.kind.fulfils_orders() {
            return false;
        }
        let Some(party) = self.draft.party else {
            return false;
        };
        self.orders.as_ref().is_some_and(|(_, rows)| {
            rows.iter().any(|o| {
                o.party == party && o.pending.0.is_sign_positive() && !o.pending.0.is_zero()
            })
        })
    }

    /// The Order Nos. row `i` of a delivery or receipt note may take, as the list offers them:
    /// the party's orders still pending for the row's item, then Not Applicable.
    #[must_use]
    pub fn order_offer(&self, masters: &Masters, i: usize) -> Vec<String> {
        self.order_choices(masters, i)
            .into_iter()
            .map(|c| c.value)
            .collect()
    }

    /// Puts the keyboard on `field`.
    pub fn go(&mut self, field: NoteField) {
        self.focus = field;
        self.focus_pending = true;
        self.pick = 0;
    }

    /// Ctrl+A: checks the note and, when it builds, leaves it for posting
    /// ([`Self::take_save_request`]).
    pub fn save(&mut self, masters: &Masters) {
        // Nothing is saved while "Discard?" waits for its answer, whatever asked for the save.
        if self.confirm_discard {
            return;
        }
        let built = self
            .draft
            .planned_batches(masters)
            .and_then(|batches| Ok((batches, self.draft.build(masters, self.fy)?)));
        match built {
            Ok((batches, mut v)) => {
                self.new_batches = batches;
                // A number typed in the box is the note's; an untouched prefill is left to the
                // engine (round s40).
                v.number = self.number.typed(self.alteration.is_some()).map(Into::into);
                self.outbox = Some(match &self.alteration {
                    Some(a) => stock_alter::merged(&a.stored, &v),
                    None => v,
                });
                self.notice = Some(NoteNotice::Info(crate::i18n::lit(
                    "Checking with the engine...",
                )));
            }
            Err(e) => self.notice = Some(NoteNotice::Error(e.to_string())),
        }
    }

    /// Numbers the voucher as its type does (round s40): call with the type's numbering method.
    #[must_use]
    pub fn numbered(mut self, method: NumberingMethod) -> Self {
        self.number = NumberBox::new(method);
        if self.number.shows(false) && method == NumberingMethod::Manual {
            self.focus = NoteField::Number;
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
    /// alteration's head is "{type} alteration" and its number (mock `stock-note.alter`, round s52); a new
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

    /// The new batch numbers of the voucher taken by [`Self::take_save_request`], once: they are
    /// created before it is posted (round s27).
    pub fn take_new_batches(&mut self) -> Vec<ledgerly_model::Batch> {
        std::mem::take(&mut self.new_batches)
    }

    /// Shows the engine's answer: a posted note starts a fresh one with the same date; anything
    /// else keeps the note and says why nothing was saved.
    pub fn finish_post(&mut self, reply: CommandReply) {
        match reply {
            CommandReply::Booked(_) if self.alteration.is_some() => {
                if let Some(a) = self.alteration.as_mut() {
                    a.saved = true;
                }
            }
            CommandReply::Booked(_) => {
                let registration = self.draft.registration.unmade();
                self.draft = NoteDraft::new(
                    self.draft.kind,
                    self.draft.type_id,
                    self.draft.date_text.clone(),
                );
                self.draft.registration = registration;
                self.extras.forget_number();
                self.number.clear();
                self.pending = None;
                self.orders = None;
                self.order_nos.clear();
                self.notice = Some(NoteNotice::Info(format!(
                    "Saved. Next {}.",
                    self.draft.kind.title().to_lowercase()
                )));
                self.go(NoteField::Party);
            }
            CommandReply::Unsupported(u) => {
                self.notice = Some(NoteNotice::Error(format!(
                    "Not saved: not supported yet: {} ({})",
                    u.what, u.reason
                )));
            }
            CommandReply::Failed(reason) => {
                // The number may be taken: the screen asks for the next one again.
                self.extras.forget_number();
                self.notice = Some(NoteNotice::Error(crate::i18n::tf(
                    "s110.say.not_saved",
                    &[("reason", &reason)],
                )));
            }
        }
    }

    /// Enter on `field`: picks the highlighted entry of the list, then moves to the next box.
    /// Enter on an empty item ends the list (End of List).
    pub fn submit(&mut self, masters: &Masters, field: NoteField) {
        self.focus = field;
        let next = match field {
            NoteField::Date if self.shows_number_box() => NoteField::Number,
            NoteField::Date | NoteField::Number => NoteField::Party,
            NoteField::Party => match self.after_party(masters) {
                Some(next) => next,
                None => return,
            },
            NoteField::OrderNos => match self.submit_order_nos(masters) {
                Some(next) => next,
                None => return,
            },
            NoteField::Item(i) => {
                if self.pick_item(masters, i) {
                    self.fill_own_number(i);
                    if self.shows_order() {
                        NoteField::Order(i)
                    } else {
                        NoteField::Tracking(i)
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
                    NoteField::Narration
                }
            }
            NoteField::Order(i) => {
                if self.draft.kind.is_order() {
                    NoteField::Due(i)
                } else {
                    self.pick_order(masters, i);
                    NoteField::Tracking(i)
                }
            }
            NoteField::Due(i) => NoteField::Qty(i),
            NoteField::Expiry(i) => self.after_expiry(i),
            NoteField::Tracking(i) => {
                self.pick_tracking(masters, i);
                if crate::screens::stock_journal::asks_godown(masters) {
                    NoteField::Godown(i)
                } else {
                    self.after_godown(masters, i)
                }
            }
            NoteField::Godown(i) => {
                if !self.pick_godown(masters, i) {
                    return;
                }
                self.after_godown(masters, i)
            }
            NoteField::Batch(i) => {
                if !self.pick_batch(masters, i) {
                    return;
                }
                self.after_batch(masters, i, NoteField::Batch(i))
            }
            NoteField::Mfg(i) => self.after_batch(masters, i, NoteField::Mfg(i)),
            NoteField::Qty(i) => {
                if self.row_takes_preclose(i) {
                    NoteField::Preclose(i)
                } else {
                    NoteField::Rate(i)
                }
            }
            NoteField::Preclose(i) => NoteField::Reason(i),
            NoteField::Reason(i) => NoteField::Rate(i),
            NoteField::Rate(i) => self.after_allocation(masters, i, 0),
            NoteField::SpreadGodown(i, k) => NoteField::SpreadQty(i, k),
            NoteField::SpreadQty(i, k) => NoteField::SpreadRate(i, k),
            NoteField::SpreadRate(i, k) => self.after_allocation(masters, i, k.saturating_add(1)),
            NoteField::Narration => NoteField::Narration,
        };
        self.draft.keep_tail();
        self.go(next);
    }

    /// The box after the rate or a further allocation of row `i`: further allocation `k`'s
    /// first box when the line has one, otherwise the next row's item.
    fn after_allocation(&mut self, masters: &Masters, i: usize, k: usize) -> NoteField {
        let spread = self.draft.rows.get(i).map_or(0, |r| r.more.len());
        if k < spread {
            if crate::screens::stock_journal::asks_godown(masters) {
                NoteField::SpreadGodown(i, k)
            } else {
                NoteField::SpreadQty(i, k)
            }
        } else {
            self.draft.keep_tail();
            NoteField::Item(i.saturating_add(1))
        }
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

    /// The box after the godown: the batch for an item kept in batches, else the quantity.
    fn after_godown(&self, masters: &Masters, i: usize) -> NoteField {
        if self.batch_item(masters, i).is_some() {
            NoteField::Batch(i)
        } else {
            NoteField::Qty(i)
        }
    }

    /// The box after `from` (the batch or the Mfg date): a new batch's dates the item tracks,
    /// then the quantity. An existing batch's dates are its master's, not typed here.
    fn after_batch(&self, masters: &Masters, i: usize, from: NoteField) -> NoteField {
        let Some(item) = self.batch_item(masters, i) else {
            return NoteField::Qty(i);
        };
        let new = self
            .draft
            .rows
            .get(i)
            .is_some_and(|r| existing_batch(masters, item, r).is_none());
        if !new {
            return NoteField::Qty(i);
        }
        if from == NoteField::Batch(i) && item.track_mfg_date {
            return NoteField::Mfg(i);
        }
        if from != NoteField::Expiry(i) && item.use_expiry_dates {
            return NoteField::Expiry(i);
        }
        NoteField::Qty(i)
    }

    /// The batches row `i` may take, filtered by what is typed, with New Number on goods coming
    /// in ([`batch_line::choices`]).
    fn batch_choices(&self, masters: &Masters, i: usize) -> Vec<BatchChoice> {
        let (Some(item), Some(row)) = (self.batch_item(masters, i), self.draft.rows.get(i)) else {
            return Vec::new();
        };
        batch_line::choices(
            masters,
            item,
            &row.batch_text,
            self.draft.kind.takes_new_batches(),
        )
    }

    /// Enter on a new batch's expiry: a period becomes the date it comes to (round s111), and the
    /// keyboard goes on to the quantity.
    fn after_expiry(&mut self, i: usize) -> NoteField {
        if let Some(row) = self.draft.rows.get_mut(i) {
            crate::screens::batch_expiry::settle(&row.mfg_text, &mut row.expiry_text);
        }
        NoteField::Qty(i)
    }

    /// Picks the highlighted batch for row `i`, or keeps the one already picked. `false` (with
    /// the reason shown) when nothing fits: goods going out name a batch that exists.
    fn pick_batch(&mut self, masters: &Masters, i: usize) -> bool {
        if self.draft.rows.get(i).is_some_and(|r| r.batch.is_some()) {
            return true;
        }
        let choices = self.batch_choices(masters, i);
        let Some(choice) = choices.get(self.pick).or_else(|| choices.first()).cloned() else {
            let typed = self.draft.rows.get(i).map_or("", |r| r.batch_text.as_str());
            self.notice = Some(NoteNotice::Error(batch_line::no_choice(typed)));
            return false;
        };
        if let Some(row) = self.draft.rows.get_mut(i) {
            row.batch = choice.id;
            row.batch_text = choice.name;
        }
        true
    }

    /// A delivery or receipt note's row takes the note's own number, the New Number the engine
    /// predicts, when nothing is typed in its tracking box; an order's row takes it as its Order
    /// No. when nothing is typed there.
    fn fill_own_number(&mut self, i: usize) {
        if self.draft.kind.is_rejection() {
            return;
        }
        let Some(number) = self.own_number() else {
            return;
        };
        let is_order = self.draft.kind.is_order();
        if let Some(row) = self.draft.rows.get_mut(i) {
            let text = if is_order {
                &mut row.order_text
            } else {
                &mut row.tracking_text
            };
            if text.trim().is_empty() {
                *text = number;
            }
        }
    }

    /// Puts the highlighted order choice in row `i`'s Order No. box; with no choice the typed
    /// text stays, an Order No. the engine checks when the note posts.
    fn pick_order(&mut self, masters: &Masters, i: usize) {
        let choices = self.order_choices(masters, i);
        let Some(choice) = choices.get(self.pick).or_else(|| choices.first()) else {
            return;
        };
        let value = choice.value.clone();
        if let Some(row) = self.draft.rows.get_mut(i) {
            row.order_text = value;
        }
        self.fill_from_order(i);
    }

    /// The orders row `i` of a delivery or receipt note may be against, filtered by what is
    /// typed: the party's Order Nos. the engine lists as pending for the row's item, with the
    /// quantity pending and the Due on date, then Not Applicable. An order's own row has none.
    fn order_choices(&self, masters: &Masters, i: usize) -> Vec<Choice> {
        let Some(row) = self.draft.rows.get(i) else {
            return Vec::new();
        };
        if !self.draft.kind.fulfils_orders() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if let (Some(party), Some((_, rows))) = (self.draft.party, self.orders.as_ref()) {
            for o in rows.iter().filter(|o| {
                o.party == party
                    && row.item.is_none_or(|item| item == o.item)
                    && o.pending.0.is_sign_positive()
                    && !o.pending.0.is_zero()
            }) {
                if out.iter().any(|c: &Choice| c.value == o.order) {
                    continue;
                }
                let unit = masters
                    .stock_items
                    .get(&o.item)
                    .and_then(|it| masters.units.get(&it.unit))
                    .map_or("", |u| u.symbol.as_str());
                let due = o.due.map_or_else(String::new, |d| {
                    format!(" \u{b7} due {}", crate::ui::format::date(d))
                });
                out.push(Choice {
                    label: format!(
                        "{} \u{b7} {} {unit} pending{due}",
                        o.order,
                        o.pending.0.normalize()
                    ),
                    value: o.order.clone(),
                });
            }
        }
        out.push(Choice {
            label: NOT_APPLICABLE.to_owned(),
            value: NOT_APPLICABLE.to_owned(),
        });
        let typed = row.order_text.trim().to_lowercase();
        if typed.is_empty() {
            return out;
        }
        out.into_iter()
            .filter(|c| c.value.to_lowercase().contains(&typed))
            .filter(|c| c.value.to_lowercase() != typed)
            .collect()
    }

    /// Picks the highlighted party, or keeps the one already picked. `false` when none is.
    fn pick_party(&mut self, masters: &Masters) -> bool {
        if self.draft.party.is_some() {
            return true;
        }
        let hits = party_hits(masters, &self.draft.party_text);
        let Some(hit) = hits.get(self.pick).or_else(|| hits.first()) else {
            self.notice = Some(NoteNotice::Error(format!(
                "No ledger named \"{}\". Pick one from the list or create it in Masters.",
                self.draft.party_text.trim()
            )));
            return false;
        };
        self.draft.party = Some(hit.0);
        self.draft.party_text.clone_from(&hit.1);
        true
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
            self.notice = Some(NoteNotice::Error(format!(
                "No item named \"{}\". Pick one from the list or create it in Masters.",
                row.item_text.trim()
            )));
            return false;
        };
        row.item = Some(hit.id);
        row.item_text.clone_from(&hit.name);
        true
    }

    /// Puts the highlighted tracking choice in row `i`'s box; with no choice the typed text
    /// stays, a number the engine checks when the note posts.
    fn pick_tracking(&mut self, masters: &Masters, i: usize) {
        let choices = self.tracking_choices(masters, i);
        let Some(choice) = choices.get(self.pick).or_else(|| choices.first()) else {
            return;
        };
        let value = choice.value.clone();
        if let Some(row) = self.draft.rows.get_mut(i) {
            row.tracking_text = value;
        }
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
            self.notice = Some(NoteNotice::Error(format!(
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
        if let NoteField::SpreadGodown(i, k)
        | NoteField::SpreadQty(i, k)
        | NoteField::SpreadRate(i, k) = self.focus
        {
            // Ctrl+D on a further allocation takes that godown off the line.
            if let Some(row) = self.draft.rows.get_mut(i)
                && k < row.more.len()
            {
                row.more.remove(k);
            }
            self.go(NoteField::Qty(i));
            return;
        }
        let (NoteField::Item(i)
        | NoteField::Order(i)
        | NoteField::Due(i)
        | NoteField::Tracking(i)
        | NoteField::Godown(i)
        | NoteField::Batch(i)
        | NoteField::Mfg(i)
        | NoteField::Expiry(i)
        | NoteField::Qty(i)
        | NoteField::Preclose(i)
        | NoteField::Reason(i)
        | NoteField::Rate(i)) = self.focus
        else {
            return;
        };
        if i < self.draft.rows.len() {
            self.draft.rows.remove(i);
        }
        self.draft.keep_tail();
        let last = self.draft.rows.len().saturating_sub(1);
        self.go(NoteField::Item(i.min(last)));
    }

    /// The tracking numbers row `i` may take, filtered by what is typed in its box: a note's own
    /// predicted number, or a rejection's party's numbers still pending in the engine's list for
    /// the row's item; then Not Applicable.
    fn tracking_choices(&self, masters: &Masters, i: usize) -> Vec<Choice> {
        let Some(row) = self.draft.rows.get(i) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if self.draft.kind.is_rejection() {
            if let (Some(party), Some((_, rows))) = (self.draft.party, self.pending.as_ref()) {
                // The line names its item, so the list does not repeat it: the pending quantity
                // and the note's date fit beside the number.
                for p in rows.iter().filter(|p| {
                    p.party == party
                        && row.item.is_none_or(|item| item == p.item)
                        && p.pending.0.is_sign_positive()
                        && !p.pending.0.is_zero()
                }) {
                    let unit = masters
                        .stock_items
                        .get(&p.item)
                        .and_then(|it| masters.units.get(&it.unit))
                        .map_or("", |u| u.symbol.as_str());
                    out.push(Choice {
                        label: format!(
                            "{}   \u{b7} {} {unit} pending \u{b7} {}",
                            p.tracking,
                            p.pending.0.normalize(),
                            crate::ui::format::date(p.first_date)
                        ),
                        value: p.tracking.clone(),
                    });
                }
            }
        } else if let Some(number) = &self.own_number() {
            out.push(Choice {
                label: format!("{number}   \u{b7} New Number"),
                value: number.clone(),
            });
        }
        out.push(Choice {
            label: NOT_APPLICABLE.to_owned(),
            value: NOT_APPLICABLE.to_owned(),
        });
        let typed = row.tracking_text.trim().to_lowercase();
        if typed.is_empty() {
            return out;
        }
        out.into_iter()
            .filter(|c| c.value.to_lowercase().contains(&typed))
            .filter(|c| c.value.to_lowercase() != typed)
            .collect()
    }

    /// The list under the box that has the keyboard: parties, items, tracking numbers or godowns
    /// matching what is typed.
    fn picker_labels(&self, masters: &Masters) -> Vec<String> {
        match self.focus {
            NoteField::Party => {
                if self.draft.party.is_some() {
                    return Vec::new();
                }
                party_hits(masters, &self.draft.party_text)
                    .into_iter()
                    .map(|(_, name)| name)
                    .collect()
            }
            NoteField::Item(i) => match self.draft.rows.get(i) {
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
            NoteField::Order(i) => self
                .order_choices(masters, i)
                .into_iter()
                .map(|c| c.label)
                .collect(),
            NoteField::Tracking(i) => self
                .tracking_choices(masters, i)
                .into_iter()
                .map(|c| c.label)
                .collect(),
            NoteField::Godown(i) => match self.draft.rows.get(i) {
                Some(row) if row.godown.is_none() => {
                    crate::screens::item_invoice::search_godowns(masters, &row.godown_text)
                        .into_iter()
                        .map(|h| h.name)
                        .collect()
                }
                Some(_) | None => Vec::new(),
            },
            NoteField::Batch(i) => match self.draft.rows.get(i) {
                Some(row) if row.batch.is_none() => self
                    .batch_choices(masters, i)
                    .into_iter()
                    .map(|c| c.label)
                    .collect(),
                Some(_) | None => Vec::new(),
            },
            NoteField::OrderNos => self.order_nos_labels(masters),
            NoteField::Date
            | NoteField::Number
            | NoteField::Due(..)
            | NoteField::Mfg(..)
            | NoteField::Expiry(..)
            | NoteField::Qty(..)
            | NoteField::Preclose(..)
            | NoteField::Reason(..)
            | NoteField::Rate(..)
            | NoteField::SpreadGodown(..)
            | NoteField::SpreadQty(..)
            | NoteField::SpreadRate(..)
            | NoteField::Narration => Vec::new(),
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
        if self.extras.gate.drive(worker, draft) {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// Asks the engine for the number the note will get.
    fn drive_number(&mut self, ui: &Ui, ctx: &AppCtx) {
        self.drive_gate(ui, ctx);
        // An alteration keeps its number.
        if self.alteration.is_some() {
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        // With several GSTINs each has its own numbers, so none is shown before one is chosen.
        let unknown = self.draft.registration.is_missing();
        if unknown {
            self.extras.forget_number();
        }
        let date = parse_entry_date(&self.draft.date_text, self.fy)
            .ok()
            .filter(|_| !unknown);
        let gstin = self.draft.registration.chosen().cloned();
        if self
            .extras
            .drive_number(worker, date.map(|d| (self.draft.type_id, d, gstin)))
        {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.number
            .prefill(self.extras.number.as_deref(), self.alteration.is_some());
    }

    /// The note's own number: the one typed in the Voucher no. box, else the engine's next
    /// (round s40: a delivery note's own tracking number follows a typed number).
    fn own_number(&self) -> Option<String> {
        self.number
            .typed(self.alteration.is_some())
            .or_else(|| self.extras.number.clone())
    }

    /// Asks the engine for a rejection's bills pending list as on the note's date.
    fn drive_pending(&mut self, ui: &Ui, ctx: &AppCtx) {
        if let Some((date, mut ticket)) = self.pending_ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => {
                    self.pending_ticket = Some((date, ticket));
                    crate::ui::skeleton::poll_repaint(ui.ctx());
                }
                Poll::Ready(reply) => {
                    let rows = match reply {
                        Ok(Outcome::Value(rows)) => rows,
                        Ok(Outcome::Unsupported(_)) | Err(_) => Vec::new(),
                    };
                    self.pending = Some((date, rows));
                }
                Poll::Lost => self.pending = Some((date, Vec::new())),
            }
        }
        if !self.draft.kind.is_rejection() || self.pending_ticket.is_some() {
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let Ok(date) = parse_entry_date(&self.draft.date_text, self.fy) else {
            return;
        };
        if self.pending.as_ref().is_some_and(|(d, _)| *d == date) {
            return;
        }
        let side = if self.draft.kind.is_sales() {
            TrackingSide::Sales
        } else {
            TrackingSide::Purchase
        };
        let ticket = worker.run(move |api: &mut ledgerly_api::Api| {
            api.tracking_pending(side, date).map_err(|e| e.to_string())
        });
        self.pending_ticket = Some((date, ticket));
        ui.ctx().request_repaint();
    }

    /// Asks the engine for a delivery or receipt note's order outstandings as on the note's date.
    fn drive_orders(&mut self, ui: &Ui, ctx: &AppCtx) {
        if let Some((date, mut ticket)) = self.orders_ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => {
                    self.orders_ticket = Some((date, ticket));
                    crate::ui::skeleton::poll_repaint(ui.ctx());
                }
                Poll::Ready((reply, terms)) => {
                    // No list offers no order; the engine still checks an Order No. typed.
                    let rows = match reply {
                        Ok(Outcome::Value(rows)) => rows,
                        Ok(Outcome::Unsupported(_)) | Err(_) => Vec::new(),
                    };
                    self.orders = Some((date, rows));
                    self.order_terms = terms;
                    ui.ctx().request_repaint();
                }
                Poll::Lost => self.orders = Some((date, Vec::new())),
            }
        }
        if !self.draft.kind.fulfils_orders() || self.orders_ticket.is_some() {
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let Ok(date) = parse_entry_date(&self.draft.date_text, self.fy) else {
            return;
        };
        if self.orders.as_ref().is_some_and(|(d, _)| *d == date) {
            return;
        }
        let side = if self.draft.kind.is_sales() {
            TrackingSide::Sales
        } else {
            TrackingSide::Purchase
        };
        let ticket = worker.run(move |api: &mut ledgerly_api::Api| {
            let terms = match api.order_terms(side, date) {
                Ok(Outcome::Value(terms)) => terms,
                // The orders are still offered; the rate is then typed.
                Ok(Outcome::Unsupported(_)) | Err(_) => Vec::new(),
            };
            let rows = api.order_outstanding(side, date).map_err(|e| e.to_string());
            (rows, terms)
        });
        self.orders_ticket = Some((date, ticket));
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
            // The new batch numbers the rows name are created first, then the note is posted.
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
    }

    /// The key that opens this kind of note.
    fn opener(&self) -> Action {
        match self.draft.kind {
            NoteKind::DeliveryNote => Action::NewDeliveryNote,
            NoteKind::ReceiptNote => Action::NewReceiptNote,
            NoteKind::RejectionIn => Action::NewRejectionIn,
            NoteKind::RejectionOut => Action::NewRejectionOut,
            NoteKind::SalesOrder => Action::NewSalesOrder,
            NoteKind::PurchaseOrder => Action::NewPurchaseOrder,
        }
    }
}

/// The ledgers matching `query`, as (id, name).
fn party_hits(masters: &Masters, query: &str) -> Vec<(ledgerly_core::LedgerId, String)> {
    search_ledgers(masters, query, &[], &std::collections::BTreeMap::new())
        .into_iter()
        .filter_map(|item| match item {
            PickerItem::Ledger(hit) => Some((hit.id, hit.name)),
            PickerItem::Create { .. } => None,
        })
        .collect()
}

impl Screen for StockNoteScreen {
    fn enters_vouchers(&self) -> bool {
        true
    }

    fn title(&self, tr: &Tr) -> String {
        if let Some(a) = &self.alteration {
            // Mocks `stock-note.alter` and `order.alter`: "Delivery Note alteration DlvN/0001",
            // named by the type.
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
        let text = if self.draft.kind.is_order() {
            tr.lit("goods ordered \u{b7} no stock or account changes")
        } else {
            tr.lit("goods moved under a tracking number \u{b7} no account changes")
        };
        Some(match self.keymap.shortcut_label(self.opener()) {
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
            // The lists of notes and orders to pick from are asked for again.
            (self.pending, self.pending_ticket) = (None, None);
            (self.orders, self.orders_ticket) = (None, None);
        }
        if self.create_ui(ui, ctx) {
            return ScreenAction::Stay;
        }
        self.drive_post(ui, ctx);
        self.drive_number(ui, ctx);
        self.drive_pending(ui, ctx);
        self.drive_orders(ui, ctx);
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

impl StockNoteScreen {
    /// Alt+C on the party, an item or a godown field: the master's own form on top of the voucher;
    /// what it creates goes in the field. `true` while the form takes the screen.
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
                if let NoteField::Item(i) = self.focus
                    && let Some(row) = self.draft.rows.get_mut(i)
                {
                    row.item = Some(id);
                    row.item_text = name;
                }
                self.go_on(ctx);
            }
            OnTop::Ledger(id, name) => {
                if self.focus == NoteField::Party {
                    self.draft.party = Some(id);
                    self.draft.party_text = name;
                }
                self.go_on(ctx);
            }
            OnTop::Godown(id, name) => {
                if let NoteField::Godown(i) = self.focus
                    && let Some(row) = self.draft.rows.get_mut(i)
                {
                    row.godown = Some(id);
                    row.godown_text = name;
                } else if let NoteField::SpreadGodown(i, k) = self.focus
                    && let Some(a) = self.draft.rows.get_mut(i).and_then(|r| r.more.get_mut(k))
                {
                    a.godown = Some(id);
                    a.godown_text = name;
                }
                self.go_on(ctx);
            }
            OnTop::Closed(Some(why)) => self.notice = Some(NoteNotice::Error(why)),
            OnTop::Open | OnTop::Closed(None) => {}
        }
        true
    }

    /// Enter in the field that has its new master: on to the next one.
    fn go_on(&mut self, ctx: &AppCtx) {
        if let Some(books) = ctx.books.as_ref() {
            self.submit(&books.masters, self.focus);
        }
    }

    /// The form of the master the field with the keyboard takes, once Alt+C is pressed on it while
    /// it holds none; the text typed there is the name.
    fn master_to_create(&self, ui: &Ui) -> Option<CreateOnTop> {
        let row = |i: usize| self.draft.rows.get(i);
        let form = if self.focus == NoteField::Party {
            self.draft
                .party
                .is_none()
                .then(|| CreateOnTop::ledger(self.draft.party_text.trim()))
        } else if let NoteField::Item(i) = self.focus {
            row(i)
                .filter(|r| r.item.is_none())
                .map(|r| CreateOnTop::item(r.item_text.trim()))
        } else if let NoteField::Godown(i) = self.focus {
            row(i)
                .filter(|r| r.godown.is_none())
                .map(|r| CreateOnTop::godown(r.godown_text.trim()))
        } else if let NoteField::SpreadGodown(i, k) = self.focus {
            row(i)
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
