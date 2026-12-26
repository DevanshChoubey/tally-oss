//! Accounting voucher entry. **Card U4** implements this module.
//!
//! Frozen interface (plan card U4):
//!
//! ```text
//! pub struct <Name>Screen { .. }
//! impl Screen for <Name>Screen { .. }
//! ```
//!
//! Here `<Name>` is `VoucherEntry`. The screen enters the vouchers that are plain debit and credit
//! lines: Contra, Payment, Receipt, Journal, Memorandum and Reversing journal. Other voucher kinds
//! answer [`Outcome::Unsupported`](ledgerly_core::Outcome::Unsupported) from [`VoucherEntryScreen::open`] (sales, purchase and notes
//! belong to the invoice screen, card U5; stock and order kinds hold no accounting lines).
//!
//! What spec 7 asks of an entry form, and where it lives:
//!
//! * Enter advances, Shift+Enter goes back ([`VoucherEntryScreen::submit`],
//!   [`VoucherEntryScreen::step_back`]).
//! * Type-ahead with fuzzy and alias matching, recents first, balance and GSTIN shown, and a
//!   "create new" item ([`search_ledgers`], [`PickerItem`]).
//! * Inline arithmetic such as `1200*18%` ([`eval_amount`]).
//! * The balancing line is prefilled ([`VoucherDraft::push_prefilled_row`]).
//! * Alt+C creates a ledger inline ([`VoucherEntryScreen::begin_create`]). The screen never writes
//!   to the store: it records a [`CreateLedgerRequest`] for the host and keeps the line
//!   [`LedgerRef::Pending`] until the host calls [`VoucherEntryScreen::resolve_created_ledger`].
//! * A fresh voucher after save ([`VoucherEntryScreen::confirm_saved`]).
//!
//! Rule C4 (the UI never sums anything): the only arithmetic here is on what the user typed. The
//! difference shown under the lines and the prefilled balancing line are an entry aid; the engine
//! recomputes and checks every voucher when it posts it (spec 5 invariant 1, spec 6.1). Ledger
//! balances shown in the type-ahead are handed in by the host through
//! [`VoucherEntryScreen::set_balances`]; a ledger without one shows no balance, never zero.
mod advance_card;
mod advance_tds_card;
mod alter;
mod amount;
mod bank;
mod bills;
mod cost;
mod cost_class;
mod create;
mod date;
mod display;
mod draft;
mod draw;
mod forex;
mod forex_class;
mod insert;
pub(crate) mod itc_card;
mod keys;
mod kind;
pub(crate) mod pay_card;
mod post;
mod refs;
pub(crate) mod repaid;
mod save;
mod search;
pub(crate) mod stat_card;
mod state;
pub(crate) mod tds_card;

pub use advance_card::{AdvanceSupply, AdvanceTaxChoice};
pub(crate) use advance_tds_card::NATURES as ADVANCE_NATURES;
pub(crate) use alter::forex_text;
pub use alter::{BankDateChoice, DraftSource, alterable, carries_tax_at_source, merged};
pub use amount::{AmountError, eval_amount};
pub use cost::CostDraft;
pub(crate) use create::check_new_ledger;
pub use date::{EntryDateError, format_entry_date, parse_entry_date};
pub use draft::{
    Balance, BankText, BillDraft, DraftError, DraftRow, LedgerRef, MODES, UNASSIGNED_VOUCHER_ID,
    VoucherDraft, mode_label, parse_mode,
};
pub use forex::{ForexText, is_foreign_amount, parse_forex};
pub use forex_class::ClassShown;
pub use kind::EntryKind;
pub(crate) use post::{created_ledger, new_ledger};
pub use refs::RefDraft;
pub use search::{
    LedgerHit, PickerItem, is_cash_or_bank, is_under, ledger_row_label, search_ledgers,
    search_ledgers_preferring, search_ledgers_where,
};
pub(crate) use state::CreateForm;
pub use state::{CreateLedgerRequest, Field, OpenError, VoucherEntryScreen};

