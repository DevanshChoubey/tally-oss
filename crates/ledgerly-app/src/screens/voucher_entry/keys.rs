//! Keys and widget events: what the keys do, and how drawn events are applied.

use egui::{Key, Modifiers, Ui};
use ledgerly_model::{Masters, VoucherStatus};

use super::state::{Field, VoucherEntryScreen};
use crate::ScreenAction;
use crate::keymap::{Action, Keymap};
use crate::screens::entry_status::{self, Marks};

/// What the user did in the widgets this frame, applied after drawing.
pub(super) enum UiEvent {
    Focus(Field),
    LedgerTyped,
    Submit { field: Field, back: bool },
    Pick(usize),
    Side(usize),
}

/// Keys read before the widgets see them.
pub(super) enum KeyCmd {
    Save,
    DeleteLine,
    CreateMaster,
    PickUp,
    PickDown,
    Escape,
    DiscardYes,
    DiscardNo,
    /// R on the reconciled-voucher question.
    RemoveBankDate,
    /// A on the reconciled-voucher question.
    RetainBankDate,
    /// Enter on the "Save?" question: yes.
    SaveYes,
    TdsWorking,
    /// Alt+J on a journal: the Stat Adjustment card (mock `journal.rcm-adjust`).
    StatAdjustment,
    /// Ctrl+F on a payment: the Stat Payment card (mock `payment.rcm-liability`).
    StatPayment,
    /// Ctrl+H on a payment or receipt: single entry mode to double entry mode, or back (round
    /// s34).
    EntryMode,
    /// Ctrl+L or Ctrl+Shift+T: marks the voucher Optional or Post-Dated, or regular again (round
    /// s110).
    Mark(VoucherStatus),
}

/// The question on screen, which takes its own keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asking {
    Nothing,
    /// "Discard?": Y or N.
    Discard,
    /// "Save?" after Enter on the narration: Enter or Esc.
    Save,
    /// "Reconciled voucher": R removes the bank date, A retains it, Esc goes back.
    Reconciled,
}

/// The keys that answer the question on screen.
fn read_answer(i: &mut egui::InputState, asking: Asking, out: &mut Vec<KeyCmd>) {
    match asking {
        Asking::Discard => {
            if i.consume_key(Modifiers::NONE, Key::Y) {
                out.push(KeyCmd::DiscardYes);
            }
            if i.consume_key(Modifiers::NONE, Key::N) {
                out.push(KeyCmd::DiscardNo);
            }
        }
        // The answer is taken here, not from the narration: the narration gave up the
        // keyboard with the first Enter and takes it back a frame later, and an Enter that
        // comes in that frame would be lost.
        // Only a bare Enter: `consume_key` with no modifiers would also take Shift+Enter,
        // which goes back a field.
        Asking::Save => {
            let bare = i.events.iter().position(|e| {
                matches!(
                    e,
                    egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. }
                        if modifiers.is_none()
                )
            });
            if let Some(at) = bare {
                i.events.remove(at);
                out.push(KeyCmd::SaveYes);
            }
        }
        Asking::Reconciled => {
            if i.consume_key(Modifiers::NONE, Key::R) {
                out.push(KeyCmd::RemoveBankDate);
            }
            if i.consume_key(Modifiers::NONE, Key::A) {
                out.push(KeyCmd::RetainBankDate);
            }
        }
        Asking::Nothing => {}
    }
}

