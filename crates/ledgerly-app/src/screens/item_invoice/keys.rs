//! Keyboard input: which keys the screen reads and what each key and event does.

use super::{Field, ItemInvoiceScreen, KeyCmd, UiEvent};
use crate::ScreenAction;
use crate::screens::entry_status::{self, Marks};
use egui::{InputState, Key, Modifiers, Ui};
use ledgerly_model::Masters;

/// Consumes the press of exactly `key` with exactly `modifiers` held, and reports whether there was
/// one. egui's `consume_key` also accepts extra Alt or Shift, so the discard question would take
/// Shift+Y as a yes. A held key that repeats is not a new press, so a held Enter cannot post a
/// save on its own.
pub(crate) fn consume_exact(input: &mut InputState, key: Key, modifiers: Modifiers) -> bool {
    crate::keymap::take_press(input, |pressed, held, repeat| {
        !repeat && pressed == key && held.matches_exact(modifiers)
    })
}

/// Consumes Ctrl+Alt+O, the purchase's "Bill photo" key (index.html:2182). Alt+O is Import, as
/// in TallyPrime, and is left to the shell; Ctrl+Alt+O is not on
/// help.tallysolutions.com/keyboard-shortcuts-tally-prime/ (read 2026-11-27).
pub(super) fn consume_ctrl_alt_o(ui: &Ui) -> bool {
    ui.ctx()
        .input_mut(|i| consume_exact(i, Key::O, Modifiers::COMMAND | Modifiers::ALT))
}

/// The marks an invoice or note can be given: Optional. The post-dated voucher page names
/// payments, receipts and contras only, and GSTR-1 has no rule for a post-dated invoice.
pub(super) const MARKS: Marks = Marks {
    optional: true,
    post_dated: false,
};

/// The questions the screen is asking, which change what Y, N and Enter do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Prompt {
    /// "Discard this invoice?" is showing.
    pub(super) discard: bool,
    /// "Save this invoice?" is showing.
    pub(super) save: bool,
    /// The mode list is showing: Up, Down and Enter move in it and pick from it.
    pub(super) modes: bool,
}

pub(super) fn read_keys(
    ui: &Ui,
    keymap: &crate::keymap::Keymap,
    picker_open: bool,
    escape_wanted: bool,
    prompt: Prompt,
) -> Vec<KeyCmd> {
    let mut out = Vec::new();
    ui.ctx().input_mut(|i| {
        if prompt.discard {
            // Plain keys only: Shift+Y must not discard the invoice.
            if consume_exact(i, Key::Y, Modifiers::NONE) {
                out.push(KeyCmd::DiscardYes);
            }
            if consume_exact(i, Key::N, Modifiers::NONE) {
                out.push(KeyCmd::DiscardNo);
            }
        }
        if prompt.save && consume_exact(i, Key::Enter, Modifiers::NONE) {
            out.push(KeyCmd::ConfirmSave);
        }
        if prompt.modes {
            if consume_exact(i, Key::Enter, Modifiers::NONE) {
                out.push(KeyCmd::ConfirmMode);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                out.push(KeyCmd::PickDown);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                out.push(KeyCmd::PickUp);
            }
        }
        // Save is the company's preset's (round s35): Ctrl+A or Ctrl+S in classic, Ctrl+S alone
        // in standard.
        if keymap.consume_action(i, crate::keymap::Action::Save) {
            out.push(KeyCmd::Save);
        }
        if picker_open && i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            out.push(KeyCmd::PickDown);
        }
        if picker_open && i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            out.push(KeyCmd::PickUp);
        }
        if !prompt.discard && !prompt.save && consume_exact(i, Key::C, Modifiers::ALT) {
            out.push(KeyCmd::Create);
        }
        if !prompt.discard && !prompt.save && consume_exact(i, Key::H, Modifiers::COMMAND) {
            out.push(KeyCmd::ChangeMode);
        }
        if !prompt.discard && !prompt.save {
            if consume_exact(i, Key::R, Modifiers::ALT) {
                out.push(KeyCmd::RecallNarration);
            }
            if consume_exact(i, Key::D, Modifiers::ALT) {
                out.push(KeyCmd::ToggleDiscount);
            }
            // Alt+I on a purchase particular: its input credit choice (round s92).
            if consume_exact(i, Key::I, Modifiers::ALT) {
                out.push(KeyCmd::InputCredit);
            }
            if consume_exact(i, Key::T, Modifiers::ALT) {
                out.push(KeyCmd::TaxWorking);
            }
            if consume_exact(i, Key::I, Modifiers::COMMAND) {
                out.push(KeyCmd::More);
            }
            if consume_exact(i, Key::D, Modifiers::COMMAND) {
                out.push(KeyCmd::DeleteLine);
            }
            // F12 on a purchase: "Applicable for Reverse Charge" for this purchase alone
            // (help.tallysolutions.com/gst-reverse-charge-mechanism/, read 2026-11-29).
            if consume_exact(i, Key::F12, Modifiers::NONE) {
                out.push(KeyCmd::ReverseCharge);
            }
            // Ctrl+L: an optional invoice, or a regular one again (round s110).
            if let Some(mark) = entry_status::read(i, MARKS) {
                out.push(KeyCmd::Mark(mark));
            }
            // Alt+U on a debit note: raised on a customer's invoice (round s105).
            if consume_exact(i, Key::U, Modifiers::ALT) {
                out.push(KeyCmd::CustomerDebit);
            }
        }
        if escape_wanted && i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(KeyCmd::Escape);
        }
    });
    // "Discard?" waits for its own answer: every other key read above is swallowed, so Ctrl+A
    // cannot save the invoice the question is about.
    if prompt.discard {
        out.retain(|cmd| matches!(cmd, KeyCmd::DiscardYes | KeyCmd::DiscardNo | KeyCmd::Escape));
    }
    out
}