use crate::i18n::Tr;
use egui::Ui;

use crate::keymap::Action;
use crate::screen::KeyHint;
use crate::screens::entry_print::PrintKey;
use crate::{AppCtx, Screen, ScreenAction};
use state::Notice;

impl VoucherEntryScreen {
    /// The keys of the TDS, reverse charge and advance cards this voucher takes.
    fn push_card_keys(&self, tr: &Tr, hints: &mut Vec<KeyHint>) {
        if self.tds_card.enabled() {
            hints.push(KeyHint::new("Alt+T", self.tds_card.key_label(tr)));
        }
        if self.draft.kind == EntryKind::Journal && self.alteration.is_none() {
            hints.push(KeyHint::new("Alt+J", tr.t("voucher.rcm.key")));
        }
        if self.pay_card_allowed() {
            hints.push(KeyHint::new("Ctrl+F", tr.t("voucher.rcm.pay_key")));
        }
        if self.draft.kind == EntryKind::Receipt {
            hints.push(KeyHint::new("Alt+J", tr.t("voucher.advance.key")));
        }
        if self.advance_tds_applies() {
            hints.push(KeyHint::new("Alt+J", tr.t("voucher.advtds.key")));
        }
    }
}

impl Screen for VoucherEntryScreen {
    fn enters_vouchers(&self) -> bool {
        true
    }

    fn title(&self, tr: &Tr) -> String {
        self.shown_type_name(tr)
    }

    fn page_title(&self, tr: &Tr) -> String {
        match self.entry_print.page_title() {
            Some(title) => title.to_owned(),
            None => self.shown_type_name(tr),
        }
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        if let Some(form) = &self.on_top {
            form.key_bar_name(tr)
        } else if self.forex_class.is_open() {
            tr.t("voucher.forex_class.bar")
        } else if self.asking_reconciled().is_some() {
            // Mock `receipt.alter-reconciled`: the bar is named by the question.
            tr.t("voucher.alter.ask_heading")
        } else {
            self.page_title(tr)
        }
    }