pub(super) fn read_keys(
    ui: &Ui,
    keymap: &Keymap,
    picker_open: bool,
    escape_wanted: bool,
    asking: Asking,
    marks: Marks,
) -> Vec<KeyCmd> {
    let mut out = Vec::new();
    ui.ctx().input_mut(|i| {
        read_answer(i, asking, &mut out);
        // Every key comes from the keymap, so a rebound key (spec 7) works here too. Consuming
        // the event keeps one press from reaching a widget as well.
        if keymap.consume_action(i, Action::Save) {
            out.push(KeyCmd::Save);
        }
        if keymap.consume_action(i, Action::DeleteLine) {
            out.push(KeyCmd::DeleteLine);
        }
        if keymap.consume_action(i, Action::CreateMaster) {
            out.push(KeyCmd::CreateMaster);
        }
        // Alt+T: the TDS working (mock `journal.tds`); not in the keymap's actions.
        if i.consume_key(Modifiers::ALT, Key::T) {
            out.push(KeyCmd::TdsWorking);
        }
        // Alt+J: the Stat Adjustment of a journal (mock `journal.rcm-adjust`); not in the keymap's
        // actions. The screen ignores it for any other kind of voucher.
        if i.consume_key(Modifiers::ALT, Key::J) {
            out.push(KeyCmd::StatAdjustment);
        }
        // Ctrl+F: the Stat Payment of a payment (mock `payment.rcm-liability`); no keymap action
        // uses it. The screen ignores it for any other kind of voucher.
        if i.consume_key(Modifiers::COMMAND, Key::F) {
            out.push(KeyCmd::StatPayment);
        }
        // Ctrl+H: the entry mode of a payment or receipt (mock `payment.double-entry`); not while
        // a question or the type-ahead list is open.
        if asking == Asking::Nothing && !picker_open && i.consume_key(Modifiers::COMMAND, Key::H) {
            out.push(KeyCmd::EntryMode);
        }
        if asking == Asking::Nothing
            && let Some(mark) = entry_status::read(i, marks)
        {
            out.push(KeyCmd::Mark(mark));
        }
        if picker_open && i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            out.push(KeyCmd::PickDown);
        }
        if picker_open && i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            out.push(KeyCmd::PickUp);
        }
        if escape_wanted && i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(KeyCmd::Escape);
        }
    });
    // A question over the sheet waits for its own answer: every other key read above is
    // swallowed, so Ctrl+A cannot save the voucher "Discard?" is about.
    if matches!(asking, Asking::Discard | Asking::Reconciled) {
        out.retain(|cmd| {
            matches!(
                cmd,
                KeyCmd::DiscardYes
                    | KeyCmd::DiscardNo
                    | KeyCmd::RemoveBankDate
                    | KeyCmd::RetainBankDate
                    | KeyCmd::Escape
            )
        });
    }
    out
}

impl VoucherEntryScreen {
    /// `picker_len` is the length of the type-ahead list this frame already computed.
    pub(super) fn handle_key(
        &mut self,
        masters: &Masters,
        cmd: &KeyCmd,
        picker_len: usize,
    ) -> ScreenAction {
        match cmd {
            KeyCmd::Save => self.save(masters),
            KeyCmd::SaveYes => {
                self.accepting = false;
                self.focus = Field::Narration;
                self.submit(masters);
            }
            KeyCmd::DeleteLine => self.delete_line(),
            KeyCmd::CreateMaster => self.begin_create(),
            KeyCmd::PickUp => self.shift_pick(picker_len, -1),
            KeyCmd::PickDown => self.shift_pick(picker_len, 1),
            KeyCmd::DiscardYes => {
                if self.answer_discard(true) {
                    return ScreenAction::Pop;
                }
            }
            KeyCmd::DiscardNo => {
                self.answer_discard(false);
            }
            KeyCmd::RemoveBankDate => {
                self.answer_reconciled(masters, super::BankDateChoice::Remove);
            }
            KeyCmd::RetainBankDate => {
                self.answer_reconciled(masters, super::BankDateChoice::Retain);
            }
            KeyCmd::Escape => return self.handle_escape(),
            KeyCmd::TdsWorking => self.tds_card.toggle(),
            KeyCmd::StatPayment => {
                if self.pay_card_allowed() {
                    self.pay_card.toggle();
                }
            }
            KeyCmd::StatAdjustment => {
                if self.draft.kind == super::kind::EntryKind::Receipt {
                    self.toggle_advance_card();
                } else if self.draft.kind == super::kind::EntryKind::Payment {
                    self.toggle_advance_tds_card();
                } else if self.draft.kind == super::kind::EntryKind::Journal {
                    let stored_kind = self.alteration.as_ref().map(|a| {
                        a.stored
                            .rare
                            .extra
                            .get(ledgerly_api::ITC_ADJUSTMENT_KEY)
                            .map(String::as_str)
                    });
                    let rule_42 = self.alteration.as_ref().is_some_and(|a| {
                        a.stored
                            .rare
                            .extra
                            .get(ledgerly_api::ITC_ADJUSTMENT_REASON_KEY)
                            .is_some_and(|reason| reason.starts_with("rule42_"))
                    });
                    match stored_kind {
                        None => self.stat_card.toggle(),
                        Some(Some("reversal")) => self
                            .stat_card
                            .toggle_for_alteration(ledgerly_api::AdjustmentKind::Reversal, rule_42),
                        Some(Some("reclaim")) => self
                            .stat_card
                            .toggle_for_alteration(ledgerly_api::AdjustmentKind::Reclaim, rule_42),
                        Some(Some(_) | None) => {}
                    }
                }
            }
            KeyCmd::EntryMode => self.switch_entry_mode(),
            KeyCmd::Mark(mark) => {
                self.draft.status = entry_status::toggled(self.draft.status, *mark);
            }
        }
        ScreenAction::Stay
    }