impl ItemInvoiceScreen {
    /// The key bar's entry for Ctrl+L.
    pub(super) fn mark_hints(&self, tr: &crate::i18n::Tr) -> Vec<crate::screen::KeyHint> {
        entry_status::hints(tr, self.draft.status, MARKS)
    }

    pub(super) fn handle_key(
        &mut self,
        masters: &Masters,
        cmd: KeyCmd,
        list_len: usize,
    ) -> ScreenAction {
        match cmd {
            KeyCmd::Save | KeyCmd::ConfirmSave => self.save(masters),
            KeyCmd::PickUp if self.mode_list.is_some() => self.step_mode_list(false),
            KeyCmd::PickDown if self.mode_list.is_some() => self.step_mode_list(true),
            KeyCmd::PickUp => self.pick_index = self.pick_index.saturating_sub(1),
            KeyCmd::PickDown => {
                let last = list_len.saturating_sub(1);
                self.pick_index = self.pick_index.saturating_add(1).min(last);
            }
            KeyCmd::ConfirmMode => self.pick_listed_mode(),
            KeyCmd::DiscardYes => {
                if self.answer_discard(true) {
                    return ScreenAction::Pop;
                }
            }
            KeyCmd::DiscardNo => {
                self.answer_discard(false);
            }
            KeyCmd::Create => self.begin_create(),
            KeyCmd::ChangeMode => self.open_mode_list(),
            KeyCmd::DeleteLine => self.delete_line(),
            KeyCmd::RecallNarration => self.recall_narration(),
            KeyCmd::ToggleDiscount => self.toggle_discount(),
            KeyCmd::More => self.toggle_more(masters),
            KeyCmd::ReverseCharge => self.toggle_reverse_charge(masters),
            KeyCmd::CustomerDebit => self.toggle_customer_debit_note(masters),
            KeyCmd::InputCredit => self.step_itc_choice(),
            KeyCmd::Mark(mark) => {
                self.confirming_save = false;
                self.draft.status = entry_status::toggled(self.draft.status, mark);
            }
            KeyCmd::TaxWorking => self.tax_card.toggle(),
            KeyCmd::Escape => {
                if self.cost.is_some() {
                    self.close_cost();
                } else if self.alloc.is_some() {
                    self.close_alloc();
                } else if self.confirm_discard {
                    self.confirm_discard = false;
                } else if self.mode_list.is_some() {
                    self.mode_list = None;
                } else if self.create.is_some() {
                    self.cancel_create();
                } else if self.confirming_save {
                    self.confirming_save = false;
                } else if self.searching() {
                    self.clear_search();
                } else if self.on_empty_later_line() {
                    // The first Esc leaves the line (DESIGN.md section 4), taking its list with
                    // it; the next Esc is the screen's (UX review F-07, repro A).
                    self.move_to(Field::Narration);
                } else if self.request_leave() {
                    return ScreenAction::Pop;
                }
            }
        }
        ScreenAction::Stay
    }

    /// `true` while the keyboard is on the item of an empty line after the first.
    pub(super) fn on_empty_later_line(&self) -> bool {
        let Field::Item(i) = self.focus else {
            return false;
        };
        i > 0
            && self
                .draft
                .rows
                .get(i)
                .is_some_and(super::draft::InvoiceRow::is_blank)
    }

    pub(super) fn apply_events(&mut self, masters: &Masters, events: Vec<UiEvent>) {
        for event in events {
            match event {
                UiEvent::Focus(field) => {
                    if self.focus != field {
                        self.focus = field;
                        self.pick_index = 0;
                        self.confirming_save = false;
                    }
                }
                UiEvent::Typed(field) => {
                    self.confirming_save = false;
                    self.typed(field);
                }
                UiEvent::Submit { field, back } => {
                    self.focus = field;
                    if back {
                        self.step_back();
                    } else {
                        self.enter(masters);
                    }
                }
                UiEvent::Pick(j) => {
                    self.pick_index = j;
                    self.enter(masters);
                }
            }
        }
    }

    /// Typing into a picked field un-picks it.
    fn typed(&mut self, field: Field) {
        self.pick_index = 0;
        match field {
            Field::Party => self.draft.party = None,
            Field::Account => {
                self.draft.account = None;
                // A choice made for the old ledger does not follow the invoice to another.
                self.draft.itc_marks.clear();
            }
            Field::Item(i) => {
                if let Some(row) = self.draft.rows.get_mut(i) {
                    row.item = None;
                }
            }
            Field::Ledger(i) => {
                if let Some(row) = self.draft.particulars.get_mut(i) {
                    row.ledger = None;
                }
            }
            Field::Date
            | Field::Number
            | Field::ReceivedIn
            | Field::Place
            | Field::Reference
            | Field::ReferenceDate
            | Field::SupplyDate
            | Field::Accepted
            | Field::DeliveryAddress
            | Field::DeliveryState
            | Field::Delivery(_)
            | Field::Qty(_)
            | Field::Billed(_)
            | Field::Rate(_)
            | Field::Discount(_)
            | Field::Amount(_)
            | Field::LedgerAmount(_)
            | Field::BillKind(_)
            | Field::BillName(_)
            | Field::BillAmount(_)
            | Field::Export(_)
            | Field::Narration => {}
        }
    }

    /// Enter in a field, or a click in its list: the "Create" line opens the master's form, and
    /// anything else goes on from the field.
    fn enter(&mut self, masters: &Masters) {
        if self.on_create_row(masters) {
            self.begin_create();
        } else {
            self.submit(masters);
        }
    }
}