    /// The sidebar row of the voucher type stays selected, as the mock marks the open screen's
    /// row (index.html line 904): Payment and Receipt have rows; Contra and Journal have none.
    fn sidebar_title(&self, tr: &Tr) -> String {
        self.shown_type_name(tr)
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        if let Some(saved) = self.entry_print.subtitle() {
            return Some(saved.to_owned());
        }
        if let Some(a) = &self.alteration {
            // A payment or receipt in double entry mode says so (round s34, mock
            // `payment.alter-double-entry`).
            let key = if self.draft.double_entry {
                "voucher.alter.subtitle_double"
            } else {
                "voucher.alter.subtitle"
            };
            return Some(tr.tf(key, &[("date", &format_entry_date(a.stored.date))]));
        }
        // A new payment or receipt switched with Ctrl+H says so (round s34, mock
        // `payment.double-entry`).
        if self.draft.double_entry {
            return Some(tr.t("voucher.subtitle_double"));
        }
        let (action, text) = match self.draft.kind {
            EntryKind::Payment => (
                Action::NewPayment,
                tr.lit("single entry: pick the cash or bank account once, then the ledgers"),
            ),
            EntryKind::Receipt => (
                Action::NewReceipt,
                tr.lit("single entry: pick the cash or bank account once, then the ledgers"),
            ),
            // The mock's contra subtitle (index.html:2075) says "pick the account once", which is
            // not how this screen works (each line has its own account), so only its first half
            // is kept.
            EntryKind::Contra => (
                Action::NewContra,
                tr.lit("cash and bank transfers \u{b7} every line has its own Dr or Cr"),
            ),
            EntryKind::Journal => (
                Action::NewJournal,
                tr.lit("debit and credit lines \u{b7} the entry must balance before it saves"),
            ),
            EntryKind::Memorandum | EntryKind::ReversingJournal => return None,
        };
        Some(match self.keymap.shortcut_label(action) {
            Some(key) => format!("{key} · {text}"),
            None => text,
        })
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        if self.entry_print.preview().is_some() {
            // index.html:2272: the preview's key bar.
            return vec![
                KeyHint::new("P", tr.lit("Print")),
                KeyHint::new("Ctrl+P", tr.lit("Save as PDF")),
                KeyHint::new("Esc", tr.lit("Close")),
            ];
        }
        if let Some(form) = &self.on_top {
            return form.keys(tr);
        }
        if let Some(hints) = self.forex_class.key_hints(tr) {
            return hints;
        }
        if self.confirm_discard {
            return vec![
                KeyHint::new("Y", tr.t("voucher.discard")),
                KeyHint::new("N", tr.t("invoice.keep_editing")),
            ];
        }
        if self.asking_reconciled().is_some() {
            // Mock `receipt.alter-reconciled`.
            return vec![
                KeyHint::new("R", tr.t("voucher.alter.remove_bank_date")),
                KeyHint::new("A", tr.t("voucher.alter.retain_bank_date")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ];
        }
        if let Some(keys) = self.insertion_keys(tr) {
            return keys;
        }
        if self.accepting {
            // The "Save?" question after Enter on the narration (DESIGN.md section 4).
            return vec![
                KeyHint::new("Enter", tr.t("voucher.save")),
                KeyHint::new("Esc", tr.t("invoice.keep_editing")),
            ];
        }
        let mut hints = vec![KeyHint::new("Enter", tr.t("voucher.key.next_field"))];
        self.push_card_keys(tr, &mut hints);
        if self.draft.kind.is_single_entry() && self.alteration.is_none() {
            let key = if self.draft.double_entry {
                "voucher.key.single_entry"
            } else {
                "voucher.key.double_entry"
            };
            hints.push(KeyHint::new("Ctrl+H", tr.t(key)));
        }
        hints.extend(crate::screens::entry_status::hints(
            tr,
            self.draft.status,
            self.draft.kind.marks(),
        ));
        let bound = [
            (Action::CreateMaster, tr.t("voucher.key.create_ledger")),
            (Action::DeleteLine, tr.t("voucher.key.delete_line")),
            (Action::Save, tr.t("voucher.save")),
        ];
        for (action, label) in bound {
            if let Some(keys) = self.keymap.shortcut_label(action) {
                hints.push(KeyHint::new(keys, label));
            }
        }
        // One Esc label, saying what Esc does now (UX review F-07): an untouched voucher closes,
        // one with entries asks to discard.
        let esc = if self.untouched() {
            tr.t("chrome.back")
        } else {
            tr.t("voucher.discard")
        };
        hints.push(KeyHint::new("Esc", esc));
        hints
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        crate::keymap::follow_company(&mut self.keymap, ctx.books.as_ref());
        self.tr = ctx.tr.clone();
        // An alteration the engine took closes the screen: back to where it was opened from.
        if self.alteration.as_ref().is_some_and(|a| a.saved)
            || self.insertion.as_ref().is_some_and(|i| i.done)
        {
            return ScreenAction::Pop;
        }
        // A question or a form on top of the sheet takes the keys itself: nothing to wait for.
        let on_top = self.accepting
            || self.confirm_discard
            || self.asking_reconciled().is_some()
            || self.insertion_busy()
            || self.create.is_some()
            || self.forex_class.is_open()
            || self.entry_print.preview().is_some();
        if self.type_ahead.lost_keyboard(ui.ctx(), on_top) {
            self.focus_pending = true;
        }
        let settled = on_top || (!self.focus_pending && self.keyboard_on == Some(self.focus));
        self.type_ahead.begin(ui.ctx(), settled);
        if self.create_ui(ui, ctx) {
            return ScreenAction::Stay;
        }
        if self.draw_print(ui, ctx) {
            return ScreenAction::Stay;
        }
        self.poll_ledger_create(ui);
        // A save that is out is polled first; the sheet is drawn either way, taking no input
        // while it waits.
        self.wait_for_post(ui);
        self.drive_extras(ui, ctx);
        // A journal of a class for forex gain/loss adjustments takes the screen (s26).
        if let Some(action) = self.forex_class_ui(ui, ctx) {
            if ctx.api.is_some() {
                self.send_saves(ctx);
            }
            return action;
        }
        if let Some(action) = self.voucher_switch(ui, ctx) {
            return action;
        }
        let action = if let Some(books) = ctx.books.as_ref() {
            self.draw(ui, &books.masters)
        } else {
            crate::ui::skeleton::waiting_for_books(
                ui,
                ctx.api.is_some(),
                &self.title(&ctx.tr),
                &no_books_text(ctx, &ctx.tr),
            );
            ScreenAction::Stay
        };
        if ctx.api.is_some() {
            self.send_saves(ctx);
            self.send_ledger_creates(ctx);
        }
        // "Discard?" answered yes after a voucher key: the other voucher opens in this one's place.
        if matches!(action, ScreenAction::Pop)
            && let Some(other) = self.switch_to.take()
        {
            return self.open_other(other, ctx);
        }
        action
    }
}

/// The keys that open a voucher, which also switch an open voucher to that type (UX review
/// F-15). Tally opens a voucher type with its key on the voucher screen itself: "Alt+G (Go To) >
/// Create Voucher > F5 (Payment)"
/// (<https://help.tallysolutions.com/tally-prime/accounting/payments-and-receipts-tally/>, read
/// 2026-12-01).
const VOUCHER_KEYS: [Action; 17] = [
    Action::NewContra,
    Action::NewPayment,
    Action::NewReceipt,
    Action::NewJournal,
    Action::NewSales,
    Action::NewPurchase,
    Action::NewCreditNote,
    Action::NewDebitNote,
    Action::NewStockJournal,
    Action::NewDeliveryNote,
    Action::NewReceiptNote,
    Action::NewRejectionIn,
    Action::NewRejectionOut,
    Action::NewPhysicalStock,
    Action::NewSalesOrder,
    Action::NewPurchaseOrder,
    Action::OtherVouchers,
];

impl VoucherEntryScreen {
    /// A voucher key pressed on this voucher: an untouched voucher gives way to the other type at
    /// once; one with entries asks "discard?" first, and the other type opens on yes.
    fn voucher_switch(&mut self, ui: &Ui, ctx: &AppCtx) -> Option<ScreenAction> {
        let busy = self.posting.is_some()
            || self.insertion_busy()
            || self.create.is_some()
            || self.confirm_discard
            || self.asking_reconciled().is_some()
            || self.panel.is_some()
            || self.cost_panel.is_some()
            || self.bank_panel.is_some();
        if busy {
            return None;
        }
        let text_focused = ui.ctx().text_edit_focused();
        let pressed = ui.input_mut(|i| {
            VOUCHER_KEYS.into_iter().find(|action| {
                !crate::permits::action_hidden(*action)
                    && self
                        .keymap
                        .consume_action_outside_text(i, *action, text_focused)
            })
        })?;
        if self.draft.is_blank() {
            return Some(self.open_other(pressed, ctx));
        }
        self.switch_to = Some(pressed);
        self.confirm_discard = true;
        None
    }

