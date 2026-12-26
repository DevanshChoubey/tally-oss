//! Saving a voucher and leaving the screen.

use ledgerly_core::{DrCr, Outcome, Paise};
use ledgerly_model::validate::LineTotals;
use ledgerly_model::{Masters, Voucher, VoucherError};

use super::display::format_amount;
use super::draft::{DraftError, DraftRow, VoucherDraft};
use super::kind::EntryKind;
use super::state::{CONTRA_EMPTY, Field, Notice, VoucherEntryScreen};

impl VoucherEntryScreen {
    // ---- saving and leaving ----

    /// Ctrl+A / Ctrl+S: checks the draft and, when it passes, leaves the voucher for the host in
    /// [`VoucherEntryScreen::take_save_request`]. The draft stays on screen until the host calls
    /// [`VoucherEntryScreen::confirm_saved`]. With a line's cost centres open it accepts them
    /// instead, as the product's Ctrl+A does there.
    pub fn save(&mut self, masters: &Masters) {
        // Nothing is saved while "Discard?" waits for its answer, whatever asked for the save.
        if self.confirm_discard {
            return;
        }
        // Ctrl+A in the cost centre allocations saves that screen; a second Ctrl+A saves the
        // voucher ("Press Ctrl+A to save the Cost Centre Allocations screen", then "Press Ctrl+A
        // to save the Payment voucher": help.tallysolutions.com/allocate-payments-to-cost-centre/,
        // read 2026-12-08).
        if self.cost_panel.is_some() {
            return self.accept_cost(masters);
        }
        if let Some(date) = self.reconciled_question(masters)
            && let Some(a) = self.alteration.as_mut()
        {
            a.asking = Some(date);
            return;
        }
        let built = self.build(masters);
        if !matches!(built, Ok(Outcome::Value(_)))
            && let Some(a) = self.alteration.as_mut()
        {
            // A refused save forgets the reconciled-voucher answer: the next save asks again.
            a.bank_choice = None;
        }
        match built {
            Ok(Outcome::Value(voucher)) => {
                self.outbox = Some(voucher);
                self.notice = Some(Notice::Info(self.tr.t("voucher.checked")));
            }
            Ok(Outcome::Unsupported(u)) => {
                self.fail(self.tr.tf(
                    "voucher.not_supported",
                    &[("what", &u.what), ("reason", &u.reason)],
                ));
            }
            // A contra with nothing in it has no account and no amount: both are said, as the
            // mock's contra does (index.html:2082).
            Err(DraftError::Voucher(VoucherError::Empty))
                if self.draft.kind == EntryKind::Contra =>
            {
                // The refused contra lists both of its lines, each saying what it still needs.
                if self.draft.rows.len() < 2 {
                    self.draft.rows.push(DraftRow::empty(DrCr::Cr));
                }
                self.fail(CONTRA_EMPTY);
            }
            Err(DraftError::Voucher(VoucherError::Unbalanced { dr, cr })) => {
                self.fail(unbalanced_text(dr, cr));
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Why the Save button is shut (UX review F-10): the draft is not a whole voucher yet, or the
    /// engine's reason. `None` while the engine would take the voucher.
    #[must_use]
    pub fn save_blocked(&self) -> Option<&str> {
        self.extras.gate.shown().blocked()
    }

    /// The voucher the user asked to save, once.
    pub fn take_save_request(&mut self) -> Option<Voucher> {
        self.outbox.take()
    }

    /// The host posted the voucher: starts a fresh one, keeping type and date.
    pub fn confirm_saved(&mut self) {
        let registration = self.draft.registration.unmade();
        self.draft = VoucherDraft::new(
            self.draft.type_id,
            self.draft.kind,
            self.draft.date_text.clone(),
        );
        self.draft.registration = registration;
        self.outbox = None;
        self.stat_mark = None;
        self.mark_gstin = false;
        self.stat_extra = None;
        self.advance_card = super::advance_card::AdvanceCard::default();
        self.advance_tds_card = super::advance_tds_card::AdvanceTdsCard::default();
        self.paid_back = None;
        self.tds_card.forget_question();
        self.extras.forget_number();
        let saved = crate::i18n::lit("Saved. Next voucher.");
        // A receipt of an advance paid back says what the next bills will ask.
        self.notice = Some(Notice::Info(match self.take_repaid_warning() {
            Some(warning) => format!("{warning} {saved}"),
            None => saved,
        }));
        self.go(Field::Ledger(0));
    }

    /// The host could not post the voucher: the draft stays and the reason is shown.
    pub fn save_failed(&mut self, reason: &str) {
        self.outbox = None;
        if let Some(a) = self.alteration.as_mut() {
            a.bank_choice = None;
        }
        self.fail(self.tr.tf("voucher.not_saved", &[("reason", reason)]));
    }

    /// The bank date of the reconciled voucher whose changed bank line the save asks about
    /// (mock `receipt.alter-reconciled`), while the question is on screen.
    #[must_use]
    pub fn asking_reconciled(&self) -> Option<ledgerly_core::Date> {
        self.alteration.as_ref().and_then(|a| a.asking)
    }

    /// Answers the reconciled-voucher question: Back returns to the voucher; Remove or Retain
    /// saves it with that answer.
    pub fn answer_reconciled(&mut self, masters: &Masters, choice: super::BankDateChoice) {
        let Some(a) = self.alteration.as_mut() else {
            return;
        };
        a.asking = None;
        if choice == super::BankDateChoice::Back {
            return;
        }
        a.bank_choice = Some((choice, self.draft.clone()));
        self.save(masters);
    }

    /// Esc: returns `true` when the screen can close now; otherwise asks "discard?" first.
    pub fn request_leave(&mut self) -> bool {
        if self.untouched() {
            true
        } else {
            self.confirm_discard = true;
            false
        }
    }

    /// `true` when leaving loses nothing: a new voucher with nothing typed, or an alteration whose
    /// draft is as it opened.
    pub(super) fn untouched(&self) -> bool {
        match &self.alteration {
            Some(a) => a.opened == self.draft,
            None => self.draft.is_blank(),
        }
    }

    /// `true` while the screen asks "discard this voucher?".
    #[must_use]
    pub fn is_confirming_discard(&self) -> bool {
        self.confirm_discard
    }

    /// Answers the "discard?" question; `true` means leave.
    pub fn answer_discard(&mut self, discard: bool) -> bool {
        self.confirm_discard = false;
        if !discard {
            self.switch_to = None;
        }
        discard
    }
}

/// What saving says when debits and credits differ (index.html:2067): by how much, and which
/// side the missing amount goes on. The figures are the model's totals, not a sum made here.
fn unbalanced_text(debit: Paise, credit: Paise) -> String {
    match (LineTotals { debit, credit }).difference() {
        Ok(Some(d)) => {
            let side = match d.side {
                DrCr::Dr => "credit",
                DrCr::Cr => "debit",
            };
            let amount = format_amount(d.amount);
            format!(
                "Debit and credit differ by {amount}. Enter {amount} more on the {side} side to save."
            )
        }
        Ok(None) => crate::i18n::lit("Debit and credit are equal."),
        Err(e) => format!("Debit and credit cannot be compared: {e}"),
    }
}