    pub(super) fn handle_escape(&mut self) -> ScreenAction {
        if self.create.is_some() {
            self.create = None;
        } else if self.panel.is_some() {
            self.close_bills();
        } else if self.cost_panel.is_some() {
            self.close_cost();
        } else if self.bank_panel.is_some() {
            self.close_bank();
        } else if self.confirm_discard {
            self.confirm_discard = false;
            self.switch_to = None;
        } else if let Some(a) = self.alteration.as_mut().filter(|a| a.asking.is_some()) {
            a.asking = None;
        } else if self.accepting {
            self.accepting = false;
            self.notice = None;
            self.focus_pending = true;
        } else if self.searching() {
            if let Field::Ledger(i) = self.focus {
                self.set_ledger_text(i, "");
            }
        } else if self.request_leave() {
            return ScreenAction::Pop;
        }
        ScreenAction::Stay
    }

    /// `true` while the ledger field that has the keyboard holds an unfinished search.
    pub(super) fn searching(&self) -> bool {
        let Field::Ledger(i) = self.focus else {
            return false;
        };
        self.draft
            .rows
            .get(i)
            .is_some_and(|r| r.ledger.is_none() && !r.ledger_text.trim().is_empty())
    }

    pub(super) fn apply_events(&mut self, masters: &Masters, events: Vec<UiEvent>) {
        for event in events {
            match event {
                UiEvent::Focus(field) => {
                    if self.focus != field {
                        self.accepting = false;
                        self.focus = field;
                        self.pick_index = 0;
                    }
                }
                UiEvent::LedgerTyped => self.pick_index = 0,
                UiEvent::Submit { field, back } => {
                    self.focus = field;
                    let asked = std::mem::take(&mut self.accepting);
                    if back {
                        self.step_back();
                    } else if field == Field::Narration && !asked {
                        // Enter on the narration asks first; the second Enter saves (DESIGN.md
                        // section 4: "Enter on narration asks \"Save?\""). Ctrl+A saves at once.
                        self.accepting = true;
                        // A one-line field gives up the keyboard on Enter; the answer is typed
                        // in the narration, so it takes the keyboard back.
                        self.focus_pending = true;
                        self.notice = Some(super::state::Notice::Info(self.tr.t("voucher.accept")));
                    } else {
                        self.submit(masters);
                    }
                }
                UiEvent::Pick(j) => {
                    self.pick_index = j;
                    self.submit(masters);
                }
                UiEvent::Side(i) => self.toggle_side(i),
            }
        }
    }
}