    /// Opens the voucher `action` names in this one's place; when it cannot open, says why and
    /// stays.
    fn open_other(&mut self, action: Action, ctx: &AppCtx) -> ScreenAction {
        let target = crate::palette::PaletteTarget::Command(action);
        match crate::shell::sidebar::screen_for(&target, ctx) {
            Ok(screen) => ScreenAction::Replace(screen),
            Err(e) => {
                self.notice = Some(Notice::Error(e.to_string()));
                ScreenAction::Stay
            }
        }
    }

    /// The voucher type's name as shown: the kind's own label in the language when the type is
    /// the kind's default, the type's name otherwise.
    fn type_label(&self, tr: &Tr) -> String {
        if self.type_name == self.draft.kind.label_in(&Tr::default()) {
            self.draft.kind.label_in(tr)
        } else {
            self.type_name.clone()
        }
    }

    /// The page head's bold title and the number drawn after it in the lighter span. An
    /// alteration's head is "{type} alteration" and its number (mock `payment.alter-double-entry`,
    /// round s52); a new voucher's is the page title and [`Self::number_heading`].
    #[must_use]
    pub fn heading(&self, tr: &Tr) -> (String, Option<String>) {
        match &self.alteration {
            Some(a) if self.entry_print.page_title().is_none() => {
                crate::ui::page_head::alteration_head(
                    tr,
                    &self.type_label(tr),
                    a.stored.number.as_deref(),
                )
            }
            _ => (crate::Screen::page_title(self, tr), self.number_heading()),
        }
    }

    /// The voucher type's name for the title and the sidebar: a type still called by its built-in
    /// English name is shown in the language of `tr`; a name the user chose is shown as typed.
    fn shown_type_name(&self, tr: &Tr) -> String {
        let name = self.type_label(tr);
        match &self.alteration {
            Some(a) => tr.tf(
                "voucher.alter.title",
                &[
                    ("type", &name),
                    ("number", a.stored.number.as_deref().unwrap_or_default()),
                ],
            ),
            None => name,
        }
    }

    /// Ctrl+P and the print preview. `true` while the preview (or its busy note) takes the
    /// screen, so the entry sheet is not drawn and takes no key.
    fn draw_print(&mut self, ui: &mut Ui, ctx: &AppCtx) -> bool {
        if let Some(note) = self.entry_print.tick(ctx) {
            self.notice = Some(match note {
                crate::screens::report_view::Notice::Info(s) => Notice::Info(s),
                crate::screens::report_view::Notice::Error(s) => Notice::Error(s),
            });
        }
        let busy = self.posting.is_some() || self.creating.is_some() || self.create.is_some();
        if !busy {
            let title = self.shown_type_name(&ctx.tr);
            self.entry_print.print_if_due(ctx, &title);
            match self
                .entry_print
                .on_ctrl_p(ui, ctx, &title, !self.draft.is_blank())
            {
                PrintKey::None | PrintKey::Started => {}
                PrintKey::Said(text) => self.notice = Some(Notice::Info(text)),
            }
        }
        self.entry_print.show(ui)
    }

    /// Asks the engine for the number the voucher will get and, for a single-entry voucher, the
    /// account's balance now and after it. The screen shows the answers and adds nothing to them.
    fn drive_extras(&mut self, ui: &Ui, ctx: &AppCtx) {
        if self.extras.follow_books(ctx) {
            self.forex_class.books_changed();
        }
        if let Some(books) = ctx.books.as_ref() {
            let draft = match self.build_for_gate(&books.masters) {
                Ok(ledgerly_core::Outcome::Value(v)) => Ok(v),
                Ok(ledgerly_core::Outcome::Unsupported(u)) => {
                    Err(crate::screens::wire::unsupported_text(&u))
                }
                Err(e) => Err(e.to_string()),
            };
            if self.extras.gate.drive(ctx.api.as_ref(), draft) {
                crate::ui::skeleton::poll_repaint(ui.ctx());
            }
        }
        let (Some(worker), Some(books)) = (ctx.api.as_ref(), ctx.books.as_ref()) else {
            return;
        };
        // A voucher being altered keeps its number: no next number is asked for.
        let date = parse_entry_date(&self.draft.date_text, self.fy)
            .ok()
            .filter(|_| self.alteration.is_none());
        let number_busy = self
            .extras
            .drive_number(worker, date.map(|d| (self.draft.type_id, d, None)));
        self.prefill_number();
        let want = self.balance_request(&books.masters);
        // Round s54: while the voucher does not build (a line whose cost centres are still open),
        // the account's balance now is asked on its own; it does not depend on the lines. Once the
        // voucher builds this answer is forgotten, so it is asked afresh the next time.
        let now_want = if want.is_none() && self.draft.is_single_entry() {
            self.balance_account()
                .zip(parse_entry_date(&self.draft.date_text, self.fy).ok())
                .map(|(account, date)| (account, date, ctx.books_serial))
        } else {
            None
        };
        let now_busy = self.extras.drive_now(worker, now_want);
        let balance_busy = self.extras.drive_balance(worker, want);
        let open = self.open_bills_request();
        let open_busy = self.extras.drive_open_bills(worker, open);
        let draft = match self.build(&books.masters) {
            Ok(ledgerly_core::Outcome::Value(v)) => Some(v),
            Ok(ledgerly_core::Outcome::Unsupported(_)) | Err(_) => None,
        };
        let repaid_busy = self.drive_repaid(worker, draft.clone());
        let tds_busy = self.tds_card.drive(worker, draft);
        let advance_busy = self.drive_advance_tds(worker);
        let month = parse_entry_date(&self.draft.date_text, self.fy)
            .ok()
            .map(|d| (d.year(), d.month()));
        let skip = self.alteration.as_ref().map(|a| a.stored.id);
        let stat_busy = self.stat_card.drive(
            worker,
            month,
            parse_entry_date(&self.draft.date_text, self.fy).ok(),
            skip,
            self.draft.registration.chosen(),
        );
        let bank = match self.draft.rows.first().and_then(|r| r.ledger.as_ref()) {
            Some(LedgerRef::Chosen(id)) => Some(*id),
            Some(LedgerRef::Pending(_)) | None => None,
        };
        let date = parse_entry_date(&self.draft.date_text, self.fy).ok();
        let pay_busy = self
            .pay_card
            .drive(worker, date, bank, self.draft.registration.chosen());
        let classes_busy = self.cost_classes.drive(worker, self.cost_panel.is_some());
        self.offer_bills();
        if number_busy
            || balance_busy
            || now_busy
            || open_busy
            || tds_busy
            || repaid_busy
            || advance_busy
            || stat_busy
            || pay_busy
            || classes_busy
        {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// The ledger and date the open bills are asked for: the line whose bill-wise details are
    /// open.
    pub(super) fn open_bills_request(
        &self,
    ) -> Option<(ledgerly_core::LedgerId, ledgerly_core::Date)> {
        let panel = self.panel?;
        let LedgerRef::Chosen(ledger) = self.draft.rows.get(panel.row)?.ledger.as_ref()? else {
            return None;
        };
        let date = parse_entry_date(&self.draft.date_text, self.fy).ok()?;
        Some((*ledger, date))
    }

    /// The account and the voucher the balance box asks about: for a single-entry voucher the
    /// account line, for a contra the credited account (the cash or bank the money leaves), once
    /// the lines build.
    pub(super) fn balance_request(
        &self,
        masters: &ledgerly_model::Masters,
    ) -> Option<(ledgerly_core::LedgerId, ledgerly_model::Voucher)> {
        let account = self.balance_account()?;
        match self
            .draft
            .build_voucher(masters, self.fy, self.books_begin)
            .ok()?
        {
            ledgerly_core::Outcome::Value(v) => Some((account, v)),
            ledgerly_core::Outcome::Unsupported(_) => None,
        }
    }

    /// The account the balance box is about: for a single-entry voucher the account line, for a
    /// contra the credited account; `None` until it is chosen.
    pub(super) fn balance_account(&self) -> Option<ledgerly_core::LedgerId> {
        let account_row = if self.draft.is_single_entry() {
            self.draft.rows.first()?
        } else if self.draft.kind == EntryKind::Contra {
            self.draft
                .rows
                .iter()
                .find(|r| r.side == ledgerly_core::DrCr::Cr && r.ledger.is_some())?
        } else {
            return None;
        };
        match account_row.ledger {
            Some(LedgerRef::Chosen(id)) => Some(id),
            Some(LedgerRef::Pending(_)) | None => None,
        }
    }
}

/// What the screen says when it has no books to draw from.
pub(crate) fn no_books_text(ctx: &AppCtx, tr: &Tr) -> String {
    if ctx.api.is_some() {
        tr.t("voucher.no_masters")
    } else {
        tr.t("voucher.no_company")
    }
}
